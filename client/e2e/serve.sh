#!/bin/sh
# Starts the stand-ins (../tests/support/fakes.py) and the real server for the page tests.
# usage: serve.sh ROOT PORT [one] — the stand-ins listen on PORT+1 to PORT+4. The desk
# offers two video models, and four image models for stills, of three families; with "one"
# it is given the settings of a single video model and of no image model. It runs the binary
# DESK_BIN names as this process: a test that ends it and starts it again does so with
# ROOT/desk.yaml and ROOT/state. With SCENE set, ROOT begins as a copy
# of that directory (a ROOT kept earlier: state, output and the stand-ins' files) instead of
# empty. The process ids of the stand-ins and of the desk are written to ROOT/fakes.pid and
# ROOT/desk.pid.
#
# First it ends what an earlier run left running on ROOT, and ends with 1, naming the port,
# when one of PORT to PORT+4 is still taken. With CLEAR set, it does that alone. The desk is
# started once the stand-ins say "ready"; when they end instead, so does this, with 1.
set -eu
ROOT=$1
PORT=$2
if [ "${3:-}" = one ]; then
  VIDEO_MODELS="  unet: unet.safetensors
  steps: 8
  sampler: euler
  scheduler: simple"
  IMAGE_MODELS=""
else
  IMAGE_MODELS="image:
  megapixels: 2
  choices:
    - name: 画像 A
      family: minimax-h3-image
      unet: image-a.safetensors
      text_encoder: te.safetensors
      vae: image-a-vae.safetensors
      steps: 6
      sampler: euler
      scheduler: simple
    - name: 画像 B（名前の長い、もう 1 つの系統のもの）
      family: p-h3-image
      unet: image-b.safetensors
      text_encoder: image-b-te.safetensors
      vae: image-b-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
    - name: 画像 Q
      family: qwen-image-2.1
      unet: image-q.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
      pixel_head: head.safetensors
    - name: 画像 Q 35（多い step で丁寧に作る、名前の長いもの）
      family: qwen-image-2.1
      unet: image-q-full.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: er_sde
      steps: 35
      scheduler: simple
      cfg: 5
      megapixels: 1
      loras:
        - file: look.safetensors
          strength: 0.8"
  VIDEO_MODELS="  choices:
    - name: 本体 A
      unet: model-a.safetensors
      steps: 8
      sampler: euler
      scheduler: simple
    - name: 本体 B（丁寧に作る・名前の長いもの）
      unet: model-b.safetensors
      steps: 20
      sampler: lcm
      scheduler: beta"
fi
HERE=$(cd "$(dirname "$0")" && pwd)

# Whether process $1 runs: one that ended and is not yet reaped does not.
running() {
  [ -e "/proc/$1" ] && ! grep -qs '^State:.*Z' "/proc/$1/status"
}

# Ends the process the file $1 names, when it runs on ROOT, and waits until it is gone.
leftover() {
  pid=$(cat "$1" 2>/dev/null) || return 0
  [ -n "$pid" ] && [ -r "/proc/$pid/cmdline" ] || return 0
  case $(tr '\0' ' ' < "/proc/$pid/cmdline") in
    *"$ROOT "* | *"$ROOT/"*) ;;
    *) return 0 ;;
  esac
  kill -9 "$pid" 2>/dev/null || return 0
  while running "$pid"; do sleep 0.01; done
}
leftover "$ROOT/desk.pid"
leftover "$ROOT/fakes.pid"
# what held a port lets go of it a moment after it ended
python3 - "$PORT" <<'PY'
import socket
import sys
import time

port = int(sys.argv[1])
until = time.monotonic() + 5
for one in range(port, port + 5):
    while True:
        with socket.socket() as probe:
            if probe.connect_ex(("127.0.0.1", one)) != 0:
                break
        if time.monotonic() > until:
            sys.exit(f"port {one} is taken by another process: E2E_PORT moves the ports of the page tests")
        time.sleep(0.01)
PY
[ -z "${CLEAR:-}" ] || exit 0
: "${DESK_BIN:?names the binary of the desk}"

rm -rf "$ROOT"
if [ -n "${SCENE:-}" ]; then
  cp -r "$SCENE" "$ROOT"
else
  mkdir -p "$ROOT"
fi
: > "$ROOT/fakes.out"
python3 "$HERE/../../tests/support/fakes.py" "$ROOT" $((PORT + 1)) $((PORT + 2)) $((PORT + 3)) $((PORT + 4)) > "$ROOT/fakes.out" &
FAKES=$!
echo "$FAKES" > "$ROOT/fakes.pid"
until grep -qs ready "$ROOT/fakes.out"; do
  if ! running "$FAKES"; then
    echo "the stand-ins of the desk on port $PORT ended" >&2
    exit 1
  fi
  sleep 0.01
done
cat > "$ROOT/desk.yaml" <<YAML
comfyui: http://127.0.0.1:$((PORT + 1))
output_dir: $ROOT/output
gpu:
  switch: http://127.0.0.1:$((PORT + 2))
  tenant: video
llm:
  url: http://127.0.0.1:$((PORT + 3))/v1
depot: http://127.0.0.1:$((PORT + 4))
model:
  text_encoder: te.safetensors
  video_vae: vae.safetensors
  audio_vae: audio.safetensors
$VIDEO_MODELS
video:
  max_refs: 3
$IMAGE_MODELS
YAML
echo $$ > "$ROOT/desk.pid"
PORT=$PORT LOG_LEVEL=warn exec "$DESK_BIN" "$ROOT/desk.yaml" --state "$ROOT/state"
