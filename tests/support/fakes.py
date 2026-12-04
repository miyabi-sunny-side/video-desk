"""Stand-ins for the services video-desk talks to (ComfyUI, an OpenAI-compatible LLM, the voice
studio and image-desk), driven by files in one directory.

usage: fakes.py DIR COMFY_PORT LLM_PORT VOICE_PORT IMAGE_DESK_PORT

ComfyUI (COMFY_PORT). Videos are saved as copies of sample.mp4 under DIR/output, and the
picture of a graph that ends in SaveImage as a PNG; uploaded pictures are kept under DIR/input.
Outputs are served over HTTP via GET /view?filename=...&subfolder=...&type=output.
  sample        the file under DIR that is saved in place of sample.mp4
  sample_still  the file under DIR that is saved as the picture of a still
  hold          while present, queued prompts stay unfinished (the ones that ended before stay ended)
  comfy_stuck   while present, ComfyUI is stuck with the prompts it was given: they stay unfinished,
                and its log does not move
  GET /internal/logs/raw answers the newest line of its log, which moves at every look, unless
                ComfyUI is stuck
  comfy_reject  while present, POST /prompt answers 400 with a node error
  comfy_error   while present, a prompt ends with an execution error
  comfy_down    while present, every request answers 503
  comfy_off     while present, ComfyUI is stopped: every request is closed without an answer
  comfy_slow    while present, a model that is let go of takes its time: the free memory
                grows at every look, and the model is in memory until the flag is gone
  comfy_unheard the next POST /free is answered and not heard (the flag is removed)
  end_after_history  the prompts that hold keeps unfinished end right after the next
                GET /history?max_items answers (the flag and hold are removed)
  others_after_free  a moment after the next POST /free has taken effect, another program's
                prompt with the model this flag names is made (the flag is removed)
  comfy_restarted  ComfyUI was started anew: at the next request it has forgotten its queue,
                its history and its models (the flag is removed). The output directory stays
  prompt_hold   while present, POST /prompt queues the prompt and does not answer
  comfy_stop_hold  while present, POST /queue (taking a prompt out of the queue) is not answered
LLM (LLM_PORT)
  llm_reply     the content of the next replies
  llm_forgets   a part of the request that is handed to no step, until the LLM is told so
  llm_forgets_read  the same for a still, once the LLM is told where a reader found its prompt to differ
  llm_deaf      while present, being told changes nothing
  llm_down      while present, answers 500
  llm_hold      while present, a request is not answered
  llm_check     the replies to the next prompt_check requests, one line each
  llm_check_down  while present, prompt_check answers 500
  DIR/llm_most holds the most requests the LLM had at once
image-desk (IMAGE_DESK_PORT): a shelf of 14 finished pictures (13 is still being drawn), two
characters, one of three pictures and one of eleven, an album of three of the pictures under two
labels, and an inbox the pictures handed in are kept in (DIR/inbox.json, their bodies alone in
DIR/inbox-<n>.bin)
  image_desk_down  while present, every request answers 503
  image_desk_odd   while present, the lists answer in a shape of another kind
  image_desk_old   while present, it is of a version before the album and the inbox: those
                   routes answer 404 with no JSON, as a route it has not
  image_desk_full  while present, the inbox refuses a picture: it holds 100

Every request is appended to DIR/calls as one JSON object per line. "ready" is printed when
every port is bound; a port that is taken ends the process instead.
"""
import http.server
import json
import os
import re
import shutil
import struct
import sys
import threading
import time
import urllib.parse
import uuid
import zlib

d, ports = sys.argv[1], [int(p) for p in sys.argv[2:6]]
SAMPLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "sample.mp4")
lock = threading.Lock()
prompts = {}  # id -> filename_prefix
queued = [0]  # how many prompts were queued so far
entries = []  # the ids of the prompts in the order they were queued, one for each time
graphs = {}  # id -> the graph it was queued with
stopped = {}  # id -> when the interrupted prompt leaves the queue and enters the history
ended = []  # the ids in the history, in the order the prompts ended: the newest last
# as many times shorter as the desk's waits between two looks (DESK_TEMPO, the same for both)
LEAVES_AFTER = 0.3 / float(os.environ.get("DESK_TEMPO", "1"))
held = set()  # the video models in memory, by file
letting_go = [None]  # when POST /free takes effect
others_due = [None]  # when another program's prompt is made after a POST /free took effect
most_held = [0]
leaving = [0]  # how often the memory was looked at while a model was slow to leave
unheard = [False]  # a POST /free that was not heard is still to be acted on
asking = [0, 0]  # the requests the LLM has at the moment, and the most it had at once
GIB = 1 << 30
newest_line = [None]  # the newest line of ComfyUI's log


REF_NAMES = {f"ref_images.ref_image_{n}" for n in range(9)}
# prompt id -> (the node, an input it does not have)
unknown = {}
# the pictures each image node takes: the first counts a hundred from 0, the second names
# nine, the third sixteen
IMAGE_NAMES = {"MiniMaxH3ImageConditioning": {f"images.image_{n}" for n in range(100)},
               "PH3ImageConditioning": {f"images.image_{n}" for n in range(1, 10)},
               "TextEncodeQwenImage21": {f"images.image_{n}" for n in range(1, 17)}}
stills = set()  # the prompts whose graph saves a picture
refmods = set()  # pre-encoded RefMod bundle names saved by MiniMaxH3RefModExtract
refmod_meta = {}  # name -> {"kind", "tokens", "description"}


def refmods_root():
    if not flag("refmods_dir"):
        return None
    val = open(path("refmods_dir")).read().strip()
    return val or None


def scan_refmod_names():
    with lock:
        names = set(refmods)
    if flag("refmods"):
        for line in open(path("refmods")).read().splitlines():
            if line.strip():
                names.add(line.strip())
    root = refmods_root()
    if root and os.path.isdir(root):
        for cur, _, files in os.walk(root):
            for fname in files:
                if fname.endswith(".safetensors"):
                    rel = os.path.relpath(os.path.join(cur, fname), root).replace("\\", "/")
                    names.add(rel[:-len(".safetensors")])
    return sorted(names)


def write_fake_safetensors(root, qualified, description, members):
    full = os.path.join(root, *qualified.split("/")) + ".safetensors"
    os.makedirs(os.path.dirname(full), exist_ok=True)
    bundle = {
        "kind": "bundle" if members > 1 else "image",
        "members": [
            {"name": f"ref_{i+1}", "kind": "image", "latent_t": 1, "latent_h": 64, "latent_w": 64, "description": description if i == 0 else ""}
            for i in range(max(1, members))
        ],
        "latent_t": 1,
        "latent_h": 64,
        "latent_w": 64,
        "description": description,
    }
    header = json.dumps({"__metadata__": {"refmod_meta": json.dumps(bundle)}}).encode("utf-8")
    with open(full, "wb") as f:
        f.write(struct.pack("<Q", len(header)))
        f.write(header)


def png(width, height, colour):
    """A picture of one colour, as the bytes of a PNG."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\x00" + bytes(colour) * width for _ in range(height))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def one(graph, key, cls=None):
    """The value of the input `key` of the first node that has it (and is of class `cls`)."""
    for node in graph.values():
        if key in node.get("inputs", {}) and cls in (None, node.get("class_type")):
            return node["inputs"][key]


def saves_of(graph):
    """The id and the prefix of every SaveImage of a graph."""
    return [(number, node["inputs"]["filename_prefix"]) for number, node in graph.items() if node["class_type"] == "SaveImage"]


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
        try:
            self.send_response(code)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError):
            pass  # the desk broke the request off

    def body(self):
        return self.rfile.read(int(self.headers.get("Content-Length") or 0))

    def json(self):
        data = json.loads(self.body() or b"null")
        note(self.service, self.command, self.path, data)
        return data


def running():
    """Whether a prompt has not ended yet."""
    return any(pid in prompts and pid not in ended for pid in entries)


def settle():
    """Lets go of the models once a POST /free has taken effect: after the prompt that runs."""
    with lock:
        if letting_go[0] is not None and time.time() >= letting_go[0] and not flag("comfy_slow") and not running():
            held.clear()
            letting_go[0] = None
            leaving[0] = 0
            if flag("others_after_free"):
                others_due[0] = time.time() + LEAVES_AFTER
        if others_due[0] is not None and time.time() >= others_due[0]:
            others_due[0] = None
            unet = open(path("others_after_free")).read().strip()
            os.remove(path("others_after_free"))
            queued[0] += 1
            pid = f"p{queued[0]}"
            entries.append(pid)
            prompts[pid] = "video/other/x"
            graphs[pid] = {"136": {"class_type": "UNETLoader", "inputs": {"unet_name": unet}}}
            held.add(unet)
            ended.append(pid)


def free_memory():
    """What GET /system_stats says: a model takes most of the card and of the machine."""
    settle()
    with lock:
        if held and letting_go[0] is not None and flag("comfy_slow"):
            leaving[0] += 1
        gone = GIB * leaving[0]
        vram, ram = (GIB, 4 * GIB + gone) if held else (15 * GIB, 30 * GIB)
    # the real one reserves next to nothing through torch, with a model or without
    return {"system": {"ram_total": 62 * GIB, "ram_free": ram},
            "devices": [{"vram_total": 16 * GIB, "vram_free": vram, "torch_vram_total": GIB // 8}]}


def hold(unet):
    """Loads a video model beside the ones in memory."""
    settle()
    with lock:
        held.add(unet)
        if len(held) > most_held[0]:
            most_held[0] = len(held)
            with open(path("most_held"), "w") as f:
                f.write(str(most_held[0]))
        if unheard[0]:
            # read only now, after the prompt was taken: too late for the model that was to go
            unheard[0] = False
            held.clear()


def empty():
    """ComfyUI was started anew, or stopped: it holds nothing."""
    with lock:
        held.clear()
        letting_go[0] = None
        unheard[0] = False


def forget():
    """ComfyUI was started anew: it has forgotten its queue, its history and its models."""
    empty()
    with lock:
        for kept in (prompts, graphs, stopped, unknown):
            kept.clear()
        stills.clear()
        entries.clear()
        ended.clear()


def restarted():
    """Forgets the queue and the history when ComfyUI was started anew."""
    if not flag("comfy_restarted"):
        return
    os.remove(path("comfy_restarted"))
    forget()


def is_upscale_graph(graph):
    """Whether `graph` is an upscale workflow rather than video/still generation."""
    return any(
        node.get("class_type") in (
            "UpscaleModelLoader",
            "SeedVR2Conditioning",
            "RelayVSRConditioning",
            "KandinskySRUpscale",
            "ReCaVSRUpscale",
            "KandinskyVideoSRUpscale",
            "BEN3RemoveBackground",
        )
        for node in graph.values()
        if isinstance(node, dict)
    )


def held_for(pid):
    """Whether prompt `pid` stays unfinished."""
    if held_back():
        return True
    if flag("hold_from"):
        try:
            limit = int(open(path("hold_from")).read().strip())
            if pid in entries and entries.index(pid) + 1 >= limit:
                return True
        except (OSError, ValueError):
            pass
    return flag("hold_generate") and not is_upscale_graph(graphs.get(pid, {}))


def end():
    """Puts the prompts that have ended into the history, in the order they ended: a stopped one
    once it has left the queue, the others once nothing holds them."""
    now = time.time()
    with lock:
        for pid in entries:
            if pid in ended or pid not in prompts:
                continue
            if pid in stopped and now >= stopped[pid] or pid not in stopped and not held_for(pid):
                ended.append(pid)


def held_back():
    """Whether the prompts that are given stay unfinished: held, or ComfyUI is stuck."""
    return flag("hold") or flag("comfy_stuck")


def history(count):
    """What GET /history answers: the newest `count` entries, all of them for None."""
    with lock:
        newest = ended if count is None else ended[len(ended) - count:] if count > 0 else []
        return {pid: {"prompt": [n, pid, graphs.get(pid, {}), {"client_id": "x"}, []], "outputs": {},
                      "status": {"status_str": "success", "completed": True, "messages": []}, "meta": {}}
                for n, pid in enumerate(newest)}


def canonical(pid):
    """Whether the real one takes `pid` for a prompt's id."""
    try:
        return isinstance(pid, str) and str(uuid.UUID(pid)) == pid
    except ValueError:
        return False


class Comfy(Base):
    service = "comfyui"

    def do_GET(self):
        if flag("comfy_off"):
            # stopped: the connection is closed without an answer
            self.close_connection = True
            return
        if flag("comfy_down"):
            return self.answer({}, 503)
        restarted()
        end()
        if self.path == "/system_stats":
            return self.answer(free_memory())
        if self.path == "/object_info/MiniMaxH3RefModsLoader":
            if flag("refmods_off"):
                return self.answer({})
            choices = ["(none)"] + scan_refmod_names()
            return self.answer({
                "MiniMaxH3RefModsLoader": {
                    "input": {
                        "required": {
                            "mod_1": [choices],
                        }
                    }
                }
            })
        if self.path == "/refmods/library":
            if flag("refmods_off"):
                return self.answer([], 404)
            names = scan_refmod_names()
            items = []
            with lock:
                meta_copy = dict(refmod_meta)
            for name in names:
                info = meta_copy.get(name, {})
                items.append({
                    "name": name,
                    "kind": info.get("kind", "bundle"),
                    "path": f"/models/refmods/{name}.safetensors",
                    "tokens": info.get("tokens", 1024),
                    "description": info.get("description", ""),
                })
            return self.answer(items)
        if self.path == "/internal/logs/raw":
            with lock:
                if not flag("comfy_stuck") or newest_line[0] is None:
                    newest_line[0] = {"t": "%.6f" % time.time(), "m": "\r 50%|#####     | 4/8"}
                line = newest_line[0]
            return self.answer({"entries": [line], "size": {"cols": 80, "rows": 24}})
        url = urllib.parse.urlsplit(self.path)
        if url.path == "/view":
            note(self.service, "GET", self.path)
            qs = urllib.parse.parse_qs(url.query)
            filename = (qs.get("filename") or [""])[0]
            subfolder = (qs.get("subfolder") or [""])[0]
            stored = path(os.path.join("output", subfolder, filename))
            if filename.endswith(".png"):
                if os.path.isfile(stored):
                    with open(stored, "rb") as f:
                        data = f.read()
                elif flag("sample_still"):
                    with open(path(open(path("sample_still")).read().strip()), "rb") as f:
                        data = f.read()
                else:
                    data = png(64, 36, (200, 120, 30))
                ct = "image/png"
            elif filename.endswith(".safetensors"):
                if os.path.isfile(stored):
                    with open(stored, "rb") as f:
                        data = f.read()
                else:
                    data = b"FAKE_H3_LATENT:" + filename.encode()
                ct = "application/octet-stream"
            else:
                if os.path.isfile(stored):
                    with open(stored, "rb") as f:
                        data = f.read()
                else:
                    sample = path(open(path("sample")).read().strip()) if flag("sample") else SAMPLE
                    with open(sample, "rb") as f:
                        data = f.read()
                ct = "video/mp4"
            self.send_response(200)
            self.send_header("Content-Type", ct)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        if url.path == "/history":
            note(self.service, "GET", self.path)
            count = urllib.parse.parse_qs(url.query).get("max_items")
            self.answer(history(int(count[0]) if count else None))
            if count and flag("end_after_history"):
                os.remove(path("end_after_history"))
                if flag("hold"):
                    os.remove(path("hold"))
            return
        if self.path.startswith("/history/"):
            pid = self.path.rsplit("/", 1)[1]
            # read at once: the desk may take the entry out, or ComfyUI forget it, meanwhile
            with lock:
                prefix = prompts.get(pid)
                leaves = stopped.get(pid)
                over = pid in ended
                odd = unknown.get(pid)
                still = pid in stills
                graph = graphs.get(pid, {})
            if prefix is None:
                return self.answer({})
            if leaves is not None:
                if time.time() < leaves:
                    return self.answer({})
                messages = [["execution_start", {}], ["execution_interrupted", {}]]
                return self.answer({pid: {"status": {"status_str": "error", "completed": False, "messages": messages}, "outputs": {}}})
            if held_for(pid) and not over:
                return self.answer({})
            if flag("comfy_error"):
                messages = [["execution_start", {}], ["execution_error", {"node_type": "SamplerCustomAdvanced", "exception_message": "CUDA out of memory\n"}]]
                return self.answer({pid: {"status": {"status_str": "error", "completed": False, "messages": messages}, "outputs": {}}})
            if odd:
                cls, name = odd
                messages = [["execution_start", {}], ["execution_error", {"node_type": cls, "exception_message": f"{cls}.execute() got an unexpected keyword argument '{name}'\n"}]]
                return self.answer({pid: {"status": {"status_str": "error", "completed": False, "messages": messages}, "outputs": {}}})
            if prefix == "__refmod__":
                return self.answer({pid: {"status": {"status_str": "success", "completed": True, "messages": []}, "outputs": {}}})
            folder, name = os.path.split(prefix)
            os.makedirs(path(os.path.join("output", folder)), exist_ok=True)
            if still:
                # every SaveImage of the graph saves its picture: one for each step of a still
                outputs = {}
                for idx, (number, prefix) in enumerate(saves_of(graph)):
                    folder, name = os.path.split(prefix)
                    os.makedirs(path(os.path.join("output", folder)), exist_ok=True)
                    saved = path(os.path.join("output", folder, name + "_00001_.png"))
                    if flag("sample_still"):
                        shutil.copyfile(path(open(path("sample_still")).read().strip()), saved)
                    else:
                        tint = (200, (120 + idx * 17) % 256, 30) if number.startswith("save_") else (200, 120, 30)
                        with open(saved, "wb") as f:
                            f.write(png(64, 36, tint))
                    outputs[number] = {"images": [{"filename": name + "_00001_.png", "subfolder": folder, "type": "output"}]}
                return self.answer({pid: {"status": {"status_str": "success", "completed": True, "messages": []}, "outputs": outputs}})
            sample = path(open(path("sample")).read().strip()) if flag("sample") else SAMPLE
            if not flag("remote_only"):
                shutil.copyfile(sample, path(os.path.join("output", folder, name + "_00001_.mp4")))
            outputs = {"92": {"images": [{"filename": name + "_00001_.mp4", "subfolder": folder, "type": "output"}], "animated": [True]}}
            for node_id, node in graph.items():
                if node.get("class_type") == "MiniMaxH3MotionContextSaveLatent":
                    lat_prefix = node["inputs"]["filename_prefix"]
                    clip_idx = int(node["inputs"].get("clip_index", 1))
                    lat_folder, lat_stem = os.path.split(lat_prefix)
                    lat_name = f"{lat_stem}_{clip_idx:05d}.safetensors"
                    if not flag("remote_only"):
                        os.makedirs(path(os.path.join("output", lat_folder)), exist_ok=True)
                        with open(path(os.path.join("output", lat_folder, lat_name)), "wb") as f:
                            f.write(f"FAKE_H3_LATENT:{lat_name}".encode())
                    outputs[node_id] = {"latents": [{"filename": lat_name, "subfolder": lat_folder, "type": "output"}]}
            return self.answer({pid: {"status": {"status_str": "success", "completed": True, "messages": []}, "outputs": outputs}})
        if self.path == "/queue":
            # what has not ended: everything while held, and a stopped prompt until it has left
            now = time.time()
            with lock:
                running = [[n, pid, graphs.get(pid, {}), {}, []] for n, pid in enumerate(entries)
                           if pid in prompts and pid not in ended
                           and (held_for(pid) or now < stopped.get(pid, now))]
            return self.answer({"queue_running": running, "queue_pending": []})
        self.answer({}, 404)

    def do_POST(self):
        if flag("comfy_off"):
            self.close_connection = True
            return
        if flag("comfy_down"):
            return self.answer({}, 503)
        restarted()
        end()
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
        if self.path == "/queue":
            while flag("comfy_stop_hold"):
                time.sleep(0.05)
            return self.answer({})
        if self.path == "/history":
            with lock:
                gone = list(ended) if data.get("clear") else data.get("delete", [])
                for pid in gone:
                    # a prompt that is still leaving the queue has no entry to delete yet
                    if pid not in stopped or time.time() >= stopped[pid]:
                        prompts.pop(pid, None)
                        if pid in ended:
                            ended.remove(pid)
            return self.answer({})
        if self.path == "/free":
            if flag("comfy_unheard"):
                os.remove(path("comfy_unheard"))
                unheard[0] = True
            elif data.get("unload_models"):
                with lock:
                    unheard[0] = False
                    letting_go[0] = time.time() + LEAVES_AFTER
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
            # like the real one: a node it does not have, or a file a loader does not list, is
            # refused before anything is queued or loaded
            # (the flag names how the classes of a pack of nodes begin; the first node of the
            # graph that is one of them is the one the answer names)
            pack = open(path("comfy_lacks")).read().strip() if flag("comfy_lacks") else None
            lacks = next((node["class_type"] for node in data["prompt"].values() if pack and node["class_type"].startswith(pack)), None)
            if lacks:
                return self.answer({"error": {"type": "missing_node_type", "message": f"Node '{lacks}' not found. The custom node may not be installed.",
                                              "details": "Node ID '#1'", "extra_info": {"class_type": lacks}}, "node_errors": {}}, 400)
            unlisted = open(path("comfy_unlisted")).read().strip() if flag("comfy_unlisted") else None
            for number, node in data["prompt"].items():
                for name, value in node["inputs"].items():
                    if unlisted is not None and value == unlisted:
                        return self.answer({"error": {"type": "prompt_outputs_failed_validation", "message": "Prompt outputs failed validation"},
                                            "node_errors": {number: {"class_type": node["class_type"], "errors": [
                                                {"type": "value_not_in_list", "message": "Value not in list", "details": f"{name}: '{value}' not in []"}]}}}, 400)
            pid = data.get("prompt_id")
            if pid is not None and not canonical(pid):
                return self.answer({"error": {"type": "invalid_prompt_id", "message": "prompt_id must be a valid UUID"}, "node_errors": {}}, 400)
            if (
                one(data["prompt"], "name", "MiniMaxH3RefModExtract") is None
                and one(data["prompt"], "preview", "MiniMaxH3RefModInspect") is None
                and one(data["prompt"], "model_name", "KandinskySRModelLoader") is None
                and one(data["prompt"], "model_name", "BEN3RemoveBackground") is None
            ):
                hold(one(data["prompt"], "unet_name", "UNETLoader"))
            with lock:
                queued[0] += 1
                pid = pid or f"p{queued[0]}"
                entries.append(pid)
                extract_name = one(data["prompt"], "name", "MiniMaxH3RefModExtract")
                if extract_name:
                    sub = str(one(data["prompt"], "subfolder", "MiniMaxH3RefModExtract") or "").strip("/")
                    desc = str(one(data["prompt"], "description", "MiniMaxH3RefModExtract") or "")
                    extract_node = next(
                        (n for n in data["prompt"].values() if n.get("class_type") == "MiniMaxH3RefModExtract"),
                        {},
                    )
                    members = sum(1 for k in extract_node.get("inputs", {}) if k.startswith("refs_image.ref_image_"))
                    qualified = f"{sub}/{extract_name}" if sub else str(extract_name)
                    root = refmods_root()
                    if root:
                        write_fake_safetensors(root, qualified, desc, members)
                    else:
                        refmods.add(qualified)
                    refmod_meta[qualified] = {
                        "kind": "bundle" if members > 1 else "image",
                        "tokens": max(1, members) * 1024,
                        "description": "" if members > 1 else desc,
                    }
                prompts[pid] = (
                    "__refmod__"
                    if extract_name is not None
                    else (
                        one(data["prompt"], "filename_prefix", "SaveVideo")
                        or one(data["prompt"], "filename_prefix", "SaveImage")
                        or one(data["prompt"], "filename_prefix")
                    )
                )
                graphs[pid] = data["prompt"]
                if any(node["class_type"] == "SaveImage" for node in data["prompt"].values()):
                    stills.add(pid)
                # like the real nodes, which take the pictures they name and fail on any other name
                for node in data["prompt"].values():
                    cls = node["class_type"]
                    for name in node["inputs"]:
                        if cls == "MiniMaxH3ReferenceToVideo" and name.startswith("ref_images.") and name not in REF_NAMES:
                            unknown[pid] = (cls, name)
                        if cls in IMAGE_NAMES and name.startswith("images.") and name not in IMAGE_NAMES[cls]:
                            unknown[pid] = (cls, name)
            while flag("prompt_hold"):
                time.sleep(0.05)
            return self.answer({"prompt_id": pid})
        self.answer({})


class Llm(Base):
    service = "llm"

    def do_POST(self):
        with lock:
            asking[0] += 1
            if asking[0] > asking[1]:
                asking[1] = asking[0]
                with open(path("llm_most"), "w") as f:
                    f.write(str(asking[1]))
        try:
            self.reply()
        finally:
            with lock:
                asking[0] -= 1

    def reply(self):
        data = json.loads(self.body())
        content = data["messages"][1]["content"]
        if isinstance(content, str):
            # a request that is one text, with no picture
            content = [{"type": "text", "text": content}]
        texts = [part["text"] for part in content if part["type"] == "text"]
        urls = [part["image_url"]["url"] for part in content if part["type"] == "image_url"]
        images = [url[:23] for url in urls]
        asked = (data.get("response_format") or {}).get("json_schema", {}).get("name")
        # the real one writes the keys of its answer in the order the schema names them
        schema = (data.get("response_format") or {}).get("json_schema", {}).get("schema") or {}
        # the keys of the answer, then those of one of its parts (a still) or steps (a video)
        properties = schema.get("properties", {})
        order = list(properties) + [key for many in ("parts", "steps") for key in properties.get(many, {}).get("items", {}).get("properties", {})]
        noted = {"texts": texts, "images": images, "pictures": urls, "seed": data.get("seed"), "model": data.get("model"), "max_tokens": data.get("max_tokens"), "asked": asked, "order": order,
                 "system": data["messages"][0]["content"].split(".")[0]}
        note(self.service, "POST", self.path, noted)
        while flag("llm_hold"):
            time.sleep(0.05)
        if flag("llm_down"):
            return self.answer({"error": "overloaded"}, 500)
        if asked == "prompt_check":
            if flag("llm_check_down"):
                return self.answer({"error": "overloaded"}, 500)
            reply = checked(texts[0])
        elif asked == "refmod_description":
            reply = json.dumps({
                "description": "2D anime girl with white hair and twin-cat choker.",
                "ja": "白髪と双子猫のチョーカーを付けた2Dアニメ調の少女。",
            }, ensure_ascii=False)
        elif asked == "refmod_translation":
            body = texts[0]
            if "Revision instruction (Japanese):\n" in body:
                cur = body.split("\n", 1)[1].split("\n\nRevision instruction (Japanese):\n", 1)[0].strip()
                inst = body.split("Revision instruction (Japanese):\n", 1)[1].strip()
                reply = json.dumps({
                    "description": f"{cur} Revised: {inst}",
                    "ja": f"修正反映: {inst}",
                }, ensure_ascii=False)
            else:
                raw = body.split("\n", 1)[1].strip() if "\n" in body else body.strip()
                reply = json.dumps({
                    "description": f"English: {raw}",
                    "ja": f"確認訳: {raw}",
                }, ensure_ascii=False)
        elif asked == "timeline_cue":
            body = texts[0]
            cue = (
                body.split("Directing cue (Japanese):\n", 1)[1].strip()
                if "Directing cue (Japanese):\n" in body
                else body.strip()
            )
            reply = json.dumps({"cue": f"Directing cue: {cue}."}, ensure_ascii=False)
        elif flag("llm_reply"):
            reply = open(path("llm_reply")).read()
        elif asked == "still_prompt":
            request = next(text for text in texts if text.startswith("The request:")).split("\n", 1)[1]
            told = any(text.startswith("Your last answer left") for text in texts) and not flag("llm_deaf")
            read = any(text.startswith("A reader checked") for text in texts)
            forgets = "llm_forgets" if flag("llm_forgets") else "llm_forgets_read" if read and flag("llm_forgets_read") else None
            words = request.split(open(path(forgets)).read(), 1) if forgets and not told else [request]
            looks = f"It looks new, as written again with seed {data.get('seed')}." if read else "It looks new."
            # the pictures under the tags the request names them by
            tags = list(schema.get("properties", {}).get("pictures", {}).get("properties", {}))
            parts = [{"words": words[0], "says": f"Make it: {request}", "looks": looks},
                     {"words": words[-1] if len(words) > 1 else "", "says": "Keep the light.", "looks": ""}]
            if not tags:
                # as the request asks: how a part looks is told only where a picture is changed
                for part in parts:
                    del part["looks"]
            answer = {"pictures": {tag: f"the thing {n}" for n, tag in enumerate(tags, 1)}, "parts": parts,
                      "keeps": "Everything else stays."} if tags else {"parts": parts, "style": "A plain photograph."}
            reply = json.dumps(answer, ensure_ascii=False)
        elif asked == "video_setting":
            setting = next((text.split("\n", 1)[1] for text in texts if text.startswith("Setting:\n")), "")
            told = any(text.startswith("Your last answer left") for text in texts) and not flag("llm_deaf")
            forgets = open(path("llm_forgets")).read() if flag("llm_forgets") else ""
            too_long = flag("llm_forgets_over") and len(setting) > int(open(path("llm_forgets_over")).read())
            if forgets and forgets in setting and (too_long or not told):
                copied = [piece for piece in setting.split(forgets, 1) if piece]
            else:
                copied = [setting] if setting else []
            shows = {f"<Picture {n}>": f"the thing {n}" for n in range(1, 1 + sum(text.startswith("Reference image") for text in texts))}
            answer = {"setting": copied, "scene": f"Set in: {setting}", "camera": "A static camera.",
                      "keeps": "Everything else.", "sounds": "A soft thud. No speech."}
            if "pictures" in properties:
                answer = {"pictures": shows, **answer}
            reply = json.dumps(answer, ensure_ascii=False)
        elif asked == "video_section":
            request = next((text.split("\n", 1)[1] for text in texts if text.startswith("Timeline:\n")), "")
            told = any(text.startswith("Your last answer left") for text in texts) and not flag("llm_deaf")
            forgets = open(path("llm_forgets")).read() if flag("llm_forgets") else ""
            too_long = flag("llm_forgets_over") and len(request) > int(open(path("llm_forgets_over")).read())
            if forgets and forgets in request and (too_long or not told):
                words = request.split(forgets, 1)
            else:
                words = [request]
            steps = [{"words": words[0], "does": "Next it moves.", "how": "", "seconds": 3},
                     {"words": words[-1] if len(words) > 1 else "", "does": "Then it finishes.", "how": "", "seconds": 2}]
            reply = json.dumps({"setting": [], "steps": steps, "camera": "", "keeps": "", "sounds": ""}, ensure_ascii=False)
        else:
            # the timeline, and the setting beside it when there is one
            part = lambda head: next((text.split("\n", 1)[1] for text in texts if text.startswith(head + ":\n")), "")
            request, setting = part("Timeline"), part("Setting")
            told = any(text.startswith("Your last answer left") for text in texts) and not flag("llm_deaf")
            forgets = open(path("llm_forgets")).read() if flag("llm_forgets") else ""
            too_long = flag("llm_forgets_over") and len(request) > int(open(path("llm_forgets_over")).read())
            # the user's words each step carries: all of them, or what stands around the forgotten part
            words = request.split(forgets, 1) if forgets and forgets in request and (too_long or not told) else [request]
            shows = {f"<Picture {n}>": f"the thing {n}" for n in range(1, 1 + sum(text.startswith("Reference image") for text in texts))}
            steps = [{"words": words[0], "does": "It begins.", "how": "Slowly.", "seconds": 2},
                     {"words": words[-1] if len(words) > 1 else "", "does": "It happens.", "how": "", "seconds": 3}]
            scene = f"A video of: {request}" + (f" Set in: {setting}" if setting else "")
            payload = {"pictures": shows, "setting": [setting] if setting else [], "scene": scene, "steps": steps,
                       "camera": "A static camera.", "keeps": "Everything else.", "sounds": "A soft thud. No speech."}
            if "recommended_seconds" in properties:
                allowed = properties["recommended_seconds"].get("enum") or [5]
                chosen = int(open(path("llm_seconds")).read().strip()) if flag("llm_seconds") else allowed[-1]
                payload["recommended_seconds"] = chosen
            reply = json.dumps(payload, ensure_ascii=False)
        room = data.get("max_tokens") or len(reply)
        self.answer({"choices": [{"message": {"content": reply[:room]}, "finish_reason": "stop" if len(reply) <= room else "length"}]})


def checked(text):
    """The reply to a request to read a prompt: the next line of llm_check, or no difference."""
    with lock:
        if flag("llm_check"):
            lines = open(path("llm_check")).read().splitlines()
            if lines:
                with open(path("llm_check"), "w") as f:
                    f.write("".join(line + "\n" for line in lines[1:]))
                return lines[0]
    sentences = text.split("The prompt:\n", 1)[1].split("\n")
    orders = [{"words": "", "by": [n], "back": "", "same": "yes", "note": ""}
              for n, sentence in enumerate(sentences, 1) if sentence.startswith(f"{n}. [order] ")]
    return json.dumps({"orders": orders, "stays": []})


def make_wav(duration_secs=1.5, sample_rate=16000, freq_hz=440.0):
    """Synthesizes a valid mono 16-bit PCM WAV of `duration_secs` seconds."""
    import math
    n_samples = max(1, int(round(duration_secs * sample_rate)))
    data_size = n_samples * 2
    header = struct.pack(
        "<4sI4s4sIHHIIHH4sI",
        b"RIFF",
        36 + data_size,
        b"WAVE",
        b"fmt ",
        16,
        1,
        1,
        sample_rate,
        sample_rate * 2,
        2,
        16,
        b"data",
        data_size,
    )
    samples = bytearray(data_size)
    for i in range(n_samples):
        val = int(6000 * math.sin(2.0 * math.pi * freq_hz * i / sample_rate))
        struct.pack_into("<h", samples, i * 2, val)
    return header + bytes(samples)


VOICE_ITEMS = [
    {
        "id": 1,
        "name": "あかり",
        "model": "irodori",
        "caption": "明るく透明感のある声",
        "created_at": "2026-12-01T10:00:00Z",
    },
    {
        "id": 2,
        "name": "れん",
        "model": "irodori",
        "caption": "落ち着いた低音",
        "created_at": "2026-12-01T11:00:00Z",
    },
]
VOICE_GENS = [
    {
        "id": 10,
        "created_at": "2026-12-03T10:00:00Z",
        "text": "おはよう！",
        "character": "あかり",
        "voice_id": 1,
        "favorite": True,
        "saved": True,
        "seed": "42",
        "speed": 1.0,
        "model": "irodori",
    }
]
VOICE_NEXT_ID = [11]
VOICE_SAMPLE_WAV = make_wav(0.6, 16000, 330.0)
VOICE_GEN_WAVS = {10: make_wav(1.5, 16000, 440.0)}


class Voice(Base):
    service = "voice"

    def do_GET(self):
        note(self.service, "GET", self.path)
        if flag("voice_down"):
            return self.answer({"error": "unavailable"}, 503)
        url = urllib.parse.urlsplit(self.path)
        p = url.path
        if p == "/api/voices":
            return self.answer({"voices": VOICE_ITEMS})
        m = re.match(r"^/api/voices/(\d+)/audio$", p)
        if m:
            vid = int(m.group(1))
            if any(v["id"] == vid for v in VOICE_ITEMS):
                return self.answer(VOICE_SAMPLE_WAV, 200, "audio/wav")
            return self.answer({"error": "not_found"}, 404)
        if p == "/api/generations":
            with lock:
                gens = list(reversed(VOICE_GENS))
            return self.answer({"generations": gens})
        m = re.match(r"^/api/generations/(\d+)$", p)
        if m:
            gid = int(m.group(1))
            with lock:
                found = next((g for g in VOICE_GENS if g["id"] == gid), None)
            if found:
                return self.answer(found)
            return self.answer({"error": "not_found"}, 404)
        m = re.match(r"^/api/generations/(\d+)/audio$", p)
        if m:
            gid = int(m.group(1))
            with lock:
                wav = VOICE_GEN_WAVS.get(gid)
            if wav is not None:
                return self.answer(wav, 200, "audio/wav")
            return self.answer({"error": "not_found"}, 404)
        return self.answer({"error": "not_found"}, 404)

    def do_POST(self):
        if flag("voice_down"):
            note(self.service, "POST", self.path)
            return self.answer({"error": "unavailable"}, 503)
        data = self.json()
        if self.path == "/api/speech":
            voice_id = int(data.get("voice_id") or 0)
            text = str(data.get("text") or "").strip()
            speed = float(data.get("speed") or 1.0)
            seed = str(data.get("seed") or "").strip() or "777"
            speaker = next((v["name"] for v in VOICE_ITEMS if v["id"] == voice_id), None)
            if not speaker or not text:
                return self.answer({"error": "invalid"}, 400)
            wav = make_wav(1.8, 16000, 520.0)
            with lock:
                gid = VOICE_NEXT_ID[0]
                VOICE_NEXT_ID[0] += 1
                VOICE_GENS.append({
                    "id": gid,
                    "created_at": "2026-12-03T10:15:00Z",
                    "text": text,
                    "character": speaker,
                    "voice_id": voice_id,
                    "favorite": False,
                    "saved": True,
                    "seed": seed,
                    "speed": speed,
                    "model": "irodori",
                })
                VOICE_GEN_WAVS[gid] = wav
            self.send_response(200)
            self.send_header("Content-Type", "audio/wav")
            self.send_header("Content-Length", str(len(wav)))
            self.send_header("X-Generation-Id", str(gid))
            self.send_header("X-Seed", seed)
            self.send_header("X-Duration", "1.800")
            self.end_headers()
            self.wfile.write(wav)
            return
        return self.answer({"error": "not_found"}, 404)


def shelf_picture(n, small=False):
    """The PNG of finished picture `n` of the shelf: a colour of its own, smaller when `small`."""
    colour = ((n * 37) % 256, (n * 91) % 256, (n * 53 + 80) % 256)
    return png(12, 8, colour) if small else png(48, 32, colour)


KINDS = ["gacha", "edit", "import"]
SHELF = []  # newest first, as image-desk lists it
for n in range(14, 0, -1):
    kind = KINDS[n % 3]
    shelved = {"id": n, "kind": kind, "gacha": None, "candidate": None, "seed": n,
               "state": "running" if n == 13 else "done", "error": None,
               "created": 1_764_800_000_000 + n * 1000, "started": None, "finished": None,
               "width": 48, "height": 32,
               "recipe": None if kind == "import" else {"model": "anima-turbo", "family": "anima"}}
    if kind == "import":
        shelved["name"] = f"harbor-{n}.png"
    SHELF.append(shelved)


def character(cid, name, reading, held):
    return {"id": cid, "name": name, "reading": reading, "memo": "", "tags": "", "description": "",
            "voice_id": None, "created": 1_764_800_000_000, "updated": 1_764_800_000_000 + cid,
            "pictures": [{"id": n, "role": role, "width": 48, "height": 32,
                          "picture": f"/api/finals/{n}/picture", "small": f"/api/finals/{n}/small"}
                         for n, role in held]}


LABELS = [{"id": 1, "name": "海", "reading": "うみ", "count": 2, "created": 1, "updated": 1},
          {"id": 2, "name": "建物", "reading": "たてもの", "count": 1, "created": 1, "updated": 1}]
# the album, the last put in first: each picture's id and its labels
ALBUM = [(12, [1]), (7, [1, 2]), (5, [])]


def album_picture(n, labels):
    item = dict(next(one for one in SHELF if one["id"] == n))
    item["added"] = 1_764_900_000_000 + n
    item["labels"] = [{"id": label["id"], "name": label["name"]} for label in LABELS if label["id"] in labels]
    item["picture"] = f"/api/finals/{n}/picture"
    item["small"] = f"/api/finals/{n}/small"
    return item


CHARACTERS = [
    character(2, "大きな束", None, [(n, f"カット {n}") for n in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]]),
    character(1, "灯台守", "とうだいもり", [(5, "正面"), (3, "全身"), (7, "")]),
]


class ImageDesk(Base):
    service = "image-desk"

    def old(self, p):
        """Whether `p` is a route an image-desk of before has not."""
        return flag("image_desk_old") and p in ("/api/labels", "/api/album", "/api/inbox")

    def do_GET(self):
        note(self.service, "GET", self.path)
        if flag("image_desk_down"):
            return self.answer({"error": "unavailable"}, 503)
        url = urllib.parse.urlsplit(self.path)
        p, query = url.path, urllib.parse.parse_qs(url.query)
        if self.old(p):
            return self.answer(b"API route not found", 404, "text/plain; charset=utf-8")
        if p == "/api/labels":
            return self.answer({"labels": LABELS, "album": len(ALBUM)})
        if p == "/api/album":
            wanted = [int(one) for one in query.get("labels", [""])[0].split(",") if one]
            kind = query.get("kind", [None])[0]
            offset = int(query.get("offset", ["0"])[0])
            limit = int(query.get("limit", ["50"])[0])
            chosen = [album_picture(n, labels) for n, labels in ALBUM
                      if all(one in labels for one in wanted)]
            chosen = [one for one in chosen if kind is None or one["kind"] == kind]
            return self.answer({"pictures": chosen[offset:offset + limit], "total": len(chosen),
                                "offset": offset, "limit": limit})
        if p == "/api/finals":
            if flag("image_desk_odd"):
                return self.answer({"pictures": []})
            before = int(query.get("before", ["9999"])[0])
            limit = int(query.get("limit", ["20"])[0])
            return self.answer({"finals": [item for item in SHELF if item["id"] < before][:limit]})
        m = re.match(r"^/api/finals/(\d+)/(picture|small)$", p)
        if m:
            n = int(m.group(1))
            if not any(item["id"] == n and item["state"] == "done" for item in SHELF):
                return self.answer({"error": f"no finished picture {n}"}, 404)
            if m.group(2) == "small":
                return self.answer(shelf_picture(n, small=True), 200, "image/png")
            return self.answer(shelf_picture(n), 200, "image/png")
        if p == "/api/characters":
            if flag("image_desk_odd"):
                return self.answer({"people": []})
            return self.answer({"characters": CHARACTERS})
        m = re.match(r"^/api/characters/(\d+)$", p)
        if m:
            found = next((item for item in CHARACTERS if item["id"] == int(m.group(1))), None)
            if found:
                return self.answer(found)
            return self.answer({"error": "no such character"}, 404)
        return self.answer({"error": "not_found"}, 404)

    def do_POST(self):
        url = urllib.parse.urlsplit(self.path)
        p, query = url.path, urllib.parse.parse_qs(url.query)
        kind = self.headers.get("Content-Type") or ""
        data = self.body()
        note(self.service, "POST", self.path, {"type": kind, "bytes": len(data)})
        if flag("image_desk_down"):
            return self.answer({"error": "unavailable"}, 503)
        if self.old(p):
            return self.answer(b"API route not found", 404, "text/plain; charset=utf-8")
        if p != "/api/inbox":
            return self.answer({"error": "not_found"}, 404)
        if not kind.startswith("image/"):
            return self.answer({"error": "send the picture as image/png, image/jpeg or image/webp"}, 415)
        told = {key: query.get(key, [None])[0] for key in ("sender", "note", "source", "name")}
        if not told["note"]:
            return self.answer({"error": "note: say what is asked of it"}, 400)
        if flag("image_desk_full"):
            return self.answer({"error": "the inbox holds 100 pictures"}, 409)
        with lock:
            kept = json.load(open(path("inbox.json"))) if flag("inbox.json") else []
            n = len(kept) + 1
            # a PNG tells its size in its header; other kinds are kept without it
            png = data[:8] == b"\x89PNG\r\n\x1a\n"
            width, height = struct.unpack(">II", data[16:24]) if png else (0, 0)
            item = {"id": n, **told, "width": width, "height": height,
                    "received": 1_764_900_000_000 + n, "picture": f"/api/inbox/{n}/picture",
                    "small": f"/api/inbox/{n}/small"}
            kept.append({**item, "type": kind})
            json.dump(kept, open(path("inbox.json"), "w"), ensure_ascii=False)
            with open(path(f"inbox-{n}.bin"), "wb") as f:
                f.write(data)
        return self.answer(item, 201)


servers = [http.server.ThreadingHTTPServer(("127.0.0.1", port), handler) for port, handler in zip(ports, [Comfy, Llm, Voice, ImageDesk])]
# said once every port is ours: a port that answers may be another process's
print("ready", flush=True)
for server in servers[1:]:
    threading.Thread(target=server.serve_forever, daemon=True).start()
servers[0].serve_forever()
