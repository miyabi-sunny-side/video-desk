//! One video as ComfyUI is asked for it: the graph of nodes, wired like the saved workflows.
use crate::config::{Choice, Lora, Model};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const FPS: u32 = 24;
/// Longest duration rendered in a single unchained H3 clip, in seconds.
pub const SINGLE_CLIP_MAX_SECONDS: u32 = 8;
/// Raw frame count per clip in an `H3-Motion-Context` chain (`17 * 8 + 5 = 141` frames = 5.875 s;
/// divisible by 3 for zero audio grid rounding error and aligned for `hold="masked"` +
/// `context_length="22"` + `geiru_drop=true`).
pub const CHAIN_CLIP_FRAMES: u32 = 141;
/// Context overlap frames trimmed from the head of each continuation clip (`index >= 2`).
pub const CHAIN_CONTEXT_FRAMES: u32 = 22;
/// Tail frames dropped by Geiru drop from each clip whose end is not pinned to a keyframe.
pub const CHAIN_GEIRU_DROP_FRAMES: u32 = 17;
/// Net new frames advanced per continuation clip (`141 - 22 - 17 = 102`), which also equals
/// Clip 1's kept frames minus the 22-frame context overlap (`124 - 22 = 102`).
pub const CHAIN_STEP_FRAMES: u32 =
    CHAIN_CLIP_FRAMES - CHAIN_CONTEXT_FRAMES - CHAIN_GEIRU_DROP_FRAMES;
/// Maximum clips allowed in one `H3-Motion-Context` chain (~69 s).
pub const MAX_CHAIN_CLIPS: usize = 16;

/// Effective output frame count of a single clip at 1-based `index` in a `total`-clip chain.
#[must_use]
pub const fn chain_clip_effective_frames(index: usize, total: usize, has_last_frame: bool) -> u32 {
    let head = if index <= 1 { 0 } else { CHAIN_CONTEXT_FRAMES };
    let tail = if has_last_frame && index == total {
        0
    } else {
        CHAIN_GEIRU_DROP_FRAMES
    };
    CHAIN_CLIP_FRAMES - head - tail
}

/// Total output frames produced by concatenating `clips` chained clips (`clips >= 2`).
#[must_use]
pub const fn effective_chain_frames(clips: usize, has_last_frame: bool) -> u32 {
    if clips <= 1 {
        return CHAIN_CLIP_FRAMES - CHAIN_GEIRU_DROP_FRAMES;
    }
    let first = CHAIN_CLIP_FRAMES - CHAIN_GEIRU_DROP_FRAMES;
    let step = CHAIN_CLIP_FRAMES - CHAIN_CONTEXT_FRAMES - CHAIN_GEIRU_DROP_FRAMES;
    let extra = if has_last_frame {
        CHAIN_GEIRU_DROP_FRAMES
    } else {
        0
    };
    #[allow(clippy::cast_possible_truncation)]
    let rest = (clips - 1) as u32;
    first + rest * step + extra
}

/// Number of `H3-Motion-Context` clips required to cover an exact target frame count `total_frames`
/// (e.g. from a `ControlNet` motion video at 24 fps): `1` when `total_frames <= 192` (`<= 8s` single
/// clip), otherwise the smallest clip count `2..=MAX_CHAIN_CLIPS` whose effective trimmed length
/// (`124 + (n - 1) * 102`, plus `17` when `has_last_frame`) is `>= total_frames`.
#[must_use]
pub fn chain_clips_for_frames(
    total_frames: u32,
    has_last_frame: bool,
    explicit_clips: usize,
) -> usize {
    if explicit_clips >= 2 {
        return explicit_clips.min(MAX_CHAIN_CLIPS);
    }
    let single_max = frames(SINGLE_CLIP_MAX_SECONDS);
    if total_frames <= single_max {
        return 1;
    }
    (2..=MAX_CHAIN_CLIPS)
        .find(|&n| effective_chain_frames(n, has_last_frame) >= total_frames)
        .unwrap_or(MAX_CHAIN_CLIPS)
}

/// Shortest single-clip H3 frame length (`17k + 5`, clamped to `22..=192`) covering `target_frames`.
#[must_use]
pub fn single_clip_frames_covering(target_frames: u32) -> u32 {
    let single_max = frames(SINGLE_CLIP_MAX_SECONDS);
    let clamped = target_frames.clamp(22, single_max);
    let covering = clamped.saturating_sub(5).div_ceil(17) * 17 + 5;
    covering.clamp(22, single_max)
}

/// Exact `(start_frame, frame_count)` slice of a 24 fps `ControlNet` motion video to feed into
/// clip `index` (1-based) of a `total`-clip run targeting `target_frames`.
///
/// For chained runs (`total >= 2`):
/// - Clip 1 receives `[0 .. 141)`: `[0..124)` kept + `[124..141)` Geiru-drop lookahead.
/// - Clip `k >= 2` receives `[(k - 1) * 102 .. (k - 1) * 102 + 141)`: its first 22 frames match
///   Clip `k - 1`'s trailing 22 held context frames, its middle 102 frames generate the new action,
///   and its final 17 frames provide the Geiru-drop lookahead for Clip `k + 1`.
#[must_use]
pub fn control_clip_window(index: usize, total: usize, target_frames: u32) -> (u32, u32) {
    if total <= 1 {
        return (0, single_clip_frames_covering(target_frames));
    }
    let step_idx = u32::try_from(index.saturating_sub(1)).unwrap_or(0);
    (
        step_idx.saturating_mul(CHAIN_STEP_FRAMES),
        CHAIN_CLIP_FRAMES,
    )
}

/// Upload filename inside ComfyUI's `input/` directory for clip `clip_index`'s `ControlNet` slice.
#[must_use]
pub fn control_slice_upload_name(job_id: &str, take_n: u32, clip_index: usize) -> String {
    format!(
        "vd-ctrl-{}-c{clip_index}.mp4",
        crate::job::stem(job_id, take_n)
    )
}

/// Number of `H3-Motion-Context` clips required for a video of `seconds`: `1` for a standard
/// single-clip video (`seconds <= 8` without multiple explicit clip prompts), otherwise the
/// smallest clip count `>= 2` whose effective trimmed length covers `seconds` (or `explicit_clips`
/// when `>= 2`), capped at [`MAX_CHAIN_CLIPS`].
#[must_use]
pub fn chain_clips(seconds: u32, has_last_frame: bool, explicit_clips: usize) -> usize {
    if explicit_clips >= 2 {
        return explicit_clips.min(MAX_CHAIN_CLIPS);
    }
    if seconds <= SINGLE_CLIP_MAX_SECONDS {
        return 1;
    }
    let target = seconds.saturating_mul(FPS);
    (2..=MAX_CHAIN_CLIPS)
        .find(|&n| effective_chain_frames(n, has_last_frame) >= target)
        .unwrap_or(MAX_CHAIN_CLIPS)
}

/// Approximate duration in whole seconds produced by `clips` chained clips (`clips >= 2`),
/// clamped to `1..=config::MAX_SECONDS`.
#[must_use]
pub fn chain_seconds(clips: usize, has_last_frame: bool) -> u32 {
    let frames = effective_chain_frames(clips.clamp(2, MAX_CHAIN_CLIPS), has_last_frame);
    let rounded = (frames + FPS / 2) / FPS;
    rounded.clamp(1, crate::config::MAX_SECONDS)
}

/// Deterministic seed for clip `clip_index` (from 1) in a chained take starting from `base`.
#[must_use]
pub fn chain_seed(base: u64, clip_index: usize) -> u64 {
    let offset = u64::try_from(clip_index.saturating_sub(1)).unwrap_or(0);
    base.wrapping_add(offset) % crate::job::SEEDS
}

/// The name the portable motion-context latent of clip `clip_index` (from 1) of take `take_n`
/// of job `job_id` is uploaded to ComfyUI's `input/` directory under.
#[must_use]
pub fn chain_latent_upload_name(job_id: &str, take_n: u32, clip_index: usize) -> String {
    format!(
        "vd-lat-{}-c{clip_index}.safetensors",
        crate::job::stem(job_id, take_n)
    )
}

/// The number of frames for `seconds`. H3 takes lengths of 17k + 5 frames; this is the shortest
/// one that covers the time. Where that would make the video more than half again as long as
/// asked, it is the one below: one second is 22 frames (0.92 s), not 39 (1.6 s).
#[must_use]
pub fn frames(seconds: u32) -> u32 {
    let asked = seconds * FPS;
    let covering = asked.saturating_sub(5).div_ceil(17) * 17 + 5;
    if covering * 2 > asked * 3 && covering > 22 {
        covering - 17
    } else {
        covering
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Wide,
    Tall,
    Square,
}

impl Shape {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "wide" => Some(Self::Wide),
            "tall" => Some(Self::Tall),
            "square" => Some(Self::Square),
            _ => None,
        }
    }

    /// The shape nearest to a picture of `width` by `height`: square unless one side is
    /// longer than the other by more than a seventh.
    #[must_use]
    pub fn of(width: u32, height: u32) -> Self {
        let (width, height) = (u64::from(width), u64::from(height));
        if width * 7 > height * 8 {
            Self::Wide
        } else if height * 7 > width * 8 {
            Self::Tall
        } else {
            Self::Square
        }
    }

    /// The name ComfyUI's `ResolutionSelector` knows the shape by.
    #[must_use]
    pub fn aspect(self) -> &'static str {
        match self {
            Self::Wide => "16:9 (Widescreen)",
            Self::Tall => "9:16 (Portrait Widescreen)",
            Self::Square => "1:1 (Square)",
        }
    }

    /// How the shape is told to the LLM.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Wide => "16:9, landscape",
            Self::Tall => "9:16, portrait",
            Self::Square => "1:1, square",
        }
    }
}

/// How `MiniMaxH3ReferenceToVideo` scales reference images before conditioning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RefImageSize {
    /// Scale reference images (down only) to match the target video pixel area (faster).
    #[default]
    Match,
    /// Keep up to 2048 px short edge for strongest identity fidelity (slower).
    Max,
}

impl RefImageSize {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "match" => Some(Self::Match),
            "max" => Some(Self::Max),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Max => "max",
        }
    }

    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Match)
    }
}

/// Maximum `RefMod` slots accepted by `MiniMaxH3RefModsLoader`.
pub const MAX_REFMODS: usize = 8;
/// Maximum images bundled into one `MiniMaxH3RefModExtract` call.
pub const MAX_REFMOD_IMAGES: usize = 16;
/// Maximum 24 fps reference videos accepted by `MiniMaxH3ReferenceToVideo` (`<Video 1>`..`<Video 3>`).
pub const MAX_REF_VIDEOS: usize = 3;

/// One 24 fps reference video wired into `MiniMaxH3ReferenceToVideo` via `LoadVideo` -> `GetVideoComponents`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefVideoInput {
    /// Uploaded 24 fps MP4 filename inside ComfyUI's `input/` directory.
    pub video: String,
    /// Wire the clip's soundtrack to `ref_video_audio_N` (`<Audio j>`).
    pub with_audio: bool,
}

/// Upload filename inside ComfyUI's `input/` directory for a job's reference video slot `index` (1-based).
#[must_use]
pub fn ref_video_upload_name(job_id: &str, take_n: u32, index: usize) -> String {
    let stem = crate::job::stem(job_id, take_n);
    format!("vd-refvid-{stem}-{index}.mp4")
}

/// Validates a `RefMod` name selected for video generation (relative path without traversal).
#[must_use]
pub fn valid_refmod_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.len() > 120
        || trimmed == "(none)"
        || trimmed.starts_with('/')
        || trimmed.ends_with('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.chars().any(char::is_control)
    {
        return false;
    }
    trimmed
        .split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// Validates a new `RefMod` name created via `POST /api/refmods` (portable filename stem).
#[must_use]
pub fn valid_new_refmod_name(name: &str) -> bool {
    let trimmed = name.trim();
    (1..=64).contains(&trimmed.len())
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// Optional `MiniMax-H3-Fun-Controlnet` motion control video attached to one video clip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Control<'a> {
    /// Model patch filename inside ComfyUI's `models/model_patches/`.
    pub model_patch: &'a str,
    /// Uploaded MP4 filename inside ComfyUI's `input/` directory for this clip's frame slice.
    pub video: &'a str,
    /// `ControlNet` guidance strength (`0.0..=2.0`).
    pub strength: f64,
}

/// Upload filename inside ComfyUI's `input/` directory for a job's lip-sync speech audio.
#[must_use]
pub fn speech_upload_name(
    job_id: &str,
    take_n: u32,
    clip_index: Option<usize>,
    ext: &str,
) -> String {
    let stem = crate::job::stem(job_id, take_n);
    match clip_index {
        Some(index) => format!("vd-speech-{stem}-c{index}.{ext}"),
        None => format!("vd-speech-{stem}.{ext}"),
    }
}

/// Optional locked lip-sync speech audio anchored onto the `MiniMax` H3 audio stream via
/// `LoadAudio` -> `VAEEncodeAudio` -> `SetLatentNoiseMask(0)` -> `LTXVConcatAVLatent`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeechAudio<'a> {
    /// Uploaded audio filename inside ComfyUI's `input/` directory.
    pub audio: &'a str,
    /// Optional leading silence in seconds before speech begins (`0.0` = start at frame 0).
    pub start_secs: f64,
}

/// What one video is made from. The pictures are names ComfyUI knows (already uploaded).
#[derive(Debug, Clone, PartialEq)]
pub struct Shot<'a> {
    pub prompt: &'a str,
    pub seed: u64,
    pub seconds: u32,
    /// Explicit single-clip H3 frame count (`17k + 5`) overriding `frames(seconds)` when set.
    pub length_frames: Option<u32>,
    pub shape: Shape,
    pub megapixels: f64,
    pub ref_image_size: RefImageSize,
    pub first: Option<&'a str>,
    pub last: Option<&'a str>,
    /// Reference pictures; the prompt calls them `<Picture 1>`, `<Picture 2>`, ...
    pub refs: &'a [String],
    /// Reference 24 fps videos; the prompt calls them `<Video 1>`, `<Video 2>`, `<Video 3>`.
    pub ref_videos: &'a [RefVideoInput],
    /// Pre-encoded `RefMod` names loaded from `ComfyUI/models/refmods/` via `MiniMaxH3RefModsLoader`.
    pub refmods: &'a [String],
    /// Optional `LoRAs` chained onto the video model via `LoraLoaderModelOnly`.
    pub loras: &'a [Lora],
    /// Optional `MiniMax-H3-Fun-Controlnet` motion control applied onto the video model.
    pub control: Option<Control<'a>>,
    /// Optional locked lip-sync speech audio anchored onto the H3 audio latent stream.
    pub speech: Option<SpeechAudio<'a>>,
    /// Where ComfyUI saves, without the counter and the extension.
    pub prefix: &'a str,
}

/// Position and portable latent wiring for one clip of an `H3-Motion-Context` chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainClip<'a> {
    /// 1-based clip index (`1..=total`).
    pub index: usize,
    /// Total clips in the chain (`>= 2`).
    pub total: usize,
    /// Uploaded filename of the previous clip's `.safetensors` latent in ComfyUI's `input/`
    /// folder (`None` for clip 1).
    pub prev_latent: Option<&'a str>,
    /// Output filename prefix for `MiniMaxH3MotionContextSaveLatent` (`None` on the final clip).
    pub save_latent_prefix: Option<&'a str>,
    /// Keep the tail 17 frames on the final clip so a pinned `last_frame` lands intact.
    pub keep_tail: bool,
}

const UNET: &str = "136";
const TEXT_ENCODER: &str = "137";
const AUDIO_VAE: &str = "124";
const SIZE: &str = "115";
const TAKE: &str = "133";
const VIDEO_VAE: &str = "123";
const VOLUME: &str = "volume";
const LOAD_LATENT: &str = "load_lat";
const MOTION_CONTEXT: &str = "mc";
const SAVE_LATENT: &str = "save_lat";
const TRIM: &str = "trim";
const REFMODS_LOAD: &str = "refmods_load";
const REFMODS_APPLY: &str = "refmods_apply";
const CTRL_PATCH: &str = "ctrl_patch";
const CTRL_VIDEO: &str = "ctrl_vid";
const CTRL_COMP: &str = "ctrl_comp";
const CTRL_APPLY: &str = "ctrl_apply";
const SPARSE_ATTN: &str = "sparse_attn";
const SPARSE_HOLD: &str = "sparse_hold";
const LOAD_SPEECH: &str = "load_speech";
const SPEECH_PAD: &str = "speech_pad";
const SPEECH_CONCAT: &str = "speech_concat";
const ENCODE_SPEECH: &str = "enc_speech";
const SPEECH_MASK: &str = "speech_mask";
const LOCK_SPEECH: &str = "lock_speech";
const CONCAT_AV: &str = "concat_av";

fn link(node: &str, slot: u32) -> Value {
    json!([node, slot])
}

fn node(graph: &mut Map<String, Value>, id: &str, class: &str, inputs: Value) {
    let mut node = Map::new();
    node.insert("class_type".into(), class.into());
    node.insert("inputs".into(), inputs);
    graph.insert(id.into(), Value::Object(node));
}

/// Loads a picture and fits it to the frame, cropping around the centre.
fn frame(graph: &mut Map<String, Value>, key: &str, image: &str) -> Value {
    let (load, fit) = (format!("load_{key}"), format!("fit_{key}"));
    node(graph, &load, "LoadImage", json!({"image": image}));
    node(
        graph,
        &fit,
        "ResizeImageMaskNode",
        json!({
            "input": link(&load, 0),
            "resize_type": "scale dimensions",
            "resize_type.width": link(SIZE, 0),
            "resize_type.height": link(SIZE, 1),
            "resize_type.crop": "center",
            // nearest-exact turns the edges of a large picture into steps
            "scale_method": "area",
        }),
    );
    link(&fit, 0)
}

/// The models and the size of the frame. Returns the link to the loaded model output
/// (`UNET`, tailed by any `LoraLoaderModelOnly` and `BlockSparseAttention` nodes, before
/// optional `MiniMaxH3SparseHold` and `MiniMaxH3FunControlNetApply` patching).
fn loaders(g: &mut Map<String, Value>, model: &Model, choice: &Choice, shot: &Shot) -> Value {
    node(
        g,
        UNET,
        "UNETLoader",
        json!({"unet_name": choice.unet, "weight_dtype": "default"}),
    );
    let mut loaded = link(UNET, 0);
    for (n, lora) in shot.loras.iter().enumerate() {
        let id = format!("lora_{}", n + 1);
        node(
            g,
            &id,
            "LoraLoaderModelOnly",
            json!({"model": loaded, "lora_name": lora.file, "strength_model": lora.strength}),
        );
        loaded = link(&id, 0);
    }
    if let Some(sa) = &model.sparse_attention {
        node(
            g,
            SPARSE_ATTN,
            "BlockSparseAttention",
            json!({
                "model": loaded,
                "selection": "sol-attn",
                "selection.tau": sa.tau,
                "start_percent": sa.start_percent,
                "end_percent": sa.end_percent,
                "dense_blocks": sa.dense_blocks,
                "min_tokens": sa.min_tokens,
                "extra_tokens": sa.extra_tokens,
                "sink_conditioning": sa.sink_conditioning,
                "verbose": false,
            }),
        );
        loaded = link(SPARSE_ATTN, 0);
    }
    node(
        g,
        TEXT_ENCODER,
        "CLIPLoader",
        json!({"clip_name": model.text_encoder, "type": "minimax", "device": "default"}),
    );
    node(
        g,
        VIDEO_VAE,
        "VAELoader",
        json!({"vae_name": model.video_vae}),
    );
    node(
        g,
        AUDIO_VAE,
        "VAELoader",
        json!({"vae_name": model.audio_vae}),
    );
    node(
        g,
        SIZE,
        "ResolutionSelector",
        json!({"aspect_ratio": shot.shape.aspect(), "megapixels": shot.megapixels, "multiple": 32}),
    );
    loaded
}

/// Attaches `MiniMaxH3FunControlNetApply` after any `BlockSparseAttention` / `MiniMaxH3SparseHold`
/// patches so `FunControlNet` chains onto the sparse attention block patches instead of being
/// overwritten by `BlockSparseAttention`.
fn apply_control(
    g: &mut Map<String, Value>,
    mut loaded: Value,
    control: Option<Control<'_>>,
) -> Value {
    if let Some(ctrl) = control {
        node(
            g,
            CTRL_PATCH,
            "ModelPatchLoader",
            json!({"name": ctrl.model_patch}),
        );
        node(g, CTRL_VIDEO, "LoadVideo", json!({"file": ctrl.video}));
        node(
            g,
            CTRL_COMP,
            "GetVideoComponents",
            json!({"video": link(CTRL_VIDEO, 0)}),
        );
        node(
            g,
            CTRL_APPLY,
            "MiniMaxH3FunControlNetApply",
            json!({
                "model": loaded,
                "model_patch": link(CTRL_PATCH, 0),
                "vae": link(VIDEO_VAE, 0),
                "strength": ctrl.strength,
                "start_percent": 0.0,
                "end_percent": 1.0,
                "control_video": link(CTRL_COMP, 0),
            }),
        );
        loaded = link(CTRL_APPLY, 0);
    }
    loaded
}

fn attach_refmods(g: &mut Map<String, Value>, conditioning: Value, refmods: &[String]) -> Value {
    if refmods.is_empty() {
        return conditioning;
    }
    let mut loader_inputs = Map::new();
    loader_inputs.insert("show_info".into(), json!(false));
    for i in 0..MAX_REFMODS {
        let slot = i + 1;
        let name = refmods.get(i).map_or("(none)", String::as_str);
        loader_inputs.insert(format!("mod_{slot}"), json!(name));
        loader_inputs.insert(format!("strength_{slot}"), json!(1.0));
        loader_inputs.insert(format!("copies_{slot}"), json!(1));
    }
    node(
        g,
        REFMODS_LOAD,
        "MiniMaxH3RefModsLoader",
        Value::Object(loader_inputs),
    );
    node(
        g,
        REFMODS_APPLY,
        "MiniMaxH3RefModApply",
        json!({
            "conditioning": conditioning,
            "mods": link(REFMODS_LOAD, 0),
            "override": false,
            "retention": 1.0,
            "curve_direction": "constant",
            "scramble_seed": -1,
            "curve_shape": "linear",
            "curve_value": 1.0,
        }),
    );
    link(REFMODS_APPLY, 0)
}

/// Standalone `MiniMaxH3RefModExtract` graph that encodes `images` (already uploaded to ComfyUI)
/// into a reusable `Full Reference` (`separate` image refs) `.safetensors` `RefMod` bundle.
#[must_use]
pub fn refmod_extract_graph(
    video_vae: &str,
    name: &str,
    subfolder: &str,
    description: &str,
    images: &[String],
    resolution: u32,
) -> Value {
    let mut g = Map::new();
    node(&mut g, "vae", "VAELoader", json!({"vae_name": video_vae}));
    let mut extract = json!({
        "name": name,
        "mode": "Full Reference",
        "concept_type": "identity",
        "background_retention": 0.0,
        "ref_resolution": resolution,
        "pool_h": 16,
        "pool_w": 16,
        "latent_frames": 16,
        "identity": 0,
        "merge": false,
        "motion_only": false,
        "multiplier": 1,
        "max_tokens": 0,
        "description": description,
        "save": true,
        "image_refs": "separate",
        "vae": link("vae", 0),
    });
    if !subfolder.is_empty() {
        extract["subfolder"] = json!(subfolder);
    }
    for (n, image) in images.iter().enumerate() {
        let load = format!("load_{}", n + 1);
        node(&mut g, &load, "LoadImage", json!({"image": image}));
        extract[format!("refs_image.ref_image_{n}")] = link(&load, 0);
    }
    node(&mut g, "extract", "MiniMaxH3RefModExtract", extract);
    Value::Object(g)
}

/// Builds a ComfyUI graph that loads an existing `RefMod` and decodes its visual latent tensors
/// (`indices`) through `MiniMaxH3RefModInspect` + `VAELoader`, saving each frame as a PNG under
/// the hidden [`crate::job::OUTPUT_DIR`] folder for `GET /view` retrieval.
#[must_use]
pub fn refmod_decode_graph(
    video_vae: &str,
    name: &str,
    indices: &[usize],
    prefix_stem: &str,
) -> Value {
    let mut g = Map::new();
    let mut loader = Map::new();
    loader.insert("show_info".into(), json!(false));
    for slot in 1..=MAX_REFMODS {
        let value = if slot == 1 { name } else { "(none)" };
        loader.insert(format!("mod_{slot}"), json!(value));
        loader.insert(format!("strength_{slot}"), json!(1.0));
        loader.insert(format!("copies_{slot}"), json!(1));
    }
    node(
        &mut g,
        "loader",
        "MiniMaxH3RefModsLoader",
        Value::Object(loader),
    );
    node(&mut g, "vae", "VAELoader", json!({"vae_name": video_vae}));
    for (pos, &member_idx) in indices.iter().enumerate() {
        let k = pos + 1;
        let inspect_id = format!("inspect_{k}");
        node(
            &mut g,
            &inspect_id,
            "MiniMaxH3RefModInspect",
            json!({
                "mods": link("loader", 0),
                "index": member_idx,
                "preview": "stored",
                "strength": 1.0,
                "vae": link("vae", 0),
                "visual_preview": "first_frame",
            }),
        );
        let save_id = format!("save_{k}");
        node(
            &mut g,
            &save_id,
            "SaveImage",
            json!({
                "images": link(&inspect_id, 1),
                "filename_prefix": format!("{}/{prefix_stem}_m{k:02}", crate::job::OUTPUT_DIR),
            }),
        );
    }
    Value::Object(g)
}

/// Filters and orders ComfyUI output filenames saved by [`refmod_decode_graph`] by member index.
#[must_use]
pub fn order_decoded_refmod_files(files: &[String], prefix_stem: &str) -> Vec<String> {
    let needle = format!("{}/{prefix_stem}_m", crate::job::OUTPUT_DIR);
    let mut matched: Vec<(usize, String)> = files
        .iter()
        .filter_map(|file| {
            let rest = file.strip_prefix(&needle)?;
            let (digits, _) = rest.split_once('_')?;
            let order = digits.parse::<usize>().ok()?;
            (order > 0).then(|| (order, file.clone()))
        })
        .collect();
    matched.sort_by_key(|(order, _)| *order);
    matched.into_iter().map(|(_, file)| file).collect()
}

fn take_with_length(
    g: &mut Map<String, Value>,
    shot: &Shot,
    length: u32,
    first: Option<&str>,
    last: Option<&str>,
) -> Value {
    let mut take = json!({
        "clip": link(TEXT_ENCODER, 0),
        "vae": link(VIDEO_VAE, 0),
        "prompt": shot.prompt,
        "width": link(SIZE, 0),
        "height": link(SIZE, 1),
        "length": length,
    });
    if shot.refs.is_empty() && shot.ref_videos.is_empty() {
        if let Some(first) = first {
            take["first_frame"] = frame(g, "first", first);
        }
        if let Some(last) = last {
            take["last_frame"] = frame(g, "last", last);
        }
        node(g, TAKE, "MiniMaxH3ImageToVideo", take);
        return attach_refmods(g, link(TAKE, 0), shot.refmods);
    }
    for (n, image) in shot.refs.iter().enumerate() {
        let load = format!("load_ref{}", n + 1);
        node(g, &load, "LoadImage", json!({"image": image}));
        // the node names its pictures from 0 (ref_image_0 is <Picture 1>)
        take[format!("ref_images.ref_image_{n}")] = link(&load, 0);
    }
    let mut needs_audio_vae = false;
    for (n, rv) in shot.ref_videos.iter().take(MAX_REF_VIDEOS).enumerate() {
        let index = n + 1;
        let load = format!("load_refvid{index}");
        let comp = format!("comp_refvid{index}");
        node(g, &load, "LoadVideo", json!({"file": rv.video}));
        node(
            g,
            &comp,
            "GetVideoComponents",
            json!({"video": link(&load, 0)}),
        );
        // the node names its videos from 0 (ref_video_0 is <Video 1>)
        take[format!("ref_videos.ref_video_{n}")] = link(&comp, 0);
        if rv.with_audio {
            needs_audio_vae = true;
            take[format!("ref_video_audios.ref_video_audio_{n}")] = link(&comp, 1);
        }
    }
    if needs_audio_vae {
        take["audio_vae"] = link(AUDIO_VAE, 0);
    }
    take["ref_image_size"] = json!(shot.ref_image_size.as_str());
    node(g, TAKE, "MiniMaxH3ReferenceToVideo", take);
    let mut conditioning = link(TAKE, 0);
    for (key, index, image) in [("first", 0, first), ("last", -1, last)] {
        let Some(image) = image else { continue };
        let picture = frame(g, key, image);
        let guide = format!("pin_{key}");
        node(
            g,
            &guide,
            "MiniMaxH3AddGuide",
            json!({
                "positive": conditioning,
                "latent": link(TAKE, 1),
                "frame_idx": index,
                "vae": link(VIDEO_VAE, 0),
                "image": picture,
            }),
        );
        conditioning = link(&guide, 0);
    }
    attach_refmods(g, conditioning, shot.refmods)
}

/// The prompt and the pictures. Answers with the conditioning the sampler is guided by.
///
/// Without reference pictures the first and last pictures go to `MiniMaxH3ImageToVideo`. With
/// them `MiniMaxH3ReferenceToVideo` takes the references, and the first and last pictures are
/// pinned to frame 0 and frame -1 with `MiniMaxH3AddGuide`.
fn take(g: &mut Map<String, Value>, shot: &Shot) -> Value {
    let length = shot.length_frames.unwrap_or_else(|| frames(shot.seconds));
    take_with_length(g, shot, length, shot.first, shot.last)
}

/// The sound `decoded` turned up or down by `volume_db`. At 0 it is left as it is, and the
/// graph is the one of a model that has no volume of its own.
fn sound(g: &mut Map<String, Value>, volume_db: i32, decoded: Value) -> Value {
    if volume_db == 0 {
        return decoded;
    }
    node(
        g,
        VOLUME,
        "AudioAdjustVolume",
        json!({"audio": decoded, "volume": volume_db}),
    );
    link(VOLUME, 0)
}

/// Wires the sampler (`BasicGuider`, `BasicScheduler`, `KSamplerSelect`, `RandomNoise`,
/// `SamplerCustomAdvanced`) and both VAE decoders onto `conditioning` and `latent_image`.
fn sample_and_decode(
    g: &mut Map<String, Value>,
    choice: &Choice,
    loaded_model: &Value,
    seed: u64,
    conditioning: &Value,
    latent_image: &Value,
) {
    node(
        g,
        "130",
        "BasicGuider",
        json!({"model": loaded_model, "conditioning": conditioning}),
    );
    node(
        g,
        "128",
        "BasicScheduler",
        json!({"model": loaded_model, "scheduler": choice.scheduler, "steps": choice.steps, "denoise": 1.0}),
    );
    node(
        g,
        "127",
        "KSamplerSelect",
        json!({"sampler_name": choice.sampler}),
    );
    node(g, "131", "RandomNoise", json!({"noise_seed": seed}));
    node(
        g,
        "129",
        "SamplerCustomAdvanced",
        json!({
            "noise": link("131", 0),
            "guider": link("130", 0),
            "sampler": link("127", 0),
            "sigmas": link("128", 0),
            "latent_image": latent_image,
        }),
    );
    node(
        g,
        "126",
        "VAEDecode",
        json!({"samples": link("129", 0), "vae": link(VIDEO_VAE, 0)}),
    );
    node(
        g,
        "125",
        "VAEDecodeAudio",
        json!({"samples": link("129", 0), "vae": link(AUDIO_VAE, 0)}),
    );
}

/// Wires `AudioAdjustVolume` (when non-zero), `CreateVideo`, and `SaveVideo`.
fn save_video(
    g: &mut Map<String, Value>,
    volume_db: i32,
    images: &Value,
    decoded_audio: Value,
    prefix: &str,
) {
    let audio = sound(g, volume_db, decoded_audio);
    node(
        g,
        "132",
        "CreateVideo",
        json!({"images": images, "audio": audio, "fps": f64::from(FPS), "bit_depth": 8}),
    );
    node(
        g,
        "92",
        "SaveVideo",
        json!({"video": link("132", 0), "filename_prefix": prefix, "format": "auto", "format.codec": "auto"}),
    );
}

/// Replaces the audio stream of `av_latent` with the locked speech audio latent (`noise_mask = 0`)
/// using stock ComfyUI nodes (`LoadAudio`, `VAEEncodeAudio`, `SolidMask`, `SetLatentNoiseMask`,
/// `LTXVConcatAVLatent`). Preserves any existing video `noise_mask` (such as Motion Context hold).
fn attach_speech(
    g: &mut Map<String, Value>,
    av_latent: Value,
    speech: Option<SpeechAudio<'_>>,
) -> Value {
    let Some(sp) = speech else {
        return av_latent;
    };
    node(g, LOAD_SPEECH, "LoadAudio", json!({"audio": sp.audio}));
    let audio_link = if sp.start_secs > 1e-3 {
        node(
            g,
            SPEECH_PAD,
            "EmptyAudio",
            json!({
                "duration": sp.start_secs,
                "sample_rate": 32_000,
                "channels": 2,
            }),
        );
        node(
            g,
            SPEECH_CONCAT,
            "AudioConcat",
            json!({
                "audio1": link(SPEECH_PAD, 0),
                "audio2": link(LOAD_SPEECH, 0),
                "direction": "after",
            }),
        );
        link(SPEECH_CONCAT, 0)
    } else {
        link(LOAD_SPEECH, 0)
    };
    node(
        g,
        ENCODE_SPEECH,
        "VAEEncodeAudio",
        json!({"audio": audio_link, "vae": link(AUDIO_VAE, 0)}),
    );
    node(
        g,
        SPEECH_MASK,
        "SolidMask",
        json!({"value": 0.0, "width": 1, "height": 1}),
    );
    node(
        g,
        LOCK_SPEECH,
        "SetLatentNoiseMask",
        json!({
            "samples": link(ENCODE_SPEECH, 0),
            "mask": link(SPEECH_MASK, 0),
        }),
    );
    node(
        g,
        CONCAT_AV,
        "LTXVConcatAVLatent",
        json!({
            "video_latent": av_latent,
            "audio_latent": link(LOCK_SPEECH, 0),
        }),
    );
    link(CONCAT_AV, 0)
}

/// The graph for `POST /prompt`: `shot`, made with the video model `choice` and the files
/// every choice shares.
#[must_use]
pub fn graph(model: &Model, choice: &Choice, shot: &Shot) -> Value {
    let mut g = Map::new();
    let loaded_model = loaders(&mut g, model, choice, shot);
    let loaded_model = apply_control(&mut g, loaded_model, shot.control);
    let conditioning = take(&mut g, shot);
    let latent_image = attach_speech(&mut g, link(TAKE, 1), shot.speech);
    sample_and_decode(
        &mut g,
        choice,
        &loaded_model,
        shot.seed,
        &conditioning,
        &latent_image,
    );
    let volume_db = if shot.speech.is_some() {
        0
    } else {
        choice.volume_db
    };
    save_video(
        &mut g,
        volume_db,
        &link("126", 0),
        link("125", 0),
        shot.prefix,
    );
    Value::Object(g)
}

/// The graph for one clip of an `H3-Motion-Context` v0.8 chain (`hold="masked"`,
/// `context_length="22"`, `geiru_drop=true`, `sound_release=12`, portable `input/` latent).
///
/// `shot.first` is applied only on clip 1 (`clip.index == 1`), and `shot.last` only on the
/// final clip (`clip.index == clip.total`). When `clip.keep_tail` is true (e.g. a pinned final
/// keyframe), `MiniMaxH3MotionContextTrim` omits `geiru_drop` so the last 17 frames stay intact
/// while `MiniMaxH3MotionContext` keeps `geiru_drop: true` to match the previous clip's trim.
#[must_use]
pub fn chain_graph(model: &Model, choice: &Choice, shot: &Shot, clip: &ChainClip<'_>) -> Value {
    let mut g = Map::new();
    let mut loaded_model = loaders(&mut g, model, choice, shot);
    let first = (clip.index == 1).then_some(shot.first).flatten();
    let last = (clip.index == clip.total).then_some(shot.last).flatten();
    let conditioning = take_with_length(&mut g, shot, CHAIN_CLIP_FRAMES, first, last);
    node(
        &mut g,
        LOAD_LATENT,
        "MiniMaxH3MotionContextLoadLatent",
        json!({
            "latent_path": clip.prev_latent.unwrap_or(""),
            "clip_index": clip.index.saturating_sub(1),
            "stock_format": false,
            "folder": "input",
        }),
    );
    node(
        &mut g,
        MOTION_CONTEXT,
        "MiniMaxH3MotionContext",
        json!({
            "conditioning": conditioning,
            "vae": link(VIDEO_VAE, 0),
            "latent": link(TAKE, 1),
            "context_length": "22",
            "audio_context_length": 18,
            "hold": "masked",
            "geiru_drop": true,
            "sound_release": 12,
            "context_latent": link(LOAD_LATENT, 0),
        }),
    );
    if let Some(sa) = &model.sparse_attention {
        node(
            &mut g,
            SPARSE_HOLD,
            "MiniMaxH3SparseHold",
            json!({
                "model": loaded_model,
                "hold_frames": link(MOTION_CONTEXT, 1),
                "dense_after": sa.dense_after,
            }),
        );
        loaded_model = link(SPARSE_HOLD, 0);
    }
    loaded_model = apply_control(&mut g, loaded_model, shot.control);
    let latent_image = attach_speech(&mut g, link(MOTION_CONTEXT, 2), shot.speech);
    sample_and_decode(
        &mut g,
        choice,
        &loaded_model,
        shot.seed,
        &link(MOTION_CONTEXT, 0),
        &latent_image,
    );
    if let Some(save_prefix) = clip.save_latent_prefix {
        node(
            &mut g,
            SAVE_LATENT,
            "MiniMaxH3MotionContextSaveLatent",
            json!({
                "latent": link("129", 0),
                "filename_prefix": save_prefix,
                "clip_index": clip.index,
                "pin_frames": link(MOTION_CONTEXT, 1),
                "geiru_drop": link(MOTION_CONTEXT, 3),
            }),
        );
    }
    let mut trim_inputs = json!({
        "images": link("126", 0),
        "trim_frames": link(MOTION_CONTEXT, 1),
        "audio": link("125", 0),
        "fps": f64::from(FPS),
        "level_first_frame": false,
        "match_tail": true,
    });
    if !clip.keep_tail {
        trim_inputs["geiru_drop"] = link(MOTION_CONTEXT, 3);
    }
    node(&mut g, TRIM, "MiniMaxH3MotionContextTrim", trim_inputs);
    let volume_db = if shot.speech.is_some() {
        0
    } else {
        choice.volume_db
    };
    save_video(
        &mut g,
        volume_db,
        &link(TRIM, 0),
        link(TRIM, 1),
        shot.prefix,
    );
    Value::Object(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(unet: &str, steps: u32, sampler: &str, scheduler: &str) -> Choice {
        Choice {
            name: unet.into(),
            unet: unet.into(),
            steps,
            sampler: sampler.into(),
            scheduler: scheduler.into(),
            volume_db: 0,
        }
    }

    /// The graph for `shot`, made with the first of two models on offer.
    fn graph(shot: &Shot) -> Value {
        super::graph(&model(), &model().choices[0], shot)
    }

    fn model() -> Model {
        Model {
            text_encoder: "te.safetensors".into(),
            video_vae: "vae.safetensors".into(),
            audio_vae: "audio.safetensors".into(),
            sparse_attention: None,
            choices: vec![
                choice("unet.safetensors", 8, "euler", "simple"),
                choice("model-b.safetensors", 20, "lcm", "beta"),
            ],
            formerly: crate::config::Formerly::new(),
        }
    }

    fn shot<'a>(first: Option<&'a str>, last: Option<&'a str>, refs: &'a [String]) -> Shot<'a> {
        Shot {
            prompt: "a cat",
            seed: 7,
            seconds: 5,
            length_frames: None,
            shape: Shape::Wide,
            megapixels: 0.4,
            ref_image_size: RefImageSize::Match,
            first,
            last,
            refs,
            ref_videos: &[],
            refmods: &[],
            loras: &[],
            control: None,
            speech: None,
            prefix: "video/desk/j1",
        }
    }

    /// Every `[node, slot]` in the graph, as (from, input name, to).
    fn links(graph: &Value) -> Vec<(String, String, String)> {
        let mut found = Vec::new();
        for (id, node) in graph.as_object().expect("a graph is an object") {
            for (name, value) in node["inputs"].as_object().expect("inputs") {
                if let Some([to, _slot]) = value.as_array().map(Vec::as_slice) {
                    found.push((
                        id.clone(),
                        name.clone(),
                        to.as_str().expect("id").to_owned(),
                    ));
                }
            }
        }
        found
    }

    #[test]
    fn the_length_is_the_shortest_17k_plus_5_that_covers_the_time() {
        for (seconds, expected) in [(2, 56), (3, 73), (5, 124), (8, 192), (10, 243), (15, 362)] {
            assert_eq!(frames(seconds), expected, "{seconds} s");
        }
        for seconds in 2..=crate::config::MAX_SECONDS {
            assert_eq!((frames(seconds) - 5) % 17, 0, "{seconds} s is on the grid");
            assert!(frames(seconds) >= seconds * FPS, "{seconds} s is covered");
            assert!(
                frames(seconds) < seconds * FPS + 17,
                "{seconds} s: the shortest"
            );
        }
    }

    #[test]
    fn one_second_is_the_length_nearest_to_it() {
        // covering it would take 39 frames, 1.6 seconds
        assert_eq!(frames(1), 22);
        for seconds in 1..=crate::config::MAX_SECONDS {
            assert!(
                frames(seconds) * 2 <= seconds * FPS * 3,
                "{seconds} s is not made half again as long as asked"
            );
        }
    }

    #[test]
    fn words_alone_make_a_video_without_any_picture() {
        let g = graph(&shot(None, None, &[]));
        assert_eq!(g[TAKE]["class_type"], "MiniMaxH3ImageToVideo");
        let inputs = g[TAKE]["inputs"].as_object().expect("inputs");
        assert!(
            !inputs.contains_key("first_frame") && !inputs.contains_key("last_frame"),
            "{inputs:?}"
        );
        assert_eq!(inputs["prompt"], "a cat");
        assert_eq!(inputs["length"], 124);
        assert_eq!(g["130"]["inputs"]["conditioning"], json!([TAKE, 0]));
        assert!(
            g.as_object()
                .expect("graph")
                .values()
                .all(|n| n["class_type"] != "LoadImage"),
            "no picture is loaded"
        );
    }

    #[test]
    fn the_first_and_last_pictures_become_the_ends_of_the_video() {
        let g = graph(&shot(Some("a.png"), Some("b.png"), &[]));
        assert_eq!(g[TAKE]["class_type"], "MiniMaxH3ImageToVideo");
        assert_eq!(g[TAKE]["inputs"]["first_frame"], json!(["fit_first", 0]));
        assert_eq!(g[TAKE]["inputs"]["last_frame"], json!(["fit_last", 0]));
        assert_eq!(g["load_first"]["inputs"]["image"], "a.png");
        assert_eq!(g["load_last"]["inputs"]["image"], "b.png");
        let fit = &g["fit_last"]["inputs"];
        assert_eq!(fit["input"], json!(["load_last", 0]));
        assert_eq!(fit["resize_type.width"], json!([SIZE, 0]));
        assert_eq!(fit["resize_type.height"], json!([SIZE, 1]));
        assert_eq!(fit["scale_method"], "area");
    }

    #[test]
    fn one_end_can_be_given_alone() {
        let g = graph(&shot(None, Some("b.png"), &[]));
        let inputs = g[TAKE]["inputs"].as_object().expect("inputs");
        assert!(!inputs.contains_key("first_frame"), "{inputs:?}");
        assert_eq!(inputs["last_frame"], json!(["fit_last", 0]));
        assert!(g.get("load_first").is_none(), "nothing is loaded for it");
    }

    #[test]
    fn reference_pictures_are_numbered_and_the_ends_are_pinned_after_them() {
        let refs = ["sheet.png".to_owned(), "room.png".to_owned()];
        let g = graph(&shot(Some("a.png"), Some("b.png"), &refs));
        assert_eq!(g[TAKE]["class_type"], "MiniMaxH3ReferenceToVideo");
        let take = &g[TAKE]["inputs"];
        // the node counts its pictures from 0; the prompt calls the first one <Picture 1>
        assert_eq!(take["ref_images.ref_image_0"], json!(["load_ref1", 0]));
        assert_eq!(take["ref_images.ref_image_1"], json!(["load_ref2", 0]));
        assert!(take.get("ref_images.ref_image_2").is_none(), "{take}");
        assert_eq!(g["load_ref2"]["inputs"]["image"], "room.png");
        assert_eq!(take["ref_image_size"], "match");
        let mut max_shot = shot(Some("a.png"), Some("b.png"), &refs);
        max_shot.ref_image_size = RefImageSize::Max;
        let g_max = graph(&max_shot);
        assert_eq!(
            g_max[TAKE]["inputs"]["ref_image_size"], "max",
            "RefImageSize::Max passes max through to MiniMaxH3ReferenceToVideo"
        );
        assert_eq!(RefImageSize::parse("match"), Some(RefImageSize::Match));
        assert_eq!(RefImageSize::parse("max"), Some(RefImageSize::Max));
        assert_eq!(RefImageSize::parse("other"), None);
        assert!(take.get("first_frame").is_none(), "the ends are guides");

        let first = &g["pin_first"]["inputs"];
        assert_eq!(g["pin_first"]["class_type"], "MiniMaxH3AddGuide");
        assert_eq!(first["frame_idx"], 0);
        assert_eq!(first["positive"], json!([TAKE, 0]));
        assert_eq!(first["latent"], json!([TAKE, 1]));
        assert_eq!(first["image"], json!(["fit_first", 0]));
        let last = &g["pin_last"]["inputs"];
        assert_eq!(last["frame_idx"], -1);
        assert_eq!(last["positive"], json!(["pin_first", 0]), "chained");
        assert_eq!(g["130"]["inputs"]["conditioning"], json!(["pin_last", 0]));
        assert_eq!(g["129"]["inputs"]["latent_image"], json!([TAKE, 1]));
    }

    #[test]
    fn reference_pictures_alone_need_no_guide() {
        let refs = ["sheet.png".to_owned()];
        let g = graph(&shot(None, None, &refs));
        assert_eq!(g["130"]["inputs"]["conditioning"], json!([TAKE, 0]));
        assert!(
            g.get("pin_first").is_none() && g.get("pin_last").is_none(),
            "no guide"
        );
        let only_last = graph(&shot(None, Some("b.png"), &refs));
        assert_eq!(
            only_last["pin_last"]["inputs"]["positive"],
            json!([TAKE, 0])
        );
        assert_eq!(
            only_last["130"]["inputs"]["conditioning"],
            json!(["pin_last", 0])
        );
    }

    #[test]
    fn the_models_the_seed_the_shape_and_the_file_name_are_placed() {
        let mut tall = shot(None, None, &[]);
        tall.shape = Shape::Tall;
        tall.seconds = 3;
        let g = graph(&tall);
        assert_eq!(g[UNET]["inputs"]["unet_name"], "unet.safetensors");
        assert_eq!(g[TEXT_ENCODER]["inputs"]["clip_name"], "te.safetensors");
        assert_eq!(g[VIDEO_VAE]["inputs"]["vae_name"], "vae.safetensors");
        assert_eq!(g[AUDIO_VAE]["inputs"]["vae_name"], "audio.safetensors");
        assert_eq!(g["128"]["inputs"]["steps"], 8);
        assert_eq!(g["128"]["inputs"]["scheduler"], "simple");
        assert_eq!(g["127"]["inputs"]["sampler_name"], "euler");
        assert_eq!(g["131"]["inputs"]["noise_seed"], 7);
        assert_eq!(
            g[SIZE]["inputs"]["aspect_ratio"],
            "9:16 (Portrait Widescreen)"
        );
        assert_eq!(g[SIZE]["inputs"]["megapixels"], 0.4);
        assert_eq!(g[TAKE]["inputs"]["length"], 73);
        assert_eq!(g["92"]["inputs"]["filename_prefix"], "video/desk/j1");
    }

    #[test]
    fn the_video_model_that_was_chosen_is_loaded_and_sampled_its_own_way() {
        let (model, none) = (model(), shot(None, None, &[]));
        let g = super::graph(&model, &model.choices[1], &none);
        assert_eq!(g[UNET]["inputs"]["unet_name"], "model-b.safetensors");
        assert_eq!(g["128"]["inputs"]["steps"], 20);
        assert_eq!(g["128"]["inputs"]["scheduler"], "beta");
        assert_eq!(g["127"]["inputs"]["sampler_name"], "lcm");
        // the files every choice shares, and the rest of the graph, are the same
        assert_eq!(g[TEXT_ENCODER]["inputs"]["clip_name"], "te.safetensors");
        let mut other = graph(&none);
        other[UNET]["inputs"]["unet_name"] = "model-b.safetensors".into();
        other["128"]["inputs"]["steps"] = 20.into();
        other["128"]["inputs"]["scheduler"] = "beta".into();
        other["127"]["inputs"]["sampler_name"] = "lcm".into();
        assert_eq!(g, other, "nothing else depends on the choice");
    }

    /// The graph of every kind: words alone, the first and the last pictures in each of their
    /// four ways, with reference pictures and without.
    fn every_kind(model: &Model, choice: &Choice) -> Vec<Value> {
        let refs = ["sheet.png".to_owned()];
        let none: [String; 0] = [];
        let mut graphs = Vec::new();
        for refs in [&none[..], &refs[..]] {
            for first in [None, Some("a.png")] {
                for last in [None, Some("b.png")] {
                    graphs.push(super::graph(model, choice, &shot(first, last, refs)));
                }
            }
        }
        graphs
    }

    #[test]
    fn the_sound_goes_into_the_video_as_it_is_decoded_for_a_model_that_leaves_it_be() {
        let model = model();
        for g in every_kind(&model, &model.choices[0]) {
            assert_eq!(g["132"]["inputs"]["audio"], json!(["125", 0]));
            let classes = g.as_object().expect("graph").values();
            assert!(
                classes
                    .into_iter()
                    .all(|n| n["class_type"] != "AudioAdjustVolume"),
                "{g}"
            );
        }
    }

    #[test]
    fn the_sound_is_turned_down_between_its_decoding_and_the_video_for_a_quieter_model() {
        let mut model = model();
        model.choices[1].volume_db = -6;
        let loud = every_kind(&model, &model.choices[0]);
        for (n, g) in every_kind(&model, &model.choices[1])
            .into_iter()
            .enumerate()
        {
            let to = g["132"]["inputs"]["audio"][0].as_str().expect("a link");
            let volume = &g[to];
            assert_eq!(volume["class_type"], "AudioAdjustVolume", "{g}");
            assert_eq!(volume["inputs"]["audio"], json!(["125", 0]));
            assert_eq!(volume["inputs"]["volume"], -6);
            assert_eq!(g["125"]["class_type"], "VAEDecodeAudio");
            // the rest is the graph of the model of the same files that leaves the sound be
            let mut rest = g.clone();
            let nodes = rest.as_object_mut().expect("graph");
            nodes.remove(to);
            nodes["132"]["inputs"]["audio"] = json!(["125", 0]);
            let mut other = loud[n].clone();
            other[UNET]["inputs"]["unet_name"] = "model-b.safetensors".into();
            other["128"]["inputs"]["steps"] = 20.into();
            other["128"]["inputs"]["scheduler"] = "beta".into();
            other["127"]["inputs"]["sampler_name"] = "lcm".into();
            assert_eq!(rest, other, "graph {n}");
        }
    }

    #[test]
    fn every_link_leads_to_a_node_of_the_graph() {
        let mut model = model();
        model.choices[1].volume_db = -6;
        for choice in &model.choices {
            for g in every_kind(&model, choice) {
                for (from, input, to) in links(&g) {
                    assert!(
                        g.get(&to).is_some(),
                        "{from}.{input} leads to a missing node {to}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_picture_has_the_shape_nearest_to_its_sides() {
        assert_eq!(Shape::of(864, 480), Shape::Wide);
        assert_eq!(Shape::of(480, 864), Shape::Tall);
        assert_eq!(Shape::of(1024, 1024), Shape::Square);
        assert_eq!(Shape::of(1100, 1024), Shape::Square, "nearly square");
        assert_eq!(Shape::of(1024, 768), Shape::Wide, "4:3");
        assert_eq!(Shape::of(768, 1024), Shape::Tall);
        assert_eq!(Shape::of(0, 0), Shape::Square, "no picture");
    }

    #[test]
    fn shapes_are_read_from_their_names() {
        assert_eq!(Shape::parse("wide"), Some(Shape::Wide));
        assert_eq!(Shape::parse("tall"), Some(Shape::Tall));
        assert_eq!(Shape::parse("square"), Some(Shape::Square));
        assert_eq!(Shape::parse("round"), None);
    }

    #[test]
    fn chain_clips_uses_single_clip_up_to_eight_seconds_and_chains_above() {
        for seconds in 1..=8 {
            assert_eq!(chain_clips(seconds, false, 0), 1, "{seconds}s single");
            assert_eq!(chain_clips(seconds, true, 0), 1, "{seconds}s kf single");
            assert_eq!(chain_clips(seconds, false, 1), 1, "{seconds}s 1 explicit");
        }
        // Without last_frame: clip1=124f, each next=102f
        // n=2 -> 226f (9.42s), n=3 -> 328f (13.67s), n=4 -> 430f (17.92s), n=5 -> 532f (22.17s)
        assert_eq!(chain_clips(9, false, 0), 2);
        assert_eq!(chain_clips(12, false, 0), 3);
        assert_eq!(chain_clips(15, false, 0), 4);
        assert_eq!(chain_clips(22, false, 0), 5);
        assert_eq!(chain_clips(30, false, 0), 7);
        assert_eq!(chain_clips(60, false, 0), 14);
        // With last_frame: final clip keeps 17f tail (119f instead of 102f)
        // n=2 -> 243f (10.125s), n=3 -> 345f (14.375s), n=4 -> 447f (18.625s)
        assert_eq!(chain_clips(10, true, 0), 2);
        assert_eq!(chain_clips(14, true, 0), 3);
        assert_eq!(chain_clips(15, true, 0), 4);
        // Explicit multi-clip prompts override duration count, capped at MAX_CHAIN_CLIPS
        assert_eq!(chain_clips(5, false, 3), 3);
        assert_eq!(chain_clips(22, false, 5), 5);
        assert_eq!(chain_clips(22, false, 99), MAX_CHAIN_CLIPS);
    }

    #[test]
    fn chain_seconds_reports_rounded_duration_of_clips() {
        assert_eq!(chain_seconds(2, false), 9);
        assert_eq!(chain_seconds(2, true), 10);
        assert_eq!(chain_seconds(5, false), 22);
        assert_eq!(chain_seconds(5, true), 23);
    }

    #[test]
    fn chain_graph_wires_motion_context_masked_hold_on_opening_and_middle_clips() {
        let model = model();
        let mut choice = model.choices[1].clone();
        choice.volume_db = -4;
        let refs = ["sheet.png".to_owned(), "office.png".to_owned()];
        let base = shot(Some("kf1.png"), Some("kf2.png"), &refs);

        let g1 = chain_graph(
            &model,
            &choice,
            &base,
            &ChainClip {
                index: 1,
                total: 3,
                prev_latent: None,
                save_latent_prefix: Some(".video-desk-latents/j1"),
                keep_tail: false,
            },
        );
        assert_eq!(g1[TAKE]["inputs"]["length"], CHAIN_CLIP_FRAMES);
        assert!(g1.get("pin_first").is_some(), "clip 1 pins first frame");
        assert!(
            g1.get("pin_last").is_none(),
            "clip 1 must not pin last frame"
        );
        assert_eq!(
            g1["load_lat"]["class_type"],
            "MiniMaxH3MotionContextLoadLatent"
        );
        assert_eq!(g1["load_lat"]["inputs"]["clip_index"], 0);
        assert_eq!(g1["load_lat"]["inputs"]["folder"], "input");
        assert_eq!(g1["mc"]["class_type"], "MiniMaxH3MotionContext");
        assert_eq!(g1["mc"]["inputs"]["hold"], "masked");
        assert_eq!(g1["mc"]["inputs"]["context_length"], "22");
        assert_eq!(g1["mc"]["inputs"]["geiru_drop"], true);
        assert_eq!(g1["mc"]["inputs"]["sound_release"], 12);
        assert_eq!(g1["mc"]["inputs"]["conditioning"], json!(["pin_first", 0]));
        assert_eq!(g1["mc"]["inputs"]["context_latent"], json!(["load_lat", 0]));
        assert_eq!(g1["130"]["inputs"]["conditioning"], json!(["mc", 0]));
        assert_eq!(g1["129"]["inputs"]["latent_image"], json!(["mc", 2]));
        assert_eq!(
            g1["save_lat"]["class_type"],
            "MiniMaxH3MotionContextSaveLatent"
        );
        assert_eq!(
            g1["save_lat"]["inputs"]["filename_prefix"],
            ".video-desk-latents/j1"
        );
        assert_eq!(g1["save_lat"]["inputs"]["clip_index"], 1);
        assert_eq!(g1["save_lat"]["inputs"]["pin_frames"], json!(["mc", 1]));
        assert_eq!(g1["save_lat"]["inputs"]["geiru_drop"], json!(["mc", 3]));
        assert_eq!(g1["trim"]["class_type"], "MiniMaxH3MotionContextTrim");
        assert_eq!(g1["trim"]["inputs"]["geiru_drop"], json!(["mc", 3]));
        assert_eq!(g1["trim"]["inputs"]["level_first_frame"], false);
        assert_eq!(g1["trim"]["inputs"]["match_tail"], true);
        assert_eq!(g1[VOLUME]["inputs"]["audio"], json!(["trim", 1]));
        assert_eq!(g1[VOLUME]["inputs"]["volume"], -4);
        assert_eq!(g1["132"]["inputs"]["images"], json!(["trim", 0]));
        assert_eq!(g1["132"]["inputs"]["audio"], json!([VOLUME, 0]));

        let g2 = chain_graph(
            &model,
            &choice,
            &base,
            &ChainClip {
                index: 2,
                total: 3,
                prev_latent: Some("vd-lat-j1-c1.safetensors"),
                save_latent_prefix: Some(".video-desk-latents/j1"),
                keep_tail: false,
            },
        );
        assert!(g2.get("pin_first").is_none() && g2.get("pin_last").is_none());
        assert_eq!(g2["load_lat"]["inputs"]["clip_index"], 1);
        assert_eq!(
            g2["load_lat"]["inputs"]["latent_path"],
            "vd-lat-j1-c1.safetensors"
        );
        assert_eq!(g2["load_lat"]["inputs"]["folder"], "input");
        assert_eq!(g2["mc"]["inputs"]["conditioning"], json!([TAKE, 0]));
        assert_eq!(g2["save_lat"]["inputs"]["clip_index"], 2);
        for g in [&g1, &g2] {
            for (from, input, to) in links(g) {
                assert!(g.get(&to).is_some(), "{from}.{input} -> missing {to}");
            }
        }
    }

    #[test]
    fn chain_graph_final_clip_pins_last_frame_omits_save_and_keeps_tail_when_requested() {
        let model = model();
        let choice = &model.choices[1];
        let refs = ["sheet.png".to_owned()];
        let base = shot(Some("kf1.png"), Some("kf2.png"), &refs);
        let g3 = chain_graph(
            &model,
            choice,
            &base,
            &ChainClip {
                index: 3,
                total: 3,
                prev_latent: Some("vd-lat-j1-c2.safetensors"),
                save_latent_prefix: None,
                keep_tail: true,
            },
        );
        assert!(g3.get("pin_first").is_none());
        assert!(g3.get("pin_last").is_some(), "final clip pins last frame");
        assert_eq!(g3["mc"]["inputs"]["conditioning"], json!(["pin_last", 0]));
        assert_eq!(
            g3["mc"]["inputs"]["geiru_drop"], true,
            "previous clip still dropped its 17f tail"
        );
        assert!(g3.get("save_lat").is_none(), "final clip saves no latent");
        assert!(
            g3["trim"]["inputs"].get("geiru_drop").is_none(),
            "keep_tail preserves final 17f so last_frame lands accurately"
        );
        for (from, input, to) in links(&g3) {
            assert!(g3.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }
    }

    #[test]
    fn refmods_inject_loader_and_apply_nodes_for_both_i2v_and_ref2v_and_extract_graph_wires_images()
    {
        let mods = ["miyamai_moka".to_owned(), "style/anime".to_owned()];

        // 1. Without live ref images: wraps MiniMaxH3ImageToVideo conditioning.
        let mut s_i2v = shot(Some("first.png"), None, &[]);
        s_i2v.refmods = &mods;
        let g_i2v = graph(&s_i2v);
        assert_eq!(g_i2v[TAKE]["class_type"], "MiniMaxH3ImageToVideo");
        assert_eq!(g_i2v[REFMODS_LOAD]["class_type"], "MiniMaxH3RefModsLoader");
        assert_eq!(g_i2v[REFMODS_LOAD]["inputs"]["mod_1"], "miyamai_moka");
        assert_eq!(g_i2v[REFMODS_LOAD]["inputs"]["mod_2"], "style/anime");
        assert_eq!(g_i2v[REFMODS_LOAD]["inputs"]["mod_3"], "(none)");
        assert_eq!(g_i2v[REFMODS_APPLY]["class_type"], "MiniMaxH3RefModApply");
        assert_eq!(
            g_i2v[REFMODS_APPLY]["inputs"]["conditioning"],
            json!([TAKE, 0])
        );
        assert_eq!(
            g_i2v[REFMODS_APPLY]["inputs"]["mods"],
            json!([REFMODS_LOAD, 0])
        );
        assert_eq!(
            g_i2v["130"]["inputs"]["conditioning"],
            json!([REFMODS_APPLY, 0])
        );

        // 2. With live ref images + first frame guide: wraps pin_first output.
        let refs = ["sheet.png".to_owned()];
        let mut s_ref = shot(Some("first.png"), None, &refs);
        s_ref.refmods = &mods;
        let g_ref = graph(&s_ref);
        assert_eq!(g_ref[TAKE]["class_type"], "MiniMaxH3ReferenceToVideo");
        assert_eq!(
            g_ref[REFMODS_APPLY]["inputs"]["conditioning"],
            json!(["pin_first", 0])
        );
        for g in [&g_i2v, &g_ref] {
            for (from, input, to) in links(g) {
                assert!(g.get(&to).is_some(), "{from}.{input} -> missing {to}");
            }
        }

        // 3. Extraction graph uses Full Reference + separate image refs on COMFY_AUTOGROW_V3.
        let ext = refmod_extract_graph(
            "vae.safetensors",
            "miyamai_moka",
            "alt",
            "anime girl with twin-cat choker",
            &["a.png".to_owned(), "b.png".to_owned()],
            1024,
        );
        assert_eq!(ext["vae"]["inputs"]["vae_name"], "vae.safetensors");
        assert_eq!(ext["load_1"]["inputs"]["image"], "a.png");
        assert_eq!(ext["load_2"]["inputs"]["image"], "b.png");
        assert_eq!(ext["extract"]["class_type"], "MiniMaxH3RefModExtract");
        assert_eq!(ext["extract"]["inputs"]["mode"], "Full Reference");
        assert_eq!(ext["extract"]["inputs"]["image_refs"], "separate");
        assert_eq!(ext["extract"]["inputs"]["ref_resolution"], 1024);
        assert_eq!(ext["extract"]["inputs"]["subfolder"], "alt");
        assert_eq!(
            ext["extract"]["inputs"]["description"],
            "anime girl with twin-cat choker"
        );
        assert_eq!(
            ext["extract"]["inputs"]["refs_image.ref_image_0"],
            json!(["load_1", 0])
        );
        assert_eq!(
            ext["extract"]["inputs"]["refs_image.ref_image_1"],
            json!(["load_2", 0])
        );
        for (from, input, to) in links(&ext) {
            assert!(ext.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }
        let root_ext = refmod_extract_graph(
            "vae.safetensors",
            "miyamai_moka",
            "",
            "",
            &["a.png".to_owned()],
            1024,
        );
        assert!(root_ext["extract"]["inputs"].get("subfolder").is_none());

        // 4. Name validators reject traversal, empty, and reserved (none).
        assert!(valid_refmod_name("miyamai_moka"));
        assert!(valid_refmod_name("chars/miyamai_moka"));
        assert!(!valid_refmod_name(""));
        assert!(!valid_refmod_name("(none)"));
        assert!(!valid_refmod_name("../secret"));
        assert!(!valid_refmod_name("/abs"));
        assert!(valid_new_refmod_name("miyamai_moka-v1"));
        assert!(!valid_new_refmod_name("bad/name"));
        assert!(!valid_new_refmod_name("bad name"));
    }

    #[test]
    fn refmod_decode_graph_wires_inspect_nodes_and_orders_outputs() {
        let dec = refmod_decode_graph("vae.safetensors", "alt/hero", &[0, 2], "refmod-dec-1");
        assert_eq!(dec["loader"]["class_type"], "MiniMaxH3RefModsLoader");
        assert_eq!(dec["loader"]["inputs"]["mod_1"], "alt/hero");
        assert_eq!(dec["vae"]["inputs"]["vae_name"], "vae.safetensors");
        assert_eq!(dec["inspect_1"]["class_type"], "MiniMaxH3RefModInspect");
        assert_eq!(dec["inspect_1"]["inputs"]["index"], 0);
        assert_eq!(dec["inspect_1"]["inputs"]["preview"], "stored");
        assert_eq!(dec["inspect_1"]["inputs"]["visual_preview"], "first_frame");
        assert_eq!(dec["inspect_2"]["inputs"]["index"], 2);
        assert_eq!(dec["save_1"]["class_type"], "SaveImage");
        assert_eq!(
            dec["save_1"]["inputs"]["filename_prefix"],
            ".video-desk/refmod-dec-1_m01"
        );
        assert_eq!(
            dec["save_2"]["inputs"]["filename_prefix"],
            ".video-desk/refmod-dec-1_m02"
        );
        assert_eq!(dec["save_2"]["inputs"]["images"], json!(["inspect_2", 1]));
        for (from, input, to) in links(&dec) {
            assert!(dec.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }
        let ordered = order_decoded_refmod_files(
            &[
                ".video-desk/other_m01_00001_.png".into(),
                ".video-desk/refmod-dec-1_m02_00001_.png".into(),
                ".video-desk/refmod-dec-1_m01_00001_.png".into(),
            ],
            "refmod-dec-1",
        );
        assert_eq!(
            ordered,
            vec![
                ".video-desk/refmod-dec-1_m01_00001_.png",
                ".video-desk/refmod-dec-1_m02_00001_.png",
            ]
        );
    }

    #[test]
    fn video_loras_chain_lora_loader_model_only_into_guider_and_scheduler() {
        let loras = [
            Lora {
                file: "minimax_h3_flf2v_lora_v1.safetensors".into(),
                strength: 1.0,
            },
            Lora {
                file: "style_extra.safetensors".into(),
                strength: 0.75,
            },
        ];
        let mut s = shot(Some("first.png"), Some("last.png"), &[]);
        s.loras = &loras;
        let g = graph(&s);
        assert_eq!(g["lora_1"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(g["lora_1"]["inputs"]["model"], json!([UNET, 0]));
        assert_eq!(
            g["lora_1"]["inputs"]["lora_name"],
            "minimax_h3_flf2v_lora_v1.safetensors"
        );
        assert_eq!(g["lora_1"]["inputs"]["strength_model"], 1.0);
        assert_eq!(g["lora_2"]["inputs"]["model"], json!(["lora_1", 0]));
        assert_eq!(
            g["lora_2"]["inputs"]["lora_name"],
            "style_extra.safetensors"
        );
        assert_eq!(g["lora_2"]["inputs"]["strength_model"], 0.75);
        assert_eq!(g["130"]["inputs"]["model"], json!(["lora_2", 0]));
        assert_eq!(g["128"]["inputs"]["model"], json!(["lora_2", 0]));
        for (from, input, to) in links(&g) {
            assert!(g.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }
    }

    #[test]
    fn control_clip_windows_account_for_geiru_drop_and_motion_context_overlap() {
        // 41.0s at 24fps = 984 frames -> 10 chained clips (124 + 9 * 102 = 1042 >= 984; 9 clips = 940 < 984)
        assert_eq!(chain_clips_for_frames(984, false, 0), 10);
        assert_eq!(effective_chain_frames(9, false), 940);
        assert_eq!(effective_chain_frames(10, false), 1042);

        // Single-clip <= 192 frames
        assert_eq!(chain_clips_for_frames(124, false, 0), 1);
        assert_eq!(chain_clips_for_frames(192, false, 0), 1);
        assert_eq!(chain_clips_for_frames(196, false, 0), 2);
        assert_eq!(control_clip_window(1, 1, 120), (0, 124));
        assert_eq!(control_clip_window(1, 1, 190), (0, 192));

        // Multi-clip windows: Clip 1 starts at 0 (keeps 0..124, drops 124..141),
        // Clip 2 starts at 102 (holds 102..124, generates 124..226, drops 226..243),
        // Clip 10 starts at 918 (holds 918..940, generates 940..1042 -> trimmed to 984).
        assert_eq!(control_clip_window(1, 10, 984), (0, 141));
        assert_eq!(control_clip_window(2, 10, 984), (102, 141));
        assert_eq!(control_clip_window(3, 10, 984), (204, 141));
        assert_eq!(control_clip_window(10, 10, 984), (918, 141));
    }

    #[test]
    fn controlnet_wires_model_patch_and_load_video_into_guider_and_scheduler() {
        let mut s = shot(None, None, &[]);
        s.control = Some(Control {
            model_patch: "minimax_h3_fun_controlnet_union_2.0_pruned_int8_convrot.safetensors",
            video: "vd-ctrl-j1-t1-c1.mp4",
            strength: 0.9,
        });
        let g = graph(&s);
        assert_eq!(g[CTRL_PATCH]["class_type"], "ModelPatchLoader");
        assert_eq!(
            g[CTRL_PATCH]["inputs"]["name"],
            "minimax_h3_fun_controlnet_union_2.0_pruned_int8_convrot.safetensors"
        );
        assert_eq!(g[CTRL_VIDEO]["class_type"], "LoadVideo");
        assert_eq!(g[CTRL_VIDEO]["inputs"]["file"], "vd-ctrl-j1-t1-c1.mp4");
        assert_eq!(g[CTRL_COMP]["class_type"], "GetVideoComponents");
        assert_eq!(g[CTRL_APPLY]["class_type"], "MiniMaxH3FunControlNetApply");
        assert_eq!(g[CTRL_APPLY]["inputs"]["model"], json!([UNET, 0]));
        assert_eq!(
            g[CTRL_APPLY]["inputs"]["model_patch"],
            json!([CTRL_PATCH, 0])
        );
        assert_eq!(g[CTRL_APPLY]["inputs"]["vae"], json!([VIDEO_VAE, 0]));
        assert_eq!(
            g[CTRL_APPLY]["inputs"]["control_video"],
            json!([CTRL_COMP, 0])
        );
        assert_eq!(g[CTRL_APPLY]["inputs"]["strength"], 0.9);
        assert_eq!(g["130"]["inputs"]["model"], json!([CTRL_APPLY, 0]));
        assert_eq!(g["128"]["inputs"]["model"], json!([CTRL_APPLY, 0]));
        for (from, input, to) in links(&g) {
            assert!(g.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }
    }

    #[test]
    fn sparse_attention_wires_before_controlnet_and_chains_sparse_hold() {
        let mut m = model();
        m.sparse_attention = Some(crate::config::SparseAttention::default());

        // Single clip with LoRA + ControlNet: UNET -> lora_1 -> sparse_attn -> ctrl_apply -> guider/scheduler
        let loras = [Lora {
            file: "orbit.safetensors".into(),
            strength: 1.0,
        }];
        let mut s = shot(Some("first.png"), None, &[]);
        s.loras = &loras;
        s.control = Some(Control {
            model_patch: "ctrl.safetensors",
            video: "ctrl.mp4",
            strength: 1.1,
        });
        let g = super::graph(&m, &m.choices[0], &s);
        assert_eq!(g[SPARSE_ATTN]["class_type"], "BlockSparseAttention");
        assert_eq!(g[SPARSE_ATTN]["inputs"]["model"], json!(["lora_1", 0]));
        assert_eq!(g[SPARSE_ATTN]["inputs"]["selection"], "sol-attn");
        assert_eq!(g[SPARSE_ATTN]["inputs"]["selection.tau"], 1.3);
        assert_eq!(g[SPARSE_ATTN]["inputs"]["start_percent"], 0.1);
        assert_eq!(g[SPARSE_ATTN]["inputs"]["end_percent"], 1.0);
        assert_eq!(g[SPARSE_ATTN]["inputs"]["min_tokens"], 8192);
        assert_eq!(g[SPARSE_ATTN]["inputs"]["extra_tokens"], 256);
        assert_eq!(
            g[SPARSE_ATTN]["inputs"]["sink_conditioning"],
            "exact_kv_and_rows"
        );
        assert!(g.get(SPARSE_HOLD).is_none());
        assert_eq!(g[CTRL_APPLY]["inputs"]["model"], json!([SPARSE_ATTN, 0]));
        assert_eq!(g["130"]["inputs"]["model"], json!([CTRL_APPLY, 0]));
        assert_eq!(g["128"]["inputs"]["model"], json!([CTRL_APPLY, 0]));
        for (from, input, to) in links(&g) {
            assert!(g.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }

        // Chained clip with ControlNet: UNET -> lora_1 -> sparse_attn -> sparse_hold -> ctrl_apply
        let clip = ChainClip {
            index: 2,
            total: 3,
            prev_latent: Some("vd-lat-j1-t1-c1.safetensors"),
            save_latent_prefix: Some("vd-lat-j1-t1-c2"),
            keep_tail: false,
        };
        let cg = super::chain_graph(&m, &m.choices[0], &s, &clip);
        assert_eq!(cg[SPARSE_ATTN]["inputs"]["model"], json!(["lora_1", 0]));
        assert_eq!(cg[SPARSE_HOLD]["class_type"], "MiniMaxH3SparseHold");
        assert_eq!(cg[SPARSE_HOLD]["inputs"]["model"], json!([SPARSE_ATTN, 0]));
        assert_eq!(
            cg[SPARSE_HOLD]["inputs"]["hold_frames"],
            json!([MOTION_CONTEXT, 1])
        );
        assert_eq!(cg[SPARSE_HOLD]["inputs"]["dense_after"], 24);
        assert_eq!(cg[CTRL_APPLY]["inputs"]["model"], json!([SPARSE_HOLD, 0]));
        assert_eq!(cg["130"]["inputs"]["model"], json!([CTRL_APPLY, 0]));
        assert_eq!(cg["128"]["inputs"]["model"], json!([CTRL_APPLY, 0]));
        for (from, input, to) in links(&cg) {
            assert!(cg.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }
    }

    #[test]
    fn speech_audio_locks_av_latent_with_stock_nodes_and_bypasses_volume_db() {
        let mut m = model();
        m.choices[0].volume_db = -6;
        let mut s = shot(Some("first.png"), None, &[]);
        s.speech = Some(SpeechAudio {
            audio: "vd-speech-j1.wav",
            start_secs: 0.0,
        });
        let g = super::graph(&m, &m.choices[0], &s);
        assert_eq!(g[LOAD_SPEECH]["class_type"], "LoadAudio");
        assert_eq!(g[LOAD_SPEECH]["inputs"]["audio"], "vd-speech-j1.wav");
        assert!(g.get(SPEECH_PAD).is_none());
        assert_eq!(g[ENCODE_SPEECH]["class_type"], "VAEEncodeAudio");
        assert_eq!(g[ENCODE_SPEECH]["inputs"]["audio"], json!([LOAD_SPEECH, 0]));
        assert_eq!(g[ENCODE_SPEECH]["inputs"]["vae"], json!([AUDIO_VAE, 0]));
        assert_eq!(g[SPEECH_MASK]["class_type"], "SolidMask");
        assert_eq!(g[SPEECH_MASK]["inputs"]["value"], 0.0);
        assert_eq!(g[LOCK_SPEECH]["class_type"], "SetLatentNoiseMask");
        assert_eq!(
            g[LOCK_SPEECH]["inputs"]["samples"],
            json!([ENCODE_SPEECH, 0])
        );
        assert_eq!(g[LOCK_SPEECH]["inputs"]["mask"], json!([SPEECH_MASK, 0]));
        assert_eq!(g[CONCAT_AV]["class_type"], "LTXVConcatAVLatent");
        assert_eq!(g[CONCAT_AV]["inputs"]["video_latent"], json!([TAKE, 1]));
        assert_eq!(
            g[CONCAT_AV]["inputs"]["audio_latent"],
            json!([LOCK_SPEECH, 0])
        );
        assert_eq!(g["129"]["inputs"]["latent_image"], json!([CONCAT_AV, 0]));
        assert!(
            g.get(VOLUME).is_none(),
            "model volume_db must not attenuate locked speech"
        );
        for (from, input, to) in links(&g) {
            assert!(g.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }

        // With leading offset > 0: prepends EmptyAudio + AudioConcat before VAEEncodeAudio
        s.speech = Some(SpeechAudio {
            audio: "vd-speech-j1.wav",
            start_secs: 0.75,
        });
        let g_off = super::graph(&m, &m.choices[0], &s);
        assert_eq!(g_off[SPEECH_PAD]["class_type"], "EmptyAudio");
        assert_eq!(g_off[SPEECH_PAD]["inputs"]["duration"], 0.75);
        assert_eq!(g_off[SPEECH_CONCAT]["class_type"], "AudioConcat");
        assert_eq!(
            g_off[SPEECH_CONCAT]["inputs"]["audio1"],
            json!([SPEECH_PAD, 0])
        );
        assert_eq!(
            g_off[SPEECH_CONCAT]["inputs"]["audio2"],
            json!([LOAD_SPEECH, 0])
        );
        assert_eq!(
            g_off[ENCODE_SPEECH]["inputs"]["audio"],
            json!([SPEECH_CONCAT, 0])
        );
        for (from, input, to) in links(&g_off) {
            assert!(g_off.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }

        // Chained clip preserves MotionContext video latent mask via LTXVConcatAVLatent
        let clip = ChainClip {
            index: 2,
            total: 2,
            prev_latent: Some("vd-lat-j1-t1-c1.safetensors"),
            save_latent_prefix: None,
            keep_tail: false,
        };
        let cg = super::chain_graph(&m, &m.choices[0], &s, &clip);
        assert_eq!(
            cg[CONCAT_AV]["inputs"]["video_latent"],
            json!([MOTION_CONTEXT, 2])
        );
        assert_eq!(cg["129"]["inputs"]["latent_image"], json!([CONCAT_AV, 0]));
        assert!(cg.get(VOLUME).is_none());
        for (from, input, to) in links(&cg) {
            assert!(cg.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }
    }

    #[test]
    fn ref_videos_wire_load_video_and_components_into_reference_to_video() {
        let m = model();
        let ref_videos = [
            RefVideoInput {
                video: "vd-refvid-j1-t1-1.mp4".into(),
                with_audio: false,
            },
            RefVideoInput {
                video: "vd-refvid-j1-t1-2.mp4".into(),
                with_audio: true,
            },
        ];
        let refs = ["hero.png".to_owned()];
        let mut s = shot(Some("first.png"), None, &refs);
        s.ref_videos = &ref_videos;
        let refmods = ["moca".to_owned()];
        s.refmods = &refmods;
        let g = super::graph(&m, &m.choices[0], &s);

        assert_eq!(
            g[TAKE]["class_type"], "MiniMaxH3ReferenceToVideo",
            "ref_videos uses MiniMaxH3ReferenceToVideo"
        );
        assert_eq!(
            g["load_refvid1"]["class_type"], "LoadVideo",
            "loads first ref video"
        );
        assert_eq!(
            g["load_refvid1"]["inputs"]["file"], "vd-refvid-j1-t1-1.mp4",
            "first ref video file"
        );
        assert_eq!(
            g["comp_refvid1"]["class_type"], "GetVideoComponents",
            "splits first ref video components"
        );
        assert_eq!(
            g[TAKE]["inputs"]["ref_videos.ref_video_0"],
            json!(["comp_refvid1", 0]),
            "video 1 frames wired"
        );
        assert!(
            g[TAKE]["inputs"]
                .get("ref_video_audios.ref_video_audio_0")
                .is_none(),
            "video 1 audio omitted when with_audio is false"
        );
        assert_eq!(
            g[TAKE]["inputs"]["ref_videos.ref_video_1"],
            json!(["comp_refvid2", 0]),
            "video 2 frames wired"
        );
        assert_eq!(
            g[TAKE]["inputs"]["ref_video_audios.ref_video_audio_1"],
            json!(["comp_refvid2", 1]),
            "video 2 audio wired when with_audio is true"
        );
        assert_eq!(
            g[TAKE]["inputs"]["audio_vae"],
            json!([AUDIO_VAE, 0]),
            "audio_vae connected when any ref video uses audio"
        );
        assert_eq!(
            g[TAKE]["inputs"]["ref_images.ref_image_0"],
            json!(["load_ref1", 0]),
            "coexists with reference images"
        );
        assert_eq!(
            g["pin_first"]["class_type"], "MiniMaxH3AddGuide",
            "first frame pinned via AddGuide"
        );
        assert_eq!(
            g[REFMODS_APPLY]["class_type"], "MiniMaxH3RefModApply",
            "coexists with RefMod"
        );
        for (from, input, to) in links(&g) {
            assert!(g.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }

        // Video-only (no reference images) still uses MiniMaxH3ReferenceToVideo without audio_vae
        let vid_only = [RefVideoInput {
            video: "vd-refvid-j1-t1-1.mp4".into(),
            with_audio: false,
        }];
        let mut s_only = shot(None, None, &[]);
        s_only.ref_videos = &vid_only;
        let g_only = super::graph(&m, &m.choices[0], &s_only);
        assert_eq!(
            g_only[TAKE]["class_type"], "MiniMaxH3ReferenceToVideo",
            "ref_videos without ref_images still uses ReferenceToVideo"
        );
        assert!(
            g_only[TAKE]["inputs"].get("audio_vae").is_none(),
            "audio_vae omitted when no ref video uses audio"
        );
        for (from, input, to) in links(&g_only) {
            assert!(g_only.get(&to).is_some(), "{from}.{input} -> missing {to}");
        }
    }
}
