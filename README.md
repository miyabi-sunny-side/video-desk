# video-desk

video-desk is a self-hosted web studio for generating short videos and keyframes with [ComfyUI](https://github.com/comfyanonymous/ComfyUI) and an OpenAI-compatible vision LLM. You write what a shot should look like in your own language, attach optional start, end, and reference images, and iterate through takes in a film-production storyboard workflow.

1. Prompt writing: An OpenAI-compatible vision LLM reads your instruction and images and converts them into a structured English prompt for the video or image model (or you can bypass the LLM with raw or multi-clip prompts).
2. ComfyUI generation: video-desk uploads input images to ComfyUI over HTTP, manages model swaps via `POST /free` when multiple models are configured, queues the workflow, and downloads the finished media via `GET /view` into its own state directory.
3. Storyboard and selection: Organize work into labels, generate rough drafts (`ラフ動画`), extract lossless PNG frames into keyframe candidates (`KF候補`), bridge adjacent keyframes with production cuts (`本動画カット`), compare multiple takes side by side, refine or 2× upscale, preview the sequence in-browser, and export a joined MP4 download.

The web UI labels are in Japanese. See [docs/glossary.md](docs/glossary.md) for the full UI terminology guide and [DESIGN.md](DESIGN.md) for the UI design contract.

video-desk has no built-in authentication. Run it on a trusted local network or behind your own reverse proxy, and do not expose the port directly to the public internet.

## Requirements

- ComfyUI reachable over HTTP (`comfyui` URL in `desk.yaml`), with the MiniMax H3 video nodes (`MiniMaxH3ImageToVideo`, `MiniMaxH3ReferenceToVideo`, `MiniMaxH3AddGuide`) and model weights (`diffusion_models`, `text_encoders`, `vae`; see [Comfy-Org/MiniMax-H3](https://huggingface.co/Comfy-Org/MiniMax-H3)). No shared filesystem with ComfyUI is required: all outputs are fetched over ComfyUI's `/view` API.
- An OpenAI-compatible vision LLM API that accepts `image_url` content parts and JSON Schema `response_format` (for example, `llama-server` running Gemma 4).
- Optional (stills and keyframes): an image model in ComfyUI from one of three supported families:
  - `minimax-h3-image` ([MiniMax H3-Image](https://huggingface.co/MiniMaxAI/MiniMax-H3-Image), node `MiniMaxH3ImageConditioning`)
  - `p-h3-image` ([P-Image-OSS](https://huggingface.co/PrunaAI/P-Image-OSS-Comfy), node `PH3ImageConditioning`)
  - `qwen-image-2.1` ([Qwen-Image 2.1](https://github.com/QwenLM/Qwen-Image-2.1), nodes `TextEncodeQwenImage21` and `QwenImage21Cache`; optional `pixel_head` requires [ComfyUI-QwenImage21-PixelHead](https://github.com/Wither033/ComfyUI-QwenImage21-PixelHead))
- Optional (upscaling): ComfyUI's native SeedVR2 nodes or an image upscale model (`upscale` block in `desk.yaml`).
- Optional (locked character lip-sync speech): an external voice studio HTTP service (such as `irodori-server`, configured via `voice.url` in `desk.yaml`) or uploaded local WAV/audio files. Uses ComfyUI's built-in MiniMax H3 audio-latent locking (`LoadAudio`, `VAEEncodeAudio`, `SolidMask`, `SetLatentNoiseMask`, `LTXVConcatAVLatent`) with no extra custom nodes.
- Optional (joined MP4 export): `ffmpeg` and `ffprobe` on `PATH` with `libx264` and `aac` encoders (also used to mux original lossless speech WAV onto finished takes and slice audio for multi-clip chains).
- To build from source: Rust (version pinned in `rust-toolchain.toml`) and Node.js 24.

## Quick start

```sh
git clone https://github.com/miyabi-sunny-side/video-desk.git
cd video-desk
npm --prefix client ci
npm --prefix client run build
cargo build --locked --release
```

Create a `desk.yaml` file (replace the URLs and model filenames with those listed by your ComfyUI instance):

```yaml
comfyui: http://127.0.0.1:8188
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

Validate the configuration and start the server:

```sh
target/release/video-desk --check desk.yaml
target/release/video-desk desk.yaml
```

Open <http://127.0.0.1:5018/> in a desktop browser.

```text
usage: video-desk <DESK.yaml> [--state DIR]
       video-desk --check <DESK.yaml>
       video-desk --version
```

| Setting | Meaning | Default |
| --- | --- | --- |
| `PORT` | HTTP listen port | `5018` |
| `LOG_LEVEL` | `off`, `error`, `warn`, `info`, `debug`, or `trace` | `info` |
| `DESK_IMAGE_DESK_URL` | This instance's image-desk, in the place of `image_desk.url`; empty links it to none | `image_desk.url` |
| `DESK_VOICE_URL` | This instance's voice studio, in the place of `voice.url`; empty links it to none | `voice.url` |
| `DESK_CLEAN_COMFYUI` | `true` or `false`, in the place of `clean_comfyui` | `clean_comfyui` |
| `DESK_REFMOD_DIRS`, `DESK_REFMOD_SAVE_DIR` | This instance's RefMod directories (comma-separated) and the one it saves to, in the place of `video.refmod_dirs` and `video.refmod_save_dir` | the settings |
| `DESK_VIDEO_LORAS_FILE` | Path to a YAML list of extra `video.loras` entries appended for this instance alone | none |
| `DESK_HOSTS` | Extra hostnames accepted in HTTP `Host` headers (comma-separated), appended to `hosts` | none |
| `--state DIR` | Directory where jobs, media, local assets, and labels are stored | `$XDG_STATE_HOME/video-desk` or `~/.local/state/video-desk` |

## Configuration (`desk.yaml`)

Unknown keys are rejected at startup. The file is read once on launch; restart video-desk to apply changes.

```yaml
comfyui: http://127.0.0.1:8188       # ComfyUI HTTP endpoint (or a ComfyUI reverse proxy)
manage_models: true                  # optional: call POST /free before swapping models (default: true)
clean_comfyui: false                 # optional: delete ComfyUI prompt history & blank uploaded inputs after each take (default: false)
parallel_upscale: false              # optional: allow standalone upscales to run in parallel with generation (default: false)
hosts: []                            # optional: extra hostnames accepted in HTTP Host headers (e.g. desk.example.ts.net)

llm:
  url: http://127.0.0.1:8000/v1      # OpenAI-compatible API root
  model: gemma                       # optional: model name when the LLM server exposes several

voice:                               # optional: decoupled voice studio (irodori-server) for locked lip-sync speech
  url: http://127.0.0.1:7860

image_desk:                          # optional: decoupled still desk (image-desk) whose pictures the slots offer
  url: http://127.0.0.1:5020

model:                               # single video model, or use `choices:` below for multiple
  text_encoder: qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
  video_vae: minimax_h3_video_vae_fp16.safetensors
  audio_vae: minimax_h3_audio_vae_fp32.safetensors
  unet: your_h3_video_model.safetensors
  steps: 8
  sampler: euler
  scheduler: simple
  volume_db: 0                       # optional: audio gain in dB (-100 to 100)
  sparse_attention:                  # optional: ComfyUI BlockSparseAttention (sol-attn) + MiniMaxH3SparseHold on chains
    tau: 1.3                         # sigma threshold (0.0 to 4.0)
    start_percent: 0.1               # keep step 0 dense to avoid frame-0 jumps
    end_percent: 1.0
    min_tokens: 8192                 # sequences below this stay dense
    extra_tokens: 256                # 0 to 256, multiple of 64
    sink_conditioning: exact_kv_and_rows
    dense_after: 24                  # frames past chained-clip joins kept dense

video:                               # optional defaults
  megapixels: 0.4                    # base frame size (0.4 is 864x480 in 16:9)
  seconds: [1, 3, 5, 8]              # offered clip lengths (1 to 60; >15s uses motion-context chaining)
  default_seconds: 5
  max_refs: 9                        # reference images per video (up to 9)
```

### Multiple video models

Use `model.choices` in place of top-level `unet`/`steps`/`sampler`/`scheduler`. All video models share the text encoder and VAEs:

```yaml
model:
  text_encoder: qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
  video_vae: minimax_h3_video_vae_fp16.safetensors
  audio_vae: minimax_h3_audio_vae_fp32.safetensors
  choices:
    - name: Fast
      unet: your_h3_video_model.safetensors
      steps: 8
      sampler: euler
      scheduler: simple
    - name: Careful
      formerly: [Slow]               # optional: migrates old job records when renaming a model
      unet: another_h3_video_model.safetensors
      steps: 20
      sampler: euler
      scheduler: simple
      volume_db: -6
      max_seconds: 15                # optional: cap maximum duration selectable for this model
```

When multiple models (video or image) are configured and `manage_models: true`, video-desk tracks which model file ComfyUI currently holds, waits for external ComfyUI queue items to finish, and calls `POST /free` (`unload_models`, `free_memory`) before queuing a job for a different model. Set `manage_models: false` if an upstream proxy already handles model lifecycle.

### Image models (stills / keyframes)

Add an `image` block to enable keyframe (`KF候補`) generation and editing:

```yaml
image:
  megapixels: 4                      # optional default (0.25 to 16)
  choices:
    - name: H3 Image
      family: minimax-h3-image
      unet: your_h3_image_model.safetensors
      text_encoder: qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
      vae: minimax_h3_image_vae_fp16.safetensors
      steps: 6
      sampler: euler
      scheduler: simple
      loras:                         # optional (supported for minimax-h3-image and qwen-image-2.1)
        - file: H3/H3_Image_Fidelity_E10.safetensors
          strength: 1.0
    - name: P-Image
      family: p-h3-image
      unet: your_p_h3_image_model.safetensors
      text_encoder: its_text_encoder.safetensors
      vae: its_vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.984753, 0.967905, 0.951688, 0.925372, 0.881923, 0.810083, 0.528718, 0.0]
      megapixels: 2
    - name: Qwen Image
      family: qwen-image-2.1
      unet: your_qwen_image_2.1_model.safetensors
      text_encoder: qwen3vl_8b_int8_convrot.safetensors
      vae: qwen_image_2.1_vae_bf16.safetensors
      sampler: euler
      steps: 35                      # use `steps` + `scheduler`, or `sigmas` (not both)
      scheduler: simple
      cfg: 5                         # optional (default: 1)
      pixel_head: qwen_image_2.1_pixel_head_v03_bf16.safetensors   # optional
      loras:                         # optional
        - file: your_lora.safetensors
          strength: 0.8
```

### Upscaling (`upscale`)

Add an `upscale` block to enable 1MP rough-video finishes (`清書して 1MP 化`) and 2× cut upscaling (`清書` / `2 倍化`):

```yaml
upscale:
  unet: seedvr2_7b_int8_convrot.safetensors
  draft_unet: seedvr2_3b_int8_convrot.safetensors  # optional lighter model for rough -> 1MP
  vae: seedvr2_ema_vae_fp16.safetensors
  multiplier: 2.0
  color_correction: wavelet                        # wavelet (default), lab, adain, or none
  default_rough: SeedVR2 3B                        # optional preset defaults when `choices` is used
  default_cut: SeedVR2 7B
  choices:                                         # optional selectable presets in 清書設定
    - name: SeedVR2 3B
      unet: seedvr2_3b_fp16.safetensors
      color_correction: none
    - name: SeedVR2 7B
      unet: seedvr2_7b_fp16.safetensors
      color_correction: lab
    - name: SPAN 2x
      kind: model
      model: 2xNomosUni_span_multijpg_ldl.safetensors
    - name: ReCaVSR
      kind: recavsr                                # requires ComfyUI-ReCaVSR (models/recavsr/)
      unet: transformer_int8_convrot.safetensors
      color_correction: none                       # none (default), adain, or wavelet
    - name: Kandinsky 6.0 VSR 2.0
      kind: kandinsky_vsr                          # requires ComfyUI-KandinskySR
      unet: kandinsky-sr/kandinsky6_vsr_2.0_distilled2steps_int8_convrot.safetensors
      vae: kandinsky-sr/kandinsky_kvae_3d_2.0_t4s16_bf16.safetensors
      upscaler_x2: kandinsky-sr/kandinsky6_sr_latent_upscaler_x2_bf16.safetensors
      upscaler_x4: kandinsky-sr/kandinsky6_sr_latent_upscaler_x4_bf16.safetensors
      stitch: latent                               # latent (default) or pixels
      window_frames: 121                           # 1 + 8k within 17..=505 (default: 121)
```

## Features & workflow

### Labels and storyboard

- Jobs are grouped under **labels** (tabs in the top header; `default` / `未分類` is always present). Right-click a tab (or drag / use `Alt+Left`/`Alt+Right`) to preview, rename, reorder, or delete an empty label.
- Within a label, the left column offers four views: **絵コンテ** (confirmed keyframes and production cuts), **選別待ち** (finished jobs awaiting review), **作業場** (active drafts), and **保管庫** (manually archived drafts).
- The right workbench switches between three modes: **ラフ動画** (fast rough exploration), **KF候補** (single- or multi-step still generation and editing), and **本動画カット** (production cuts bridging start/end keyframes).

### Takes and comparison

- Every job keeps its prompt, input images, and parameters once, while **takes** record individual generations (different seeds, models, or refine/upscale passes).
- Multi-select models and count (`1 / 3 / 5`) in the workbench, or add takes directly from the detail view (`+1`, `+3`, all models, or another model).
- Compare finished video takes side by side via their last frames (`最後のコマを並べる`), double-click or press `Enter` on a take pill to adopt (`採用`), or settle (`本採用`) to discard other takes.
- Press `?` in the UI to open the keyboard shortcut reference (`Del` deletes the selected take or unconfirmed 1-take job).

### Local Asset Library

Uploaded reference, start, end, and base images are automatically deduplicated and saved in `<state_dir>/assets/` using a content-addressed 16-hex SHA-256 ID:

- Clicking any image slot opens the local asset picker with three tabs for reference slots (**同ラベル**, **別ラベル**, **すべて**), search filtering, file upload, drag-and-drop, and clipboard paste (`Ctrl+V`). With [`image_desk`](#pictures-from-image-desk-image_desk) set, it also offers image-desk's pictures.
- Reusing a stored asset sends `asset:<id>` instead of re-uploading the file and tags the asset with the current label.
- Unused assets can be removed from the library directly from the picker (`DELETE /api/assets/{id}`); existing jobs keep their own copies under `<state_dir>/jobs/<id>/`.

### Pictures from image-desk (`image_desk`)

With `image_desk.url` set, the window that chooses a picture also offers the finished pictures and
the characters of an [image-desk](https://github.com/miyabi-sunny-side/image-desk). video-desk
asks image-desk over HTTP (no shared database); the browser talks to video-desk alone.

- **完成画像** lists image-desk's finished pictures, each marked with what made it (ガチャ, 加工 or
  取込), from its album or its whole shelf. **アルバム** (opened first while the album holds any)
  lists the pictures the user keeps there, the last put in first, with image-desk's labels and
  how many pictures bear each above them: a label pressed narrows the album to the pictures that
  bear it, and more labels pressed to those that bear every one. **棚のすべて** lists every drawn
  picture, newest first. **続きを読み込む** reads the next page of either. It is a tab of every
  picture window: beside **素材** (the library) for the start, end and base slots and in RefMod,
  and after the three library tabs for the reference slots. Only the small pictures shown are
  fetched; a picture chosen is copied into the local asset library under the open label, once
  however often it is chosen, and goes in as any asset does (`asset:<id>`). Jobs keep their own
  copies, whatever image-desk does with the picture later.
- **キャラクター** (reference slots) lists image-desk's characters with their pictures in their order and
  each picture's role. Choosing one puts its pictures into the reference slots, from the first,
  as many as the slots take (`video.max_refs`, up to 9); the card tells how many fit, and the
  form tells how many were left out. While the slots hold pictures, the character goes after
  them (**続きに足す**, the default) or in their place (**置き換える**); full slots can only be
  replaced.
- **image-desk へ預ける** hands a picture to image-desk's inbox, to have something done with it
  there: the frame shown of a finished video (**今のコマを image-desk へ預ける**), a still (**image-desk
  へ預ける** beside its other actions), or an asset (the round button at the top left of its card in
  the picture window). A small window shows the picture and asks what is to be done with it
  (**してほしい事**, 500 characters at most); video-desk tells image-desk who sends it (`video-desk`
  with the machine and port the page opened it by, such as `video-desk agent-hub:5018`) and where
  it came from (the job, the take and the second of a frame; the job and take of a still; the
  name of an asset). The window then says it was kept, or why not (image-desk's inbox is full,
  the picture will not do, image-desk is stopped or of a version before the inbox), and the
  picture may be handed in again. What image-desk makes of it is taken back from its album later.
- When image-desk is stopped or answers in a shape video-desk does not read, those two tabs say
  why and offer **再試行**; the rest of the window and the desk go on. An image-desk of a version
  before the album offers **棚のすべて** alone, and says it has no album. Without `image_desk`,
  nothing of it is shown.

### Locked character voice lip-sync (`voice`)

Attach a fixed character speech track under **詳しい設定 → セリフ音声** in any video mode (`ラフ動画`, `本動画カット`, `ダンス`) to preserve the exact voice timbre while MiniMax H3 synchronizes mouth movements and acting to the waveform:

- **Voice studio integration (`voice.url`)**: Opens a modal to synthesize new lines with registered speakers or pick from saved history on an external `irodori-server` instance over HTTP + WAV (no shared database).
- **Local audio upload**: Works even without `voice.url` configured by selecting a local audio file (`.wav`, `.mp3`, `.flac`, `.ogg`, `.m4a`).
- **Timing & lossless mux**: Specify an optional start offset (`開始秒`), let **おまかせ** fit the clip length (or multi-clip chain) to cover the speech, and let `ffmpeg` mux the original lossless WAV back onto finished takes while preserving H3 ambience outside the speech window.

### In-browser preview and MP4 download

- Choose **動画をつなぐ** from a label tab menu (or the storyboard toolbar) to play the label's confirmed cuts (or all finished videos if no cuts exist) seamlessly back-to-back in the browser without creating a file.
- Click **MP4 を書き出す** in the preview player to join those videos with `ffmpeg` into a single MP4 inside `<state_dir>/exports/` and download it directly via **MP4 をダウンロード** (`GET /api/labels/{id}/export/video`).

### Queue holds and MCP tools

Another tool or AI agent sharing the GPU can temporarily pause new video-desk generations while letting the currently running take finish cleanly:

```sh
curl -s -X PUT http://127.0.0.1:5018/api/hold \
  -H 'Content-Type: application/json' \
  -d '{"by": "renderer", "reason": "batch render", "minutes": 30}'
curl -s 'http://127.0.0.1:5018/api/hold?wait=600'
curl -s -X DELETE 'http://127.0.0.1:5018/api/hold?by=renderer'
```

The same hold controls are exposed as streamable-HTTP MCP tools at `/mcp` (`queue_status`, `queue_hold`, `queue_resume`). Unlike the HTTP API, MCP `queue_hold` requires a bounded duration (`minutes`: 1 to 240).

### Running multiple isolated instances

Because all data lives under `--state`, you can run separate workspaces on the same host (for example, different projects or private workspaces) by launching independent processes with different `PORT`, `desk.yaml`, and `--state` paths:

```sh
PORT=5018 video-desk ~/.config/video-desk/desk.yaml --state ~/.local/state/video-desk
PORT=5019 video-desk ~/.config/video-desk/desk-2.yaml --state ~/.local/state/video-desk-2
```

Instances can also share one `desk.yaml` (the models, ComfyUI, the LLM) and differ by environment variables alone. Each can be linked to services of its own: `DESK_IMAGE_DESK_URL` and `DESK_VOICE_URL` take the place of `image_desk.url` and `voice.url` (or link an instance whose settings name none), and an empty value links that instance to none. Their values are checked as the settings file's are: a value that is no `http://` or `https://` address stops the start (and `--check`) with the variable named. `GET /api/info` tells `image_desk` and `voice_studio` as the instance is linked.

```sh
PORT=5018 video-desk ~/.config/video-desk/desk.yaml --state ~/.local/state/video-desk
PORT=5019 DESK_IMAGE_DESK_URL=http://127.0.0.1:5021 DESK_VOICE_URL=http://127.0.0.1:7863 \
  DESK_CLEAN_COMFYUI=true \
  video-desk ~/.config/video-desk/desk.yaml --state ~/.local/state/video-desk-2
```

Enable `clean_comfyui: true` in an instance's `desk.yaml` if you want video-desk to delete its ComfyUI prompt history entries and overwrite uploaded input images with a blank 1×1 PNG after each take completes. When multiple instances share one ComfyUI backend, each detects the other's queued prompts via ComfyUI's `/queue` and `/history` APIs.

### Crash recovery and storage layout

All job records (`jobs/<id>/job.json`), input images, downloaded outputs (`video.mp4`, `video-2.mp4`, `still.png`, `still-2.png`, intermediate clips/steps), labels (`labels.json`), templates (`phrases/`), holds (`hold.json`), joined exports (`exports/`), and reusable assets (`assets/`) live under `--state`.

If video-desk restarts while a take is running, it reconnects to ComfyUI by the saved `prompt_id`: completed outputs are fetched from ComfyUI `/view`, running prompts continue to be watched without re-queuing, and queued takes resume in priority order.

### Names it answers

The server has no login, so it checks where each request comes from instead:

- It answers a request to an IP address (`127.0.0.1`, `192.168.1.10`, `[::1]`), to `localhost`, to the name of the machine it runs on and that name with `.local` (`agent-hub`, `agent-hub.local`), and to the names added in `hosts` (or `DESK_HOSTS`); the port is not looked at. A request to any other name (such as DNS rebinding) is refused with `403` and names `hosts`, logging each refused name once. A request without a `Host` is refused with `400`. `GET /healthz` answers whatever the name.
- A request that changes state (any method other than `GET`, `HEAD`, and `OPTIONS`) is refused with `403` when its `Origin` names another host or port than `Host`, or when the browser marks it cross-site (`Sec-Fetch-Site: cross-site`). Requests without `Origin` (programs, other servers, MCP clients, updaters) go through.
- Every response sets `X-Frame-Options: DENY` and `Content-Security-Policy: frame-ancestors 'none'`.

## HTTP API

| Endpoint | Purpose |
| --- | --- |
| `GET /api/info` | Server configuration summary: offered models, durations, `ffmpeg`, `upscale`, `voice_studio`, `image_desk`, `version` |
| `GET /api/assets` | List local assets (`?label=<id>&category=&tag=&q=` to filter) |
| `POST /api/assets` | Upload an image (`multipart/form-data`: `file` or `url`, optional `label`) into the local asset library |
| `PATCH /api/assets/{id}`, `DELETE /api/assets/{id}` | Update asset catalog metadata (`name`, `category`, `tags`, `note`) or delete an asset |
| `GET /api/assets/{id}/thumb` | Asset thumbnail JPEG |
| `GET /api/catalog/videos`, `POST /api/catalog/videos` | List (`?role=&category=&tag=&q=`) or register a 24 fps reference/control video (`file` or `url`, `role`, `category`, `tags`, `note`, `recommended_strength`, `avoid_models`) |
| `GET /api/catalog/videos/{id}`, `.../thumb` | Serve a catalog video MP4 or its JPEG thumbnail |
| `PATCH /api/catalog/videos/{id}`, `DELETE /api/catalog/videos/{id}` | Update catalog video metadata or delete a catalog video |
| `GET /api/labels`, `POST /api/labels` | List labels or create a label (`{"name": "..."}`) |
| `PATCH /api/labels/{id}`, `DELETE /api/labels/{id}` | Rename a label or delete an empty label |
| `PUT /api/labels/order` | Reorder label tabs (`{"labels": ["id", ...]}`) |
| `GET /api/labels/{id}/order`, `PUT /api/labels/{id}/order` | Read or update job order within a label |
| `POST /api/labels/{id}/export`, `GET /api/labels/{id}/export` | Start or poll joined MP4 export |
| `GET /api/labels/{id}/export/video` | Download the finished joined MP4 (`Content-Disposition: attachment`) |
| `GET /api/jobs`, `POST /api/jobs` | List jobs (`?label=<id>`) or submit a video/still order (`multipart/form-data`) |
| `PATCH /api/jobs/{id}`, `DELETE /api/jobs/{id}` | Move label / choose take / archive / update role, or delete a job |
| `POST /api/jobs/{id}/cancel` | Cancel active takes of a job |
| `POST /api/jobs/{id}/takes` | Add one or more takes (`seed`, `model` or `models`, draft quality, refine/upscale) |
| `POST /api/jobs/{id}/takes/{n}/retake` | Re-queue a failed or cancelled take under the same number and seed |
| `POST /api/jobs/{id}/takes/{n}/settle` | Adopt take `n` and delete all other takes |
| `POST /api/jobs/{id}/takes/{n}/cancel`, `DELETE /api/jobs/{id}/takes/{n}` | Cancel or delete a single take |
| `GET /api/jobs/{id}/video`, `GET /api/jobs/{id}/still` | Serve the adopted take's video (with range support) or PNG (`?download`) |
| `GET /api/jobs/{id}/takes/{n}/video`, `.../still`, `.../midway/{k}` | Serve a specific take's media or intermediate step/clip |
| `GET /api/jobs/{id}/pictures/{file}` | Serve an input image or its thumbnail (`first.thumb.jpg`) |
| `GET /api/jobs/{id}/ref-videos/{n}` | Serve the job's 1-based 24 fps reference video slot (`<Video n>`) |
| `GET /api/jobs/{id}/speech` | Serve the locked lip-sync speech audio attached to a video job |
| `GET /api/voice/voices`, `GET /api/voice/voices/{id}/audio` | Proxy registered speakers and sample WAVs from the configured voice studio |
| `GET /api/voice/generations`, `GET /api/voice/generations/{id}/audio` | Proxy saved speech history and WAVs from the configured voice studio |
| `POST /api/voice/speech` | Synthesize a new speech line via the configured voice studio (`voice_id`, `text`, optional `speed`/`seed`) |
| `GET /api/image-desk/finals` | image-desk's drawn finished pictures, newest first (`?before=<id>&limit=<1-100>`, default 30): `finals` (`id`, `kind`, `width`, `height`, `model`, `name`, `created_unix`, `small`) and `next` (the `before` of the next page, or `null`) |
| `GET /api/image-desk/finals/{id}/small` | A finished picture of image-desk, small |
| `GET /api/image-desk/labels` | The labels of image-desk's album (`id`, `name`, `reading`, `count`: how many pictures bear it) and how many pictures the album holds (`album`); 502 `image_desk_outdated` from an image-desk before the album |
| `GET /api/image-desk/album` | A page of image-desk's album, the last put in first (`?labels=<id,id>&kind=gacha\|edit\|import&offset=<n>&limit=<1-200>`, default 50; every label asked for is borne): `pictures` (as `finals` tells them, with `labels` (`id`, `name`) and `added_unix`), `total`, `offset`, `limit` |
| `GET /api/image-desk/characters`, `GET /api/image-desk/characters/{id}` | image-desk's characters (`id`, `name`, `reading`, `updated_unix`, and `pictures` in their order: `id`, `role`, `width`, `height`, `small`) |
| `POST /api/image-desk/inbox` | Hand a picture to image-desk's inbox (multipart): `picture` (a file, `asset:<id>` or `still:<id>[/<take>]`), `note` (what is asked of it, 1–500 characters) and, for a frame drawn of a video, `source_job`, `source_take` and `source_time`. Answers 201 with what the inbox keeps (`id`, `sender`, `note`, `source`, `name`, `width`, `height`); 502 `image_desk_failed` with image-desk's reason when it refuses, `image_desk_outdated` from an image-desk before the inbox |
| `POST /api/image-desk/import` | Copy finished pictures of image-desk into the local asset library (`{"pictures": [ids], "label"?: "<label id>"}`, at most 16): answers 201 with `assets` in that order |
| `GET/PUT/DELETE /api/hold` | Read, acquire, or release queue holds |
| `POST /mcp` | Streamable HTTP MCP endpoint (`queue_status`, `queue_hold`, `queue_resume`) |
| `GET /healthz`, `GET /api/health` | Liveness probe |

Image fields on `POST /api/jobs` (`first`, `last`, `base`, repeatable `ref`) accept uploaded files as well as server-side references: `asset:<16-hex-id>`, `job:<id>/<file>`, `still:<id>`, or `still:<id>/<n>`. Repeatable `ref_video` / `ref_video_url` (up to 3, with optional `ref_video_audio` boolean flags) accept uploaded videos, HTTP(S) URLs, `catalog:<id>`, or `job:<id>/<file>` and wire 24 fps frames into `MiniMaxH3ReferenceToVideo` (`<Video 1>`..`<Video 3>`). `control_video` also accepts `catalog:<id>` for `Depth`/`DWPose` catalog clips. The optional `speech` field accepts an uploaded audio file, `voice_gen:<id>` (when `voice.url` is set), or `job:<id>/<file>`, alongside optional `speech_start`, `speech_text`, `speech_character`, and `speech_voice_id`.

## Limits

- **Video length quantization**: MiniMax H3 generates at 24 fps in `17k + 5` frame increments (`1s` is 22 frames / 0.92s; `3s` is 73 frames / 3.04s; `5s` is 124 frames / 5.17s; `8s` is 192 frames / 8.00s). Lengths above 15s (up to 60s) chain clips via `H3-Motion-Context`.
- **UNET loader**: Video models are loaded through ComfyUI's `UNETLoader` (`.safetensors`); GGUF loaders are not supported.
- **ComfyUI cleanup (`clean_comfyui: true`)**: Cleanup operates through ComfyUI's HTTP API (`/history` deletion and overwriting uploaded input filenames with a 1×1 blank PNG). ComfyUI's own server logs and disk caches are outside video-desk's control.
- **Browser compatibility**: Layout, video preview, frame capture, and clipboard paste are verified in Chromium.

## Verify changes

`bin/verify` runs every formatting, typecheck, lint, unit, contract, integration, and headless Chromium browser test locally with content-based stage caching:

```sh
bin/verify quick   # fast checks without the binary or Chromium
bin/verify         # full verification suite including Rust integration and Chromium page tests
```

Integration tests run against built-in local stand-ins (`tests/support/fakes.py`), so neither a GPU nor external services are required. When API response schemas change, refresh the frontend contract snapshots and inspect the diff:

```sh
SAMPLES=write cargo test --test desk samples::
git diff client/src/testing/samples
```

## License

MIT (see [LICENSE](LICENSE)).
