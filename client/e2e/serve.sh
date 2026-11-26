#!/bin/sh
# Starts the stand-ins (../tests/support/fakes.py) and the real server for the page tests.
# usage: serve.sh ROOT PORT [one] — the stand-ins listen on PORT+1 to PORT+4. The desk
# offers two video models, and four image models for stills, of three families; with "one"
# it is given the settings of a single video model and of no image model. With DESK_BIN set,
# that binary is run in place of `cargo run`, as this process: a test that ends it and starts
# it again does so with ROOT/desk.yaml and ROOT/state. With SCENE set, ROOT begins as a copy
# of that directory (a ROOT kept earlier: state, output and the stand-ins' files) instead of
# empty. The stand-ins' process id is written to ROOT/fakes.pid.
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
rm -rf "$ROOT"
if [ -n "${SCENE:-}" ]; then
  cp -r "$SCENE" "$ROOT"
else
  mkdir -p "$ROOT"
fi
python3 "$HERE/../../tests/support/fakes.py" "$ROOT" $((PORT + 1)) $((PORT + 2)) $((PORT + 3)) $((PORT + 4)) &
echo $! > "$ROOT/fakes.pid"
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
if [ -n "${DESK_BIN:-}" ]; then
  PORT=$PORT LOG_LEVEL=warn exec "$DESK_BIN" "$ROOT/desk.yaml" --state "$ROOT/state"
fi
PORT=$PORT LOG_LEVEL=warn exec cargo run -q --manifest-path "$HERE/../../Cargo.toml" -- "$ROOT/desk.yaml" --state "$ROOT/state"
