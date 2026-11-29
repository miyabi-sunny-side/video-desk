# video-desk

video-desk is a web page for ordering short videos from a video model that runs in
[ComfyUI](https://github.com/comfyanonymous/ComfyUI). You write what the video should show, in
your own language, and may add a first picture, a last picture and reference pictures. The
page turns that into a video and plays it:

1. A local LLM looks at your words and pictures and carries them over, step by step, into the English prompt the video model follows.
2. [gpu-switch](https://github.com/miyabi-sunny-side/gpu-switch) hands the GPU to ComfyUI, starts it, and keeps it there until the video is kept.
3. ComfyUI generates the video. The page shows where the job stands and plays the result.
4. With nothing left to make, the GPU is given back.

With image models in the settings the form also orders **stills**: one picture, made from
your words alone or by changing a picture you hand in, such as a frame of a video the page
made. A still can be changed again, and it can become the first picture, the last picture
or a reference picture of the next video (["Making a still"](#making-a-still)).

The web UI organizes video production around a film-production storyboard workflow
(**絵コンテ**, **KF** / keyframes, **ラフ動画**, **KF候補**, **本動画カット**, and **テイク**).
See the Japanese terminology guide in [docs/glossary.md](docs/glossary.md) for the full list
of UI terms and the standard shooting flow.

It was made for [MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3) and models derived
from it, whose ComfyUI workflows are a screen of nodes: writing a long English prompt by hand
and rewiring nodes for each combination of pictures is the work this page takes over.

The settings can offer several video models. The form then has a select for the model, and
video-desk has ComfyUI let go of the model it holds before a job is made with another one,
be that a video model or an image model
(["Choosing the video model"](#choosing-the-video-model)).

The videos are sorted under labels, the tabs in the title row. A label can be marked R18:
its videos are then shown and listed only under that label
(["Labels and the R18 zone"](#labels-and-the-r18-zone)). The videos of a label are listed in an
order you can change (["The order of a label's videos"](#the-order-of-a-labels-videos)), and
the finished ones can be joined in that order into one video and written to
[depot-server](https://github.com/miyabi-sunny-side/depot-server)
(["Joining a label's videos"](#joining-a-labels-videos)). Before it is written, the page
plays the videos one after the other as they would be joined
(["Playing the joined video on the page"](#playing-the-joined-video-on-the-page)).

When another program needs the GPU of the same machine for a while, it can hold the queue.
video-desk then finishes the video it is making, begins no other and gives the GPU back, until
the program lets go or the time it asked for runs out
([Holding the queue](#holding-the-queue)). The page has a button for it too, and AI agents
have MCP tools for it ([MCP tools for agents](#mcp-tools-for-agents)).

It has no authentication: run it on a home network you trust and do not publish the port.

## Requirements

- ComfyUI with the MiniMax H3 nodes (`MiniMaxH3ImageToVideo`, `MiniMaxH3ReferenceToVideo`,
  `MiniMaxH3AddGuide`; they are part of ComfyUI itself) and the model files in its `models`
  directory: one or more video models as `.safetensors` in `diffusion_models`, the text encoder in
  `text_encoders`, and the video and audio VAE in `vae`. The text encoder and the VAEs are in
  [Comfy-Org/MiniMax-H3](https://huggingface.co/Comfy-Org/MiniMax-H3). If ComfyUI's own H3
  workflow makes a video with these files, video-desk can use them
- Optional, for stills: an image model of one of three families, with its text encoder and
  its VAE. `minimax-h3-image` is
  [MiniMax H3-Image](https://huggingface.co/MiniMaxAI/MiniMax-H3-Image) (node
  `MiniMaxH3ImageConditioning`), `p-h3-image` is P-H3-Image, also called
  [P-Image-OSS](https://huggingface.co/PrunaAI/P-Image-OSS-Comfy) (node
  `PH3ImageConditioning`), and `qwen-image-2.1` is
  [Qwen-Image 2.1](https://github.com/QwenLM/Qwen-Image-2.1) (nodes `TextEncodeQwenImage21`
  and `QwenImage21Cache`). The nodes are part of ComfyUI itself
- Optional, for a `qwen-image-2.1` model that names a `pixel_head`: the custom node
  [ComfyUI-QwenImage21-PixelHead](https://github.com/Wither033/ComfyUI-QwenImage21-PixelHead)
  in ComfyUI, and the weights of the head in `models/pixel_heads`
- ComfyUI's output directory readable from the machine video-desk runs on (the videos and
  the stills are served from it)
- An OpenAI-compatible chat API that takes pictures (`image_url` parts) and a JSON schema
  (`response_format`). It is used with llama.cpp's server and Gemma 4
- Optional: gpu-switch, when ComfyUI shares its GPU with other work (0.1.4 or later holds the
  GPU for each video until it is kept; an older one is asked as before); depot-server, to pick
  pictures from and to write joined videos to (0.1.1 or later, for the R18 labels; 0.1.2 or
  later keeps what R18 labels make in its zone while it is made, as
  [Labels and the R18 zone](#labels-and-the-r18-zone) says)
- Optional, to join videos: `ffmpeg` and `ffprobe` on the `PATH` of video-desk when it
  starts, with the `libx264` and `aac` encoders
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

Open <http://127.0.0.1:5018/>. The labels of the page are in Japanese. On a window of 800 px
or wider the page is split into two halves of its whole width: the videos on the left, and the
form you order with on the right, where it stays in sight. On a narrower one the form comes
first and the videos follow below it.

- Write what the video should show and press 作る ("make"). Ctrl+Enter does the same.
  Pressed again on a form that is as it was, 作る gives the same job another take: the same
  prompt and pictures with a new seed, or the seed under 詳しい設定
  ([Takes of a job](#takes-of-a-job)). The model is the take's as well: with another model
  chosen, 作る gives the job a take of that model, beside the others. Anything else changed,
  or another tab, orders a new job.
- The three kinds of picture are optional. 開始画 becomes the first frame, 終了画 the last
  frame. 設定画 (a reference picture) tells how a person or a place looks and is not a frame.
  Click a slot to choose a file or a picture from the depot, or drop or paste a file onto it.
  While the window of a slot is open, Ctrl+V puts the picture on the clipboard in as
  ファイルから would, after any pictures marked in the window.
  A video takes up to nine 設定画: the empty 設定画 slot takes several at once (mark them in the
  depot and press "N 枚を入れる", or choose or drop several files). They are numbered in the
  order they go in.
- The form keeps its own copy of a picture that a job sends to it: deleting the job, or the
  take of a still you used next, leaves the form as it is. A picture the depot no longer has
  shows 無くなりました in its slot, and nothing is sent until you choose another or take it
  off.
- The window of a 設定画 has three tabs. 同ラベル, which it opens on, lists the pictures under
  the depot's label that has the name of the open label, where the 設定画 of earlier orders
  under it are kept ([Reference pictures in the depot](#reference-pictures-in-the-depot)): a
  picture from the web that you used once is there from then on. 別ラベル lists those of
  another label, chosen in a select (under an ordinary label, one of the other ordinary
  ones), and depot those of the whole depot, as the window of the other slots does. Pictures
  marked under different tabs go in together.
- モデル is the video model, when the settings offer more than one
  (["Choosing the video model"](#choosing-the-video-model)). When the page is opened it is on
  the first model of the settings.
- 長さ is the length in seconds, 向き the shape of the frame (横 16:9, 縦 9:16, 正方形 1:1).
  1 秒 is for a pose that is held a moment longer, or for a short bridge between a first and a
  last picture; it lasts a little less than a second
  (["How long a video is"](#how-long-a-video-is)).
- Each job is one row at first: a small picture of what it made, an icon of what it makes (a
  strip of film for a video, a picture for a still), and its state and your words, cut to a
  line. The icon is there before anything is made as well, and in a window narrower than
  360px, which leaves the small picture out. Click the row, or focus it and press Enter or
  Space, to open the job, and again to fold it. Any number can be open at once; opening the
  page or the tab folds them all. An open job shows all of your words, your steps said back in
  your language while it is made, the video and the icons.
- 詳しく opens the written prompt, the seed and the model the take on show was made with, how
  long it took and, for a failure, the reason. The icons add a take to the job with the model
  of the take on show, put the job's words and pictures back into the form to change them,
  and delete it with all its takes (the red trash can at the right end, which asks first);
  while a take is made, a square at the left end stops it. A job ordered through the API
  with a prompt of its own goes back into the form by its words alone: made from there, they
  are a new job whose prompt the LLM writes.
  Where the settings offer more than one model for what the job makes, the stack of layers
  right of the icon that adds a take opens a menu of those models: one adds a take of it, and
  全部のモデルで作る ("make with every model") adds a take of each, the model of the take on
  show among them. The icons keep their places whatever the job's takes are: one that cannot
  be used for the take on show is dimmed.
- A job of several takes says in its row how many of them were made and how many there are
  (`2/3`). Open, a job lists its takes by their numbers under the icons, one take as well;
  they are listed by model, each model named before its first take, the models in the order
  of モデル in the form (those no longer offered after them, by name), and each model's takes
  by number. Deleting a take never moves the other models' takes ahead of its model's, so a
  pointer left on a number deletes one take of that model after another. Click a number, or
  move with the left and the right arrow, to
  see that take; a video plays from its start. The
  number in bold and in the accent colour is the adopted take (採用), the one the videos are joined with. Double-click
  a number, middle-click it, or open its menu, to adopt that take, make it again or delete it
  ([Takes of a job](#takes-of-a-job)). Saving a still, keeping it as a template, cutting a
  frame, 続きを作成 and using a still next take the take on show.
- On a video, the grid at the right end of the numbers, 最後のコマを並べる ("lay the last
  frames side by side"), works once two or more takes were made, and shows the last frame of each take
  that was made in the place of the video, whole, with its number on it (and its model, among
  takes of several models). Press a frame to see that take, double-click it or press Enter to
  adopt it, and right-click it for its menu, as on its number. Every open card shows its last
  frames until the grid is pressed again or the page is read anew.
- The videos of a tab are listed first to last, and a new one goes last. Take a video by the
  grip at its left edge and drop it at another place, or put the focus on the grip and press
  the up or the down arrow, to change the order
  (["The order of a label's videos"](#the-order-of-a-labels-videos)).
- 続きを作成 ("make what comes next"), left of the icon that adds a take, puts the last
  frame of the take on show into 開始画 and makes the form a video of the job's length, shape,
  model and reference pictures, with no words, 終了画 or seed yet: write what happens next
  and press 作る for a new job. It takes the place of what the form held, as the pencil does.
- The scissors of an open video cut a frame out of it. Stop the video where you want, step
  frame by frame with the two arrows, and press the slot the frame goes into: 開始画, 終了画
  or 設定画 while the form orders a video, 元画像 or 設定画 while it orders a still. The
  frame replaces the picture in that slot, in the shape of the video, or goes after the
  reference pictures; the form stays on what it orders.
- 後処理 (the wand right of the scissors, on a desk that makes stills) makes a still of the
  frame on show with the templates of the label, one step for each, in the order you chose
  ([Making a still](#making-a-still)). Its window holds the order, a row for each template
  (the empty row at the end adds one), 提示数 (how many takes; the arrow keys count it up and
  down), and the frame: 見ているコマを登録 orders the still, made one take after the other.
  The label keeps the order and 提示数, so the next time two presses do it. The form stays as
  it is.
- Under 詳しい設定 you can fix the seed.
- The tabs in the title row are the labels. A tab lists its videos, and a new video goes under
  the tab that is open. The + after the tabs adds a label: a name, and 普通 (ordinary) or R18.
  The tag icon on a video puts it under another label. A right click on a tab, a long press,
  or Shift+F10 opens its menu: join its videos (動画をつなぐ, a player where they play one
  after the other as they would be joined, and from which they are written to the depot),
  rename it, make it R18 or ordinary, delete it.

A job first shows "prompt を書いています" (the LLM writes, about ten seconds), then
"生成中" with the time so far. With an 8-step H3 model on a 16 GB card, a 5-second video of
864x480 took about three minutes, and a 1-second one about 35 seconds with the model already
loaded. A job that fails says which step failed; 詳しく shows the message of the LLM,
gpu-switch or ComfyUI.

```text
usage: video-desk <DESK.yaml> [--state DIR]
       video-desk --check <DESK.yaml>
```

| Setting | Meaning | Default |
| --- | --- | --- |
| `PORT` | HTTP port | `5018` |
| `LOG_LEVEL` | `off`, `error`, `warn`, `info`, `debug` or `trace` | `info` |
| `--state DIR` | Where the jobs, the pictures given to them and the labels are kept | `$XDG_STATE_HOME/video-desk`, or `~/.local/state/video-desk` |

## The settings file

```yaml
comfyui: http://127.0.0.1:8188       # ComfyUI (or a standard ComfyUI proxy such as comfy-router)
output_dir: ~/ComfyUI/output         # where ComfyUI saves; files absent here are fetched via GET /view
parallel_upscale: false              # optional: run standalone upscales in parallel with generation
manage_models: true                  # optional: call POST /free on model swap (false when a proxy manages it)

gpu:                                 # optional: ask gpu-switch for the GPU before a job
  switch: http://127.0.0.1:5017
  tenant: video                      # the tenant ComfyUI's video work runs as
  stall_seconds: 900                 # optional: how long ComfyUI may not move on with a take
                                     # before it is started anew; 0 never does so

llm:
  url: http://127.0.0.1:8000/v1      # the root of the OpenAI-compatible API
  model: gemma                       # optional: for servers that hold several models

depot: http://127.0.0.1:5015         # optional: depot-server, to pick pictures from and to
                                     # write the joined videos of a label to

model:                               # file names as ComfyUI's loader nodes list them
  text_encoder: qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
  video_vae: minimax_h3_video_vae_fp16.safetensors
  audio_vae: minimax_h3_audio_vae_fp32.safetensors
  unet: your_h3_video_model.safetensors
  steps: 8
  sampler: euler
  scheduler: simple
  volume_db: 0                       # optional: turns the sound up or down, in dB

video:                               # optional; these are the defaults
  megapixels: 0.4                    # the size of a frame; 0.4 is 864x480 in 16:9
  seconds: [1, 3, 5, 8]              # the lengths the page offers (1 to 15)
  default_seconds: 5
  max_refs: 9                        # reference pictures per video (H3 takes up to 9)
```

Unknown keys are refused. The file is read once, at start.

To offer several video models, write them as a list under `model.choices` in place of
`unet`, `steps`, `sampler` and `scheduler`. The text encoder and the two VAEs are shared by
all of them:

```yaml
model:
  text_encoder: qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
  video_vae: minimax_h3_video_vae_fp16.safetensors
  audio_vae: minimax_h3_audio_vae_fp32.safetensors
  choices:
    - name: Fast                     # what the page calls it; the file's name when left out
      unet: your_h3_video_model.safetensors
      steps: 8
      sampler: euler
      scheduler: simple
    - name: Careful
      unet: another_h3_video_model.safetensors
      steps: 20
      sampler: euler
      scheduler: simple
      volume_db: -6                  # optional: its videos sound half as loud
```

The first model of the list is the one the page offers first, and the one an order that
names no model is made with. The names must differ. One file may be listed twice under two
names, to offer it with other steps or another sampler. A file with `unet`, `steps`,
`sampler`, `scheduler` and `volume_db` directly under `model` offers that one model, named
after its file; writing both forms is refused.

`volume_db` turns the sound of a model's videos up or down by that many decibels, a whole
number from -100 to 100: -6 halves it, 6 doubles it. Left out, it is 0, and the sound is left
as the model makes it. Where it is not 0, the sound goes through ComfyUI's
`AudioAdjustVolume` between `VAEDecodeAudio` and `CreateVideo`. Models that differ in their
volume alone are one model to ComfyUI: switching between them loads nothing.

To make stills, name the image models under `image`. Each one brings its own text encoder
and VAE, and its `family` says which of ComfyUI's image nodes it is made for, and with that
how it is sampled:

```yaml
image:
  megapixels: 4                      # optional: how large a still is made (0.25 to 16)
  choices:
    - name: Image                    # what the page calls it; the file's name when left out
      family: minimax-h3-image       # sampled in steps, by a scheduler
      unet: your_h3_image_model.safetensors
      text_encoder: qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
      vae: minimax_h3_image_vae_fp16.safetensors
      steps: 6
      sampler: euler
      scheduler: simple
    - name: Fast image
      family: p-h3-image             # sampled along the sigmas its makers give
      unet: your_p_h3_image_model.safetensors
      text_encoder: its_text_encoder.safetensors
      vae: its_vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.984753, 0.967905, 0.951688, 0.925372, 0.881923, 0.810083, 0.528718, 0.0]
      megapixels: 2                  # optional: a size of its own
    - name: Turbo image
      family: qwen-image-2.1         # sampled along sigmas, or in steps by a scheduler
      unet: your_qwen_image_2.1_turbo_model.safetensors
      text_encoder: qwen3vl_8b_int8_convrot.safetensors
      vae: qwen_image_2.1_vae_bf16.safetensors
      sampler: euler
      sigmas: [1.0, 0.978453, 0.95418, 0.926626, 0.89508, 0.845148, 0.704534, 0.414568, 0.0]
      pixel_head: qwen_image_2.1_pixel_head_v03_bf16.safetensors   # optional
      megapixels: 2
    - name: Careful image
      family: qwen-image-2.1
      unet: your_qwen_image_2.1_model.safetensors
      text_encoder: qwen3vl_8b_int8_convrot.safetensors
      vae: qwen_image_2.1_vae_bf16.safetensors
      sampler: euler
      steps: 35                      # in the place of sigmas
      scheduler: simple
      cfg: 5                         # optional: the guidance; 1 when left out
      loras:                         # optional: applied to the model in this order
        - file: your_lora.safetensors
          strength: 0.8              # optional: 1 when left out
```

A `minimax-h3-image` model needs `steps` and `scheduler`, a `p-h3-image` model its `sigmas`,
each smaller than the one before, down to 0; the keys of the other family are refused.

A `qwen-image-2.1` model is sampled in one of the two ways: write its `sigmas`, or `steps`
and `scheduler`, not both. Three more keys are its own and refused for the other families:

- `cfg`, from 0 to 100. Where it is not 1, the negative prompt is one space and not empty,
  as the makers of such models ask for.
- `pixel_head`, the weights of a pixel head. With it the picture is made from the last
  layer of the model, which is faster than decoding with the VAE and needs less memory;
  without it, and for stills smaller than 1 megapixel ([Limits](#limits)), the VAE decodes.
- `loras`, each a `file` in ComfyUI's `models/loras` and a `strength` from -100 to 100.

Its `megapixels` give the side of a square of that size, rounded down to a multiple of 64
pixels and at most 2048, the largest the model makes: 1 gives 1024, 2 gives 1408, and 4
gives 2048. More than 4 counts as 4.

The names must differ among the image models. Two of them may load one file, for example
with and without a LoRA. Without `image` video-desk makes videos only: the form has no
switch for stills, and an order for one is refused.

To upscale finished videos with ComfyUI's native `SeedVR2` nodes, add an `upscale` block:

```yaml
upscale:
  unet: seedvr2_7b_int8_convrot.safetensors        # used by 2x upscale
  draft_unet: seedvr2_3b_int8_convrot.safetensors  # optional: lighter model for rough -> 1MP finishes
  vae: seedvr2_ema_vae_fp16.safetensors
  multiplier: 2.0                                  # optional: scale factor for 2x upscale (1.0 to 4.0)
  color_correction: wavelet                        # optional: wavelet (default), lab, adain or none
  temporal_overlap: 0                              # optional: kept for config compatibility (0 to 16)
```

Long high-resolution clips are automatically split in pixel space (`ImageFromBatch` + `BatchImagesNode`)
so every segment starts at a clean causal frame 0 without latent-space chunking ghosting and stays
within 16 GB VRAM. When `draft_unet` is left out, rough -> 1MP finishes use `unet`.

To give a model a new name and keep what was made with it, write the names it had before
under `formerly`, beside its `name`, in `model.choices` and in `image.choices` alike:

```yaml
    - name: Careful
      formerly: [Slow, Slow 20]      # optional: the names it had before
      unet: another_h3_video_model.safetensors
```

When video-desk starts, every job and take made with a model of one of those names and of
the same file is written down under the name it has now: its card shows that name and makes
more takes with it, and its takes are listed with that model's. Nothing else of what they
were made with changes. A model of another file stays another model. The log says how many
records of jobs and of takes were renamed, once for each name before. An order or a take
that names a model by a name it had before is made with it, under its name now. A name
before must not be the name of a model of the same kind, nor a name before of another one.
Once the records have their new names, `formerly` may be left out.

## What a job does

1. **Pictures.** Each picture is checked (PNG, JPEG or WebP) and kept with the job under the
   state directory, together with a small copy for the page. A photograph that its EXIF data
   turns is kept as it came, as ComfyUI turns it when it loads it; its size, its small copy
   and the copy the LLM looks at are as it is seen. With a depot in the settings,
   the reference pictures are left there as well
   ([Reference pictures in the depot](#reference-pictures-in-the-depot)).
2. **Prompt.** The LLM gets your words, the length, the shape and the pictures (at most 1024 px
   on the longer side), each announced as the first frame, the last frame or reference picture
   `<Picture N>`. The form has two boxes for the words of a video, and the LLM gets them apart,
   under `Setting:` and `Timeline:`: the setting (the place, how things look, the camera: what
   stays the whole video) goes into the scene, the camera, what stays and the sounds, and never
   becomes a step; the timeline is cut into the steps. Either may be left empty: a video of a
   setting alone is one step that holds the scene for its whole length. The words of the
   setting have to be copied into the LLM's `setting` and those of the timeline into a step or
   the `setting`, or they count as missing (below). The LLM does not write the prompt. It answers with the parts: what each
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
   three times. When words are still missing after that, nothing is made of the answer: the
   takes fail at `llm`, their reason names what is missing ("prompt に入らなかった部分: 「…」"),
   and 作り直す has the prompt written anew. The steps said back are what the page shows
   while the video is made. A job that was ordered with its prompt through the API skips
   this step: the prompt is used as it came, and nothing is added to it
   ([`prompt`](#http-api)).
   The prompt is written as soon as the job is ordered, while the GPU makes other videos: the
   LLM writes one prompt at a time, prioritized by work type (still edits > text-to-still >
   rough videos > production cuts, FIFO within each tier), and a job's prompt is
   written once for all its [takes](#takes-of-a-job).
3. **GPU.** With `gpu` set, gpu-switch is asked for the GPU, with a lease, for each take
   ([Takes of a job](#takes-of-a-job)) once its prompt is written: while the LLM writes, no
   lease is held. While another tenant is in the middle of a job, holds a lease or waits in
   line before the tenant, the page says which one, and the request waits in gpu-switch's line
   until it is granted. Who gets the GPU next is up to gpu-switch. The lease is renewed as
   often as gpu-switch says for as long as the take is under way, so nobody else is handed the
   GPU, and ComfyUI is not stopped, while a long video is made. A gpu-switch older than leases (before
   0.1.4) is asked without one, every three seconds while others are busy. While gpu-switch
   does not answer, because it is stopped or being started anew by an update, the take waits:
   the page says gpu-switch の応答を待っています, and it is asked again every three seconds
   until it answers. An error it answers with, such as a unit that did not start or a tenant
   it does not know, fails the take at `gpu`.
4. **Model.** When ComfyUI holds another video model than the job's, or may do, it is made to
   let go of it first. Where several models are on offer, prompts that others queued in
   ComfyUI are waited for before that (["Choosing the video model"](#choosing-the-video-model)).
5. **Video.** The pictures are uploaded to ComfyUI and a graph is queued, under an id
   video-desk chooses and writes into the job's record first. Without reference
   pictures the first and last pictures go to `MiniMaxH3ImageToVideo`; with them
   `MiniMaxH3ReferenceToVideo` takes the references and the two ends are pinned to frame 0 and
   frame -1 with `MiniMaxH3AddGuide`. The video is saved as `tmp/<job>_00001_.mp4` in
   ComfyUI's output directory, and that of a later take as `tmp/<job>-t<n>_00001_.mp4`.
   Under an R18 label it is saved in `tmp-r18/` instead, and taken out of there as soon as it
   is made ([below](#labels-and-the-r18-zone)). The length goes to the model as a number of
   frames (["How long a video is"](#how-long-a-video-is)).
6. **Done.** Once the take is kept (its record says `done` and its video lies where the record
   says), or once it has failed or was stopped, and what it left in ComfyUI is taken back out
   ([below](#labels-and-the-r18-zone)), gpu-switch is told that its job is done
   (`POST /api/done`). From then on it may hand the GPU to a tenant waiting in line, which stops
   ComfyUI; the next take then waits for the GPU as in step 3, and has ComfyUI started again.
7. **Giving back.** The GPU makes one take at a time per worker lane, of the takes whose job
   has its prompt, ordered by priority (rough/cut refine and upscale finishes > still edits >
   text-to-still > rough video gachas > cut video gachas, FIFO within each tier): a take that
   waits for its prompt lets the ones behind it go first. When nothing is left to make, after
   the last take is done, the GPU is
   given back — unless the tenant owned it before the first job asked, which means someone is
   using ComfyUI by hand. gpu-switch refuses to take it back while the tenant is in the middle
   of a job, as for the seconds after a take is stopped, until ComfyUI has let go of it.
   video-desk then asks again by itself, after two seconds at first and twice as long after
   each refusal, up to once a minute. A take that is ordered meanwhile is made on the GPU
   first, and the GPU is given back when nothing is left to make again. While the queue is
   held, the GPU is given back as soon as the take under way is made
   ([Holding the queue](#holding-the-queue)).

**When ComfyUI gets stuck.** With `gpu` set, a take that holds a lease is watched while
ComfyUI makes it. ComfyUI moves on when the newest line of its log changes
(`GET /internal/logs/raw`): every line it writes and every step of a progress bar does. When
nothing moves for `stall_seconds` (15 minutes by default), counting the time ComfyUI gives no
answer, ComfyUI is taken for stuck: gpu-switch takes the GPU back by force
(`POST /api/release` with `"force": true`), which ends ComfyUI's jobs and stops it; the take
asks for the GPU again, which starts ComfyUI anew, and is sent once more, after what ComfyUI
was saving of it is swept away. The page says ComfyUI を起こし直しています meanwhile, and
送り直して生成中 once the take is sent again. gpu-switch may take the GPU back first, when
ComfyUI gives no answer for its own `hung_seconds` (300 by default): the take is sent again in
the same way. The second time ComfyUI gets stuck with the same take, either way, the take fails
at `comfyui`, and the card's 詳しく says why. While ComfyUI does not answer, a take that holds
a lease is not given up before that; one without a lease, as with a gpu-switch older than
leases, fails after 20 seconds without an answer. A video that takes long but goes on is never
stopped for its length.

Stopping a job takes its prompt out of ComfyUI's queue and interrupts it when it is running.
Deleting a job removes its pictures and its video.

## Takes of a job

A job holds one set of words, pictures and prompt. Each time it is made is a **take**: the
same prompt, the same pictures and the same settings, with a seed of its own, and with the
job's model or another one. A job is ordered with one take, or with one for each model it
names, and `POST /api/jobs/{id}/takes` adds more, to try the same video again, or with other
models, and keep the best one. On the page, 作る on an unchanged form and the icon of a card
add a take, and the card is where a take is adopted, adopted for good, made again, or
deleted. A still of templates has the models of its steps, and its takes no other
([Making a still](#making-a-still)).

- **On the page.** 作る on a form that orders the same with another model, and the icons of
  the card, add takes of other models to the job, one model or every model at once; the card
  lists the takes by model. Double-click the number of a take, or press Enter on it: a take that was
  made is adopted, and the others stay; a take that failed or was stopped is made again: it
  goes back to the end of the queue under its number, with its seed and its model, and its
  mark turns to waiting. No take is added, and the take on show does not change. A take that
  waits, is being made, or is being stopped is left as it is. Right-click a number, hold a finger on it, or press the menu key or Shift+F10, for
  its menu: 採用 ("adopt"); 本採用 ("adopt for good"), which deletes every other take after
  asking once, and has nothing to do for a job of one take; 作り直す ("make again"), which
  does what a double click does to a take that failed or was stopped; and, below a line,
  削除, which deletes that take without asking. Middle-click a number to delete that take at
  once, as 削除 does; the last one goes with its job. Middle-click the row of a job of one
  take, folded or open, to delete the job at once, without the question its trash can asks. A take that
  is being made when it is deleted is dimmed until it has stopped, and goes then; so does a
  job of one take, which is stopped first. A take whose model is no longer in the settings is
  seen, adopted and deleted as any other, but neither the icon that adds a take nor 作り直す
  works on it: they say このモデルは今は選べません ("this model cannot be chosen now").

- **Numbers.** The takes of a job are numbered from 1. A number is given once: a take that
  is deleted leaves a gap.
- **Seeds.** A take is added with the seed it is given (`{"seed": n}`), or a fresh one that
  no other take of the job has.
- **Making a take again.** `POST /api/jobs/{id}/takes/{n}/retake` puts take `n`, one that
  failed or was stopped, back in the queue as it is: its number, its seed and its model stay,
  and it is made after the takes that were waiting already. What the making before left goes:
  why it failed, how long it took, and what ComfyUI saved of it. A job whose prompt the LLM
  did not write has it written again. A take that was made, waits, is being made or is being
  stopped, or one of an R18 label whose leftovers in ComfyUI are not taken out yet, is refused
  with `409` and `not_over`, and nothing changes. No take is added: a take
  of the seed of another is added with `{"seed": n}`.
- **Models.** A take is made with the model of its job, the one the job was ordered with,
  unless it is added with one of its own: `{"model": "<name>"}` names a video model for a
  video and an image model for a still, as `GET /api/info` lists them, and
  `{"models": ["<name>", …]}` adds one take for each, last and in their order, written down
  together: all of them or none. A name that is not on offer adds none and answers `400` with
  `no_such_model`. Either may come with a `seed`, which every take then has. The take keeps
  the model as the settings have it when it is added, its steps and volume among them, and is
  made again with it. An order names several models with `models` (below).
- **One prompt.** The takes of a job share its prompt, whatever their models, so they show
  the same thing made by each. The LLM writes it once, for the model the job was ordered
  with, in that model's tags. A still the LLM is shown pictures for is written once more
  for the first take of a model whose tags are of the other form, by the rules of that form,
  and the takes of that form are made from it; any other take is sent the job's prompt with
  its tags rewritten ([Making a still](#making-a-still)).
- **The prompt.** A take added to a job whose prompt is written is made from it, and the LLM
  is not asked. A take added while the prompt is written waits for it with the others. When
  the LLM does not write it, every take that waited fails at `llm`; a take added after that
  has the LLM asked again.
- **The take in use.** One take is the job's video, which the page marks 採用 ("adopted"):
  the one you chose (`PATCH /api/jobs/{id}` with `chosen`), or while none is chosen, the
  first one that was made (the smallest number among the done takes). It is what an export joins, what the page
  plays one after the other, what `GET /api/jobs/{id}/video` (or `/still`) serves, and what
  `still:<id>` gives the next order. A take made later does not take its place.
- **Stopping and deleting.** A take is stopped and deleted on its own; the others go on, and
  the job's pictures stay. A chosen take that is deleted is no longer chosen. Deleting the
  last take deletes the job, with its pictures. Stopping or deleting the job does so to all
  its takes. A take under way (`waiting` or `generating`) is stopped first, shows `stopping`
  and `discard`, and goes as soon as it ends, however it ends; every other take goes at once.
  A take added in the meantime stays, and so does its job.
- **Settling on a take.** `POST /api/jobs/{id}/takes/{n}/settle` makes take `n`, one that was
  made, the job's video for good: it is chosen, and every other take is deleted as above.
  Choosing with `PATCH` keeps the other takes.
- **Files.** The first take's files are named after the job, as before there were takes; take
  `n` from 2 on after `<job>-t<n>` in ComfyUI's output directory, and `video-<n>.mp4` (or
  `still-<n>.png`) when it lies with the job.

## When video-desk stops

video-desk can be stopped at any moment, by `systemctl restart`, an update, `kill -9` or a
crash, and started again: its jobs go on from where they were, none is lost and none is made
twice. ComfyUI goes on with what it was given in the meantime. Where a job and each of its
takes had come to is in its record (`jobs/<job>/job.json` in the state directory), which is
written whole or not at all. A take that was added, chosen or deleted, and a take that was
settled on, is in the record before the request is answered; a deleted job's record is gone
by then.

| When it stopped, a take was | When it starts again |
| --- | --- |
| `queued` | It stays in the queue, in its place. |
| `writing` | The LLM is asked again, once for all the takes of the job that wait for the prompt. A prompt that was written already is used. |
| `waiting` | The GPU is asked for again. |
| `generating` | ComfyUI is asked about its prompt (below). A still of templates whose steps have more than one model goes on with the part it was making: the parts made before are not made again. |
| being stopped | It ends as `cancelled`, and is taken out of ComfyUI's queue. |
| being stopped to be deleted | It ends as one being stopped does, without being made again, and goes; so does its job when no other take is left. |

The take that was under way goes on first, then the queue in its order.

The records of the versions before there were takes, one making to a job, are read as jobs
with one take, numbered 1: what it made, where it stood, why it failed and its place under
its label stay as they were. A record is written in the form with takes when the job
changes; one that does not change stays as it was written.

The id a take is queued in ComfyUI under (`prompt_id`) is written into its record before the
graph is sent, so the take is found by it even when video-desk stopped in the very moment it
was sent. For a take that was generating:

| ComfyUI says | What happens |
| --- | --- |
| Its history holds the video | The video is taken in; the job is done. |
| Its history holds a failure | The job fails, with ComfyUI's reason. |
| It runs or queues the prompt | It is waited for, and not sent again. |
| It knows nothing of the prompt, because it was started anew | A finished file ComfyUI saved for the job in its output directory is taken in. Without one, the same graph, with the same seed, is queued once more under the same id, after the GPU is asked for as for a new job. A job ComfyUI loses a second time fails, unless gpu-switch had handed the GPU to another tenant in between, which stopped ComfyUI. |
| Nothing, because it does not run | The GPU is asked for, as for a new job: gpu-switch starts ComfyUI when it hands the GPU over. |

ComfyUI is taken to know nothing of a prompt when neither its history nor its queue shows it
three times in a row, a second apart. This is watched while video-desk runs, too: a ComfyUI
that is started anew under a job is noticed in the same way.

Besides the jobs:

- **The GPU.** While video-desk has a GPU to give back, `gpu.json` in the state directory
  says so, with the tenant that had it before. A video-desk that starts again gives it back
  when its queue is empty. A GPU that was the tenant's before the first job asked for it is
  not given back, as always.
- **The lease.** gpu-switch keeps the lease of the take that was under way, for as long as it
  lasts without being renewed. A take that was generating asks for it again before ComfyUI is
  asked about its prompt: it is still held, or held anew, or the take waits in line while
  another tenant has the GPU, which stopped ComfyUI and the take is made again once the GPU
  is back. While gpu-switch does not answer, ComfyUI is followed without it. Its job is said
  to be done once it is kept, as always.
- **Exports.** What an export was begun with is kept beside the file it joins into, while it
  is under way: the label, its jobs in their order, and the time the file is named after
  (`exports/<label>.json`, or `r18/exports/<label>.json` for an R18 label). An
  export that was under way is begun anew, and its file is sent under the same name: the
  depot replaces it, and holds it once.
- **Reference pictures.** The reference pictures of a job that are still to be left in the
  depot are listed in its record (`filing`), and the rest of them are sent when video-desk
  starts again ([Reference pictures in the depot](#reference-pictures-in-the-depot)).
- **The depot's labels.** A label that is made R18 notes in `labels.json`, in the same write
  that makes it R18, that the depot's label of its name is still to be made R18
  (`depot_mark`), and a label that is renamed, that the depot's label of the old name is still
  to be renamed (`depot_rename`). The note is taken off once the depot has done it, and a
  video-desk that starts again with the note there asks the depot again
  ([Labels and the R18 zone](#labels-and-the-r18-zone)).
- **R18 labels.** A job of an R18 label notes on its record that what it left in ComfyUI is
  still to be taken back ([below](#labels-and-the-r18-zone)), until that is done. What was
  left half-done, or did not reach ComfyUI, is finished when video-desk starts again, once
  the job it goes on with has ended: until then ComfyUI may still load a picture the two
  jobs share.
- **Deleted takes and jobs.** Before a job is written down without the takes that were
  deleted, or is removed, the takes are noted under `left/` in the state directory, and the
  note goes once what ComfyUI saved for them is removed from its output directory. A start
  that finds a note removes those files for the takes that are no longer there, so a stop in
  between leaves no file that depot-server would go on listing. (Under an R18 label,
  `r18/owed/` does this, [below](#labels-and-the-r18-zone).)

## Holding the queue

A program that needs the GPU of the same machine for a while, such as a renderer or a test
that loads a model of its own, can hold the queue. While it is held, video-desk makes the take
it is making to its end, tells gpu-switch that it is done, begins no other, and gives back the
GPU it borrowed for it, also while the LLM still writes a prompt. Orders are taken, and their prompts are written, as
always; their takes wait in the queue. Once nobody holds the queue, the takes that waited are
made in the order they were asked for.

On the page, the pause button left of the menu holds the queue until you let it go. While the
queue is held, the button turns into 再開, and a line under the header says who holds it, what
for and when it goes on by itself, and, while a video is being made, that it is made to its
end. The 再開 of that line lets every hold go at once. The line shows under every tab.

A program holds the queue under a name of its own (`by`) and says what for (`reason`, which
the page shows), then waits until the GPU is free:

```sh
curl -s -X PUT localhost:5018/api/hold -H 'Content-Type: application/json' \
  -d '{"by": "three-live", "reason": "書き出し", "minutes": 30}'
curl -s 'localhost:5018/api/hold?wait=600'
# answers {"held":true,"holds":[{"by":"three-live","reason":"書き出し","since_unix":1795709384,
#   "until_unix":1795711184}],"making":0,"queued":2,"idle":true}
curl -s -X DELETE 'localhost:5018/api/hold?by=three-live'
```

- **Idle.** `idle` is `true` once no take is being made and video-desk has given back the GPU
  it borrowed. `?wait=<seconds>` (at most 600) answers as soon as it is, or when the seconds
  have gone by: ask again while it is `false`. Begin the work on the GPU once it is `true`.
- **Until when.** `minutes` is a whole number from 1 to 240, 30 when it is left out, or `null`
  for a hold that lasts until it is let go, as the page's does. A hold runs out by itself at
  its time, so a program that forgets to let go holds the queue no longer than it said. For
  longer work, hold the queue again before the time comes.
- **Several at once.** Any number of names can hold the queue; it goes on once the last of
  them lets go. Holding it again under the same name takes the place of that name's hold
  (for a later time, or another reason) and keeps the time it began. `DELETE` with `by` lets
  go of that name's hold alone, and without `by` of every hold. Letting go of a name that
  holds nothing answers how the queue stands.
- **What the answer tells.** Each hold has `by`, `reason`, `since_unix` and `until_unix`
  (`null` for one that lasts until it is let go). `making` is the number of takes being made
  (0 or 1), and `queued` the number of takes that wait, of every label, also while their
  prompt is written. The answer names no job: no id, words or label of one.
- **Across a restart.** The holds are written to `hold.json` in the state directory before the
  request is answered. A video-desk that is started again, after an update or a crash, holds
  the queue as it was, finishes the take it was making, and takes out a hold whose time came
  while it was stopped. The log names who put, renewed, let go of or ran out of a hold, and
  leaves the reason out.

### MCP tools for agents

The same holds are offered as MCP tools over streamable HTTP at `/mcp`, for an AI agent that
is about to use the GPU itself. Register the desk as an HTTP MCP server in the agent; with
Claude Code, for example:

```sh
claude mcp add --transport http video-desk http://localhost:5018/mcp
```

| Tool | Arguments | What it does |
| --- | --- | --- |
| `queue_status` | `wait_seconds`: 0 when left out, at most 600 | Answers as `GET /api/hold` does; with `wait_seconds`, once the desk is idle or when the seconds have gone by |
| `queue_hold` | `by`, `reason`; `minutes`: 1 to 240, 30 when left out; `wait_seconds` as above | Holds the queue under `by`, as `PUT /api/hold` does, then answers as `queue_status` |
| `queue_resume` | `by` | Lets go of the hold of `by` alone, as `DELETE /api/hold?by=` does |

An agent takes the same steps as the program above, with the tools: `queue_hold` with
`wait_seconds` before its own work on the GPU, `queue_status` with `wait_seconds` while `idle`
is `false`, `queue_hold` again under the same `by` when the work takes longer, and
`queue_resume` when it is done.

Unlike the HTTP API, the tools refuse a hold without an end (`"minutes": null`), so a hold an
agent forgets runs out at its time; people can let every hold go from the page at any time. A
call that cannot be done (an empty `by` or `reason`, `minutes` out of range, an unknown
argument) comes back as a tool error that says why, and changes nothing.

The endpoint keeps no sessions: every request is answered on its own, whatever session id it
carries. An agent that is connected goes on calling the tools after the desk is restarted or
updated, without connecting again. It offers no event stream (`GET /mcp` answers 405).

## Making a still

Where the settings name image models, the form begins with a choice: 動画 or 静止画. For a
still it takes your words row by row, one picture to change (元画像) and reference pictures
(設定画) for each row, and has no length.

元画像 and the 開始画 of a video are one picture: switch between 動画 and 静止画 and it is
there under the other name. 終了画 is a video's alone: a still is ordered without it, and it
is still there when you switch back to 動画. The words and the reference pictures of a
video are those of the first row of a still; the rows after it wait while the form orders a
video.

- **With a picture to change**, the still is that picture with your changes made to it. It
  keeps the shape of the picture and is made at the size of the model (`megapixels`): the
  picture is brought to that size first, because the image models are weak at the size of a
  frame of a video.
- **Without one**, the still is made from your words alone, in the shape you choose (向き).

The prompt counts the pictures: the one to change is the first, the reference pictures
follow, eight pictures at most. In your words you can call a picture by the name of its
place on the form (元画像, 設定画 1, 設定画 2, …, or 設定画 when there is one) or count
them as you like ("2 枚目の絵の帽子"). In the prompt each picture has a tag, and the
families of models read two forms of it:

| Family | The picture to change | The reference pictures |
| --- | --- | --- |
| `minimax-h3-image`, `p-h3-image` | `<Picture 1>` | `<Picture 2>`, `<Picture 3>`, … |
| `qwen-image-2.1` | `<image1>` | `<image2>`, `<image3>`, … |

A `qwen-image-2.1` order with a single picture has no tag in its prompt: the picture is
"the image" there, as the makers of the model write such an edit.

The LLM is told the name each picture has on the form, so 設定画 1 is `<Picture 2>` (or
`<image2>`) when there is a picture to change, and your words are said back to you by the
same names. It writes the tags in the form of the model the order names. A prompt you write or
change yourself may use either form: when a still is sent to ComfyUI, tags of the other
form are rewritten into the form its model reads, so a prompt that was written for one
model can be made with another. The job shows the prompt in the form of the model it was
ordered with, as that model was sent it; a take of another model is sent it in the form of
that model. Where the LLM writes the prompt from pictures, a take of a model of the other
form is sent one written for that form, and the job shows the prompt of the take on show. The prompt of a video is not touched: a video counts its pictures in another
way.

**From a video.** With the form on 静止画, the scissors under a finished video put a frame
into 元画像; write what to change and press 作る.

**The card of a still**, opened, shows the picture. A click opens it at its full size in a window
of its own, and the arrow down saves it as a PNG. The bent arrow offers the same slots as the
scissors: 元画像 (change it once more) or 設定画 on 静止画; 開始画, 終了画 or 設定画 on 動画.
The other icons are those of a video: move it to another label, add a take, put it back
into the form, delete it.

**Changing a still once more.** Several changes can be asked for in one order
("帽子を設定画 1 に合わせて、設定画 2 のマフラーを首に巻いて、顔のアップにして"). To change a
finished still again there are two ways:

- Put the job back into the form, add to your words and make it: the still is made anew
  from the first picture, with every change.
- Send the still to 元画像 with the bent arrow and write only the next change: the model
  draws that still once more, and each such round loses some of its detail.

**In steps.** An image model often does only some of several changes asked for at once. A
still can then be ordered in steps, up to eight: each step is one thing to do, with
reference pictures of its own, and is made from the picture the step before it made. On the
form each step is a row: write one thing in it, and add its 設定画 with the picture button
on its right (or drop pictures onto the row). Once the last row says something, an empty
row grows under it for the next step; a row with neither words nor pictures is left out.
Drag a row by its grip, or press the arrow keys on the grip, to put it before or after
another: its pictures go with it. The
first step works on 元画像, or makes the still from words when there is none; the last
step's picture is the still. It is one order and one job: every take goes through all the
steps, in one graph, and keeps the picture each step before the last made, which the job
shows with the take: the card of such a still lists its steps, and its details show each
step's prompt and the pictures the take on show made on the way, each opening at its full
size in a window of its own.

The LLM writes the prompt of every step when the order comes, before any picture is made.
A step after the first is written from its own words and reference pictures: the LLM is
told there is a picture to change, the one the steps before make, and is not shown it.
Shown 元画像 in its place, it wrote what is to stay as 元画像 has it, and so undid the steps
before ("keep the red ball" after the ball was made blue). A step counts its pictures as an
order of one step does: the picture it changes is the first, its own reference pictures
follow, and each step takes eight pictures at most.

In the graph the models are loaded once. Each step after the first takes the picture the
one before it decoded, at the size it has, and each step is sampled from a noise of its own:
the first with the seed of the take, each after it with one more (the same noise again and
again grows grain and blotches). Where a pixel head makes the pictures, the next step takes
what the VAE decodes of the one before, while the pixel head's picture is the one saved: read
back by the VAE, a pixel head's picture loses its fine lines and letters faster. Each step
saves its picture
as `tmp/<job>_step<k>_00001_.png` beside the still (in `tmp-r18/` under an R18 label, where
they go into the zone with the still), and they go with their take.

**Templates.** A still that came out well can be kept as a template (調整テンプレート) of its
label, to make the same change again from another picture. On the card of a still of one
step that changes a picture, 調整テンプレートとして保存 (the bookmark right of 保存する) opens
a window once the take on show is made: it keeps a name (the head of your words at first),
the image model of the take on show, the prompt that model was sent, as it was sent, and the
job's reference pictures, numbered as the prompt calls them (元画像 is 1). The name, the
model and the prompt can be changed there before 保存. A template's prompt is what the image
model is sent as it is: no LLM writes it again. 調整テンプレート in the menu of the header
opens the window that tidies the templates of the open tab's label: rename one, give it
another model or prompt, move it up or down, or delete it (asked to make sure: its prompt
and pictures cannot be made again). Its reference pictures are shown with the numbers the
prompt calls them by: add more (from the picture window, a file, a drop or a paste, up to
`max_still_pictures` with the picture it changes), take one out with its ×, or drag one, or
move it with the left and right arrow keys, to another place. The prompt is not rewritten
when the numbers move: what calls a picture by its old number is yours to change. Under an
ordinary label, a picture of the R18 zone is refused as it is in an order. A template whose
model the settings no longer offer is kept, and says so. Each label keeps its own, and an
R18 label's are listed under its tab alone.

On the first start of this version, nothing is moved or rewritten: the phrases (頻出命令)
an earlier version kept are read where they lie, as templates, each with its words as its
prompt, no pictures, and no model of its own, which makes it with the image model offered
first until one is chosen; a phrase without a name is named by the head of its words. An
earlier version reads the templates as phrases of their names and prompts, and writing them
there leaves out their models and pictures.

**A still of templates.** An order can name templates of its label in place of words
(`templates`, repeated, in the order of the steps) with a picture to change and how many
takes (`takes`, 1 to 8): it is a still of one step for each template, the template's name
as its words, its prompt as it is sent, its reference pictures and its model. No LLM writes
or reads anything for it. What the templates are when it is ordered is the job's: changing or
deleting them afterwards changes nothing of it. Steps of one model are made in one graph;
where the next step has another model, the picture the steps before made is changed in a
graph of its own, after ComfyUI has let go of the model before. A take is made from its
first step to its last before the next take begins, and asks for the GPU once. 作る again
adds a take of the same steps and models; another model is not taken for it. An earlier
version reads such a job as a still whose prompts came with the order, and makes what it is
left with, or is asked to make again, with the first step's model in every step.

Each label keeps one flow of templates, the ones to order in their order and how many takes,
in the file of its templates (`GET`/`PUT /api/labels/{id}/flow`). A template that is deleted
leaves the flow. An earlier version keeps the templates and leaves out the flow when it
writes them.

On the page, 後処理 on an open video orders such a still of the frame the player stands on
(its last frame once it has played to its end, or the last frame of the take on show while
the last frames are laid side by side). Its window chooses the templates of the label, each
named with its model, and how many takes, and keeps them as the label's flow as they are
changed; 調整テンプレートを整理 opens the window that tidies the templates. The card of such
a still names the model of each step under 詳しく; 別のモデルで作る and 直して作る do not take
it, and 同じ内容でもう一度作る adds a take of the same steps and models.

**The prompt.** As for a video, the LLM does not write the prompt but answers with its
parts, each with the words of yours it carries, and words it copied nowhere are named to it;
an answer still missing words after three tries fails the take. A still has no timeline and
no line about music; its prompt is one paragraph:

- When pictures come with the order, each thing you ask for becomes an instruction
  ("Change the fur of the cat in `<Picture 1>` to white.") followed by a sentence on how
  what is changed or added looks, and the paragraph ends with what stays as it is. That
  last sentence never keeps what an instruction changes: after "顔のアップにして" it keeps
  the person, their face and their clothes, not the room that no longer fits into the frame,
  and after a new background it keeps neither the old place nor its light.
- For a `qwen-image-2.1` model with pictures, the paragraph follows the rules the makers of
  the model give their own rewriter of edit prompts
  ([Qwen-Image 2.1](https://github.com/QwenLM/Qwen-Image-2.1), `prompt_rewrite/`). Each
  instruction leads with what is done. A thing taken from a reference picture is pointed at
  by its tag and not described ("Wrap the scarf from `<image3>` around the neck of the boy
  in `<image1>`."): words about how it looks lead the model to draw it anew. A remark such as
  "帽子が設定画 1 と違う" becomes the order to put it right. A thing removed is followed by how
  its place looks once it is gone, with what goes together with it ("The vase is gone with
  its flowers and its shadow, and the bare shelf and the wall behind it continue where it
  stood."): told only "Remove the window.", the model left the sky seen through it on the
  wall. The last sentence keeps, in one sentence, what no instruction touches.
- From words alone, each thing you say becomes a sentence that describes it, and nothing is
  added but a last sentence on the medium when you name none.

When pictures come with the order, the LLM then reads the prompt once more against your
words, sentence by sentence and with each picture called by the name you call it. Three
kinds of fault are acted on:

- the last sentence keeps what your words change (the old light after "背景を設定画にすりかえて");
- an instruction does not point at the 設定画 your words name (`<Picture 3>` where you wrote
  設定画3, which is `<Picture 4>`);
- a part of your words stands in no instruction, or an instruction carries nothing you
  asked for.

On a fault, the LLM writes its answer once more, told where, with a seed of its own, and the
answer is read again; up to three readings in all. A prompt with a fault still found after
the third is not made: the takes fail at `llm`, with where it differs as their reason
("prompt が指示と食い違う所: 「…」"), and 作り直す has the prompt written anew. An answer
written again that leaves words out after its three tries fails the takes the same way, with
both reasons on a line each.
This costs one more request to the LLM, and two more for each fault. When the first reading
does not come (no answer, an error, or a reply that is no reading), the prompt is used as it
was written; when that of an answer written again does not come, the fault found before
stands and the takes fail. A prompt you bring yourself is used as it is.

These two forms were chosen by making the same orders in several forms with the
`minimax-h3-image` and the `p-h3-image` model. Told without how the change looks, an image model added three halves of an egg
for "two eggs"; told as a narration of the finished picture, both dropped things that were
to stay. From words alone it was the other way round: with details the LLM added, a
watercolour came out as a photograph and three apples as two.

**The graph.** The pictures are uploaded and one of three graphs is queued, by the family of
the model. For `minimax-h3-image`: `MiniMaxH3ImageConditioning`, sampled by `KSampler` at
CFG 1 with the model's steps and scheduler; the picture to change is scaled to the size of
the model and every picture onto a grid of 32 pixels. For `p-h3-image`:
`PH3ImageConditioning` with `MiniMaxH3SigmaShift` at 1.0/1.0, sampled along the model's
sigmas (`ManualSigmas`, `SamplerCustomAdvanced`); the picture to change is scaled to the
size of the model, and that size is named to the node, which then takes in the reference
pictures at no more than it. Without a picture to change, `ResolutionSelector` gives the size for
the shape.

For `qwen-image-2.1`: `UNETLoader`, the model's LoRAs (`LoraLoaderModelOnly`) and
`QwenImage21Cache`, then `TextEncodeQwenImage21` with the prompt, the pictures as they are
and the side of the still (`resolution`): the node brings every picture to that size and
onto a grid of 32 pixels, and says how large the still of a picture to change is. Without
a picture to change, `EmptyLatentImage` has the size of the shape, counted as the node
counts it. The model is sampled by `SamplerCustomAdvanced` with `CFGGuider`, along its
sigmas (`ManualSigmas`) or in its steps (`BasicScheduler`). With a `pixel_head`,
`QwenImage21PixelHeadTap` stands before the sampler and `QwenImage21PixelDecode` makes the
picture; without one `VAEDecode` does, and `SplitImageWithAlpha` takes away the alpha
channel the VAE of this family adds. Either way the still is an opaque PNG.

The still is saved as `tmp/<job>_00001_.png` in ComfyUI's output
directory, beside the videos, and under an R18 label in `tmp-r18/`, where it is taken out
of as a video is ([below](#labels-and-the-r18-zone)).

On the machine this was measured on (an RTX 5060 Ti with 16 GB, 62 GB of memory, no swap),
at 2 megapixels and from a frame of a video: a `p-h3-image` model changes a picture in 22
to 23 seconds, 40 with one reference picture, and makes one from words in 9 to 10; a
`minimax-h3-image` model takes 32, 49 and 10. The first still after another model adds the
loading of its own, about 10 seconds. At 4 megapixels a change takes about twice as long
(46 and 49 seconds). ComfyUI grew to 27 GB with the `p-h3-image` model, which brings a small
text encoder, and to 35 GB with the `minimax-h3-image` model, which was run with the large
text encoder of the video model. Between a video model and an image model ComfyUI let go in
2.8 to 3.2 seconds, and never held two models.

On the same machine a quantized `qwen-image-2.1` model that is sampled along eight sigmas
changes a frame of a video in 35 to 37 seconds at 2 megapixels (1888 by 1056), 53 with one
reference picture, and makes a still from words in 21 to 22 seconds, or in 14 at 1
megapixel (the text encoder runs again for each new prompt). A model of the family that is
sampled in 8 steps with a LoRA makes a still of 1 megapixel from words in 7 seconds, one in
35 steps at a guidance of 5 in 44. Decoded by the pixel head or by the VAE, the still is
the same picture. ComfyUI grew to 18 to 20 GB, and 17 GB of memory stayed free. The same
file without a LoRA, with one, and without it again made the first picture again, pixel
for pixel, and was not loaded a second time.

A still is a job like a video: it waits in the same queue, asks for the GPU as the same
tenant, lies under a label and has a place in the label's order. It is no part of the
video joined from the label, and the player on the page passes it by.

## Choosing the video model

With more than one model under `model.choices`, the form has a select, モデル, and every job
is made with the model that was chosen for it. When the page is opened the select is on the
first model of the list, whichever model ComfyUI was sent last. From then on it stays as you
set it, under every tab. A job says what it is made with under 詳しく: the name of the
model, its steps, sampler and scheduler, and its volume where it is not 0 (音量 -6 dB), as
the settings had them when that take was added. A job holds takes of any of the models: 作る
on the same form with another model chosen, and the card's menu of models, add a take of it
([Takes of a job](#takes-of-a-job)), made with the model as the settings have it then. The
icon that adds a take uses the model of the take on show; it is dimmed for a model that is no
longer in the settings, which is told apart by its name and its file. Putting a job back into
the form sets the select to the model of the take it shows, or leaves the select as it is
when that model is gone. With a single model there is no select, and no menu of models.

ComfyUI keeps a video model in memory once it has loaded it, and does not let go of it when
a job asks for another one. Two of them need more memory than a machine that fits one has:
on the machine this was measured on (62 GB, no swap), ComfyUI grew to 36 GB with one 22 GB
model. So where several models are on offer, video-desk keeps track of the file ComfyUI
holds and, before it queues a job, decides:

| What video-desk knows | What it does |
| --- | --- |
| The last job it sent ComfyUI was made with this model, and nothing of others has run since | Nothing |
| gpu-switch says that it has just handed the GPU to the tenant (`changed`), so ComfyUI was started or emptied | Nothing |
| The last job it sent ComfyUI was made with another model | Has ComfyUI let go (below) |
| Nothing: the tenant had the GPU already when it was granted, and video-desk has just started or has given the GPU back since (gpu-switch 0.1.9 and later keep the tenant the owner then, with ComfyUI and its model, until another tenant asks: that is known); or ComfyUI has run a prompt of others since the last job | The same, in case it is another model |

Prompts reach ComfyUI by other means as well: from its own page, from a script that runs as
the same tenant, or from a second video-desk. Each is made with the model its graph names.
So before it queues a job, video-desk asks ComfyUI for the newest entry of its history
(`GET /history?max_items=1`) and for its queue (`GET /queue`), and uses their prompt ids
alone: the entries hold what people wrote, and nothing of them is kept or logged. A prompt is
video-desk's own when the record of one of its takes names it, or when video-desk queued it
last.

- **Prompts of others in the queue** are waited for, because ComfyUI would make each with its
  model between letting go and the job. The job stays `waiting` with
  `waiting_for: ["ComfyUI"]`, the page says ComfyUI の仕事が終わるのを待っています, and
  ComfyUI is asked again every second. Once they are gone, the model is not known.
- **The newest entry of the history** tells whether others have used ComfyUI since
  video-desk last looked. Each prompt enters the history when it ends, on top of the others.
  While nobody else has used ComfyUI, the newest entry is one of video-desk's own, or the one
  it saw before its last job, when that job is still queued or video-desk took its entry out
  again (as under an R18 label). Anything else, such as another prompt on top, a history
  emptied after video-desk's job had ended there, or no answer, leaves the model not known.

Once ComfyUI has let go, it is looked at again in the same way, for prompts that came in
meanwhile. The takes of a job, and jobs that follow each other with one model, are made
without letting go in between. Two desks that share one ComfyUI take each other's prompts for
others' ([Limits](#limits) names the case they miss).

To have ComfyUI let go, video-desk sends `POST /free` with `unload_models` and `free_memory`
and watches the memory ComfyUI reports as free in `GET /system_stats` (`vram_free` of the
cards plus `ram_free` of the machine) every half second. ComfyUI answers before it lets go,
and its worker may not have heard at all: it reads such requests once after each prompt and
then sleeps until it is woken, so a request that arrives in between is acted on only after
the next prompt was taken, with its model beside the old one. For this reason the request is
repeated while no memory has come back, which wakes a worker that sleeps, and the job is
queued once the free memory has grown and then not grown for two readings in a row (growth
of less than 512 MiB does not count). When nothing comes back, the wait ends after two
readings where no model is known to be there, and after ten where one is; it never lasts
more than 30 seconds. That is a second with nothing to let go of, and was about three
seconds (2.6 to 3.3) with a 22 GB model, whose memory was back after 1.7.

A job that swaps models shows モデルを入れ替えています while ComfyUI lets go, and then
生成中 with "モデルの読み込みを含む" in place of the usual time: the new model is loaded as
part of generating. Jobs and takes with different models in the queue are made in the order
they were asked for, each swap as above: they are not gathered by model.

Image models are part of this. For a still the select lists the image models, and is on
the first of them. A video model makes way for an image model, an image
model for a video model, and one image model for another, in the way described above: the
models are told apart by their files. Where the settings name one video model and no image
model, video-desk never asks ComfyUI to let go of anything.

## How long a video is

The videos have 24 frames a second, and H3 makes them in lengths of 17k + 5 frames (22, 39,
56, 73, ...). A length in seconds becomes the shortest of these that covers it, so most
videos last a little longer than the number on the button.

| 長さ | Frames | Lasts |
| --- | --- | --- |
| 1 秒 | 22 | 0.92 s |
| 3 秒 | 73 | 3.04 s |
| 5 秒 | 124 | 5.17 s |
| 8 秒 | 192 | 8.00 s |

One second is the exception. Covering it would take 39 frames, 1.6 seconds, more than half
again as long as asked; it is made of 22 frames instead and ends 0.08 seconds early. Every
other length from 2 to 15 seconds is covered.

Ask a video of 1 秒 for one small motion, or for none ("そのまま動かない"). With Gemma 4 as
the LLM, an instruction of four to nine steps came back as a single line of the timeline,
from 0s to 1s, that names them all. ["Limits"](#limits) says what was tried.

A settings file that names its own `video.seconds` offers 1 秒 once `1` is added to that
list and the server is started again.

## Labels and the R18 zone

Every job is under one label. One label is always there: its id is `default`, the page calls
it 未分類 until you rename it, and a job that names no label goes under it, as do the jobs
made before there were labels. It cannot be deleted and cannot be R18.

A label marked R18 is a zone, for videos that must not turn up among the others:

- **Its jobs are answered only to a request that names the label.** `GET /api/jobs?label=<id>`
  lists them; `GET /api/jobs` without a label leaves them out. On the page they show under
  their tab and under no other.
- `GET /api/labels` does list the R18 labels, with their names and `"r18": true`, so that a
  program can tell which labels to leave alone without looking inside.
- Their templates lie in the zone, in `r18/phrases/<label>.json`, with their pictures in
  `r18/phrases/<label>/<template>/`; those of the other labels are in `phrases/`. They move
  with the label when it is made R18 or ordinary, as its jobs do, and go when it is deleted.
  A label that is renamed keeps them.
- Their files lie apart, under `r18/` in the state directory: `r18/jobs/<job>/` holds the
  job's record, its pictures and what its takes made (`video.mp4`, `video-2.mp4`, …, or
  `still.png`, `still-2.png`, … for a still). The
  jobs of the other labels are in `jobs/<job>/`, and their videos and stills stay in
  ComfyUI's output directory.
- While a take is made, ComfyUI saves what it makes in its output directory: in `tmp-r18/`
  for a job under an R18 label, in `tmp/` for the others (the label the job is under when
  the take is sent to ComfyUI decides). A depot-server that watches ComfyUI's output can
  keep them apart: started with `--label tmp=<source>/tmp --zone tmp-r18=<source>/tmp-r18`
  (0.1.2 or later), it puts what shows up in `tmp-r18/` under an R18 label from the start,
  so that it is never listed among the other items, and what shows up in `tmp/` under the
  label `tmp`. video-desk does not make or name these labels of the depot.
- What video-desk put into ComfyUI for them is taken back when a take ends, whether it was
  made, failed or was stopped, and finished when video-desk starts again after it stopped on
  the way. The video is moved out of the output directory, where tools
  such as depot-server would list it, and the take's entry is taken out of ComfyUI's history.
  The pictures uploaded for the job are written over with an empty picture, because ComfyUI
  has no way to delete them, once none of the job's takes is left to make: the takes that
  wait use the same pictures. A job or a take that is deleted before this is done leaves what
  it still owes under `r18/owed/` in the state directory (prompt ids, file names and the
  names of its uploaded pictures, nothing of what it shows), and it is done in the same way.
  ["Limits"](#limits) says what this does not reach.
- On the page, what you write into the form under an R18 tab stays with the R18 tabs: under
  the other tabs the form holds what you wrote there. A job or a
  still sent to the form goes into the form of the tab it was sent from, also when another
  tab is opened before its pictures arrive.
- The reference pictures of its jobs go into the depot's zone, under `r18/refs/`
  ([below](#reference-pictures-in-the-depot)). The window of a 設定画 under an ordinary tab
  does not offer the R18 labels.
- **Its pictures go into orders under R18 labels only.** An order under an ordinary label, or
  under none, that names a picture of one of its jobs (`job:`, `still:`) or an item
  video-desk put into the depot's zone (`depot:video-desk/r18/…`, also as the item a file
  came from, `ref_depot` and the like) is refused with `400` and `label_zoned`. A picture of a job that came from that item counts as well, also
  after the job is taken out of the R18 label. Nothing more of the picture is looked at: the
  answer is the same whether the picture is there or not. So is an item outside `r18/` that
  carries an R18 label in the depot, of another source or one video-desk wrote before its
  label was made R18: the order asks the depot for the item and its labels first, before the
  picture, and a depot that does not answer has the order refused with `502` and
  `depot_unavailable`. Pictures are used as before within
  the zone, among the other labels, and from those into the zone.
- The log names a job of an R18 label by its id and does not say why it failed. The reason
  is on the job.

Putting a job under an R18 label, or marking its label R18, moves its files and its video
into the zone at once, and what the job left in ComfyUI is taken back as above. Taking it
out again moves the files back; the video then stays with the job (`jobs/<job>/video.mp4`)
and is not put back into ComfyUI's output directory. A job that is found in the zone
without an R18 label when video-desk starts, as after a power cut in the middle of a move,
is kept in the zone, under an R18 label made for such jobs.
A label is deleted only when no job is under it, so the jobs of an R18 label never spill
into the default label.

With `depot` in the settings, **marking a label R18 has the depot follow**: what was written
from the label and the reference pictures left under it lie under the depot's label of the
same name, and the depot is asked to make that label R18 too (`PUT /api/labels/{name}` with
`{"r18": true}`). That takes in everything under the depot's label, whatever put it there
(["Limits"](#limits)). A depot that has no label of that name, or has made it R18 already,
is asked nothing more, and no label is made there.

- Until the depot has done it, the label names the depot's label in `depot_mark`. A depot
  that does not answer or refuses leaves the label R18 all the same: its tab carries a
  warning sign, a line above the tab's jobs says so, and 詳しく there has the reason. The depot
  is asked again by itself, two seconds later, then twice as long after each failure, up to
  once a minute, and right away when a label is changed.
- Making the label ordinary again asks nothing of the depot, and what the label still owed
  it is dropped. The depot's label stays R18: make it ordinary in the depot, on the page
  that ラベル in the depot's menu opens.

**The zone is not access control.** There is no authentication, and a request that names an
R18 label, or a job in it by its id, is answered. The zone keeps people and programs from
coming across those videos by accident; it does not stop anyone who asks for them.

### For AI agents

- Do not name an R18 label in a request: not to list, read, order, move, delete, put in
  order or write to the depot.
  Read `GET /api/labels` first and leave every label with `"r18": true` alone.
  `GET /api/jobs` without a label is the list that is yours to read.
- Do not read, write or list files under `r18/` in the state directory.
- Do not read the templates of an R18 label (`GET /api/labels/{id}/templates` with its id),
  nor their pictures.
- To check a running video-desk, look at values that tell nothing of the content:
  `/api/health`, `--version`, the `jobs` counts of `GET /api/labels`.

## The order of a label's videos

The jobs under a label have an order: the tab lists them in it, the first on top, and an
export joins their videos in it. Until you change it, it is the order they were ordered in.

- **Changing it.** Each job has a grip at its left edge, as tall as its card. Take it with
  the mouse or a finger: an open job folds into its row while you hold one, a line shows
  where it would go, and letting go puts it there and opens again what was open. Escape gives
  the drag up. With the keyboard, put the focus on the grip and press the up or the down arrow.
- **The numbers** on the grips count the videos an export joins, in the order it joins them.
  A job without a finished video has a place in the list and no number.
- **A new video goes last**, and so does a video that is put under the label from another
  one. Deleting a video, or putting it under another label, leaves the others as they are.
- The order is the order of the list and of the joined video. It does not change which
  video is made next: the jobs that wait are made in the order they were ordered in.
- **Where it is kept.** Each job's record (`job.json`) holds its `place` under its label, so
  the order is the same on every device and after a restart, and the order of an R18 label
  lies in `r18/` with its jobs. Jobs from before version 0.1.5 have no place: they stay in
  the order they were ordered in, before any job that has one.

`PUT /api/labels/{id}/order` takes the ids of the label's jobs in the order they shall have.
It is forgiving of a list that is out of date: an id that is not under the label is passed
over, and the jobs the list does not name follow in the order they have. The answer, and
`GET` on the same path, tell the order that is kept.

```sh
curl -s -X PUT localhost:5018/api/labels/20261125-101500-2abc/order \
  -H 'Content-Type: application/json' \
  -d '{"jobs": ["20261125-102200-7def", "20261125-101800-1a2b"]}'
# answers {"jobs":["20261125-102200-7def","20261125-101800-1a2b","20261125-103000-9c0d"],
#   "videos":["20261125-102200-7def","20261125-101800-1a2b"]}
```

`jobs` is every job under the label, first to last. `videos` is the ones among them an export
joins, in the order it joins them: the place to read which videos play one after the other.
`GET /api/jobs?label={id}` lists the jobs themselves in the same order and carries the same
`videos`.

## Playing the joined video on the page

動画をつなぐ in the menu of a tab plays the finished videos of that label one after the other
on the page, without making a file: to see them in their order before the label is written
to the depot. It cannot be chosen for a label without a finished video.

- **What plays.** The videos an export joins, in
  [the order of the label](#the-order-of-a-labels-videos), each one from the moment the one
  before it ends. The picture has the frame of the first video: a video of another shape
  lies in its middle, as large as fits, with black around it. This is the order and the
  frame an export has that begins at that moment.
- **Where.** The player takes the place of the form while it is open. On a window of 800 px
  or wider it is the right half, beside the list. On a narrower one it lies above the list, and stays under the title row while the
  list scrolls below it (on a window at least 640 px high).
- **Closing.** The cross in the top right corner of the player closes it, and so does Escape,
  wherever the focus is on the page (a window or a menu that is open over the page closes
  first). The form is back with what you had written in it.
- **The list** tells the video that is on screen: its card has a border in the accent
  colour, and the arrowhead in its row is filled. Every numbered video has
  that arrowhead while the player is open: press it to play from that video on. The video on
  screen is kept in sight in the list.
- **The line** under the picture is the whole joined video: a block for each video, as long
  as the video. Click or drag on it to move. The time and the length stand beside it.
- **Keys**, with the focus anywhere in the player: Space plays and stops; the left and the
  right arrow move by a second, and with Shift to where the video before or after begins;
  Home and End go to the two ends. A click on the picture plays and stops as well. At its
  end the player shows the last picture; played again, it begins anew.
- **It follows the list.** Change the order, delete a video or make a new one while the
  player is open, and what plays is the list as it is then. The video on
  screen stays on screen as long as the list has it.
- depot に書き出す under the picture closes the player and begins the export
  ([below](#joining-a-labels-videos)). Where an export cannot begin it cannot be pressed,
  and says why.
- Another tab closes the player. The videos of an R18 label play under its tab only, like
  everything else of the label.

The browser plays the videos' own files and draws their pictures on one canvas. It reads
the next video while one plays, so that its first picture is drawn in the very frame the
one before ends. Nothing is joined on the server, and the page asks for nothing but the
videos the tab lists (`GET /api/jobs/{id}/video`). ["Limits"](#limits) says where what
plays and what is written can differ.

## Joining a label's videos

depot に書き出す in the player ([above](#playing-the-joined-video-on-the-page)) joins the
finished videos of the label into one video and writes it to depot-server. It needs `depot`
in the settings file and `ffmpeg` on the machine; without one of them the button cannot be
pressed, and says beside it which is missing.

1. **Which videos.** Of each job under the label, the take in use
   ([one video for each job](#takes-of-a-job), however many takes were made), in
   [the order of the label](#the-order-of-a-labels-videos): the order the tab lists them in.
   A job none of whose takes was made has no part in it.
2. **Joining.** Each video begins where the one before it ends. When all the videos have one
   form (H.264 and AAC, the same size, frame rate and encoder settings, as the videos of one
   model and one shape have), their streams are copied one after the other, which takes a
   moment and changes nothing in them. When they differ, every video is fitted into the
   frame of the first one: scaled down to fit, with black to fill the rest, at the first
   one's frame rate. A video of another rate keeps its last picture, and so may last up to a
   picture longer than it did. Then everything is encoded anew (`libx264`, CRF 18, and AAC). The sound
   is carried over; a video without sound gets silence of its own length, and when no video
   has sound the joined one has none. For a moment between two videos, put a short video
   between them, such as one of 1 秒.
3. **Writing.** The file goes to the source `video-desk` of the depot, as
   `<label>-<date>-<time>.mp4`, under the depot label that has the label's name. A label
   written out again within the same second gets a number after the time (`-2`, `-3`).
4. The tab shows where this stands (joining, sending), then a link to the page of the item in
   the depot, or where it stopped and why. One label is written once at a time, and the
   videos of one label are joined at a time: another label waits its turn.

From an **R18 label** the joined video stays in the zone on its way:

- It is made under `r18/exports/` in the state directory, beside what the export was begun
  with, and both are removed when it was sent or could not be. (From other labels they are
  made under `exports/`.)
- Before anything is sent, the depot is told to make the label of that name R18
  (`PUT /api/labels/{name}` with `{"r18": true}`). If the depot does not, nothing is sent.
- The file is sent to `r18/<label>-<date>-<time>.mp4` with `zone=r18`, so the depot refuses
  it unless the label is R18 there, and it is in the depot's zone from its first moment.
  depot-server leaves files where they are put: the `r18/` in the path lets a tool that
  reads the depot's files leave it alone.

The depot takes no comma in a label's name, and no label called `.` or `..`: these are written
with their full-width forms (`，`, `．`). So are `/`, `\` and a `.` at the start in the file's
name (`／`, `＼`, `．`). Two labels whose names differ only in such a character write to the
same file when they are written out in the same second.

An export is broken off the moment its label, or one of the videos it joins, is changed: the
label is renamed or made R18 or ordinary, a video is put under another label or deleted, or
another take of its job is chosen. A
video may belong in a zone from then on, so what was joined is removed with the change and
nothing is sent. When the file was being sent already, the upload is broken off; and if the
label is R18 by then, the depot is told to make its label R18, in case it had taken the whole
file (which then lies outside `r18/` in the depot's store). If the depot does not, the export
says so (`label`). Write the label out again once it is as you want it.

## Reference pictures in the depot

With `depot` in the settings, the reference pictures (設定画) of every order are left in
depot-server, under the depot's label that has the name of the job's label: the window of a
設定画 lists them under 同ラベル from then on. The first picture, the last picture and the
picture a still changes are not.

- **Once for a job**, when it is ordered. The order is answered at once and the pictures are
  sent after it; a take added to the job sends nothing.
- **A file, a picture of an earlier job or a still** goes to the source `video-desk` as
  `refs/<name>-<hash>.<ext>`: the name of the file it was handed in as without its
  extension, the first eight hex digits of the SHA-256 of the picture, and the extension of
  what the picture is (`png`, `jpg` or `webp`); `/`, `\` and a `.` at the start of the name
  are written with their full-width forms. Its title in the depot is the name of the file. A
  picture the depot has there already is not sent again, only given the label when it lacks
  it. A picture of an earlier job keeps the name and the depot item it came with; a still is
  named `<job>.png`, or `<job>-<n>.png` for take `n` from 2 on.
- **A picture from the depot**, or a file that names the item it came from
  (`ref_depot`), is given the label where it is. Nothing is copied.
- **Under an R18 label** the depot is told to make its label of that name R18 before anything
  else, and the picture is sent to `r18/refs/…` with `zone=r18`, as an export is
  ([Joining a label's videos](#joining-a-labels-videos)). A picture from the depot is copied
  there rather than given the label, because an R18 label would take it out of every other
  list. One of those copies, chosen again, is given the label where it is.
- **Marking the label R18 afterwards** takes them into the depot's zone with the depot's
  label ([Labels and the R18 zone](#labels-and-the-r18-zone)).
- **When the depot does not take them,** because it does not answer or refuses, the job goes
  on, and the log has a warning that names the job and, under an ordinary label, the
  reason. The pictures are tried again when an order uses them again.
- **Listing them.** `GET /api/depot/pictures?label=<id>` lists the depot's label of that
  name. Under an ordinary label nothing of the depot's zone is listed: a label that is R18
  in the depot lists nothing, and asking for an R18 label of video-desk from an ordinary one
  (`from=<id>`) is refused.

## HTTP API

| Request | Meaning |
| --- | --- |
| `GET /api/info` | The lengths on offer, the number of reference pictures allowed, the frames per second of the videos, whether a depot is set (`depot`), whether `ffmpeg` was found (`ffmpeg`), the video models on offer (`models`: `name`, `unet`, `steps`, `sampler`, `scheduler`, `volume_db`) and the name of the one offered first, the first of the settings (`default_model`), the image models on offer for stills (`image_models`, as the settings name them; empty when there are none) with the name of the one offered first, the first of them (`default_image_model`, or `null`), how many pictures a still takes, in each of its steps (`max_still_pictures`), how many steps a still may be ordered in (`max_steps`), and the version of video-desk (`version`) |
| `GET /api/labels` | Every label, in the order of the tabs: `id`, `name`, `r18`, `jobs`, the number of jobs under it, `videos`, the number of finished videos among them, and `depot_mark`: `null`, or for a label that was made R18 and whose depot label is still to be made R18, `{"name", "failure"}`, the name of that depot label and why the depot did not do it the last time it was asked (`null` until it failed); and `depot_rename`: `null`, or for a label that was renamed and whose depot label of an old name is still to get the new one, `{"name", "failure"}` in the same way, with the old name |
| `POST /api/labels` | Adds a label. JSON `{"name", "r18"}`; `r18` is `false` when left out. `201` with the label |
| `PATCH /api/labels/{id}` | Renames a label or marks it R18 or not. JSON with `name`, `r18` or both. Answers with the label; one made R18 has the depot's label of its name made R18 after the answer, and one renamed has the depot's label of its old name renamed |
| `DELETE /api/labels/{id}` | Deletes a label no job is under. `409` while jobs are under it |
| `POST /api/labels/{id}/export` | Begins to join the label's finished videos and to write them to the depot. `202` with `{"export": …}` |
| `GET /api/labels/{id}/export` | Where the label's last export stands: `{"export": …}`, or `{"export": null}` when there was none |
| `DELETE /api/labels/{id}/export` | Puts the result of the last export away. `409` while it is under way |
| `GET /api/labels/{id}/order` | The order of the label: `{"jobs": […], "videos": […]}`, the ids of its jobs first to last and of the videos an export joins, in the order it joins them |
| `PUT /api/labels/{id}/order` | Puts the label's jobs in an order. JSON `{"jobs": ["<id>", …]}`. Answers as `GET` does |
| `GET /api/labels/{id}/templates` | The label's templates, in their order: `{"templates": [{"id", "name", "prompt", "model", "offered", "refs"}, …]}`. `model` names the image model it is made with (`null` while none is offered); `offered` is `false` for one the settings no longer offer; `refs` are its reference pictures (`file`, `width`, `height`) |
| `POST /api/labels/{id}/templates` | Keeps a take of a still of the label as a template, after the others. JSON `{"job", "take", "name"}`, and `prompt` or `model` (the name of an image model on offer) to keep in the place of the take's. `201` with `{"template": "<id>", "templates": […]}`. Refused with `not_one_step` (`409`) for a job that is not a still of one step with 元画像, `not_made` (`409`) for a take that has not made its still, `no_such_job` (`400`) for a job not under the label, `no_such_model` (`400`), `template_taken` (`409`) when another template of the label has the name, `templates_full` (`409`) beyond 50, `name_empty`, `name_too_long` (beyond 24 characters), `prompt_empty` or `prompt_too_long` (beyond 4000) |
| `PATCH /api/labels/{id}/templates/{template}` | Gives a template another `name`, `prompt` or `model`. Answers with `{"templates": […]}`; refused as `POST` is, and with `404` and `no_such_template` |
| `DELETE /api/labels/{id}/templates/{template}` | Deletes a template and its pictures. Answers with `{"templates": […]}` |
| `PUT /api/labels/{id}/templates/order` | Puts the templates in an order. JSON `{"templates": ["<id>", …]}`: an id that is not one of them is passed over, and those it leaves out follow in the order they had. Answers with `{"templates": […]}` |
| `GET /api/labels/{id}/templates/{template}/pictures/{file}` | One of a template's reference pictures, or its small copy (`ref1.thumb.jpg`) |
| `POST /api/labels/{id}/templates/{template}/pictures` | Adds reference pictures to a template, after its others (multipart form: `ref`, repeated, each a file or a picture named as `POST /api/jobs` names one, and `ref_depot` after a file). `201` with `{"templates": […]}`. Refused with `too_many_refs` beyond `max_still_pictures` less one, and as an order's pictures are (`picture_unusable`, `picture_gone`, `depot_unavailable`, `label_zoned`); `no_such_template` (`404`) |
| `DELETE /api/labels/{id}/templates/{template}/pictures/{file}` | Takes a reference picture out of a template, with its small copy. Answers with `{"templates": […]}`; `no_such_picture` (`404`) |
| `PUT /api/labels/{id}/templates/{template}/pictures/order` | Puts a template's reference pictures in an order. JSON `{"refs": ["<file>", …]}`, as the templates' order. Answers with `{"templates": […]}` |
| `GET /api/labels/{id}/flow` | The label's flow of templates: `{"templates": ["<id>", …], "takes": <n>}`, without the templates deleted since; `{"templates": [], "takes": 1}` before one is kept |
| `PUT /api/labels/{id}/flow` | Keeps the label's flow. JSON `{"templates", "takes"}`: an id that is not a template of the label is passed over, and the same one may come twice. Answers with the flow as it is kept. Refused with `too_many_steps` beyond `max_steps`, and `takes_out_of_range` outside 1 to `max_takes` |
| `GET /api/jobs` | The jobs outside the R18 labels, newest first |
| `GET /api/jobs?label={id}` | The jobs under one label, R18 or not, in the order of the label, with `videos` as above. `404` for a label that does not exist |
| `POST /api/jobs` | Orders a video, or a still (multipart form, below). `201` with the job |
| `PATCH /api/jobs/{id}` | Puts a job under another label, chooses the take it uses, or both. JSON `{"label": "<id>"}`, `{"chosen": <n>}`, or `{"chosen": null}` for none |
| `POST /api/jobs/{id}/cancel` | Stops the takes of a job that wait or run |
| `DELETE /api/jobs/{id}` | Deletes a job with its takes. `204` once it is gone; `202` with the job while a take of it, under way, is stopped: the job goes once that take ends |
| `POST /api/jobs/{id}/takes` | Adds a take to a job, last. JSON `{"seed": <n>}`, or no body for a fresh seed. `{"model": "<name>"}` makes it with that model, and `{"models": ["<name>", …]}` adds one take for each, in their order, all of them or none (`400` with `no_such_model` for a name that is not on offer); either goes with `seed`, not with each other. Any other field is `400`. `201` with the job |
| `POST /api/jobs/{id}/takes/{n}/retake` | Makes take `n`, one that failed or was stopped, again: it goes back in the queue under its number, with its seed and its model. `409` with `not_over` for any other take, `404` when there is no such take. `200` with the job |
| `POST /api/jobs/{id}/takes/{n}/cancel` | Stops take `n`, when it waits or runs |
| `DELETE /api/jobs/{id}/takes/{n}` | Deletes take `n`. The last one deletes the job. `204` once it is gone; `202` with the job while the take, under way, is stopped: it goes once it ends |
| `POST /api/jobs/{id}/takes/{n}/settle` | Settles on take `n`, one that was made: it becomes the chosen one, and every other take is deleted as `DELETE` deletes it. `200` with the job |
| `GET /api/jobs/{id}/video` | The video of the take in use, with range requests. Another take chosen puts another file here, so it is sent with `Cache-Control: no-store`, without `Last-Modified`, and whatever the request says it had. `404` for a still, and while no take was made |
| `GET /api/jobs/{id}/still` | The still of the take in use, a PNG, sent as `/video` is; with `?download` it is sent to be saved as `<id>.png`. `404` for a video |
| `GET /api/jobs/{id}/takes/{n}/video`, `GET /api/jobs/{id}/takes/{n}/still` | The video, or the still, of take `n` once it is done; a still is saved as `<id>-<n>.png` |
| `GET /api/jobs/{id}/takes/{n}/midway/{k}` | For a still of steps: the picture step `k` (from 1) made on the way to the still of take `n`, once the take is done, a PNG. The take names these files in `midway`, in their order |
| `GET /api/jobs/{id}/pictures/{file}` | A picture of the job (`first.png`), or its small copy (`first.thumb.jpg`) |
| `GET /api/depot/pictures` | The pictures of the depot for the picker, newest first, up to 300. With `label={id}`, those under the depot's label that has the name of that label: none when the depot has no such label, or when it is R18 there and the label is not. `from={id}` names the label the page is under: an R18 `label` from an ordinary one answers `400` with `label_zoned`. `404` for a label that does not exist |
| `GET /api/depot/thumb/{source}/{path}` | The small copy of a picture of the depot |
| `GET /api/hold` | Whether the queue is held: `{"held", "holds", "making", "queued", "idle"}`; with `wait=<seconds>`, once it is idle ([Holding the queue](#holding-the-queue)) |
| `PUT /api/hold` | Holds the queue. JSON `{"by", "reason", "minutes"}`; answers as `GET` does |
| `DELETE /api/hold` | Lets go of the hold of `?by=<name>`, or of every hold without `by`. Answers as `GET` does |
| `/mcp` | The MCP tools `queue_status`, `queue_hold` and `queue_resume`, over streamable HTTP ([MCP tools for agents](#mcp-tools-for-agents)) |
| `GET /healthz`, `GET /api/health` | Liveness |

Fields of `POST /api/jobs`:

| Field | Meaning |
| --- | --- |
| `kind` | `video`, or `still` for a still; left out for a video |
| `instruction` | What the video or the still should show: of a video, its timeline, what happens in its order. Required, unless `prompt` or `setting` is given |
| `setting` | Of a video, what stays the whole video, written apart from the timeline: the place, how things look, the camera. With it, `instruction` may be empty. Refused with `setting_not_taken` for a still, with `raw` and with `prompt`, which leave the LLM out. Kept on the job as `setting`, absent when none was given |
| `prompt` | The prompt for the model, used as it is: the LLM is not asked, and nothing is added. `instruction` is then kept as your own words. Without an `instruction` the prompt is taken for it, and the job is a `raw` one |
| `raw` | `true` to use `instruction` as the prompt as it is. Not looked at when `prompt` is given |
| `seconds`, `shape` | One of the lengths on offer; `wide`, `tall` or `square`. A still has no length, and takes its shape from the picture it changes when it has one |
| `seed` | A number; left out for a fresh one |
| `label` | The id of the label the job goes under; left out for `default` |
| `model` | The name of the video model; left out for the one `GET /api/info` names in `default_model`. For a still, the name of an image model, or left out for `default_image_model` |
| `models` (repeatable) | In place of `model`: a take for each model, in their order, with the job made with the first (`model` and `models` together are `invalid`). Each take has the `seed`, or without one a fresh one of its own |
| `first`, `last`, `ref` (repeatable) | A file, or `job:<id>/<file>` for a picture of an earlier job, or `still:<id>` for the still of the take an earlier job uses, `still:<id>/<n>` for that of its take `n`, or `depot:<source>/<path>`. A still takes no `first` and no `last`. Under an ordinary label, a picture of a job of an R18 label or of the depot's zone (video-desk's `r18/`, or an item under an R18 label of the depot), named here or in a `_depot` field, is refused with `label_zoned` ([Labels and the R18 zone](#labels-and-the-r18-zone)) |
| `base` | For a still: the picture it changes, given as the other pictures are. Left out, the still is made from the words alone |
| `first_depot`, `last_depot`, `base_depot`, `ref_depot` | Right after a file in that slot (`ref_depot` after a `ref`): the depot item the file came from, as `<source>/<path>`. The job's picture keeps it as its `depot`, and the item is given the label in place of a copy. Anywhere else, or not of that form, it is `invalid` |
| `step` (repeatable) | For a still: begins its next step, with what that step should do. The `instruction` and the `ref`s before the first `step` are the first step; each `ref` after a `step` is a reference picture of that step. A step without words is refused with `step_empty`, whatever pictures it brings. The order is refused with `too_many_steps` beyond `max_steps`, with `too_many_refs` when a step brings more than `max_still_pictures` less one, with `steps_not_offered` for a video, and with `steps_worded` together with `prompt` or `raw` |

A browser sends the line breaks of a form as CR LF; `instruction`, `prompt` and `step` are read with LF.

A job of a still of steps has `steps`, those after the first, each with its `instruction`,
`refs`, `prompt` and `gist` (the first step is the job's own); a job of one step has none.

An order of templates (`kind=still`) brings `base`, `label`, `templates` (repeatable: the ids
of templates of the label, in the order of the steps) and `takes` (1 to `max_takes` of
`GET /api/info`; 1 when left out), and `seed` for its first take, and nothing else. Its job
has `templates`, the ids it was made of, and each of its `steps` has `model`, the image model
of its template (the first step's is the job's `image_model`). Refused with
`templates_alone` for any other field, `base_missing`, `no_such_template` (`404`) for an id
that is not a template of the label, `template_not_offered` when a template's model is not on
offer, `too_many_steps`, `takes_out_of_range`, and `takes_without_templates` for `takes` in
an order of words. A take of it is not added with another model (`409`,
`models_of_templates`).

```sh
curl -s localhost:5018/api/jobs -F kind=still -F label=default -F base=@frame.png \
  -F templates=20261127-101500-1a2b -F templates=20261127-102000-3c4d -F takes=2
```

```sh
curl -s localhost:5018/api/jobs -F instruction='猫が窓の外を見て、こちらへ振り向く' -F first=@cat.png
```

A job made again with another seed, and the take that is kept:

```sh
curl -s -X POST localhost:5018/api/jobs/20261125-153012-2abc/takes
# answers {"id":"20261125-153012-2abc","last_take":2,"takes":[{"n":1,…},{"n":2,…}],…}
curl -s -X PATCH localhost:5018/api/jobs/20261125-153012-2abc \
  -H 'Content-Type: application/json' -d '{"chosen": 2}'
curl -s -X DELETE localhost:5018/api/jobs/20261125-153012-2abc/takes/1
# or, to keep take 2 alone:
curl -s -X POST localhost:5018/api/jobs/20261125-153012-2abc/takes/2/settle
```

A still in three steps, the second with a reference picture of its own:

```sh
curl -s localhost:5018/api/jobs -F kind=still -F base=@cat.png -F instruction='猫の毛を白くする' \
  -F step='帽子をかぶせる' -F ref=@hat.png -F step='背景を夜にする'
```

A still, changed from a picture, and a video that begins with that still:

```sh
curl -s localhost:5018/api/jobs -F kind=still -F instruction='猫の毛を白くする' -F base=@cat.png
# answers {"id":"20261125-153012-2abc","kind":"still",…}; once it is done:
curl -s -o white-cat.png localhost:5018/api/jobs/20261125-153012-2abc/still
curl -s localhost:5018/api/jobs -F instruction='猫が振り向く' -F first=still:20261125-153012-2abc
```

Labels, and a job under one of them:

```sh
curl -s localhost:5018/api/labels
curl -s localhost:5018/api/labels -H 'Content-Type: application/json' -d '{"name": "study"}'
# answers {"depot_mark":null,"depot_rename":null,"id":"20261125-101500-2abc","jobs":0,"name":"study","r18":false,"videos":0}
curl -s localhost:5018/api/jobs -F instruction='猫が振り向く' -F label=20261125-101500-2abc
curl -s 'localhost:5018/api/jobs?label=20261125-101500-2abc'
```

A picture of a job (in `pictures`) has its `file`, `width` and `height`, and, where they are
known, `name`, the name of the file it was handed in as, and `depot`, the item of the depot it
was chosen from (`<source>/<path>`). `filing` lists the files of the reference pictures that
are still to be left in the depot, and is left out once there are none.

A job holds what is made: `instruction`, `pictures`, `prompt`, `model` and so on, and
`takes`, each with its number `n`, `seed`, `phase`, `phase_since_unix`, `waiting_for`,
`failure`, `video`, `took`, `prompt_id`, `sends`, and `model` and `image_model`, the models
it is made with: those it was added with, or else the job's. A take of a still has `prompt`
as well, once it is written: that of its first step, as its image model is sent it. `chosen` is the number of the take you
chose, or `null`; `using` that of the take in use (`null` while none was made); and
`last_take` the number the newest take was given. Beside its own fields, a job has the fields
of one of its takes, the one `take` names: the take in use, or while none was made, the one
that is furthest on its way. A program that knows one making to a job reads those as it did.

A take has a `phase`: `queued`, `writing` (the LLM writes the job's prompt), `waiting` (for the GPU, with
`waiting_for` naming who is busy, for prompts of others in ComfyUI's queue, with `waiting_for`
`["ComfyUI"]`, for gpu-switch to answer, with `waiting_for` `["gpu-switch"]`, for ComfyUI
to be started anew when it got stuck, with `waiting_for` `["ComfyUI restart"]`, and for ComfyUI
to let go of another model), `generating`,
and the ends `done`, `failed` and `cancelled`. A failed take
says where it stopped in `failure.at` (`llm`, `gpu` or `comfyui`, and `interrupted` in the
records of earlier versions, which failed the job under way when they started again) and why
in `failure.message`. An order that is not taken answers `400` with `{"error", "message"}`, and
`"slot"` when a picture is the reason; a `model` that is not on offer is `no_such_model`, a
still on a desk without image models `stills_not_offered`, and a picture in a slot that
what is ordered does not have (`base` for a video, `first` or `last` for a still)
`picture_misplaced`. A picture that is not there any more (the job, the take or the depot
item it names is gone) is `picture_gone`, and one that is no picture `picture_unusable`; a
depot that does not give its picture answers `502` with `depot_unavailable`. A picture of the
R18 zone named under an ordinary label is `label_zoned`.
`wording` is `given` for a job that was ordered with a `prompt` beside its instruction, and
`written` for every other one; a `given` job has its `prompt` from the start and no `gist`.
A `written` job has its `prompt` once the LLM wrote it, and every take is made from it.
A job names the model of the take it shows in `model`, as `GET /api/info` lists it, without
`volume_db` where that is 0 (`null` for a job from before there was a choice, and for a
still), and so does each take; a job's record keeps the model it was ordered with, and a
take's record a model only where it was added with one. `kind` is `video` or `still`. A still
names its image model in `image_model` in the same way, has 0 `seconds`, and holds the picture it changes
in `pictures.base`. A take's `took` holds the seconds each step took: `took.writing` how
long the LLM wrote the prompt it waited for (`null` for a take that found it written), and
`took.swapping`, `null` unless ComfyUI let go of another model for the take, set from the
moment it is asked to. A job names its label in `label`, and a take what it made in
`video`: the path under ComfyUI's output directory, or `video.mp4` (for a still, `still.png`;
`video-<n>.mp4` and `still-<n>.png` from the second take on)
when it lies with the job. `place` is where the job stands under its label: the jobs are listed from the smallest
to the largest, and 0 is a job from before the order could be changed. `prompt_id` is the id a take is queued
under in ComfyUI, and `sends` how often its graph was sent (2 when ComfyUI lost it once).
`stopping` is `true` from the moment a take under way is stopped until it ends, `discard`
from the moment a take under way is deleted until it goes, and `leftovers` while what a take
of an R18 label left in ComfyUI is still to be taken back; all three are left out otherwise.
A job of an R18 label has `pictures_left` while the pictures it uploaded are still to be
written over.

A change to a take that is not made answers with `{"error", "message"}`: `404` for a job or a
take that does not exist (`not_found`, `no_such_take`), and `400` for a take that is chosen
and does not exist (`no_such_take`) or is chosen or settled on and was not made (`not_made`).
Every answer names the version of video-desk in
the header `X-Desk-Version`: a page that stays open while video-desk is updated reads itself
anew, or offers to when its form holds something.

An export has a `phase`: `joining`, `sending`, and the ends `done` and `failed`. `videos` is
the number of videos joined, `page` the page of the item in the depot once it is there, and
`failure` says where it stopped in `at` and why in `message`: `join` (reading the videos or
joining them), `changed` (the label or a video was changed in the meantime, and the export
was broken off), `label` (the depot did not make its label R18) or `upload`. When the depot is reached on the machine video-desk
runs on (`127.0.0.1`), `page` carries the host name the request came by instead, so that the
browser that asks can open it. An export that cannot begin answers `409` with
`{"error", "message"}`: `no_depot`, `no_ffmpeg`, `no_videos` or `export_running`.

```sh
curl -s -X POST localhost:5018/api/labels/20261125-101500-2abc/export
curl -s localhost:5018/api/labels/20261125-101500-2abc/export
# answers {"export":{"phase":"done","videos":3,"started_unix":1795546582,
#   "page":"http://localhost:5015/view/video-desk/study-20261125-101730.mp4","failure":null}}
```

A change to the labels that is not made answers with `{"error", "message"}` too: `400` for a
name that is empty or longer than 24 characters (`name_empty`, `name_too_long`) and for a
label that does not exist in the body of a request (`no_such_label`), `409` for a name
another label has (`name_taken`), for a label jobs are still under (`not_empty`) and for
marking the default label R18 or deleting it (`default_label`).

A hold that is not put answers `400` with `{"error", "message"}`: `by_empty` and `by_too_long`
for a name that is empty or longer than 40 characters, `reason_empty` and `reason_too_long`
for a reason that is empty or longer than 120, `minutes_invalid` for `minutes` that are not a
whole number from 1 to 240 or `null`, and `invalid` for a body that is not one of these
fields. `DELETE /api/hold?by=` with an empty name is `by_empty`, and a `wait` that is not a
whole number of seconds `invalid`. Names and reasons are kept on one line, without the space
around them.

## Limits

- Holding the queue does not stop the take being made: it is made to its end, which can take
  minutes. Stop its job to end it sooner.
- Holding the queue keeps video-desk from beginning takes; it does not keep others from the
  GPU. Who gets it next is up to gpu-switch.
- The page shows a hold that a program puts when it next reads the list: every 1.5 seconds
  while a take is under way, every 6 seconds otherwise.

- A take or a job deleted with the middle button cannot be brought back, as one deleted from
  the menu of a take cannot: the middle click asks nothing.

- A still that changes a frame of a video is not a clean copy of it at a larger size. The
  frame has 0.4 megapixels, and the steps along its edges stay visible at 2 or 4.
- What a still is to keep is told to the image model, not enforced: colours and small
  things beside the change can shift, and a reflection in a window may follow the change
  or not.
- Each step of a still of steps draws the picture once more, and loses some of its detail:
  the more steps, the more is lost. With the `qwen-image-2.1` model of the machine above,
  small letters lost about 1.5 dB a step against 元画像, while a plain wall stayed as smooth
  after four steps as after one. A step can also change more than it asks: in the same four
  steps, a `p-h3-image` model wrote other digits on a sign and a `minimax-h3-image` one
  covered the wall in wood. Each
  step is sampled in its turn: on the machine above, with a `qwen-image-2.1` model at 2
  megapixels, a take of three steps took 114 seconds where one of a single step took 37
  (with the loading of the model).
- A step is told to keep everything else, and can still change more than it asks: putting
  a hat on a table took away the ball that stood there.
- The prompts of the steps are written before any picture is made: the LLM does not see the
  picture a step after the first changes. A step that names what an earlier step added
  ("その帽子を赤くする") is written about a thing the LLM has not seen, and what it says of
  how a thing looks comes from your words alone.
- The size of a still is that of its model in the settings (`megapixels`); it cannot be
  chosen for one order.
- A still of templates whose steps have two models takes as long as two takes, and more:
  ComfyUI lets go of one model and loads the other, in each take. The picture handed from
  one model to the next is the PNG the first saved.
- A label keeps 50 templates at most, each with a name of up to 24 characters and a prompt
  of up to 4000. Two templates of one label never have the same name. A template is kept
  only from a still of one step that changes a picture, and its pictures are not changed in
  the window that tidies it. The page reads the templates when a tab is opened: one added
  from another page shows after the tab is opened again.
- The reference pictures stay in the form when it is switched between a video and a still.
  When more are there than the order takes, the page says how many to take out, and sends
  nothing.
- Reference pictures without a picture to change are counted from the first tag
  (`<Picture 1>` or `<image1>`). A `p-h3-image` model takes the first of them for the
  picture to change: that is how its node reads its pictures.
- A still takes eight pictures, the one to change among them, whatever its model: the node
  of `qwen-image-2.1` would take sixteen. More than two were not tried on the machine this
  was measured on.
- Only the tags of a still are rewritten for its model, and only tags that are written out
  in full (`<Picture 2>`, `<image2>`). A prompt that comes with an order names every
  picture itself: the desk adds no tag to it, and a picture the prompt does not name is
  not used as the user means it.
- A `qwen-image-2.1` model makes as many pixels as a square of 2048 at most (a wide still
  is 2720 by 1536 then): `megapixels` above 4 count as 4. Its stills are opaque; the alpha
  channel the family can make is dropped.
- A pixel head is used only for stills of 1 megapixel or more. Below that the desk has
  the VAE decode, because a pixel head left a mesh all over a photographic picture of 0.4
  megapixels (864 by 480), where the VAE left none; at 1 megapixel and above the two gave
  the same picture.
- Two image models that load one file, with different LoRAs or without, count as one model
  when ComfyUI is asked to let go: the file stays loaded, and ComfyUI applies the LoRAs of
  each job.
- When ComfyUI lacks the pixel head node or the weights a model names, it refuses the
  still; the job fails, and its details say what ComfyUI said.
- Text in a still comes out right only when it is short. Long or small text turns into
  shapes that look like letters (the makers of `minimax-h3-image` and `p-h3-image` say so).
- A still is no part of the video joined from its label, or of the player on the page. It keeps its place in the order of the label, and the videos around it are
  joined as if it were not there.
- The page shows a still at its full size; a PNG of 4 megapixels is several megabytes.
- One video is made at a time. Work queued in ComfyUI by other means runs before or after it.
  With a single model in the settings a job waits behind it in ComfyUI's queue and counts that
  time as generating; with several, the job waits before it is queued, for as long as such
  work is there. A program that keeps ComfyUI's queue full, or queues its next prompt while
  ComfyUI lets go for video-desk, as a second video-desk with jobs in its queue does, holds
  the jobs back until it pauses.
- A job ComfyUI lost is made again from its start: what ComfyUI had made of it is gone. So
  is a video ComfyUI was still writing when it stopped, which is not taken in.
- A record is flushed to the disk before it takes the place of the old one; the directory
  it lies in is not. After a power cut a job may be found one step behind: a job that had
  just been queued in ComfyUI is then queued again. Where ComfyUI runs on the same machine,
  it lost the first one with the power.
- The video of a job under an R18 label is in ComfyUI's output directory, in `tmp-r18/`,
  while it is made and for about a second after, until video-desk moves it. A tool that
  reads that directory at that moment and does not keep `tmp-r18/` apart sees it, and may
  keep a copy or a thumbnail of its own.
- A job put under an R18 label while a take of it is made has that take saved in `tmp/`, as
  it was sent, until the take ends and is taken into the zone; a job taken out of an R18
  label meanwhile has it saved in `tmp-r18/`.
- What video-desk 0.1.69 and earlier had ComfyUI save lies in `video/desk/`, for every
  label. It is served, deleted and taken into the zone as before, and is not moved.
- Taking a job back out of ComfyUI needs ComfyUI to answer. When it does not, as for a job
  that was made earlier and is put under an R18 label while ComfyUI is not running, the
  pictures it uploaded stay in ComfyUI's input directory until video-desk starts again
  while ComfyUI answers. A video that ComfyUI saves after
  it could not be reached is removed the next time video-desk has nothing to make, or starts.
- A take of an R18 label that is stopped holds the next take back until ComfyUI has let go
  of it, for up to a minute: its entry can be taken out of the history only then.
- The pictures of a job of an R18 label stay in ComfyUI's input directory while a take of the
  job waits to be made.
- The id of a job reaches its video and its pictures whatever label it is under. Among the
  answers of the API, only the list of an R18 label tells the ids of its jobs; the log names
  them too.
- video-desk takes back what it put into ComfyUI through ComfyUI's API. What ComfyUI keeps
  on its own, such as its log and its caches, is out of its reach.
- An export that was under way when video-desk stopped is joined anew when it starts again;
  what it had joined is removed. Where an export that had ended stood is not kept across a
  restart. An export cannot be stopped.
- An export joins the videos in the order the label had when it began. Changing the order
  while it is under way does not reach it.
- Sound that goes on after a video's last picture is played to its end before the next
  video begins, and the last picture stands meanwhile.
- The order is written into the record of every job that changes its place, one file after
  the other. If video-desk is stopped in the middle of that, the order it finds when it
  starts again is partly the new one.
- On a touch screen a finger on a grip moves the video and does not scroll the page: scroll
  beside the grip.
- A new order replaces the whole order of the label. When two pages change the order of one
  label at about the same time, the one that is kept last wins, with the order that page
  showed.
- The player on the page plays the videos' own files and not the joined one. It shows the
  order and the frame of the joined video, not its pictures as they are encoded
  anew. A video whose frame rate differs from the first one's plays at its own rate. Where
  one video follows another, the next one is set moving without its sound a moment before
  the one before it ends, since a browser takes a while to set a file with sound going: its
  pictures follow at once, and its sound comes in when it takes the stage, a few hundredths
  of a second into it. Its first picture can stand a frame of the page shorter than in the
  joined video, or up to two frames longer: the next video is set moving on one frame and
  its second picture is drawn on another. A busy machine draws the frames further apart,
  and the first picture stands longer by as much (as long as 0.19 seconds where the joined
  video shows it for 0.042). The first video takes about a tenth of a second to begin. A video
  that is not read yet when its turn comes is waited for on the last picture of the one
  before.
- The player reads the length of every video when it opens, one after the other, and begins
  to play once it has them all. While the page is out of sight, as in a browser tab that is
  not shown, it stops at the end of the video it plays and goes on when the page is back.
  It has no control for the loudness, and was checked in Chromium only.
- Videos of different forms are encoded anew to be joined, which loses a little of their
  quality and takes longer than copying them: encoding 20 videos of 5 seconds at 864x480
  anew took 5 to 6 seconds on 12 cores. The frame is the first video's. They are all opened at
  once: at 864x480 that took about 13 MB of memory for each video.
- What was written to the depot stays as it was written. A video that is put under an R18
  label, or deleted, afterwards is still in what was written from its old label, also when
  that happens in the moment the depot has just taken the whole file: delete that item in
  the depot.
- Making the depot's label R18 holds for everything under that label in the depot, also for
  items that were put there earlier under an ordinary label of the same name, by video-desk
  or by another program. Such an item is listed under that label only from then on: take
  the label off it in the depot to have it in the other lists again.
- **Renaming a label has the depot follow as well**: the depot's label of the old name is
  given the new one (`PATCH /api/labels/{old name}` with `{"name": "<new name>"}`), so
  同ラベル and the next export find what was left under the old name. A depot that has a label
  of the new name already merges the two. The renamed label is R18 when the label is, or
  either label of the depot was (`"r18": true`); renaming never takes a label of the depot
  out of R18. Renamed and made R18 at once, the depot's label is made R18 first and renamed
  then. A depot without a label of the old name, or a name the depot writes as the old one
  (`,` and `.` become `，` and `．` there), is asked nothing.
- Until the depot has renamed it, the label names the old name in `depot_rename`, and the
  rename is kept with the label, so it is done also after video-desk stops. A depot that does
  not answer or refuses is told and asked again as for `depot_mark`; the line and the tab
  name the old name. Renamed again meanwhile, the depot's label gets the newest name.
- The depot follows the change of a label to R18, not a label that is R18 already. A label
  that was made R18 before video-desk 0.1.23 has its depot label made R18 with its next
  export, or the next order that leaves a reference picture under it.
- The depot leaves its files where they are when a label becomes R18 there: what was written
  under an ordinary label stays outside `r18/` in the depot's store.
- Reference pictures that were left in the depot under an ordinary label stay there when the
  job is put under an R18 label afterwards: they are under the depot's label of the job's
  old label.
- A reference picture is told apart by its name as well as its content: the same picture
  handed in under another name is another item in the depot.
- Items under `r18/` stay refused to ordinary labels after their depot label is made
  ordinary again. Whether another item is under an R18 label is asked of the depot when the
  order is made: a picture whose item was put under one afterwards stays with the jobs that
  already used it.
- What ComfyUI holds is told from what video-desk sent it and from the ids ComfyUI shows of
  its work. A prompt of others goes unseen when its entry leaves the history before
  video-desk looks, as under an R18 label of a second desk, or when it reaches ComfyUI in the
  moment between the last look and the job, while the job's pictures are uploaded: its model
  may then be loaded beside the job's. A history emptied after video-desk's last job ended
  there, as when ComfyUI is started anew by other means, counts as others: the next job has
  ComfyUI let go once more.
- The lease is renewed by a worker of its own, as often as gpu-switch says (every 30 seconds
  by default). While gpu-switch does not answer, the take goes on, and a lease that ran out
  meanwhile is taken anew when it answers again, unless another tenant was handed the GPU.
- A take waits for gpu-switch for as long as gpu-switch does not answer: video-desk does not
  give up by itself. Stop the take to end it sooner.
- Whether ComfyUI moves on with a take is read from its log, which tells nothing of the
  prompt: while another program's prompt runs before the take and moves on, the take is not
  taken for stuck. A ComfyUI that shows no log is never taken for stuck while it answers. A
  ComfyUI that writes nothing for longer than `stall_seconds` while it works, as one loading
  a model from a slow disk, is started anew: raise the value if that happens.
- How often ComfyUI got stuck with a take is not kept across a restart of video-desk: a take
  that was started anew once before the restart may be started anew once more after it.
- When a lease goes to another tenant while ComfyUI still makes the take, as one that ran out
  with a tenant in line, whom gpu-switch holds off until ComfyUI is done, the take is followed
  to its end without it. The GPU is asked for again once ComfyUI does not answer.
- A video-desk that stops after a take ended and before it told gpu-switch so leaves the
  lease to run out (two minutes by default), unless the next take renews it or the GPU is
  given back. So does a take that was being stopped when video-desk stopped.
- While gpu-switch refuses to take the GPU back, it stays with the tenant and ComfyUI keeps
  the model it holds: after a stopped take, for the seconds until ComfyUI has let go of it;
  behind work queued in ComfyUI by other means, until that work ends, and up to a minute
  longer. gpu-switch tells that the tenant is busy, not whose work it is: a program that runs
  as the same tenant while video-desk has the GPU loses it when video-desk, with nothing left
  to make, asks while that program is between two of its jobs.
- Whether ComfyUI has let go is read from the memory it reports as free, which other
  programs change as well. A ComfyUI that neither reports it nor acts on two requests half
  a second apart is taken to hold nothing where no model is known to be there.
- After a restart of video-desk the first job has ComfyUI let go of its models even when it
  holds the right one, which is then loaded again. With a single model in the settings
  ComfyUI is never asked to let go.
- Loading a model is not told apart from generating: the page cannot say when one ends and
  the other begins. The usual time shown while a video is made is that of the finished
  videos of its length and model, and includes the loading where they loaded one.
- The select is set when the page is opened. A page that stays open does not follow the
  model another page has used since.
- The models on offer are read at start. To change them, change the file and restart.
- Takes of several models are made in the order they were asked for, and ComfyUI loads a
  model anew each time the next take has another one: with one take of each of three
  models, three loads. A 22 GB video model took about three seconds to let go of, and its
  loading is part of generating (["Choosing the video model"](#choosing-the-video-model)).
- The takes of a job share one prompt, written for the model the job was ordered with. A
  still's take of a model whose tags are of the other form has the LLM write once more for
  that form, but a prompt that came with the order, or words that are the prompt, are sent
  to it with their tags rewritten: a `qwen-image-2.1` model is written for in words of its
  own (such as no tag for a single picture, and no description of what a reference picture
  shows), and the other families in theirs, so such a take follows a prompt written for the
  other's.
- The video model is loaded with `UNETLoader`. GGUF files, which need a different loader node,
  are not supported.
- A prompt that comes with an order is used as it is. Background music is ruled out only
  when the prompt says so (`non_diegetic_music: N/A`), and the model ignores a reference
  picture whose tag (`<Picture 1>`) the prompt does not hold.
- Pasting a picture while the window of a slot is open was checked in Chromium only.
- A written prompt never asks for background music. To have some, order through the API with
  a prompt of your own (`prompt`) that describes the music after `non_diegetic_music:`.
- The check on left-out words sees which of your words the LLM copied to a step, not whether it
  translated them well: read the steps said back on the job to check that.
- A video of 1 秒 lasts 0.92 seconds, and the next length that can be offered, 2 秒, lasts
  2.33: nothing between the two can be ordered. H3 was trained on about 124 to 362 frames,
  says its ComfyUI node; 22 lie far below that. Two such videos were checked frame by frame,
  at 864x480 from simple drawings: one from a first picture, one between a first and a last
  picture. Both kept the picture and moved as asked. Other subjects, sizes and shapes were
  not tried.
- The timeline counts in tenths of a second: more than ten steps in a video of 1 秒 leave
  the last lines without a length.
- Pictures given to jobs are kept until the job is deleted.
- Reference pictures ride through every step of the sampling, so each one makes the video slower
  to make. They are handed over at the size of the video (`ref_image_size: match`); a larger
  picture gains nothing.
- A frame is cut out in the browser, from the video as it plays there: it has the size of the
  video and carries the traces of its compression.

## Verify changes

`bin/verify` checks the working tree before a commit; GitHub Actions does not run it. It needs
`python3`, and the integration stage needs `ffmpeg` and `ffprobe` as well.

```sh
bin/verify quick   # while you work: every stage but those of the real binary and the browser
bin/verify         # for the last commit of a change, and for a release: every stage
```

A stage remembers its command and the files it read when it passed. When they are the same,
it is not run again and says `same`: after a change to `README.md` alone, `bin/verify` ends in
about a second. Every worktree of the repository shares what was remembered (under
`verify/` of the git directory they share, the last 32 passes of each stage), so a tree that
passed in one worktree is not verified again in another, after a merge for one. `deps` and
`build`, which make something in the checkout (`client/node_modules`, `client/dist/`), remember
their last pass in that checkout alone (`target/verify/`). The version of video-desk (the
`version` line of `Cargo.toml` and its entry in `Cargo.lock`) counts only for `build`, which
writes it into the page, so after a version bump only `build` runs, and `compile` checks that
`Cargo.lock` agrees with `Cargo.toml`. Stages that do not wait for one
another run side by side. At the end it prints each stage's result and seconds, and the end of the log of a stage
that failed; the whole log is `target/verify/<stage>.log`. `bin/verify --force` runs every stage
again, except `deps`, which depends on `client/package.json` and its lock file alone, and
`chrome`, which depends on the version `bin/browser` pins.

| Stage | What it checks | In `quick` |
|---|---|---|
| `deps` | `npm ci` installs the page's dependencies | yes |
| `format` | Prettier finds the page's code formatted | yes |
| `check` | `svelte-check` finds no type error or warning (its cache is `client/.svelte-check/`) | yes |
| `unit-client` | the page's unit tests, and its tests in jsdom (Vitest) | yes |
| `design` | [`DESIGN.md`](DESIGN.md), the design contract of the page, is well formed | yes |
| `build` | Vite builds the page into `client/dist/`, which the binary embeds | yes |
| `fmt` | `cargo fmt --check` | yes |
| `self` | the tests of `bin/verify` | yes |
| `compile` | `cargo test --no-run` builds the binary and the tests; Cargo itself tells what is out of date, so it always runs. When `clippy`, `unit-rust` and `integration` passed on the same files, it only checks that `Cargo.lock` agrees with `Cargo.toml` (`cargo metadata --locked`) | yes |
| `clippy` | Clippy, with warnings as errors | yes |
| `unit-rust` | the Rust unit tests | yes |
| `chrome` | `bin/browser` fetches the browser the page tests drive, chrome-headless-shell and chromedriver of the version it pins, into `~/.cache/video-desk/browser/` once | no |
| `integration` | `cargo test`: every Rust test, among them those that run the real binary, and the page tests (`tests/page.rs`) in that browser, one after another | no |

The page's tests in jsdom (`client/src/pages/page.*.test.ts`) open the whole page against a
desk in memory (`client/src/testing/desk.ts`), which answers with copies of samples of the real
desk's answers (`client/src/testing/samples/`). The integration tests `samples::` of
`tests/desk.rs` ask the real binary for the same answers and fail when one differs from its
sample, and `client/src/testing/desk.test.ts` fails when the desk in memory answers in another
shape than the samples. After a change to what the desk answers, write the samples anew and look
at what changed:

```sh
SAMPLES=write cargo test --test desk samples::
git diff client/src/testing/samples
```

The integration tests start the real binary with stand-ins for ComfyUI, gpu-switch, the LLM
and the depot (`tests/support/fakes.py`), so they need neither a GPU nor those services. They
start the binary and the stand-ins with `DESK_TEMPO=10`: the desk looks again ten times as often
at what it waits for, and so do the stand-ins and, in the page tests, the page; how long anything
may take is not changed.

The page tests are only what needs a browser's engine: where things lie and how big they are,
what is over what, the colours the theme resolves to, decoded videos, scrolling, and the mouse
and the finger dragged over the page. They drive one browser through chromedriver and run one
after another, in groups: each group starts a desk with stand-ins of its own on free ports, and
lays out what its tests begin with through the desk's API. The tests of each part of the page
lie in `tests/page/<part>.rs`, with the groups they run in; what the page tests find and measure
on the page is `tests/support/page.js`.

To run some tests alone:

```sh
DESK_TEMPO=1 cargo test --test desk           # at the pace of a desk in use
cargo test --test desk restart::               # the tests that end the server in the middle of its work
cargo test --test desk -- --skip restart::     # the others
cargo test --test page -- "title"              # the page tests whose title has these words
SHOTS=/tmp/shots cargo test --test page        # and pictures of the page for a person to look at
npm --prefix client test -- page.order         # the page's tests in jsdom of one file
```

## License

[MIT](LICENSE)
