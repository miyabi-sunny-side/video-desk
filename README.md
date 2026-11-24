# video-desk

video-desk is a web page for ordering short videos from a video model that runs in
[ComfyUI](https://github.com/comfyanonymous/ComfyUI). You write what the video should show, in
your own language, and may add a first picture, a last picture and reference pictures. The
page turns that into a video and plays it:

1. A local LLM looks at your words and pictures and carries them over, step by step, into the English prompt the video model follows.
2. [gpu-switch](https://github.com/miyabi-sunny-side/gpu-switch) hands the GPU to ComfyUI and starts it.
3. ComfyUI generates the video. The page shows where the job stands and plays the result.
4. With nothing left to make, the GPU is given back.

It was made for [MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3) and models derived
from it, whose ComfyUI workflows are a screen of nodes: writing a long English prompt by hand
and rewiring nodes for each combination of pictures is the work this page takes over.

It has no authentication: run it on a home network you trust and do not publish the port.

## Requirements

- ComfyUI with the MiniMax H3 nodes (`MiniMaxH3ImageToVideo`, `MiniMaxH3ReferenceToVideo`,
  `MiniMaxH3AddGuide`; they are part of ComfyUI itself) and four model files in its `models`
  directory: the video model as `.safetensors` in `diffusion_models`, the text encoder in
  `text_encoders`, and the video and audio VAE in `vae`. The text encoder and the VAEs are in
  [Comfy-Org/MiniMax-H3](https://huggingface.co/Comfy-Org/MiniMax-H3). If ComfyUI's own H3
  workflow makes a video with these files, video-desk can use them
- ComfyUI's output directory readable from the machine video-desk runs on (the videos are served from it)
- An OpenAI-compatible chat API that takes pictures (`image_url` parts) and a JSON schema
  (`response_format`). It is used with llama.cpp's server and Gemma 4
- Optional: gpu-switch, when ComfyUI shares its GPU with other work; depot-server, to pick pictures from
- To build: Rust 1.96 (selected by `rust-toolchain.toml` through `rustup`) and Node.js 24

## Quick start

```sh
git clone git@github.com:miyabi-sunny-side/video-desk.git
cd video-desk
npm --prefix client ci
npm --prefix client run build
cargo build --locked --release
```

Write a `desk.yaml` (all keys are in ["The settings file"](#the-settings-file)). Replace
`unet` with the name of your video model as ComfyUI's `UNETLoader` node lists it, and the other
URLs and names with yours:

```yaml
comfyui: http://127.0.0.1:8188
output_dir: ~/ComfyUI/output
llm:
  url: http://127.0.0.1:8000/v1
model:
  unet: your_h3_video_model.safetensors
  text_encoder: qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
  video_vae: minimax_h3_video_vae_fp16.safetensors
  audio_vae: minimax_h3_audio_vae_fp32.safetensors
  steps: 8
  sampler: euler
  scheduler: simple
```

```sh
target/release/video-desk --check desk.yaml   # reads the file and reports mistakes
target/release/video-desk desk.yaml
```

Open <http://127.0.0.1:5018/>. The labels of the page are in Japanese.

- Write what the video should show and press 作る ("make"). Ctrl+Enter does the same.
- The three kinds of picture are optional. 最初の絵 becomes the first frame, 最後の絵 the last
  frame. 設定画 (a reference picture) tells how a person or a place looks and is not a frame.
  Click a slot to choose a file or a picture from the depot, or drop or paste a file onto it.
  A video takes up to nine 設定画: the empty 設定画 slot takes several at once (mark them in the
  depot and press "N 枚を入れる", or choose or drop several files). They are numbered in the
  order they go in.
- 長さ is the length in seconds, 向き the shape of the frame (横 16:9, 縦 9:16, 正方形 1:1).
- Each job shows its state and your steps said back in your language, then the video. 詳しく opens
  the written prompt and, for a failure, the reason.
  The icons order the same thing once more, put the job back into the form to change it, and delete it.
- The scissors under a finished video cut a frame out of it. Stop the video where you want, step
  frame by frame with the two arrows, and press 最初の絵にする or 最後の絵にする: the frame on
  screen becomes the first or the last picture of the next video, which takes the same shape.
- Under 詳しい設定 you can have your words used as the prompt as they are, and fix the seed.
  With the LLM down, this is the way to still make a video: write the English prompt yourself.

A job first shows "prompt を書いています" (the LLM writes, about ten seconds), then
"生成中" with the time so far. With an 8-step H3 model on a 16 GB card, a 5-second video of
864x480 took about three minutes. A job that fails says which step failed; 詳しく shows the
message of the LLM, gpu-switch or ComfyUI.

```text
usage: video-desk <DESK.yaml> [--state DIR]
       video-desk --check <DESK.yaml>
```

| Setting | Meaning | Default |
| --- | --- | --- |
| `PORT` | HTTP port | `5018` |
| `LOG_LEVEL` | `off`, `error`, `warn`, `info`, `debug` or `trace` | `info` |
| `--state DIR` | Where the jobs and the pictures given to them are kept | `$XDG_STATE_HOME/video-desk`, or `~/.local/state/video-desk` |

## The settings file

```yaml
comfyui: http://127.0.0.1:8188       # ComfyUI
output_dir: ~/ComfyUI/output         # where ComfyUI saves; ~/ is the home directory

gpu:                                 # optional: ask gpu-switch for the GPU before a job
  switch: http://127.0.0.1:5017
  tenant: video                      # the tenant ComfyUI's video work runs as

llm:
  url: http://127.0.0.1:8000/v1      # the root of the OpenAI-compatible API
  model: gemma                       # optional: for servers that hold several models

depot: http://127.0.0.1:5015         # optional: depot-server, to pick pictures from

model:                               # file names as ComfyUI's loader nodes list them
  unet: your_h3_video_model.safetensors
  text_encoder: qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
  video_vae: minimax_h3_video_vae_fp16.safetensors
  audio_vae: minimax_h3_audio_vae_fp32.safetensors
  steps: 8
  sampler: euler
  scheduler: simple

video:                               # optional; these are the defaults
  megapixels: 0.4                    # the size of a frame; 0.4 is 864x480 in 16:9
  seconds: [3, 5, 8]                 # the lengths the page offers (1 to 15)
  default_seconds: 5
  max_refs: 9                        # reference pictures per video (H3 takes up to 9)
```

Unknown keys are refused. The file is read once, at start.

## What a job does

1. **Pictures.** Each picture is checked (PNG, JPEG or WebP) and kept with the job under the
   state directory, together with a small copy for the page.
2. **Prompt.** The LLM gets your words, the length, the shape and the pictures (at most 1024 px
   on the longer side), each announced as the first frame, the last frame or reference picture
   `<Picture N>`. The LLM does not write the prompt. It answers with the parts: what each
   reference picture shows ("the girl", "the office"), the first moment of the scene, the camera,
   the sounds, and your instruction cut into steps. With each step it copies the words of yours
   that the step carries, translates them, adds how the motion is carried out and how long it
   takes, and says the step back in your language.
   video-desk puts the prompt together from these parts: the scene, a timeline with one line for
   every step that together cover the whole length, the constraints, and a last line that rules
   background music out (`non_diegetic_music: N/A`, the wording of the model's own prompt
   guide; a song or an instrument inside the scene still sounds). A reference picture the scene
   does not name is introduced in a sentence at the top ("The office looks as shown in
   `<Picture 2>`."), because the model ignores a picture that is never named.
   Words of yours that the LLM copied to no step are named to it and it is asked again, up to
   three times. What is still missing after that is told on the job ("prompt に入らなかった
   部分"), and the video is made all the same. The steps said back are what the page shows
   while the video is made. With "use my words as the prompt" this step is skipped, and nothing
   is added to your words.
3. **GPU.** With `gpu` set, gpu-switch is asked for the GPU. While another tenant is in the
   middle of a job the page says which one, and the request is repeated until it is granted.
4. **Video.** The pictures are uploaded to ComfyUI and a graph is queued. Without reference
   pictures the first and last pictures go to `MiniMaxH3ImageToVideo`; with them
   `MiniMaxH3ReferenceToVideo` takes the references and the two ends are pinned to frame 0 and
   frame -1 with `MiniMaxH3AddGuide`. The video is saved as `video/desk/<job>_00001_.mp4` in
   ComfyUI's output directory.
5. **Giving back.** Jobs run one at a time, oldest first. When the queue is empty, the GPU is
   given back — unless the tenant owned it before the first job asked, which means someone is
   using ComfyUI by hand.

Stopping a job takes its prompt out of ComfyUI's queue and interrupts it when it is running.
Deleting a job removes its pictures and its video.

## HTTP API

| Request | Meaning |
| --- | --- |
| `GET /api/info` | The lengths on offer, the number of reference pictures allowed, the frames per second of the videos, whether a depot is set |
| `GET /api/jobs` | Every job, newest first |
| `POST /api/jobs` | Orders a video (multipart form, below). `201` with the job |
| `POST /api/jobs/{id}/cancel` | Stops a job that waits or runs |
| `DELETE /api/jobs/{id}` | Deletes a finished job. `409` while it is under way |
| `GET /api/jobs/{id}/video` | The video, with range requests |
| `GET /api/jobs/{id}/pictures/{file}` | A picture of the job (`first.png`), or its small copy (`first.thumb.jpg`) |
| `GET /api/depot/pictures`, `GET /api/depot/thumb/{source}/{path}` | The pictures of the depot, for the picker |
| `GET /healthz`, `GET /api/health` | Liveness |

Fields of `POST /api/jobs`:

| Field | Meaning |
| --- | --- |
| `instruction` | What the video should show. Required |
| `raw` | `true` to use `instruction` as the prompt as it is |
| `seconds`, `shape` | One of the lengths on offer; `wide`, `tall` or `square` |
| `seed` | A number; left out for a fresh one |
| `first`, `last`, `ref` (repeatable) | A file, or `job:<id>/<file>` for a picture of an earlier job, or `depot:<source>/<path>` |

```sh
curl -s localhost:5018/api/jobs -F instruction='猫が窓の外を見て、こちらへ振り向く' -F first=@cat.png
```

A job has a `phase`: `queued`, `writing` (the prompt), `waiting` (for the GPU; `waiting_for`
names who is busy), `generating`, and the ends `done`, `failed` and `cancelled`. A failed job
says where it stopped in `failure.at` (`llm`, `gpu`, `comfyui` or `interrupted`) and why in
`failure.message`. An order that is not taken answers `400` with `{"error", "message"}`, and
`"slot"` when a picture is the reason.

## Limits

- One video is made at a time. Work queued in ComfyUI by other means runs before or after it;
  a job waits behind it and counts that time as generating.
- A restart of video-desk marks the job under way as interrupted. ComfyUI still finishes it and
  saves the file, and the GPU stays with the tenant until someone gives it back.
- The settings name one model. To use another, change the file and restart.
- The video model is loaded with `UNETLoader`. GGUF files, which need a different loader node,
  are not supported.
- A written prompt never asks for background music. To have some, put the job's prompt back
  into the form (この prompt を直して作る) and describe the music after `non_diegetic_music:`.
- The check on left-out words sees which of your words the LLM copied to a step, not whether it
  translated them well: read the steps said back on the job to check that.
- Pictures given to jobs are kept until the job is deleted.
- Reference pictures ride through every step of the sampling, so each one makes the video slower
  to make. They are handed over at the size of the video (`ref_image_size: match`); a larger
  picture gains nothing.
- A frame is cut out in the browser, from the video as it plays there: it has the size of the
  video and carries the traces of its compression.

## Verify changes

Run the complete set from the repository root before every commit; GitHub Actions does not run it.

```sh
npm --prefix client ci
npm --prefix client run format:check
npm --prefix client run check
npm --prefix client test
npm --prefix client run build
npm --prefix client run lint:design
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --locked
npx --prefix client playwright install chromium
npm --prefix client run test:e2e
```

`cargo test` and the end-to-end run start the real binary with stand-ins for ComfyUI,
gpu-switch, the LLM and the depot (`tests/support/fakes.py`, needs `python3`), so they need
neither a GPU nor those services. [`DESIGN.md`](DESIGN.md) is the design contract of the page.

## License

[MIT](LICENSE)
