"""Stand-ins for the services video-desk talks to, driven by files in one directory.

usage: fakes.py DIR COMFY_PORT SWITCH_PORT LLM_PORT DEPOT_PORT

ComfyUI (COMFY_PORT). Videos are "saved" as copies of sample.mp4 under DIR/output, and the
picture of a graph that ends in SaveImage as a PNG; uploaded pictures are kept under DIR/input. A prompt that is interrupted leaves the queue a moment
later, as the real one does between two steps, and is in the history only from then on.
It holds the model of every prompt it was given, a video model or an image model, as the
real one does, until POST /free
has it let go of them all, which takes effect a moment after the answer, once no prompt is
running: the real one reads the request after the prompt it runs. GET /system_stats
tells the memory it has free, which grows when a model leaves, and DIR/most_held the most
models it held at once. The switch below starts it empty when it hands the GPU to a tenant
that did not have it, and stops it when the GPU is given back.
  sample        the file under DIR that is saved in place of sample.mp4
  sample_still  the file under DIR that is saved as the picture of a still
  hold          while present, queued prompts stay unfinished (the ones that ended before stay ended)
  comfy_stuck   while present, ComfyUI is stuck with the prompts it was given: they stay unfinished,
                and its log does not move. The switch below removes it when it starts ComfyUI anew,
                unless it holds "always"
  GET /internal/logs/raw answers the newest line of its log, which moves at every look, unless
                ComfyUI is stuck
  comfy_reject  while present, POST /prompt answers 400 with a node error
  comfy_error   while present, a prompt ends with an execution error
  comfy_down    while present, every request answers 503
  comfy_off     while present, ComfyUI is stopped: every request is closed without an answer.
                The switch below sets it when it stops ComfyUI for another tenant, and removes
                it when it hands the GPU to a tenant that did not have it: ComfyUI starts anew,
                having forgotten its queue, its history and its models
  comfy_slow    while present, a model that is let go of takes its time: the free memory
                grows at every look, and the model is in memory until the flag is gone
  comfy_unheard the next POST /free is answered and not heard (the flag is removed): the
                real one reads such a request once after each prompt and then sleeps until
                it is woken. It is acted on after the next prompt was taken, or when asked again
  end_after_history  the prompts that hold keeps unfinished end right after the next
                GET /history?max_items answers (the flag and hold are removed)
  others_after_free  a moment after the next POST /free has taken effect, another program's
                prompt with the model this flag names is made (the flag is removed): the
                memory that came back is taken again
  comfy_restarted  ComfyUI was started anew: at the next request it has forgotten its queue,
                its history and its models (the flag is removed). The output directory stays
  prompt_hold   while present, POST /prompt queues the prompt and does not answer
  comfy_stop_hold  while present, POST /queue (taking a prompt out of the queue) is not answered
  A prompt is queued under the prompt_id the request names, which the real one takes when it is
  a UUID written out in lowercase (another one is refused), and under p1, p2, ... otherwise. Like
  the real one, it queues a prompt as often as it is sent, under the same id or not.
  A prompt enters the history when it ends, on top of the ones that ended before, as the real
  one's does: GET /history?max_items=N answers the newest N entries (all without max_items),
  POST /history takes entries out ({"delete": [ids]}) or all of them ({"clear": true}).
gpu-switch (SWITCH_PORT), as gpu-switch 0.1.4 answers, with leases: a request with "lease"
  takes one, or renews the one the tenant holds; while a tenant holds one, nobody else is
  handed the GPU. POST /api/done ends it, as does POST /api/release by its holder. A request
  with wait_seconds waits that long for the GPU before it is refused.
  owner         the current owner (absent: nobody)
  gpu_busy      while present, POST /api/switch answers 409 with the tenant "render" busy
  release_busy  while present, POST /api/release answers 409: the tenant is in the middle of a job
  lease_seconds how long a lease lasts unless it is renewed (absent: 120); it is renewed every
                quarter of that, at least every second. A lease that runs out leaves lease_expired
  next_tenant   the tenant first in line: when the holder of the lease says it is done, the GPU
                goes to it (the flag is removed) and it is at work there (gpu_busy). gpu-switch
                stops ComfyUI then, which answers nothing until the GPU is handed back, and
                starts it anew, having forgotten its queue, its history and its models
  take_back     the tenant first in line: at the next request of the holder of the lease, the
                lease is taken back from it, as from a holder that shows no work, and the GPU
                goes to that tenant as with next_tenant (the flag is removed)
  switch_old    while present, it answers as gpu-switch 0.1.3, which has no leases: 422 to
                "lease", 404 to POST /api/done
  switch_down   while present, every request is closed without an answer
  switch_error  while present, POST /api/switch answers with the error of the status the flag
                holds: 500 (failed: ComfyUI did not start) or 404 (unknown_tenant)
  hung          at the next request of the holder of the lease, the lease is found taken back
                because ComfyUI gave no answer (taken_back with reason "hung"): ComfyUI was
                stopped, and the request starts it anew (the flag is removed)
  release_hold  while present, POST /api/release is not answered
  release_keeps while present, POST /api/release (without "force") by the owner answers as
                gpu-switch 0.1.9 does: it ends the tenant's lease and keeps it the owner, ComfyUI
                and its models as they are ("owner" the tenant, "changed" false). Absent, it
                answers as gpu-switch 0.1.4: the GPU goes to nobody and ComfyUI is emptied
  POST /api/release with "force" takes the GPU and the lease from the tenant and stops ComfyUI,
  as the real one's evict and the stop of its units do
  A holder of a lease that gives the GPU back leaves stopped_before_done: ComfyUI would be
  stopped under a take that has not said it is done. POST /api/done is noted with whether the
  tenant held a lease then ("held"), the files ComfyUI's output holds for the desk ("output")
  and the number of takes the desk's records under DIR/state/jobs say are done ("done").
LLM (LLM_PORT)
  llm_reply     the content of the next replies (absent: the parts of a prompt, with the request
                in the scene and handed whole to the first step; for a still, the parts of its
                prompt, with the request handed whole to the first part)
  llm_forgets   a part of the request that is handed to no step, until the LLM is told so
  llm_forgets_read  the same for a still, but only once the LLM is told where a reader found its
                prompt to differ
  llm_deaf      while present, being told changes nothing
  A still written again where a reader found its prompt to differ says how it looks with the
  seed it was written with ("It looks new, as written again with seed 45.").
  llm_down      while present, answers 500
  An answer is cut off where the room the request gives it (max_tokens, a letter for a
  token) ends, as the real one's is: what is left is no JSON.
  llm_hold      while present, a request is not answered
  A request to read a prompt against the request (prompt_check) is answered before llm_reply
  is looked at: by default with no difference, every [order] sentence carrying a piece of the
  request and nothing named as kept.
  llm_check     the replies to the next such requests, one line each, taken in turn (the line
                is removed); once they are used up, the default
  llm_check_down  while present, such a request answers 500
  DIR/llm_most holds the most requests the LLM had at once
depot (DEPOT_PORT)
  lists the items of depot.json, with what was sent to it, as depot-server v0.1.1 does:
  GET /api/items leaves out the items under an R18 label, GET /api/items?label={name} lists
  those under one label (404 for one it does not have), GET /api/items/{source}/{path} answers
  one item. Serves DIR/depot/ and DIR/depot_store/ as /files/ and /thumbs/. Takes labels
  (PUT /api/labels/{name}), renames of labels (PATCH /api/labels/{name} with name and r18:
  a name that is taken merges the two), files (PUT /api/files/{source}/{path}) and labels put
  on an item (PATCH /api/items/{source}/{path} with add_labels), refusing what the real one
  refuses; the
  files are kept under DIR/depot_store, what it knows of them and of the labels in
  DIR/depot_catalog.json (remove it to begin anew).
  depot_label_refused  while present, PUT and PATCH /api/labels answer 500
  depot_label_plain    while present, PUT /api/labels leaves the label an ordinary one
  depot_hold           while present, an upload is not answered
  depot_full           while present, an upload answers 500
  depot_ask_hold       while present, GET /api/items/{source}/{path} is not answered: for every
                       path, or for those that hold what the flag holds
  depot_labels_hold    while present, GET /api/labels is not answered
  depot_files_down     while present, GET /files/ answers 500
  depot_down           while present, every request is read and closed without an answer

Every request is appended to DIR/calls as one JSON object per line. "ready" is printed when
all four ports are bound; a port that is taken ends the process instead.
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
import unicodedata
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
lease = [None]  # the lease gpu-switch holds for a tenant: tenant, since, renewed
taken_back = [None]  # the last lease gpu-switch took back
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
        node.get("class_type") in ("UpscaleModelLoader", "SeedVR2Conditioning", "RelayVSRConditioning", "MiniMaxH3LatentUpscaleWithModel")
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
            if filename.endswith(".png"):
                data = png(64, 36, (200, 120, 30))
                ct = "image/png"
            elif filename.endswith(".safetensors"):
                stored = path(os.path.join("output", subfolder, filename))
                if os.path.isfile(stored):
                    with open(stored, "rb") as f:
                        data = f.read()
                else:
                    data = b"FAKE_H3_LATENT:" + filename.encode()
                ct = "application/octet-stream"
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
            folder, name = os.path.split(prefix)
            os.makedirs(path(os.path.join("output", folder)), exist_ok=True)
            if still:
                # every SaveImage of the graph saves its picture: one for each step of a still
                outputs = {}
                for number, prefix in saves_of(graph):
                    folder, name = os.path.split(prefix)
                    os.makedirs(path(os.path.join("output", folder)), exist_ok=True)
                    saved = path(os.path.join("output", folder, name + "_00001_.png"))
                    if flag("sample_still"):
                        shutil.copyfile(path(open(path("sample_still")).read().strip()), saved)
                    else:
                        with open(saved, "wb") as f:
                            f.write(png(64, 36, (200, 120, 30)))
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
            hold(one(data["prompt"], "unet_name", "UNETLoader"))
            with lock:
                queued[0] += 1
                pid = pid or f"p{queued[0]}"
                entries.append(pid)
                prompts[pid] = (
                    one(data["prompt"], "filename_prefix", "SaveVideo")
                    or one(data["prompt"], "filename_prefix", "SaveImage")
                    or one(data["prompt"], "filename_prefix")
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


def lease_seconds():
    return float(open(path("lease_seconds")).read().strip()) if flag("lease_seconds") else 120.0


def lease_status(held, renewed=None):
    """The lease as the real one tells it: with "renewed" in the answer to a request for it."""
    span = lease_seconds()
    left = max(0.0, span - (time.time() - held["renewed"]))
    status = {"tenant": held["tenant"], "since_unix": int(held["since"]), "seconds_left": int(-(-left // 1)),
              "renew_every_seconds": max(1, int(span) // 4), "idle_seconds": 0}
    if renewed is not None:
        status["renewed"] = renewed
    return status


def mark(name):
    open(path(name), "a").close()


def expire():
    """Ends a lease that was not renewed in time."""
    with lock:
        held = lease[0]
        if held and time.time() - held["renewed"] > lease_seconds():
            lease[0] = None
            taken_back[0] = {"tenant": held["tenant"], "reason": "expired", "at_unix": int(time.time()),
                             "after_seconds": int(lease_seconds())}
            mark("lease_expired")


def hand_away(tenant):
    """The GPU goes to `tenant`, which is at work on it: ComfyUI is stopped for it."""
    with open(path("owner"), "w") as f:
        f.write(tenant)
    mark("gpu_busy")
    mark("comfy_off")


def done_takes():
    """How many takes the desk's records say are done."""
    count = 0
    jobs = path(os.path.join("state", "jobs"))
    for name in os.listdir(jobs) if os.path.isdir(jobs) else []:
        try:
            with open(os.path.join(jobs, name, "job.json")) as f:
                job = json.load(f)
        except (OSError, ValueError):
            continue
        count += sum(1 for take in job.get("takes", []) if take.get("phase") == "done")
    return count


class Switch(Base):
    service = "gpu-switch"

    def owner(self):
        return open(path("owner")).read().strip() if flag("owner") else None

    def do_GET(self):
        if flag("switch_down"):
            self.close_connection = True
            return
        expire()
        tenants = [{"id": "video", "title": "動画"}, {"id": "render", "title": "Render"}]
        with lock:
            held = lease[0]
            status = {"owner": self.owner(), "tenants": tenants, "lease": lease_status(held) if held else None,
                      "waiting": [], "taken_back": taken_back[0]}
        self.answer(status)

    def refused(self, to):
        """Who keeps `to` from the GPU: a tenant at work, or one that holds a lease."""
        if flag("gpu_busy"):
            return ["render"]
        with lock:
            held = lease[0]
        if held and held["tenant"] != to:
            return [held["tenant"]]
        return None

    def do_POST(self):
        if flag("switch_down"):
            self.close_connection = True
            return
        expire()
        if self.path == "/api/done":
            data = json.loads(self.body() or b"null")
            # where the desk has ComfyUI save: under the labels that are not R18, the R18 ones,
            # and before 0.1.70
            dirs = [path(os.path.join("output", *d)) for d in (["tmp"], ["tmp-r18"], ["video", "desk"])]
            kept = sorted(name for d in dirs if os.path.isdir(d) for name in os.listdir(d))
            with lock:
                held = bool(lease[0]) and lease[0]["tenant"] == data.get("tenant")
            note(self.service, "POST", self.path, dict(data, held=held, output=kept, done=done_takes()))
        else:
            data = self.json()
        if self.path == "/api/switch":
            to = data["to"]
            if flag("switch_error"):
                code = int(open(path("switch_error")).read().strip())
                error = {500: {"error": "failed", "message": "comfyui.service did not start"},
                         404: {"error": "unknown_tenant", "message": f"no tenant \"{to}\""}}[code]
                return self.answer(error, code)
            if flag("switch_old") and "lease" in data:
                return self.answer(b"Failed to deserialize the JSON body into the target type: unknown field `lease`\n",
                                   422, "text/plain; charset=utf-8")
            if flag("hung"):
                with lock:
                    held = lease[0]
                    if held and held["tenant"] == to:
                        os.remove(path("hung"))
                        lease[0] = None
                        taken_back[0] = {"tenant": to, "reason": "hung", "at_unix": int(time.time()), "after_seconds": 300}
                        if flag("owner"):
                            os.remove(path("owner"))
                        mark("comfy_off")
            if flag("take_back"):
                with lock:
                    held = lease[0]
                if held and held["tenant"] == to:
                    tenant = open(path("take_back")).read().strip()
                    os.remove(path("take_back"))
                    with lock:
                        lease[0] = None
                        taken_back[0] = {"tenant": to, "reason": "idle", "at_unix": int(time.time()), "after_seconds": 180}
                    hand_away(tenant)
            deadline = time.time() + data.get("wait_seconds", 0)
            while True:
                busy = self.refused(to)
                if not busy:
                    break
                if time.time() >= deadline:
                    return self.answer({"error": "busy", "message": f"in the middle of a job: {busy[0]}", "busy": busy, "ahead": []}, 409)
                time.sleep(0.05)
            before = self.owner()
            changed = before != to
            if changed:
                # as the real one: what the tenant runs is started, or emptied of the last one's work
                if flag("comfy_off"):
                    forget()
                    os.remove(path("comfy_off"))
                    if flag("comfy_stuck") and open(path("comfy_stuck")).read().strip() != "always":
                        os.remove(path("comfy_stuck"))
                empty()
            with open(path("owner"), "w") as f:
                f.write(to)
            status = None
            if data.get("lease"):
                now = time.time()
                with lock:
                    held = lease[0]
                    if held and held["tenant"] == to:
                        held["renewed"] = now
                        status = lease_status(held, True)
                    else:
                        lease[0] = {"tenant": to, "since": now, "renewed": now}
                        status = lease_status(lease[0], False)
            return self.answer({"from": before, "to": to, "owner": to, "changed": changed, "freed": True, "lease": status})
        if self.path == "/api/done":
            if flag("switch_old"):
                return self.answer(b"API route not found\n", 404, "text/plain; charset=utf-8")
            tenant = data["tenant"]
            with lock:
                held = lease[0]
                if not held or held["tenant"] != tenant:
                    back = taken_back[0] if taken_back[0] and taken_back[0]["tenant"] == tenant else None
                    return self.answer({"error": "no_lease", "message": f"{tenant} holds no lease: nothing to end", "owner": self.owner(),
                                        "lease": lease_status(held) if held else None, "taken_back": back}, 409)
                lease[0] = None
            following = None
            if flag("next_tenant"):
                following = open(path("next_tenant")).read().strip()
                os.remove(path("next_tenant"))
                hand_away(following)
            return self.answer({"tenant": tenant, "ended": True, "owner": self.owner(), "next": following})
        if self.path == "/api/release":
            while flag("release_hold"):
                time.sleep(0.05)
            if flag("release_busy"):
                return self.answer({"error": "busy", "message": "in the middle of a job: video", "busy": ["video"]}, 409)
            if data.get("force"):
                before = self.owner()
                with lock:
                    held = lease[0]
                    if held and held["tenant"] == data.get("tenant"):
                        lease[0] = None
                        taken_back[0] = {"tenant": held["tenant"], "reason": "forced", "at_unix": int(time.time()), "after_seconds": 0}
                if flag("owner"):
                    os.remove(path("owner"))
                mark("comfy_off")
                empty()
                return self.answer({"from": before, "to": None, "owner": None, "changed": before is not None, "forced": True, "freed": True})
            before = self.owner()
            changed = before == data.get("tenant")
            if changed and flag("release_keeps"):
                with lock:
                    held = lease[0]
                    if held and held["tenant"] == before:
                        lease[0] = None
                return self.answer({"from": before, "to": before, "owner": before, "changed": False, "forced": False,
                                    "freed": True, "previous": None})
            with lock:
                held = lease[0]
                if held and held["tenant"] == data.get("tenant"):
                    lease[0] = None
                    mark("stopped_before_done")
            if changed:
                os.remove(path("owner"))
                empty()
            return self.answer({"from": before, "to": None, "owner": self.owner(), "changed": changed, "freed": True})
        self.answer({}, 404)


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
        noted = {"texts": texts, "images": images, "pictures": urls, "seed": data.get("seed"), "model": data.get("model"), "asked": asked, "order": order,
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
            parts = [{"words": words[0], "says": f"Make it: {request}", "looks": looks, "back": f"「{request}」の絵です。"},
                     {"words": words[-1] if len(words) > 1 else "", "says": "Keep the light.", "looks": "", "back": ""}]
            if not tags:
                # as the request asks: how a part looks is told only where a picture is changed
                for part in parts:
                    del part["looks"]
            answer = {"pictures": {tag: f"the thing {n}" for n, tag in enumerate(tags, 1)}, "parts": parts,
                      "keeps": "Everything else stays."} if tags else {"parts": parts, "style": "A plain photograph."}
            reply = json.dumps(answer, ensure_ascii=False)
        else:
            # the timeline, and the setting beside it when there is one
            part = lambda head: next((text.split("\n", 1)[1] for text in texts if text.startswith(head + ":\n")), "")
            request, setting = part("Timeline"), part("Setting")
            told = any(text.startswith("Your last answer left") for text in texts) and not flag("llm_deaf")
            # the user's words each step carries: all of them, or what stands around the forgotten part
            words = request.split(open(path("llm_forgets")).read(), 1) if flag("llm_forgets") and not told else [request]
            shows = {f"<Picture {n}>": f"the thing {n}" for n in range(1, 1 + sum(text.startswith("Reference image") for text in texts))}
            steps = [{"words": words[0], "does": "It begins.", "how": "Slowly.", "seconds": 2, "back": f"「{request}」の動画です。"},
                     {"words": words[-1] if len(words) > 1 else "", "does": "It happens.", "how": "", "seconds": 3, "back": ""}]
            scene = f"A video of: {request}" + (f" Set in: {setting}" if setting else "")
            reply = json.dumps({"pictures": shows, "setting": [setting] if setting else [], "scene": scene, "steps": steps,
                                "camera": "A static camera.", "keeps": "Everything else.", "sounds": "A soft thud. No speech."}, ensure_ascii=False)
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


def catalog():
    """What the depot knows: its labels (name -> whether it is R18) and the items it was sent
    or changed. Read under the lock."""
    try:
        with open(path("depot_catalog.json")) as f:
            return json.load(f)
    except FileNotFoundError:
        return {"labels": {}, "items": []}


def keep_catalog(known):
    with open(path("depot_catalog.json"), "w") as f:
        json.dump(known, f, ensure_ascii=False)


def depot_list(known):
    """Every item: those of depot.json, with what was sent or changed in their place."""
    listed = json.load(open(path("depot.json")))["items"] if flag("depot.json") else []
    changed = {(item["source"], item["path"]) for item in known["items"]}
    return [item for item in listed if (item["source"], item["path"]) not in changed] + known["items"]


def png_size(data):
    """The width and height of a PNG; None for anything else."""
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        return struct.unpack(">II", data[16:24])
    return None, None


def depot_label(value):
    """A label as depot-server keeps it, or the reason it refuses it."""
    label = value.strip()
    if not label:
        return None, "a label may not be empty"
    if len(label) > 64:
        return None, "a label may have at most 64 characters"
    if any(c == "," or unicodedata.category(c) == "Cc" for c in label):
        return None, f"label {label!r} may not contain commas or control characters"
    if label in (".", ".."):
        return None, f"a label may not be {label!r}"
    return label, None


def depot_path(rel):
    """A path as depot-server takes it: never absolute, upward or hidden."""
    parts = [part for part in rel.split("/") if part not in ("", ".")]
    bad = rel.startswith("/") or not parts or any(
        part.startswith(".") or "\\" in part or len(part.encode()) > 255 or any(unicodedata.category(c) == "Cc" for c in part) for part in parts)
    return None if bad else "/".join(parts)


class Depot(Base):
    service = "depot"

    def down(self):
        """Whether the depot is down: then the request is read whole (the connection ends
        cleanly) and closed without an answer."""
        if not flag("depot_down"):
            return False
        self.upload()
        self.close_connection = True
        return True

    def do_GET(self):
        if self.down():
            return
        note(self.service, "GET", self.path)
        url = urllib.parse.urlsplit(self.path)
        if url.path == "/api/items":
            with lock:
                known = catalog()
                items = depot_list(known)
            zone = {name for name, r18 in known["labels"].items() if r18}
            named = dict(urllib.parse.parse_qsl(url.query)).get("label")
            if named is None:
                listed = [item for item in items if not zone & set(item.get("labels", []))]
            elif named not in known["labels"] and not any(named in item.get("labels", []) for item in items):
                return self.answer({"error": "no such label"}, 404)
            else:
                # an ordinary label lists none of the items it shares with an R18 one
                listed = [item for item in items if named in item.get("labels", []) and (named in zone or not zone & set(item["labels"]))]
            return self.answer({"items": listed, "sources": []})
        if url.path.startswith("/api/items/"):
            source, _, rel = urllib.parse.unquote(url.path[len("/api/items/"):]).partition("/")
            while flag("depot_ask_hold") and open(path("depot_ask_hold")).read().strip() in rel:
                time.sleep(0.05)
            with lock:
                found = [item for item in depot_list(catalog()) if (item["source"], item["path"]) == (source, rel)]
            return self.answer(found[0]) if found else self.answer({"error": "not found"}, 404)
        if self.path == "/api/labels":
            while flag("depot_labels_hold"):
                time.sleep(0.05)
            with lock:
                known = catalog()
                items = depot_list(known)
            labels = [{"name": name, "r18": r18, "items": sum(name in item.get("labels", []) for item in items)} for name, r18 in known["labels"].items()]
            return self.answer({"labels": labels})
        if self.path.startswith("/view/"):
            return self.answer(b"<!doctype html><title>depot</title>", kind="text/html")
        match = re.match(r"/(files|thumbs)/(.+)", urllib.parse.unquote(self.path))
        if match and match.group(1) == "files" and flag("depot_files_down"):
            return self.answer({"error": "the store is not there"}, 500)
        for place in ("depot", "depot_store"):
            file = match and path(os.path.join(place, match.group(2)))
            if file and os.path.isfile(file):
                return self.answer(open(file, "rb").read(), kind="image/png")
        self.answer({"error": "not found"}, 404)

    def do_PATCH(self):
        if self.down():
            return
        url = urllib.parse.urlsplit(self.path)
        body = self.json()
        if url.path.startswith("/api/labels/"):
            return self.relabel(urllib.parse.unquote(url.path[len("/api/labels/"):]), body)
        if not url.path.startswith("/api/items/"):
            return self.answer({"error": "not found"}, 404)
        source, _, rel = urllib.parse.unquote(url.path[len("/api/items/"):]).partition("/")
        unknown = set(body) - {"title", "note", "labels", "add_labels", "remove_labels", "source", "path"}
        if unknown:
            return self.answer({"error": f"unknown field {sorted(unknown)[0]!r}"}, 400)
        added = []
        for one in body.get("add_labels", []):
            label, refused = depot_label(one)
            if refused:
                return self.answer({"error": refused}, 400)
            added.append(label)
        with lock:
            known = catalog()
            found = [item for item in depot_list(known) if (item["source"], item["path"]) == (source, rel)]
            if not found:
                return self.answer({"error": "not found"}, 404)
            item = dict(found[0])
            item["labels"] = item.get("labels", []) + [label for label in added if label not in item.get("labels", [])]
            for label in added:
                known["labels"].setdefault(label, False)
            known["items"] = [one for one in known["items"] if (one["source"], one["path"]) != (source, rel)] + [item]
            keep_catalog(known)
        return self.answer(item)

    def relabel(self, name, body):
        """PATCH /api/labels/{name}: renames the label on every item, merging it into one of the
        new name, and makes it R18 or not, as depot-server v0.1.1 does."""
        unknown = set(body) - {"name", "r18"}
        if unknown:
            return self.answer({"error": f"unknown field {sorted(unknown)[0]!r}"}, 400)
        to, refused = depot_label(body.get("name", name))
        if refused:
            return self.answer({"error": refused}, 400)
        if flag("depot_label_refused"):
            return self.answer({"error": "the catalog could not be written"}, 500)
        with lock:
            known = catalog()
            labels = known["labels"]
            items = depot_list(known)
            if name not in labels and not any(name in item.get("labels", []) for item in items):
                return self.answer({"error": "no such label"}, 404)
            was = labels.get(name, False)
            merged = to != name and (to in labels or any(to in item.get("labels", []) for item in items))
            if merged and "r18" not in body and was != labels.get(to, False):
                return self.answer({"error": "one of the two labels is R18; say which the merged one is with r18"}, 409)
            r18 = body["r18"] if "r18" in body else (was or labels.get(to, False))
            for item in items:
                if name in item.get("labels", []):
                    one = dict(item)
                    one["labels"] = [to if label == name else label for label in item["labels"]]
                    one["labels"] = list(dict.fromkeys(one["labels"]))
                    known["items"] = [other for other in known["items"] if (other["source"], other["path"]) != (one["source"], one["path"])] + [one]
            labels.pop(name, None)
            labels[to] = r18
            keep_catalog(known)
            count = sum(to in item.get("labels", []) for item in depot_list(known))
        return self.answer({"name": to, "r18": r18, "items": count})

    def upload(self):
        """The body of a request, sent whole or in chunks."""
        if self.headers.get("Transfer-Encoding", "").lower() != "chunked":
            return self.body()
        data = b""
        while True:
            size = int(self.rfile.readline().split(b";")[0], 16)
            data += self.rfile.read(size)
            self.rfile.readline()
            if size == 0:
                return data

    def do_PUT(self):
        if self.down():
            return
        url = urllib.parse.urlsplit(self.path)
        if url.path.startswith("/api/labels/"):
            # one segment: a slash in the name arrives encoded
            name, refused = depot_label(urllib.parse.unquote(url.path[len("/api/labels/"):]))
            body = self.json()
            if refused:
                return self.answer({"error": refused}, 400)
            if flag("depot_label_refused"):
                return self.answer({"error": "the catalog could not be written"}, 500)
            with lock:
                known = catalog()
                labels = known["labels"]
                if body.get("r18") is False and labels.get(name):
                    return self.answer({"error": f"label {name!r} is R18"}, 409)
                labels[name] = labels.get(name, False) or (body.get("r18") is True and not flag("depot_label_plain"))
                keep_catalog(known)
                items = sum(name in item.get("labels", []) for item in depot_list(known))
                return self.answer({"name": name, "r18": labels[name], "items": items})
        if url.path.startswith("/api/files/"):
            data = self.upload()
            note(self.service, "PUT", self.path, {"bytes": len(data)})
            source, _, rel = urllib.parse.unquote(url.path[len("/api/files/"):]).partition("/")
            rel = depot_path(rel)
            labels, zone, title = [], False, None
            for key, value in urllib.parse.parse_qsl(url.query, keep_blank_values=True):
                if key == "label":
                    for one in value.split(","):
                        label, refused = depot_label(one)
                        if refused:
                            return self.answer({"error": refused}, 400)
                        labels.append(label)
                elif key == "zone" and value == "r18":
                    zone = True
                elif key == "title":
                    if len(value.strip()) > 200:
                        return self.answer({"error": "text may have at most 200 characters"}, 400)
                    title = value.strip() or None
                elif key != "note":
                    return self.answer({"error": f"unknown parameter {key!r}; use label, title, note or zone"}, 400)
            if not source or rel is None:
                return self.answer({"error": "no such file"}, 400)
            with lock:
                if zone and not any(catalog()["labels"].get(label) for label in labels):
                    return self.answer({"error": "none of the labels is R18"}, 409)
            if not data:
                return self.answer({"error": "the file is empty"}, 400)
            while flag("depot_hold"):
                time.sleep(0.05)
            if flag("depot_full"):
                return self.answer({"error": "no space left on device"}, 500)
            file = path(os.path.join("depot_store", source, rel))
            os.makedirs(os.path.dirname(file), exist_ok=True)
            with open(file, "wb") as f:
                f.write(data)
            width, height = png_size(data)
            image = os.path.splitext(rel)[1].lower() in (".png", ".jpg", ".jpeg", ".webp")
            item = {"source": source, "path": rel, "kind": "image" if image else "video", "labels": labels, "title": title,
                    "modified_ms": int(time.time() * 1000), "trashed_ms": None, "width": width, "height": height}
            with lock:
                known = catalog()
                for label in labels:
                    known["labels"].setdefault(label, False)
                # like the real one: a file sent under a name that is taken replaces it
                known["items"] = [one for one in known["items"] if (one["source"], one["path"]) != (source, rel)] + [item]
                keep_catalog(known)
            host = self.headers.get("Host")
            named = urllib.parse.quote(f"{source}/{rel}")
            return self.answer({"item": item, "url": f"http://{host}/files/{named}", "page": f"http://{host}/view/{named}"}, 201)
        self.answer({"error": "not found"}, 404)


servers = [http.server.ThreadingHTTPServer(("127.0.0.1", port), handler) for port, handler in zip(ports, [Comfy, Switch, Llm, Depot])]
# said once every port is ours: a port that answers may be another process's
print("ready", flush=True)
for server in servers[1:]:
    threading.Thread(target=server.serve_forever, daemon=True).start()
servers[0].serve_forever()
