#!/bin/sh
# Starts the stand-ins (../tests/support/fakes.py) and the real server for the page tests.
# usage: serve.sh ROOT PORT [one] — the stand-ins listen on PORT+1 to PORT+4. The desk
# offers two video models; with "one" it is given the settings of a single model.
set -eu
ROOT=$1
PORT=$2
if [ "${3:-}" = one ]; then
  VIDEO_MODELS="  unet: unet.safetensors
  steps: 8
  sampler: euler
  scheduler: simple"
else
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
rm -rf "$ROOT"
mkdir -p "$ROOT"
python3 "$HERE/../../tests/support/fakes.py" "$ROOT" $((PORT + 1)) $((PORT + 2)) $((PORT + 3)) $((PORT + 4)) &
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
YAML
PORT=$PORT LOG_LEVEL=warn exec cargo run -q --manifest-path "$HERE/../../Cargo.toml" -- "$ROOT/desk.yaml" --state "$ROOT/state"
