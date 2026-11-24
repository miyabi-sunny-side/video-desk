"""Stand-ins for the services video-desk talks to, driven by files in one directory.

usage: fakes.py DIR COMFY_PORT SWITCH_PORT LLM_PORT DEPOT_PORT

ComfyUI (COMFY_PORT). Videos are "saved" as copies of sample.mp4 under DIR/output, uploaded
pictures are kept under DIR/input. A prompt that is interrupted leaves the queue a moment
later, as the real one does between two steps, and is in the history only from then on.
  hold          while present, queued prompts stay unfinished
  comfy_reject  while present, POST /prompt answers 400 with a node error
  comfy_error   while present, a prompt ends with an execution error
  comfy_down    while present, every request answers 503
gpu-switch (SWITCH_PORT)
  owner         the current owner (absent: nobody)
  gpu_busy      while present, POST /api/switch answers 409 with the tenant "render" busy
LLM (LLM_PORT)
  llm_reply     the content of the next replies (absent: the parts of a prompt, with the request
                in the scene and handed whole to the first step)
  llm_forgets   a part of the request that is handed to no step, until the LLM is told so
  llm_deaf      while present, being told changes nothing
  llm_down      while present, answers 500
depot (DEPOT_PORT)
  serves depot.json as /api/items and DIR/depot/ as /files/ and /thumbs/

Every request is appended to DIR/calls as one JSON object per line.
"""
import http.server
import json
import os
import re
import shutil
import sys
import threading
import time
import urllib.parse

d, ports = sys.argv[1], [int(p) for p in sys.argv[2:6]]
SAMPLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "sample.mp4")
lock = threading.Lock()
prompts = {}  # id -> filename_prefix
queued = [0]  # how many prompts were queued so far
graphs = {}  # id -> the graph it was queued with
stopped = {}  # id -> when the interrupted prompt leaves the queue and enters the history
LEAVES_AFTER = 0.3


REF_NAMES = {f"ref_images.ref_image_{n}" for n in range(9)}
# prompt id -> an input the reference node does not have
unknown = {}


def path(name):
    return os.path.join(d, name)


def flag(name):
    return os.path.exists(path(name))


def note(service, method, url, body=None):
    with lock, open(path("calls"), "a") as f:
        f.write(json.dumps({"service": service, "method": method, "path": url, "body": body}, ensure_ascii=False) + "\n")


class Base(http.server.BaseHTTPRequestHandler):
    service = ""

    def log_message(self, *args):
        pass

    def answer(self, body, code=200, kind="application/json"):
        data = body if isinstance(body, bytes) else json.dumps(body, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def body(self):
        return self.rfile.read(int(self.headers.get("Content-Length") or 0))

    def json(self):
        data = json.loads(self.body() or b"null")
        note(self.service, self.command, self.path, data)
        return data


class Comfy(Base):
    service = "comfyui"

    def do_GET(self):
        if flag("comfy_down"):
            return self.answer({}, 503)
        if self.path.startswith("/history/"):
            pid = self.path.rsplit("/", 1)[1]
            if pid not in prompts:
                return self.answer({})
            if pid in stopped:
                if time.time() < stopped[pid]:
                    return self.answer({})
                messages = [["execution_start", {}], ["execution_interrupted", {}]]
                return self.answer({pid: {"status": {"status_str": "error", "completed": False, "messages": messages}, "outputs": {}}})
            if flag("hold"):
                return self.answer({})
            if flag("comfy_error"):
                messages = [["execution_start", {}], ["execution_error", {"node_type": "SamplerCustomAdvanced", "exception_message": "CUDA out of memory\n"}]]
                return self.answer({pid: {"status": {"status_str": "error", "completed": False, "messages": messages}, "outputs": {}}})
            if pid in unknown:
                messages = [["execution_start", {}], ["execution_error", {"node_type": "MiniMaxH3ReferenceToVideo", "exception_message": f"MiniMaxH3ReferenceToVideo.execute() got an unexpected keyword argument '{unknown[pid]}'\n"}]]
                return self.answer({pid: {"status": {"status_str": "error", "completed": False, "messages": messages}, "outputs": {}}})
            prefix = prompts[pid]
            folder, name = os.path.split(prefix)
            os.makedirs(path(os.path.join("output", folder)), exist_ok=True)
            shutil.copyfile(SAMPLE, path(os.path.join("output", folder, name + "_00001_.mp4")))
            outputs = {"92": {"images": [{"filename": name + "_00001_.mp4", "subfolder": folder, "type": "output"}], "animated": [True]}}
            return self.answer({pid: {"status": {"status_str": "success", "completed": True, "messages": []}, "outputs": outputs}})
        if self.path == "/queue":
            left = [pid for pid, at in stopped.items() if time.time() >= at]
            running = [[n, pid, graphs.get(pid, {}), {}, []] for n, pid in enumerate(prompts) if pid not in left] if flag("hold") else []
            return self.answer({"queue_running": running, "queue_pending": []})
        self.answer({}, 404)

    def do_POST(self):
        if flag("comfy_down"):
            return self.answer({}, 503)
        if self.path == "/upload/image":
            raw = self.body()
            name = re.search(rb'filename="([^"]+)"', raw).group(1).decode()
            boundary = b"--" + self.headers["Content-Type"].split("boundary=")[1].encode()
            fields = {}
            for part in raw.split(boundary)[1:-1]:
                head, _, content = part.partition(b"\r\n\r\n")
                fields[re.search(rb'name="([^"]+)"', head).group(1).decode()] = content[:-2]
            # like the real one: a name that is taken is written over only when asked to
            overwrite = fields.get("overwrite") in (b"true", b"1")
            stem, ext = os.path.splitext(name)
            n = 0
            while not overwrite and os.path.exists(path(os.path.join("input", name))):
                n += 1
                name = f"{stem} ({n}){ext}"
            os.makedirs(path("input"), exist_ok=True)
            with open(path(os.path.join("input", name)), "wb") as f:
                f.write(fields["image"])
            note(self.service, "POST", self.path, {"filename": name, "bytes": len(raw)})
            return self.answer({"name": name, "subfolder": "", "type": "input"})
        data = self.json()
        if self.path == "/history":
            with lock:
                for pid in data.get("delete", []):
                    # a prompt that is still leaving the queue has no entry to delete yet
                    if pid not in stopped or time.time() >= stopped[pid]:
                        prompts.pop(pid, None)
            return self.answer({})
        if self.path == "/interrupt":
            with lock:
                if data.get("prompt_id") in prompts:
                    stopped.setdefault(data["prompt_id"], time.time() + LEAVES_AFTER)
            return self.answer({})
        if self.path == "/prompt":
            if flag("comfy_reject"):
                return self.answer({"error": {"type": "prompt_outputs_failed_validation", "message": "Prompt outputs failed validation"},
                                    "node_errors": {"136": {"class_type": "UNETLoader", "errors": [{"message": "Value not in list", "details": "unet_name"}]}}}, 400)
            with lock:
                queued[0] += 1
                pid = f"p{queued[0]}"
                prompts[pid] = data["prompt"]["92"]["inputs"]["filename_prefix"]
                graphs[pid] = data["prompt"]
                # like the real node, which takes ref_image_0 to ref_image_8 and fails on any other name
                for node in data["prompt"].values():
                    if node["class_type"] == "MiniMaxH3ReferenceToVideo":
                        for name in node["inputs"]:
                            if name.startswith("ref_images.") and name not in REF_NAMES:
                                unknown[pid] = name
            return self.answer({"prompt_id": pid})
        self.answer({})


class Switch(Base):
    service = "gpu-switch"

    def owner(self):
        return open(path("owner")).read().strip() if flag("owner") else None

    def do_GET(self):
        tenants = [{"id": "video", "title": "動画"}, {"id": "render", "title": "Render"}]
        self.answer({"owner": self.owner(), "tenants": tenants})

    def do_POST(self):
        data = self.json()
        if self.path == "/api/switch":
            if flag("gpu_busy"):
                return self.answer({"error": "busy", "message": "in the middle of a job: render", "busy": ["render"]}, 409)
            with open(path("owner"), "w") as f:
                f.write(data["to"])
            return self.answer({"to": data["to"], "owner": data["to"], "freed": True})
        if self.path == "/api/release":
            if self.owner() == data.get("tenant"):
                os.remove(path("owner"))
            return self.answer({"to": None, "owner": self.owner(), "freed": True})
        self.answer({}, 404)


class Llm(Base):
    service = "llm"

    def do_POST(self):
        data = json.loads(self.body())
        content = data["messages"][1]["content"]
        texts = [part["text"] for part in content if part["type"] == "text"]
        images = [part["image_url"]["url"][:23] for part in content if part["type"] == "image_url"]
        note(self.service, "POST", self.path, {"texts": texts, "images": images, "seed": data.get("seed"), "model": data.get("model")})
        if flag("llm_down"):
            return self.answer({"error": "overloaded"}, 500)
        if flag("llm_reply"):
            reply = open(path("llm_reply")).read()
        else:
            request = next(text for text in texts if text.startswith("The request:")).split("\n", 1)[1]
            told = any(text.startswith("Your last answer left") for text in texts) and not flag("llm_deaf")
            # the user's words each step carries: all of them, or what stands around the forgotten part
            words = request.split(open(path("llm_forgets")).read(), 1) if flag("llm_forgets") and not told else [request]
            shows = {f"<Picture {n}>": f"the thing {n}" for n in range(1, 1 + sum(text.startswith("Reference image") for text in texts))}
            steps = [{"words": words[0], "does": "It begins.", "how": "Slowly.", "seconds": 2, "back": f"「{request}」の動画です。"},
                     {"words": words[-1] if len(words) > 1 else "", "does": "It happens.", "how": "", "seconds": 3, "back": ""}]
            reply = json.dumps({"pictures": shows, "setting": [], "scene": f"A video of: {request}", "steps": steps,
                                "camera": "A static camera.", "keeps": "Everything else.", "sounds": "A soft thud. No speech."}, ensure_ascii=False)
        self.answer({"choices": [{"message": {"content": reply}, "finish_reason": "stop"}]})


class Depot(Base):
    service = "depot"

    def do_GET(self):
        note(self.service, "GET", self.path)
        if self.path == "/api/items":
            return self.answer(open(path("depot.json"), "rb").read() if flag("depot.json") else {"items": []})
        match = re.match(r"/(files|thumbs)/(.+)", urllib.parse.unquote(self.path))
        file = match and path(os.path.join("depot", match.group(2)))
        if file and os.path.isfile(file):
            return self.answer(open(file, "rb").read(), kind="image/png")
        self.answer({"error": "not found"}, 404)


servers = [http.server.ThreadingHTTPServer(("127.0.0.1", port), handler) for port, handler in zip(ports, [Comfy, Switch, Llm, Depot])]
for server in servers[1:]:
    threading.Thread(target=server.serve_forever, daemon=True).start()
servers[0].serve_forever()
