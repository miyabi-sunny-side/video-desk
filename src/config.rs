//! The settings file: where the other services are, and which models make the videos and
//! the stills.
use crate::tags::Tags;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// ComfyUI, for example `http://127.0.0.1:8188`.
    pub comfyui: String,
    /// Run pure upscale takes on a dedicated worker lane in parallel with video/still generation
    /// (for multi-GPU ComfyUI routers). Defaults to `false`.
    #[serde(default)]
    pub parallel_upscale: bool,
    /// Have the desk call `POST /free` when switching models. Set `false` when a ComfyUI reverse
    /// proxy manages per-backend model unloading itself. Defaults to `true`.
    #[serde(default = "default_true")]
    pub manage_models: bool,
    /// Delete ComfyUI prompt history entries and overwrite uploaded input files after each take
    /// finishes. Useful for privacy-focused instances. Defaults to `false`.
    #[serde(default)]
    pub clean_comfyui: bool,
    pub llm: Llm,
    pub model: Model,
    #[serde(default)]
    pub video: Video,
    /// The image models a still is made with. Without them the desk makes videos only.
    #[serde(default)]
    pub image: Option<Image>,
    /// The `SeedVR2` upscaler for finished videos. Without it the desk offers no 2x upscaling.
    #[serde(default)]
    pub upscale: Option<Upscale>,
    /// Optional decoupled voice studio (`irodori-server`) for fixed character speech WAVs.
    #[serde(default)]
    pub voice: Option<Voice>,
    /// Optional decoupled still desk (`image-desk`), whose finished pictures and characters
    /// the picture slots offer.
    #[serde(default)]
    pub image_desk: Option<ImageDesk>,
    /// Additional hostnames accepted in the HTTP `Host` header (besides IP addresses,
    /// `localhost`, and this machine's hostname).
    #[serde(default)]
    pub hosts: Vec<String>,
}

/// Decoupled voice studio (`irodori-server`) HTTP endpoint.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Voice {
    /// Root URL of `irodori-server`, for example `http://127.0.0.1:7860`.
    pub url: String,
}

/// Decoupled still desk (`image-desk`) HTTP endpoint.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ImageDesk {
    /// Root URL of `image-desk`, for example `http://127.0.0.1:5020`.
    pub url: String,
}

/// Kind of upscaler backend executed in ComfyUI.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpscaleKind {
    /// Native ComfyUI `SeedVR2` one-step video restoration model.
    #[default]
    Seedvr2,
    /// Lightweight pixel-space super-resolution model via `UpscaleModelLoader` +
    /// `ImageUpscaleWithModel` (SPAN, `RealPLKSR`, ESRGAN, etc.).
    Model,
    /// Native ComfyUI `RelayVSR` sparse-keyframe one-step diffusion + Flash decoder.
    RelayVsr,
    /// `ComfyUI-ReCaVSR` one-step streaming diffusion + `FlashDecoder` (`ReCaVSRLoader` -> `ReCaVSRUpscale`).
    Recavsr,
    /// `ComfyUI-KandinskySR` 2-step distilled Video SR 2.0 (`KandinskyVideoSRLoader` -> `KandinskyVideoSRUpscale`).
    KandinskyVsr,
}

/// One named upscaling preset offered in the UI's `清書設定` modal.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct UpscaleChoice {
    pub name: String,
    #[serde(default)]
    pub kind: UpscaleKind,
    /// For `seedvr2` / `relay_vsr` / `recavsr` / `kandinsky_vsr`: diffusion model filename
    /// (defaults to parent `upscale.unet` for `seedvr2`, required for the others).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unet: Option<String>,
    /// For `seedvr2` / `relay_vsr` / `kandinsky_vsr`: VAE, Flash decoder, or KVAE
    /// filename (defaults to parent `upscale.vae` for `seedvr2`, required for the others).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vae: Option<String>,
    /// For `seedvr2`: color correction (`"none"`, `"wavelet"`, `"lab"`, `"adain"`).
    /// For `recavsr`: `color_fix` (`"none"`, `"adain"`, `"wavelet"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_correction: Option<String>,
    /// For `seedvr2`: input resize interpolation (`"lanczos"`, `"bicubic"`, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_method: Option<String>,
    /// For `model`: filename inside ComfyUI's `models/upscale_models/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// For `model` / `relay_vsr`: native upscale factor of the checkpoint (default `2.0`).
    /// For `kandinsky_vsr`: discrete VSR scale (`2.0`, `2.25`, or `4.0`, default `2.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_scale: Option<f64>,
    /// For `relay_vsr`: `VSRDecode` detail residual strength (`0.0..=1.0`, default `1.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<f64>,
    /// For `kandinsky_vsr`: x2 latent upscaler inside `models/latent_upscale_models/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upscaler_x2: Option<String>,
    /// For `kandinsky_vsr`: x4 latent upscaler inside `models/latent_upscale_models/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upscaler_x4: Option<String>,
    /// For `kandinsky_vsr`: tile stitching mode (`"latent"` or `"pixels"`, default `"latent"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stitch: Option<String>,
    /// For `kandinsky_vsr`: temporal window size on the `1 + 8k` grid (`17..=505`, default `121`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_frames: Option<u32>,
}

/// Concrete upscaler parameters resolved for a single take execution.
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedUpscale {
    Seedvr2 {
        unet: String,
        vae: String,
        multiplier: f64,
        color_correction: String,
        scale_method: String,
    },
    Model {
        model: String,
        multiplier: f64,
        model_scale: f64,
    },
    RelayVsr {
        unet: String,
        vae: String,
        multiplier: f64,
        model_scale: f64,
        detail: f64,
    },
    Recavsr {
        unet: String,
        multiplier: f64,
        color_correction: String,
    },
    KandinskyVsr {
        unet: String,
        vae: String,
        upscaler_x2: String,
        upscaler_x4: String,
        multiplier: f64,
        model_scale: f64,
        stitch: String,
        window_frames: u32,
    },
}

impl ResolvedUpscale {
    /// Model filename held in ComfyUI VRAM for unloading/loading bookkeeping.
    #[must_use]
    pub fn model_file(&self) -> &str {
        match self {
            Self::Seedvr2 { unet, .. }
            | Self::RelayVsr { unet, .. }
            | Self::Recavsr { unet, .. }
            | Self::KandinskyVsr { unet, .. } => unet,
            Self::Model { model, .. } => model,
        }
    }

    /// Configured base upscale factor (e.g. `2.0`).
    #[must_use]
    pub const fn multiplier(&self) -> f64 {
        match self {
            Self::Seedvr2 { multiplier, .. }
            | Self::Model { multiplier, .. }
            | Self::RelayVsr { multiplier, .. }
            | Self::Recavsr { multiplier, .. }
            | Self::KandinskyVsr { multiplier, .. } => *multiplier,
        }
    }
}

/// Allowed `SeedVR2PostProcessing` color correction methods.
const UPSCALE_COLOR_CORRECTIONS: [&str; 4] = ["none", "wavelet", "lab", "adain"];
/// Allowed `ReCaVSRUpscale` color fix methods.
const RECAVSR_COLOR_CORRECTIONS: [&str; 3] = ["none", "adain", "wavelet"];
/// Allowed `KandinskyVideoSRUpscale` tile stitching modes.
const KANDINSKY_VSR_STITCHES: [&str; 2] = ["latent", "pixels"];
/// Allowed discrete `KandinskyVideoSRUpscale` scale multipliers.
const KANDINSKY_VSR_SCALES: [f64; 3] = [2.0, 2.25, 4.0];

/// The `SeedVR2` / SR video upscaler configuration and optional selectable presets.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Upscale {
    pub unet: String,
    /// Optional lighter `SeedVR2` model (for example 3B) used when a rough video is upscaled to a
    /// target megapixel size (`upscale_megapixels`, e.g. `清書して 1MP 化`). Falls back to `unet`.
    #[serde(default)]
    pub draft_unet: Option<String>,
    pub vae: String,
    #[serde(default = "upscale_multiplier")]
    pub multiplier: f64,
    #[serde(default = "upscale_color_correction")]
    pub color_correction: String,
    #[serde(default = "upscale_temporal_overlap")]
    pub temporal_overlap: u32,
    /// Optional named presets selectable from the UI's `清書設定` modal.
    #[serde(default)]
    pub choices: Vec<UpscaleChoice>,
    /// Default preset name for rough-video (`1MP 化`) upscaling when `choices` is non-empty.
    #[serde(default)]
    pub default_rough: Option<String>,
    /// Default preset name for main-cut (`2 倍化`) upscaling when `choices` is non-empty.
    #[serde(default)]
    pub default_cut: Option<String>,
}

impl Upscale {
    /// Returns the model to use for an upscale pass: `draft_unet` when targeting a megapixel
    /// rough-video finish and configured, otherwise `unet`.
    #[must_use]
    pub fn unet_for(&self, target_megapixels: Option<f64>) -> &str {
        if target_megapixels.is_some()
            && let Some(draft) = self.draft_unet.as_deref()
        {
            return draft;
        }
        &self.unet
    }

    /// Default preset name for rough (`1MP 化`) or main-cut (`2 倍化`) upscaling when `choices` is
    /// non-empty, falling back to the first configured preset.
    #[must_use]
    pub fn default_preset(&self, rough: bool) -> Option<&str> {
        let preferred = if rough {
            self.default_rough.as_deref()
        } else {
            self.default_cut.as_deref()
        };
        preferred.or_else(|| self.choices.first().map(|choice| choice.name.as_str()))
    }

    /// Validates a requested preset name (or fills in the configured default when `None`).
    ///
    /// # Errors
    /// Returns an error if `name` is `Some` and does not match any entry in `choices`.
    pub fn validate_preset(
        &self,
        name: Option<&str>,
        rough: bool,
    ) -> Result<Option<String>, String> {
        if let Some(requested) = name {
            if self.choices.iter().any(|choice| choice.name == requested) {
                Ok(Some(requested.to_owned()))
            } else {
                Err(format!("no upscale preset named {requested}"))
            }
        } else {
            Ok(self.default_preset(rough).map(str::to_owned))
        }
    }

    /// Resolves a preset name (falling back to default preset or legacy top-level `SeedVR2`
    /// settings) into concrete execution parameters for ComfyUI.
    #[must_use]
    pub fn resolve(&self, preset: Option<&str>, target_megapixels: Option<f64>) -> ResolvedUpscale {
        let rough = target_megapixels.is_some();
        let wanted = preset.or_else(|| self.default_preset(rough));
        if let Some(name) = wanted
            && let Some(choice) = self.choices.iter().find(|c| c.name == name)
        {
            return match choice.kind {
                UpscaleKind::Seedvr2 => ResolvedUpscale::Seedvr2 {
                    unet: choice
                        .unet
                        .clone()
                        .unwrap_or_else(|| self.unet_for(target_megapixels).to_owned()),
                    vae: choice.vae.clone().unwrap_or_else(|| self.vae.clone()),
                    multiplier: self.multiplier,
                    color_correction: choice
                        .color_correction
                        .clone()
                        .unwrap_or_else(|| self.color_correction.clone()),
                    scale_method: choice
                        .scale_method
                        .clone()
                        .unwrap_or_else(|| "lanczos".to_owned()),
                },
                UpscaleKind::Model => ResolvedUpscale::Model {
                    model: choice.model.clone().unwrap_or_default(),
                    multiplier: self.multiplier,
                    model_scale: choice.model_scale.unwrap_or(2.0),
                },
                UpscaleKind::RelayVsr => ResolvedUpscale::RelayVsr {
                    unet: choice.unet.clone().unwrap_or_default(),
                    vae: choice.vae.clone().unwrap_or_default(),
                    multiplier: self.multiplier,
                    model_scale: choice.model_scale.unwrap_or(2.0),
                    detail: choice.detail.unwrap_or(1.0),
                },
                UpscaleKind::Recavsr => ResolvedUpscale::Recavsr {
                    unet: choice.unet.clone().unwrap_or_default(),
                    multiplier: self.multiplier,
                    color_correction: choice
                        .color_correction
                        .clone()
                        .unwrap_or_else(|| "none".to_owned()),
                },
                UpscaleKind::KandinskyVsr => ResolvedUpscale::KandinskyVsr {
                    unet: choice.unet.clone().unwrap_or_default(),
                    vae: choice.vae.clone().unwrap_or_default(),
                    upscaler_x2: choice.upscaler_x2.clone().unwrap_or_default(),
                    upscaler_x4: choice.upscaler_x4.clone().unwrap_or_default(),
                    multiplier: self.multiplier,
                    model_scale: choice.model_scale.unwrap_or(2.0),
                    stitch: choice.stitch.clone().unwrap_or_else(|| "latent".to_owned()),
                    window_frames: choice.window_frames.unwrap_or(121),
                },
            };
        }
        ResolvedUpscale::Seedvr2 {
            unet: self.unet_for(target_megapixels).to_owned(),
            vae: self.vae.clone(),
            multiplier: self.multiplier,
            color_correction: self.color_correction.clone(),
            scale_method: "lanczos".to_owned(),
        }
    }
}

const fn upscale_multiplier() -> f64 {
    2.0
}

fn upscale_color_correction() -> String {
    "wavelet".to_owned()
}

const fn upscale_temporal_overlap() -> u32 {
    0
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Llm {
    /// The root of an OpenAI-compatible API, for example `http://127.0.0.1:8000/v1`.
    pub url: String,
    /// The model to name in the request; servers with one model need none.
    #[serde(default)]
    pub model: Option<String>,
}

/// ComfyUI `BlockSparseAttention` (`sol-attn`) settings applied to `MiniMax` H3 video models,
/// paired with `MiniMaxH3SparseHold` on chained clips to keep the seam dense.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SparseAttention {
    /// Score-distribution sigma threshold (`0.0..=4.0`, default `1.3`). Higher is sparser.
    #[serde(default = "default_sparse_tau")]
    pub tau: f64,
    /// Sampling fraction where sparse attention starts (`0.0..=1.0`, default `0.1`).
    /// Keeping at least step 0 dense (`>= 0.1` on 8-step turbo) avoids frame-0 scene jumps.
    #[serde(default = "default_sparse_start_percent")]
    pub start_percent: f64,
    /// Sampling fraction where sparse attention ends (`0.0..=1.0`, default `1.0`).
    #[serde(default = "default_sparse_end_percent")]
    pub end_percent: f64,
    /// Sequences shorter than this stay dense (default `8192`, accelerating 3s+ clips).
    #[serde(default = "default_sparse_min_tokens")]
    pub min_tokens: u32,
    /// Extra top-scoring tokens attended per query block (`0..=256`, multiple of 64, default `256`).
    #[serde(default = "default_sparse_extra_tokens")]
    pub extra_tokens: u32,
    /// Conditioning sink mode (`"exact_kv"`, `"exact_kv_and_rows"`, or `"off"`, default `"exact_kv_and_rows"`).
    #[serde(default = "default_sparse_sink_conditioning")]
    pub sink_conditioning: String,
    /// Transformer block indices kept dense (e.g. `"0, 1, 48-49"`, default `""`).
    #[serde(default)]
    pub dense_blocks: String,
    /// Frames past a chained clip's held head kept dense by `MiniMaxH3SparseHold` (`0..=120`, default `24`).
    #[serde(default = "default_sparse_dense_after")]
    pub dense_after: u32,
}

impl Default for SparseAttention {
    fn default() -> Self {
        Self {
            tau: default_sparse_tau(),
            start_percent: default_sparse_start_percent(),
            end_percent: default_sparse_end_percent(),
            min_tokens: default_sparse_min_tokens(),
            extra_tokens: default_sparse_extra_tokens(),
            sink_conditioning: default_sparse_sink_conditioning(),
            dense_blocks: String::new(),
            dense_after: default_sparse_dense_after(),
        }
    }
}

const fn default_sparse_tau() -> f64 {
    1.3
}

const fn default_sparse_start_percent() -> f64 {
    0.1
}

const fn default_sparse_end_percent() -> f64 {
    1.0
}

const fn default_sparse_min_tokens() -> u32 {
    8192
}

const fn default_sparse_extra_tokens() -> u32 {
    256
}

fn default_sparse_sink_conditioning() -> String {
    "exact_kv_and_rows".to_owned()
}

const fn default_sparse_dense_after() -> u32 {
    24
}

const SPARSE_SINK_MODES: [&str; 3] = ["exact_kv", "exact_kv_and_rows", "off"];

fn validate_sparse_attention(sa: &SparseAttention) -> Result<(), String> {
    if !(sa.tau.is_finite() && (0.0..=4.0).contains(&sa.tau)) {
        return Err(format!(
            "model.sparse_attention.tau: {} is outside 0.0 to 4.0",
            sa.tau
        ));
    }
    if !(sa.start_percent.is_finite() && (0.0..=1.0).contains(&sa.start_percent)) {
        return Err(format!(
            "model.sparse_attention.start_percent: {} is outside 0.0 to 1.0",
            sa.start_percent
        ));
    }
    if !(sa.end_percent.is_finite() && (0.0..=1.0).contains(&sa.end_percent)) {
        return Err(format!(
            "model.sparse_attention.end_percent: {} is outside 0.0 to 1.0",
            sa.end_percent
        ));
    }
    if sa.start_percent > sa.end_percent {
        return Err(format!(
            "model.sparse_attention.start_percent ({}) exceeds end_percent ({})",
            sa.start_percent, sa.end_percent
        ));
    }
    if sa.min_tokens > (1 << 20) {
        return Err(format!(
            "model.sparse_attention.min_tokens: {} is outside 0 to {}",
            sa.min_tokens,
            1_u32 << 20
        ));
    }
    if sa.extra_tokens > 256 || !sa.extra_tokens.is_multiple_of(64) {
        return Err(format!(
            "model.sparse_attention.extra_tokens: {} must be a multiple of 64 within 0 to 256",
            sa.extra_tokens
        ));
    }
    if !SPARSE_SINK_MODES.contains(&sa.sink_conditioning.as_str()) {
        return Err(format!(
            "model.sparse_attention.sink_conditioning: {:?} is not one of exact_kv, exact_kv_and_rows, off",
            sa.sink_conditioning
        ));
    }
    if sa.dense_after > 120 {
        return Err(format!(
            "model.sparse_attention.dense_after: {} is outside 0 to 120",
            sa.dense_after
        ));
    }
    Ok(())
}

/// The models a video is made with. The text encoder and the two VAEs are shared; the video
/// model itself is one of `choices`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(try_from = "ModelFile")]
pub struct Model {
    pub text_encoder: String,
    pub video_vae: String,
    pub audio_vae: String,
    /// Optional ComfyUI `BlockSparseAttention` (`sol-attn`) applied to every video model.
    pub sparse_attention: Option<SparseAttention>,
    /// The video models on offer, in the order they are written. At least one.
    pub choices: Vec<Choice>,
    /// The names video models on offer had before.
    pub formerly: Formerly,
}

/// The names models had before, each with the name of the model on offer that had it: what
/// the `formerly` of each model of a kind says. A job made with a model of that name and of
/// the same file is one of that model.
pub type Formerly = BTreeMap<String, String>;

/// Checks the names the models of a kind had before (`before`, by model, in the order they are
/// written) against the names they have now. `at` is how the file names the list, for the
/// message.
fn formerly(at: &str, names: &[&str], before: Vec<Vec<String>>) -> Result<Formerly, String> {
    let mut formerly = Formerly::new();
    for (n, (now, written)) in names.iter().zip(before).enumerate() {
        let at = format!("{at}[{}].formerly", n + 1);
        for name in written {
            let name = name.trim().to_owned();
            if name.is_empty() {
                return Err(format!("{at}: a name is empty"));
            }
            if names.contains(&name.as_str()) {
                return Err(format!("{at}: {name:?} is the name of a model on offer"));
            }
            if let Some(other) = formerly.insert(name.clone(), (*now).to_owned())
                && other != *now
            {
                return Err(format!("{at}: {name:?} was the name of {other:?} as well"));
            }
        }
    }
    Ok(formerly)
}

/// One video model on offer, and how it is sampled.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Choice {
    /// What the page calls it. No two on offer have the same name.
    pub name: String,
    pub unet: String,
    pub steps: u32,
    pub sampler: String,
    pub scheduler: String,
    /// How far the sound of its videos is turned up or down, in dB: -6 halves it, 0 leaves
    /// it as the model makes it. Written down only where it is not 0, so a record keeps the
    /// form of the versions before.
    #[serde(default, skip_serializing_if = "is_default")]
    pub volume_db: i32,
}

/// The volumes `AudioAdjustVolume` takes, in dB.
const VOLUME: std::ops::RangeInclusive<i32> = -100..=100;

/// Whether `value` is the one a key that is left out stands for.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// `model` as it is written: with one video model beside the shared files, or with a list.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelFile {
    text_encoder: String,
    video_vae: String,
    audio_vae: String,
    sparse_attention: Option<SparseAttention>,
    unet: Option<String>,
    steps: Option<u32>,
    sampler: Option<String>,
    scheduler: Option<String>,
    volume_db: Option<i32>,
    choices: Option<Vec<ChoiceFile>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChoiceFile {
    name: Option<String>,
    #[serde(default)]
    formerly: Vec<String>,
    unet: String,
    steps: u32,
    sampler: String,
    scheduler: String,
    #[serde(default)]
    volume_db: i32,
}

/// The name a model has when the file gives it none: its file, without the directory and the
/// extension.
fn file_stem(unet: &str) -> &str {
    let file = unet.rsplit('/').next().unwrap_or(unet);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// Checks one model on offer. `at` is how the file names it, for the message.
fn choice(at: &str, written: ChoiceFile) -> Result<Choice, String> {
    let name = match written.name {
        Some(name) => name.trim().to_owned(),
        None => file_stem(&written.unet).to_owned(),
    };
    for (key, value) in [
        ("unet", &written.unet),
        ("name", &name),
        ("sampler", &written.sampler),
        ("scheduler", &written.scheduler),
    ] {
        if value.is_empty() {
            return Err(format!("{at}.{key} is empty"));
        }
    }
    if written.steps == 0 {
        return Err(format!("{at}.steps is 0"));
    }
    if !VOLUME.contains(&written.volume_db) {
        return Err(format!(
            "{at}.volume_db: {} is outside -100 to 100",
            written.volume_db
        ));
    }
    Ok(Choice {
        name,
        unet: written.unet,
        steps: written.steps,
        sampler: written.sampler,
        scheduler: written.scheduler,
        volume_db: written.volume_db,
    })
}

impl TryFrom<ModelFile> for Model {
    type Error = String;

    fn try_from(file: ModelFile) -> Result<Self, String> {
        for (key, value) in [
            ("text_encoder", &file.text_encoder),
            ("video_vae", &file.video_vae),
            ("audio_vae", &file.audio_vae),
        ] {
            if value.is_empty() {
                return Err(format!("model.{key} is empty"));
            }
        }
        let alone = (file.unet, file.steps, file.sampler, file.scheduler);
        let (choices, before) = match (file.choices, alone) {
            (Some(list), (None, None, None, None)) if file.volume_db.is_none() => {
                if list.is_empty() {
                    return Err("model.choices is empty".into());
                }
                let (checked, before): (Vec<_>, Vec<_>) = list
                    .into_iter()
                    .enumerate()
                    .map(|(n, mut written)| {
                        let before = std::mem::take(&mut written.formerly);
                        (
                            choice(&format!("model.choices[{}]", n + 1), written),
                            before,
                        )
                    })
                    .unzip();
                (checked.into_iter().collect::<Result<Vec<_>, _>>()?, before)
            }
            (Some(_), _) => {
                return Err(
                    "model: write unet, steps, sampler, scheduler and volume_db under each of choices, or leave choices out; not both"
                        .into(),
                );
            }
            (None, (None, None, None, None)) if file.volume_db.is_none() => {
                return Err("model.choices is missing: the video models on offer".into());
            }
            (None, (unet, steps, sampler, scheduler)) => {
                let missing = |key: &str| format!("model.{key} is missing");
                let written = ChoiceFile {
                    name: None,
                    formerly: Vec::new(),
                    unet: unet.ok_or_else(|| missing("unet"))?,
                    steps: steps.ok_or_else(|| missing("steps"))?,
                    sampler: sampler.ok_or_else(|| missing("sampler"))?,
                    scheduler: scheduler.ok_or_else(|| missing("scheduler"))?,
                    volume_db: file.volume_db.unwrap_or_default(),
                };
                (vec![choice("model", written)?], vec![Vec::new()])
            }
        };
        for (n, one) in choices.iter().enumerate() {
            if choices[..n].iter().any(|other| other.name == one.name) {
                return Err(format!(
                    "model.choices: two models are named {:?}",
                    one.name
                ));
            }
        }
        let names: Vec<&str> = choices.iter().map(|one| one.name.as_str()).collect();
        let formerly = formerly("model.choices", &names, before)?;
        if let Some(sa) = &file.sparse_attention {
            validate_sparse_attention(sa)?;
        }
        Ok(Self {
            text_encoder: file.text_encoder,
            video_vae: file.video_vae,
            audio_vae: file.audio_vae,
            sparse_attention: file.sparse_attention,
            choices,
            formerly,
        })
    }
}

/// `Kandinsky ImageSR 2.0` still super-resolution settings (`image.upscale`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StillUpscale {
    /// Diffusion model inside ComfyUI's `models/diffusion_models/` (e.g. `kandinsky_imagesr_2.0.safetensors`).
    pub model: String,
    /// FLUX.1 VAE inside ComfyUI's `models/vae/` (e.g. `ae.safetensors`).
    pub vae: String,
    /// Upscale factor (`2` or `4`, default `2`).
    #[serde(default = "default_still_upscale_factor")]
    pub factor: u32,
    /// Creativity (`0..=8`, default `4`).
    #[serde(default = "default_still_upscale_creativity")]
    pub creativity: u32,
    /// Tile overlap fraction (`0.0..=0.5`, default `0.25`).
    #[serde(default = "default_still_upscale_overlap")]
    pub overlap: f64,
    /// Tile batch size (`1..=16`, default `1`).
    #[serde(default = "default_still_upscale_tile_batch")]
    pub tile_batch_size: u32,
    /// Model weight dtype (`"default"`, `"fp8_e4m3fn"`, `"fp8_e5m2"`, default `"fp8_e4m3fn"`).
    #[serde(default = "default_still_upscale_dtype")]
    pub weight_dtype: String,
}

const fn default_still_upscale_factor() -> u32 {
    2
}

const fn default_still_upscale_creativity() -> u32 {
    4
}

const fn default_still_upscale_overlap() -> f64 {
    0.25
}

const fn default_still_upscale_tile_batch() -> u32 {
    1
}

fn default_still_upscale_dtype() -> String {
    "fp8_e4m3fn".to_owned()
}

const STILL_UPSCALE_DTYPES: [&str; 3] = ["default", "fp8_e4m3fn", "fp8_e5m2"];

fn validate_still_upscale(upscale: &StillUpscale) -> Result<(), String> {
    if upscale.model.trim().is_empty() {
        return Err("image.upscale.model is empty".into());
    }
    if upscale.vae.trim().is_empty() {
        return Err("image.upscale.vae is empty".into());
    }
    if !matches!(upscale.factor, 2 | 4) {
        return Err(format!(
            "image.upscale.factor: {} must be 2 or 4",
            upscale.factor
        ));
    }
    if upscale.creativity > 8 {
        return Err(format!(
            "image.upscale.creativity: {} is outside 0 to 8",
            upscale.creativity
        ));
    }
    if !(upscale.overlap.is_finite() && (0.0..=0.5).contains(&upscale.overlap)) {
        return Err(format!(
            "image.upscale.overlap: {} is outside 0.0 to 0.5",
            upscale.overlap
        ));
    }
    if !(1..=16).contains(&upscale.tile_batch_size) {
        return Err(format!(
            "image.upscale.tile_batch_size: {} is outside 1 to 16",
            upscale.tile_batch_size
        ));
    }
    if !STILL_UPSCALE_DTYPES.contains(&upscale.weight_dtype.as_str()) {
        return Err(format!(
            "image.upscale.weight_dtype: {:?} is not one of default, fp8_e4m3fn, fp8_e5m2",
            upscale.weight_dtype
        ));
    }
    Ok(())
}

/// `PramaLLC/BEN3` still background removal settings (`image.background_removal`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct StillBackgroundRemoval {
    /// Checkpoint inside ComfyUI's `models/ben3/` (e.g. `ben3.pth`).
    pub model: String,
    /// Output background (`"transparent"`, `"white"`, `"black"`, `"green"`, default `"transparent"`).
    #[serde(default = "default_still_bg_background")]
    pub background: String,
    /// Inference precision (`"fp16"` or `"fp32"`, default `"fp16"`).
    #[serde(default = "default_still_bg_precision")]
    pub precision: String,
}

fn default_still_bg_background() -> String {
    "transparent".to_owned()
}

fn default_still_bg_precision() -> String {
    "fp16".to_owned()
}

const STILL_BG_BACKGROUNDS: [&str; 4] = ["transparent", "white", "black", "green"];
const STILL_BG_PRECISIONS: [&str; 2] = ["fp16", "fp32"];

fn validate_still_background_removal(cfg: &StillBackgroundRemoval) -> Result<(), String> {
    if cfg.model.trim().is_empty() {
        return Err("image.background_removal.model is empty".into());
    }
    if !STILL_BG_BACKGROUNDS.contains(&cfg.background.as_str()) {
        return Err(format!(
            "image.background_removal.background: {:?} is not one of transparent, white, black, green",
            cfg.background
        ));
    }
    if !STILL_BG_PRECISIONS.contains(&cfg.precision.as_str()) {
        return Err(format!(
            "image.background_removal.precision: {:?} is not one of fp16, fp32",
            cfg.precision
        ));
    }
    Ok(())
}

/// The image models a still is made with. Each brings its own text encoder and VAE.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(try_from = "ImageFile")]
pub struct Image {
    /// The image models on offer, in the order they are written. At least one.
    pub choices: Vec<ImageChoice>,
    /// The names image models on offer had before.
    pub formerly: Formerly,
    /// Optional `Kandinsky ImageSR 2.0` still upscaler for finished stills.
    pub upscale: Option<StillUpscale>,
    /// Optional `PramaLLC/BEN3` background removal for finished stills.
    pub background_removal: Option<StillBackgroundRemoval>,
}

/// Which of ComfyUI's image nodes a model is made for: the graph it is run with.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Family {
    /// `MiniMaxH3ImageConditioning`: sampled in a number of steps, by a scheduler.
    MinimaxH3Image,
    /// `PH3ImageConditioning`: sampled along sigmas that are written down.
    #[serde(rename = "p-h3-image")]
    PH3Image,
    /// `TextEncodeQwenImage21`: sampled along sigmas that are written down, or in a number
    /// of steps by a scheduler.
    #[serde(rename = "qwen-image-2.1")]
    QwenImage21,
}

impl Family {
    /// How the settings name the family.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::MinimaxH3Image => "minimax-h3-image",
            Self::PH3Image => "p-h3-image",
            Self::QwenImage21 => "qwen-image-2.1",
        }
    }

    /// The form of the tags a prompt for a model of the family names its pictures by.
    #[must_use]
    pub fn tags(self) -> Tags {
        match self {
            Self::MinimaxH3Image | Self::PH3Image => Tags::Picture,
            Self::QwenImage21 => Tags::Image,
        }
    }
}

/// How many pictures one still may take, the one to change and the reference pictures
/// together: what the makers of `p-h3-image` give as its most.
pub const STILL_PICTURES: usize = 8;

/// How many steps one still may be ordered in: each is sampled in turn, and the picture loses a
/// little at each.
pub const STILL_STEPS: usize = 8;

/// One image model on offer, and how it is sampled.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ImageChoice {
    /// What the page calls it. No two on offer have the same name.
    pub name: String,
    pub family: Family,
    pub unet: String,
    pub text_encoder: String,
    pub vae: String,
    pub sampler: String,
    /// The number of steps and the scheduler of a `minimax-h3-image` model, or of a
    /// `qwen-image-2.1` model that has no sigmas.
    pub steps: Option<u32>,
    pub scheduler: Option<String>,
    /// The sigmas of a `p-h3-image` model, from the first step to 0, or of a
    /// `qwen-image-2.1` model that has no steps.
    pub sigmas: Option<Vec<f64>>,
    /// How large a still is made: a picture to change is brought to this size first.
    pub megapixels: f64,
    /// How far a `qwen-image-2.1` model is led away from what it makes without the prompt;
    /// 1 when none is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cfg: Option<f64>,
    /// The weights that make the picture of what a `qwen-image-2.1` model sampled, in the
    /// place of the VAE. None, whatever the settings name, for a model whose stills are
    /// smaller than a pixel head draws cleanly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_head: Option<String>,
    /// The `LoRAs` a `minimax-h3-image` or `qwen-image-2.1` model is loaded with, in the order
    /// they are applied.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loras: Vec<Lora>,
}

/// A `LoRA`, and how much of it is applied.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Lora {
    pub file: String,
    pub strength: f64,
}

/// The side of the largest square a `qwen-image-2.1` model makes, in pixels.
pub const LARGEST_SIDE: u32 = 2048;
/// The megapixels of that square: a `qwen-image-2.1` model is no larger.
const LARGEST_MEGAPIXELS: f64 = 4.0;
/// The side of the smallest square a pixel head draws cleanly: on smaller pictures it
/// leaves a mesh all over, where the VAE leaves none.
const SMALLEST_HEADED_SIDE: u32 = 1024;
/// The strength `LoraLoaderModelOnly` takes.
const STRENGTH: std::ops::RangeInclusive<f64> = -100.0..=100.0;

/// The side of a square of `megapixels`, in pixels, as a `qwen-image-2.1` model is told the
/// size of a still: a multiple of 64 that is not larger than asked for (1024 for 1, 1408
/// for 2), and not larger than the model makes.
#[must_use]
pub fn resolution(megapixels: f64) -> u32 {
    const GRID: f64 = 64.0;
    let side = ((megapixels.max(0.0).sqrt() * 1024.0) / GRID).floor() * GRID;
    // in range: the cast keeps the value
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let side = side.clamp(GRID, f64::from(LARGEST_SIDE)) as u32;
    side
}

/// How large a still is made when the settings do not say: what the makers tuned for.
pub const STILL_MEGAPIXELS: f64 = 4.0;
/// The sizes ComfyUI's scaling nodes take, in megapixels.
const STILL_SIZES: std::ops::RangeInclusive<f64> = 0.25..=16.0;

/// `image` as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageFile {
    megapixels: Option<f64>,
    choices: Vec<ImageChoiceFile>,
    #[serde(default)]
    upscale: Option<StillUpscale>,
    #[serde(default)]
    background_removal: Option<StillBackgroundRemoval>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageChoiceFile {
    name: Option<String>,
    #[serde(default)]
    formerly: Vec<String>,
    family: Family,
    unet: String,
    text_encoder: String,
    vae: String,
    sampler: String,
    steps: Option<u32>,
    scheduler: Option<String>,
    sigmas: Option<Vec<f64>>,
    megapixels: Option<f64>,
    cfg: Option<f64>,
    pixel_head: Option<String>,
    loras: Option<Vec<LoraFile>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoraFile {
    file: String,
    strength: Option<f64>,
}

/// The guidance `CFGGuider` takes.
const GUIDANCE: std::ops::RangeInclusive<f64> = 0.0..=100.0;

/// Whether sigmas lead a sampler from noise to the picture: two at least, each smaller than
/// the one before, down to 0.
fn descend(sigmas: &[f64]) -> bool {
    sigmas.len() >= 2
        && sigmas
            .iter()
            .all(|sigma| sigma.is_finite() && *sigma >= 0.0)
        && sigmas.windows(2).all(|pair| pair[0] > pair[1])
        && sigmas.last().is_some_and(|last| *last == 0.0)
}

/// Checks how a model is sampled: each family in its own way. `at` is how the file names
/// the model, for the message.
fn sampled(at: &str, written: &ImageChoiceFile) -> Result<(), String> {
    let family = written.family.name();
    match written.family {
        Family::MinimaxH3Image => {
            if written.steps.is_none_or(|steps| steps == 0) {
                return Err(format!(
                    "{at}.steps: a {family} model needs a number of steps"
                ));
            }
            if written.scheduler.as_deref().is_none_or(str::is_empty) {
                return Err(format!(
                    "{at}.scheduler: a {family} model needs a scheduler"
                ));
            }
            if written.sigmas.is_some() {
                return Err(format!(
                    "{at}.sigmas: a {family} model is sampled in steps, not along sigmas"
                ));
            }
        }
        Family::PH3Image => {
            if !written.sigmas.as_deref().is_some_and(descend) {
                return Err(format!(
                    "{at}.sigmas: a {family} model needs its sigmas, each smaller than the one before, down to 0"
                ));
            }
            for (key, given) in [
                ("steps", written.steps.is_some()),
                ("scheduler", written.scheduler.is_some()),
            ] {
                if given {
                    return Err(format!(
                        "{at}.{key}: a {family} model is sampled along its sigmas"
                    ));
                }
            }
        }
        Family::QwenImage21 => match (&written.sigmas, written.steps, &written.scheduler) {
            (Some(sigmas), None, None) => {
                if !descend(sigmas) {
                    return Err(format!(
                        "{at}.sigmas: each smaller than the one before, down to 0"
                    ));
                }
            }
            (Some(_), _, _) => {
                return Err(format!(
                    "{at}.sigmas: a {family} model is sampled along its sigmas, or in steps by a scheduler; not both"
                ));
            }
            (None, None, None) => {
                return Err(format!(
                    "{at}: a {family} model needs its sigmas, or steps and a scheduler"
                ));
            }
            (None, steps, scheduler) => {
                if steps.is_none_or(|steps| steps == 0) {
                    return Err(format!(
                        "{at}.steps: a {family} model without sigmas needs a number of steps"
                    ));
                }
                if scheduler.as_deref().is_none_or(str::is_empty) {
                    return Err(format!(
                        "{at}.scheduler: a {family} model without sigmas needs a scheduler"
                    ));
                }
            }
        },
    }
    Ok(())
}

/// Checks optional family-specific settings (`cfg`, `pixel_head`, `loras`), and answers with
/// the model's `LoRAs`. `at` is how the file names the model, for the message.
fn extras(at: &str, written: &mut ImageChoiceFile) -> Result<Vec<Lora>, String> {
    if written.family != Family::QwenImage21 {
        for (key, given) in [
            ("cfg", written.cfg.is_some()),
            ("pixel_head", written.pixel_head.is_some()),
        ] {
            if given {
                return Err(format!(
                    "{at}.{key}: a {} model takes none; only a {} model does",
                    written.family.name(),
                    Family::QwenImage21.name()
                ));
            }
        }
    }
    if !matches!(written.family, Family::MinimaxH3Image | Family::QwenImage21)
        && written.loras.is_some()
    {
        return Err(format!(
            "{at}.loras: a {} model takes none; only a {} or {} model does",
            written.family.name(),
            Family::MinimaxH3Image.name(),
            Family::QwenImage21.name()
        ));
    }
    if written.cfg.is_some_and(|cfg| !GUIDANCE.contains(&cfg)) {
        return Err(format!(
            "{at}.cfg: outside {} to {}",
            GUIDANCE.start(),
            GUIDANCE.end()
        ));
    }
    if written.pixel_head.as_deref().is_some_and(str::is_empty) {
        return Err(format!("{at}.pixel_head is empty"));
    }
    let mut loras = Vec::new();
    for (n, lora) in written.loras.take().into_iter().flatten().enumerate() {
        let at = format!("{at}.loras[{}]", n + 1);
        if lora.file.is_empty() {
            return Err(format!("{at}.file is empty"));
        }
        let strength = lora.strength.unwrap_or(1.0);
        if !STRENGTH.contains(&strength) {
            return Err(format!(
                "{at}.strength: {strength} is outside {} to {}",
                STRENGTH.start(),
                STRENGTH.end()
            ));
        }
        loras.push(Lora {
            file: lora.file,
            strength,
        });
    }
    Ok(loras)
}

/// Checks one image model on offer. `at` is how the file names it, for the message;
/// `shared` the size of a model that names none.
fn image_choice(
    at: &str,
    mut written: ImageChoiceFile,
    shared: f64,
) -> Result<ImageChoice, String> {
    let name = match &written.name {
        Some(name) => name.trim().to_owned(),
        None => file_stem(&written.unet).to_owned(),
    };
    for (key, value) in [
        ("unet", &written.unet),
        ("name", &name),
        ("text_encoder", &written.text_encoder),
        ("vae", &written.vae),
        ("sampler", &written.sampler),
    ] {
        if value.is_empty() {
            return Err(format!("{at}.{key} is empty"));
        }
    }
    let loras = extras(at, &mut written)?;
    sampled(at, &written)?;
    let megapixels = written.megapixels.unwrap_or(shared);
    if !STILL_SIZES.contains(&megapixels) {
        return Err(format!(
            "{at}.megapixels: {megapixels} is outside {} to {}",
            STILL_SIZES.start(),
            STILL_SIZES.end()
        ));
    }
    let (megapixels, pixel_head) = if written.family == Family::QwenImage21 {
        // no larger than the family makes; and decoded by the VAE where the still is
        // smaller than a pixel head draws cleanly
        let megapixels = megapixels.min(LARGEST_MEGAPIXELS);
        let headed = resolution(megapixels) >= SMALLEST_HEADED_SIDE;
        (megapixels, written.pixel_head.filter(|_| headed))
    } else {
        (megapixels, written.pixel_head)
    };
    Ok(ImageChoice {
        name,
        family: written.family,
        unet: written.unet,
        text_encoder: written.text_encoder,
        vae: written.vae,
        sampler: written.sampler,
        steps: written.steps,
        scheduler: written.scheduler,
        sigmas: written.sigmas,
        megapixels,
        cfg: written.cfg,
        pixel_head,
        loras,
    })
}

impl TryFrom<ImageFile> for Image {
    type Error = String;

    fn try_from(file: ImageFile) -> Result<Self, String> {
        let shared = file.megapixels.unwrap_or(STILL_MEGAPIXELS);
        if !STILL_SIZES.contains(&shared) {
            return Err(format!(
                "image.megapixels: {shared} is outside {} to {}",
                STILL_SIZES.start(),
                STILL_SIZES.end()
            ));
        }
        if file.choices.is_empty() {
            return Err("image.choices is empty: leave image out to make videos only".into());
        }
        let (checked, before): (Vec<_>, Vec<_>) = file
            .choices
            .into_iter()
            .enumerate()
            .map(|(n, mut written)| {
                let before = std::mem::take(&mut written.formerly);
                let at = format!("image.choices[{}]", n + 1);
                (image_choice(&at, written, shared), before)
            })
            .unzip();
        let choices = checked.into_iter().collect::<Result<Vec<_>, _>>()?;
        for (n, one) in choices.iter().enumerate() {
            if choices[..n].iter().any(|other| other.name == one.name) {
                return Err(format!(
                    "image.choices: two image models are named {:?}",
                    one.name
                ));
            }
        }
        let names: Vec<&str> = choices.iter().map(|one| one.name.as_str()).collect();
        let formerly = formerly("image.choices", &names, before)?;
        if let Some(upscale) = &file.upscale {
            validate_still_upscale(upscale)?;
        }
        if let Some(bg) = &file.background_removal {
            validate_still_background_removal(bg)?;
        }
        Ok(Self {
            choices,
            formerly,
            upscale: file.upscale,
            background_removal: file.background_removal,
        })
    }
}

/// One selectable video `LoRA` (for example a 360° orbit turnaround `LoRA`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VideoLora {
    pub name: String,
    pub file: String,
    #[serde(default = "default_one")]
    pub strength: f64,
    /// Marks this `LoRA` as the 360° orbit turnaround `LoRA` offered as a 1-tap preset on stills.
    #[serde(default)]
    pub orbit: bool,
    /// Optional short description shown in the UI tooltip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional source repository ID or URL (e.g. Hugging Face `owner/repo` or URL).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

const fn default_one() -> f64 {
    1.0
}

/// `MiniMax-H3-Fun-Controlnet` motion-control patch (`video.controlnet`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ControlNet {
    /// Model patch filename inside ComfyUI's `models/model_patches/`.
    pub model_patch: String,
    /// Default `ControlNet` strength (`0.0..=2.0`, default `1.0`).
    #[serde(default = "default_one")]
    pub default_strength: f64,
}

/// `H3 Ripple` frame-edit propagation `LoRA` & sampling setup (`video.ripple`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Ripple {
    /// Ripple `LoRA` filename inside ComfyUI's `models/loras/` (e.g. `H3/minimax_H3_Ripple-v1.safetensors`).
    pub lora: String,
    /// Optional dedicated `MiniMax` H3 UNET (e.g. low-RAM `minimax_h3_fl2va_pruned_fp8_Q4_0.gguf`).
    /// When omitted, runs Ripple on the source take's video model directly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unet: Option<String>,
    /// Optional `Pika H3 Flex` `LoRA` applied before the Ripple `LoRA` (required for non-turbo FL2VA bases).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pika_lora: Option<String>,
    /// Ripple `LoRA` strength (`0.0..=2.0`, default `1.0`).
    #[serde(default = "default_one")]
    pub strength: f64,
    /// `Pika H3 Flex` `LoRA` strength (`0.0..=2.0`, default `1.0`).
    #[serde(default = "default_one")]
    pub pika_strength: f64,
    /// Sampling steps override (defaults to `6` when `pika_lora` is set, else `8` or fallback model steps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
    /// Sampler name override (defaults to `"lcm"` when `pika_lora` is set, else fallback model sampler).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampler: Option<String>,
    /// Scheduler name override (defaults to `"simple"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduler: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Video {
    /// The size of a frame; 0.4 is 864x480 in 16:9.
    pub megapixels: f64,
    /// The lengths the page offers, in seconds.
    pub seconds: Vec<u32>,
    pub default_seconds: u32,
    /// How many reference pictures one video may take.
    pub max_refs: usize,
    /// Optional `LoRAs` selectable per video order.
    pub loras: Vec<VideoLora>,
    /// Optional `MiniMax-H3-Fun-Controlnet` model patch enabling motion/dance control videos.
    pub controlnet: Option<ControlNet>,
    /// Optional `H3 Ripple` frame-edit propagation settings enabling visual retouch retakes.
    pub ripple: Option<Ripple>,
    /// Optional local path to ComfyUI's `models/refmods` directory, enabling fast header
    /// inspection, rename, and delete on managed `RefMod` files.
    pub refmods_dir: Option<PathBuf>,
    /// Subdirectories under `models/refmods` visible to this instance (`""` = root only).
    /// Defaults to `[""]` so sibling subdirectories stay isolated unless explicitly listed.
    pub refmod_dirs: Vec<String>,
    /// Subdirectory under `models/refmods` where newly created `RefMod`s are saved (`""` = root).
    pub refmod_save_dir: String,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            megapixels: 0.4,
            seconds: vec![1, 3, 5, 8],
            default_seconds: 5,
            max_refs: MAX_REFS,
            loras: Vec::new(),
            controlnet: None,
            ripple: None,
            refmods_dir: None,
            refmod_dirs: vec![String::new()],
            refmod_save_dir: String::new(),
        }
    }
}

/// Maximum video length offered, in seconds (lengths over 8 seconds are chained with
/// `ComfyUI-H3-Motion-Context`).
pub const MAX_SECONDS: u32 = 60;
/// H3 takes up to nine reference pictures.
pub const MAX_REFS: usize = 9;

fn url(name: &str, value: &mut String) -> Result<(), String> {
    if !(value.starts_with("http://") || value.starts_with("https://")) {
        return Err(format!("{name}: {value:?} is not an http(s) URL"));
    }
    while value.ends_with('/') {
        value.pop();
    }
    Ok(())
}

/// The address environment variable `name` gives a service, checked as the settings file's
/// are: `None` for an empty value, which links the instance to none.
fn linked(name: &str, raw: &str) -> Result<Option<String>, String> {
    let mut value = raw.trim().to_owned();
    if value.is_empty() {
        return Ok(None);
    }
    url(name, &mut value)?;
    Ok(Some(value))
}

fn has_kandinsky_vsr_fields(choice: &UpscaleChoice) -> bool {
    choice.upscaler_x2.is_some()
        || choice.upscaler_x4.is_some()
        || choice.stitch.is_some()
        || choice.window_frames.is_some()
}

fn validate_seedvr2_choice(choice: &UpscaleChoice) -> Result<(), String> {
    if choice.unet.as_deref().is_some_and(|s| s.trim().is_empty()) {
        return Err(format!("upscale.choices {:?}: unet is empty", choice.name));
    }
    if choice.vae.as_deref().is_some_and(|s| s.trim().is_empty()) {
        return Err(format!("upscale.choices {:?}: vae is empty", choice.name));
    }
    if choice
        .scale_method
        .as_deref()
        .is_some_and(|s| s.trim().is_empty())
    {
        return Err(format!(
            "upscale.choices {:?}: scale_method is empty",
            choice.name
        ));
    }
    if let Some(cc) = choice.color_correction.as_deref()
        && !UPSCALE_COLOR_CORRECTIONS.contains(&cc)
    {
        return Err(format!(
            "upscale.choices {:?}: color_correction {cc:?} is not one of none, wavelet, lab, adain",
            choice.name
        ));
    }
    if choice.model.is_some()
        || choice.model_scale.is_some()
        || choice.detail.is_some()
        || has_kandinsky_vsr_fields(choice)
    {
        return Err(format!(
            "upscale.choices {:?}: model/model_scale/detail/kandinsky_vsr fields are not valid for kind: seedvr2",
            choice.name
        ));
    }
    Ok(())
}

fn validate_model_choice(choice: &UpscaleChoice) -> Result<(), String> {
    if choice.model.as_deref().is_none_or(|s| s.trim().is_empty()) {
        return Err(format!(
            "upscale.choices {:?}: model is required for kind: model",
            choice.name
        ));
    }
    if let Some(scale) = choice.model_scale
        && !(scale.is_finite() && (1.0..=8.0).contains(&scale))
    {
        return Err(format!(
            "upscale.choices {:?}: model_scale {scale} is outside 1.0 to 8.0",
            choice.name
        ));
    }
    if choice.unet.is_some()
        || choice.vae.is_some()
        || choice.color_correction.is_some()
        || choice.scale_method.is_some()
        || choice.detail.is_some()
        || has_kandinsky_vsr_fields(choice)
    {
        return Err(format!(
            "upscale.choices {:?}: seedvr2/relay_vsr/kandinsky_vsr fields are not valid for kind: model",
            choice.name
        ));
    }
    Ok(())
}

fn validate_relay_vsr_choice(choice: &UpscaleChoice) -> Result<(), String> {
    if choice.unet.as_deref().is_none_or(|s| s.trim().is_empty()) {
        return Err(format!(
            "upscale.choices {:?}: unet is required for kind: relay_vsr",
            choice.name
        ));
    }
    if choice.vae.as_deref().is_none_or(|s| s.trim().is_empty()) {
        return Err(format!(
            "upscale.choices {:?}: vae is required for kind: relay_vsr",
            choice.name
        ));
    }
    if let Some(scale) = choice.model_scale
        && !(scale.is_finite() && (1.0..=8.0).contains(&scale))
    {
        return Err(format!(
            "upscale.choices {:?}: model_scale {scale} is outside 1.0 to 8.0",
            choice.name
        ));
    }
    if let Some(detail) = choice.detail
        && !(detail.is_finite() && (0.0..=1.0).contains(&detail))
    {
        return Err(format!(
            "upscale.choices {:?}: detail {detail} is outside 0.0 to 1.0",
            choice.name
        ));
    }
    if choice.model.is_some()
        || choice.color_correction.is_some()
        || choice.scale_method.is_some()
        || has_kandinsky_vsr_fields(choice)
    {
        return Err(format!(
            "upscale.choices {:?}: model/color_correction/scale_method/kandinsky_vsr fields are not valid for kind: relay_vsr",
            choice.name
        ));
    }
    Ok(())
}

fn validate_recavsr_choice(choice: &UpscaleChoice) -> Result<(), String> {
    if choice.unet.as_deref().is_none_or(|s| s.trim().is_empty()) {
        return Err(format!(
            "upscale.choices {:?}: unet is required for kind: recavsr",
            choice.name
        ));
    }
    if let Some(cc) = choice.color_correction.as_deref()
        && !RECAVSR_COLOR_CORRECTIONS.contains(&cc)
    {
        return Err(format!(
            "upscale.choices {:?}: color_correction {cc:?} is not one of none, adain, wavelet for kind: recavsr",
            choice.name
        ));
    }
    if choice.vae.is_some()
        || choice.scale_method.is_some()
        || choice.model.is_some()
        || choice.model_scale.is_some()
        || choice.detail.is_some()
        || has_kandinsky_vsr_fields(choice)
    {
        return Err(format!(
            "upscale.choices {:?}: vae/scale_method/model/model_scale/detail/kandinsky_vsr fields are not valid for kind: recavsr",
            choice.name
        ));
    }
    Ok(())
}

fn validate_kandinsky_vsr_choice(choice: &UpscaleChoice) -> Result<(), String> {
    for (field, value) in [
        ("unet", choice.unet.as_deref()),
        ("vae", choice.vae.as_deref()),
        ("upscaler_x2", choice.upscaler_x2.as_deref()),
        ("upscaler_x4", choice.upscaler_x4.as_deref()),
    ] {
        if value.is_none_or(|s| s.trim().is_empty()) {
            return Err(format!(
                "upscale.choices {:?}: {field} is required for kind: kandinsky_vsr",
                choice.name
            ));
        }
    }
    if let Some(scale) = choice.model_scale
        && !KANDINSKY_VSR_SCALES
            .iter()
            .any(|allowed| (scale - allowed).abs() < 1e-6)
    {
        return Err(format!(
            "upscale.choices {:?}: model_scale {scale} is not one of 2.0, 2.25, 4.0 for kind: kandinsky_vsr",
            choice.name
        ));
    }
    if let Some(stitch) = choice.stitch.as_deref()
        && !KANDINSKY_VSR_STITCHES.contains(&stitch)
    {
        return Err(format!(
            "upscale.choices {:?}: stitch {stitch:?} is not one of latent, pixels",
            choice.name
        ));
    }
    if let Some(wf) = choice.window_frames
        && !((17..=505).contains(&wf) && (wf - 1).is_multiple_of(8))
    {
        return Err(format!(
            "upscale.choices {:?}: window_frames {wf} must be 1 + 8k within 17..=505",
            choice.name
        ));
    }
    if choice.model.is_some()
        || choice.color_correction.is_some()
        || choice.scale_method.is_some()
        || choice.detail.is_some()
    {
        return Err(format!(
            "upscale.choices {:?}: model/color_correction/scale_method/detail are not valid for kind: kandinsky_vsr",
            choice.name
        ));
    }
    Ok(())
}

fn validate_upscale_choice<'a>(
    choice: &'a UpscaleChoice,
    seen: &mut std::collections::HashSet<&'a str>,
) -> Result<(), String> {
    if choice.name.trim().is_empty() {
        return Err("upscale.choices: choice name is empty".into());
    }
    if !seen.insert(choice.name.as_str()) {
        return Err(format!(
            "upscale.choices: duplicate choice name {:?}",
            choice.name
        ));
    }
    match choice.kind {
        UpscaleKind::Seedvr2 => validate_seedvr2_choice(choice),
        UpscaleKind::Model => validate_model_choice(choice),
        UpscaleKind::RelayVsr => validate_relay_vsr_choice(choice),
        UpscaleKind::Recavsr => validate_recavsr_choice(choice),
        UpscaleKind::KandinskyVsr => validate_kandinsky_vsr_choice(choice),
    }
}

fn validate_upscale(upscale: &Upscale) -> Result<(), String> {
    if upscale.unet.trim().is_empty() {
        return Err("upscale.unet is empty".into());
    }
    if upscale
        .draft_unet
        .as_deref()
        .is_some_and(|s| s.trim().is_empty())
    {
        return Err("upscale.draft_unet is empty".into());
    }
    if upscale.vae.trim().is_empty() {
        return Err("upscale.vae is empty".into());
    }
    if !(upscale.multiplier.is_finite() && (1.0..=4.0).contains(&upscale.multiplier)) {
        return Err(format!(
            "upscale.multiplier: {} is outside 1.0 to 4.0",
            upscale.multiplier
        ));
    }
    if upscale.temporal_overlap > 16 {
        return Err(format!(
            "upscale.temporal_overlap: {} is more than 16",
            upscale.temporal_overlap
        ));
    }
    if !UPSCALE_COLOR_CORRECTIONS.contains(&upscale.color_correction.as_str()) {
        return Err(format!(
            "upscale.color_correction: {:?} is not one of none, wavelet, lab, adain",
            upscale.color_correction
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for choice in &upscale.choices {
        validate_upscale_choice(choice, &mut seen)?;
    }
    for (field, value) in [
        ("upscale.default_rough", upscale.default_rough.as_deref()),
        ("upscale.default_cut", upscale.default_cut.as_deref()),
    ] {
        if let Some(name) = value
            && !seen.contains(name)
        {
            return Err(format!("{field}: {name:?} is not one of upscale.choices"));
        }
    }
    Ok(())
}

const fn default_true() -> bool {
    true
}

/// Reads the YAML settings file.
#[allow(clippy::too_many_lines)]
pub fn parse(yaml: &str) -> Result<Config, String> {
    let mut config: Config = serde_norway::from_str(yaml).map_err(|e| e.to_string())?;
    url("comfyui", &mut config.comfyui)?;
    url("llm.url", &mut config.llm.url)?;
    if let Some(voice) = &mut config.voice {
        url("voice.url", &mut voice.url)?;
    }
    if let Some(image_desk) = &mut config.image_desk {
        url("image_desk.url", &mut image_desk.url)?;
    }
    validate_hosts("hosts", &mut config.hosts)?;
    let video = &config.video;
    if !(0.1..=2.0).contains(&video.megapixels) {
        return Err(format!(
            "video.megapixels: {} is outside 0.1 to 2.0",
            video.megapixels
        ));
    }
    if video.seconds.is_empty() {
        return Err("video.seconds is empty".into());
    }
    if let Some(bad) = video
        .seconds
        .iter()
        .find(|s| !(1..=MAX_SECONDS).contains(*s))
    {
        return Err(format!(
            "video.seconds: {bad} is outside 1 to {MAX_SECONDS}"
        ));
    }
    if !video.seconds.contains(&video.default_seconds) {
        return Err(format!(
            "video.default_seconds: {} is not one of video.seconds",
            video.default_seconds
        ));
    }
    if video.max_refs > MAX_REFS {
        return Err(format!(
            "video.max_refs: {} is more than {MAX_REFS}",
            video.max_refs
        ));
    }
    validate_video_loras(&mut config.video.loras)?;
    if let Some(ctrl) = &config.video.controlnet {
        if ctrl.model_patch.trim().is_empty() {
            return Err("video.controlnet.model_patch is empty".into());
        }
        if !(ctrl.default_strength.is_finite() && (0.0..=2.0).contains(&ctrl.default_strength)) {
            return Err(format!(
                "video.controlnet.default_strength: {} is outside 0.0 to 2.0",
                ctrl.default_strength
            ));
        }
    }
    if let Some(ripple) = &config.video.ripple {
        if ripple.lora.trim().is_empty() {
            return Err("video.ripple.lora is empty".into());
        }
        if let Some(unet) = &ripple.unet
            && unet.trim().is_empty()
        {
            return Err("video.ripple.unet is empty".into());
        }
        if let Some(pika) = &ripple.pika_lora
            && pika.trim().is_empty()
        {
            return Err("video.ripple.pika_lora is empty".into());
        }
        if !(ripple.strength.is_finite() && (0.0..=2.0).contains(&ripple.strength)) {
            return Err(format!(
                "video.ripple.strength: {} is outside 0.0 to 2.0",
                ripple.strength
            ));
        }
        if !(ripple.pika_strength.is_finite() && (0.0..=2.0).contains(&ripple.pika_strength)) {
            return Err(format!(
                "video.ripple.pika_strength: {} is outside 0.0 to 2.0",
                ripple.pika_strength
            ));
        }
        if let Some(steps) = ripple.steps
            && !(1..=50).contains(&steps)
        {
            return Err(format!("video.ripple.steps: {steps} is outside 1 to 50"));
        }
        if let Some(sampler) = &ripple.sampler
            && sampler.trim().is_empty()
        {
            return Err("video.ripple.sampler is empty".into());
        }
        if let Some(scheduler) = &ripple.scheduler
            && scheduler.trim().is_empty()
        {
            return Err("video.ripple.scheduler is empty".into());
        }
    }
    if let Some(dir) = &config.video.refmods_dir
        && dir.as_os_str().is_empty()
    {
        return Err("video.refmods_dir is empty".into());
    }
    if config.video.refmod_dirs.is_empty() {
        return Err("video.refmod_dirs is empty".into());
    }
    let mut norm_dirs = Vec::with_capacity(config.video.refmod_dirs.len());
    for raw in &config.video.refmod_dirs {
        let norm = crate::refmod::normalize_dir(raw)
            .ok_or_else(|| format!("video.refmod_dirs: invalid directory {raw:?}"))?;
        if !norm_dirs.contains(&norm) {
            norm_dirs.push(norm);
        }
    }
    let save_dir =
        crate::refmod::normalize_dir(&config.video.refmod_save_dir).ok_or_else(|| {
            format!(
                "video.refmod_save_dir: invalid directory {:?}",
                config.video.refmod_save_dir
            )
        })?;
    if !norm_dirs.contains(&save_dir) {
        return Err(format!(
            "video.refmod_save_dir: {save_dir:?} is not listed in video.refmod_dirs"
        ));
    }
    config.video.refmod_dirs = norm_dirs;
    config.video.refmod_save_dir = save_dir;
    if let Some(upscale) = &config.upscale {
        validate_upscale(upscale)?;
    }
    Ok(config)
}

/// Normalizes and validates every entry in `video.loras`.
fn validate_video_loras(loras: &mut [VideoLora]) -> Result<(), String> {
    let mut seen_loras = std::collections::HashSet::new();
    for (n, lora) in loras.iter_mut().enumerate() {
        let at = format!("video.loras[{}]", n + 1);
        lora.name = lora.name.trim().to_owned();
        if lora.name.is_empty() {
            return Err(format!("{at}.name is empty"));
        }
        if !seen_loras.insert(lora.name.clone()) {
            return Err(format!("video.loras: duplicate lora name {:?}", lora.name));
        }
        if lora.file.trim().is_empty() {
            return Err(format!("{at}.file is empty"));
        }
        if !(lora.strength.is_finite() && STRENGTH.contains(&lora.strength)) {
            return Err(format!(
                "{at}.strength: {} is outside {} to {}",
                lora.strength,
                STRENGTH.start(),
                STRENGTH.end()
            ));
        }
        lora.description = lora
            .description
            .take()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        lora.source = lora
            .source
            .take()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
    }
    Ok(())
}

/// Parses an instance-specific YAML list of extra [`VideoLora`] entries, appends them to
/// `config.video.loras`, and validates the combined list.
pub fn merge_video_loras_yaml(config: &mut Config, yaml: &str) -> Result<(), String> {
    let extra = serde_norway::from_str::<Option<Vec<VideoLora>>>(yaml)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let orig_len = config.video.loras.len();
    config.video.loras.extend(extra);
    if let Err(err) = validate_video_loras(&mut config.video.loras) {
        config.video.loras.truncate(orig_len);
        return Err(err);
    }
    Ok(())
}

/// Applies optional instance-specific environment overrides (`DESK_CLEAN_COMFYUI`,
/// `DESK_IMAGE_DESK_URL`, `DESK_VOICE_URL`, `DESK_REFMOD_DIRS`, `DESK_REFMOD_SAVE_DIR`,
/// `DESK_VIDEO_LORAS_FILE`) on top of a parsed [`Config`], so multiple instances can share
/// one canonical `desk.yaml` without duplicating model/upscale settings, each linked to
/// services and `LoRA` lists of its own.
pub fn apply_env<F>(config: &mut Config, get: F) -> Result<(), String>
where
    F: Fn(&str) -> Option<String>,
{
    if let Some(raw) = get("DESK_CLEAN_COMFYUI") {
        let trimmed = raw.trim().to_ascii_lowercase();
        if !trimmed.is_empty() {
            config.clean_comfyui = match trimmed.as_str() {
                "1" | "true" | "yes" => true,
                "0" | "false" | "no" => false,
                _ => {
                    return Err(format!(
                        "DESK_CLEAN_COMFYUI: {raw:?} must be true/false (or 1/0)"
                    ));
                }
            };
        }
    }
    // the services an instance is linked to: another address, or none with an empty value
    if let Some(raw) = get("DESK_IMAGE_DESK_URL") {
        config.image_desk = linked("DESK_IMAGE_DESK_URL", &raw)?.map(|url| ImageDesk { url });
    }
    if let Some(raw) = get("DESK_VOICE_URL") {
        config.voice = linked("DESK_VOICE_URL", &raw)?.map(|url| Voice { url });
    }
    if let Some(raw) = get("DESK_REFMOD_DIRS") {
        let mut norm_dirs = Vec::new();
        for part in raw.split(',') {
            let norm = crate::refmod::normalize_dir(part)
                .ok_or_else(|| format!("DESK_REFMOD_DIRS: invalid directory {part:?}"))?;
            if !norm_dirs.contains(&norm) {
                norm_dirs.push(norm);
            }
        }
        if norm_dirs.is_empty() {
            return Err("DESK_REFMOD_DIRS is empty".into());
        }
        config.video.refmod_dirs = norm_dirs;
    }
    if let Some(raw) = get("DESK_REFMOD_SAVE_DIR") {
        let norm = crate::refmod::normalize_dir(&raw)
            .ok_or_else(|| format!("DESK_REFMOD_SAVE_DIR: invalid directory {raw:?}"))?;
        config.video.refmod_save_dir = norm;
    }
    if !config
        .video
        .refmod_dirs
        .contains(&config.video.refmod_save_dir)
    {
        return Err(format!(
            "video.refmod_save_dir: {:?} is not listed in video.refmod_dirs",
            config.video.refmod_save_dir
        ));
    }
    if let Some(raw) = get("DESK_VIDEO_LORAS_FILE") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let yaml = std::fs::read_to_string(trimmed)
                .map_err(|e| format!("DESK_VIDEO_LORAS_FILE ({trimmed}): {e}"))?;
            merge_video_loras_yaml(config, &yaml)
                .map_err(|e| format!("DESK_VIDEO_LORAS_FILE ({trimmed}): {e}"))?;
        }
    }
    if let Some(raw) = get("DESK_HOSTS") {
        let mut extra: Vec<String> = raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        validate_hosts("DESK_HOSTS", &mut extra)?;
        for host in extra {
            if !config.hosts.contains(&host) {
                config.hosts.push(host);
            }
        }
    }
    Ok(())
}

fn validate_hosts(field: &str, hosts: &mut [String]) -> Result<(), String> {
    for host in hosts {
        let trimmed = host.trim().to_owned();
        if !crate::guard::is_valid_host_name(&trimmed) {
            return Err(format!("{field}: {host:?} is no name of a host"));
        }
        *host = trimmed;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) const SAMPLE: &str = "
comfyui: http://127.0.0.1:8188/
llm:
  url: http://127.0.0.1:8000/v1/
model:
  unet: unet.safetensors
  text_encoder: te.safetensors
  video_vae: vae.safetensors
  audio_vae: audio.safetensors
  steps: 8
  sampler: euler
  scheduler: simple
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_with_the_defaults_for_the_video() {
        let config = parse(SAMPLE).expect("the sample is valid");
        assert_eq!(config.comfyui, "http://127.0.0.1:8188", "trailing slash");
        assert!(
            !config.parallel_upscale,
            "parallel_upscale defaults to false"
        );
        assert!(config.manage_models, "manage_models defaults to true");
        assert!(!config.clean_comfyui, "clean_comfyui defaults to false");
        let dual =
            format!("{SAMPLE}parallel_upscale: true\nmanage_models: false\nclean_comfyui: true\n");
        let dual = parse(&dual).expect("dual-lane settings parse");
        assert!(dual.parallel_upscale, "parallel_upscale enabled");
        assert!(!dual.manage_models, "manage_models disabled");
        assert!(dual.clean_comfyui, "clean_comfyui enabled");
        assert_eq!(config.llm.url, "http://127.0.0.1:8000/v1");
        assert_eq!(config.video, Video::default());
        assert_eq!(config.model.text_encoder, "te.safetensors");
        assert_eq!(
            config.model.choices,
            [Choice {
                name: "unet".into(),
                unet: "unet.safetensors".into(),
                steps: 8,
                sampler: "euler".into(),
                scheduler: "simple".into(),
                volume_db: 0,
            }],
            "one model, named after its file"
        );
    }

    /// The sample with its one model replaced by a list of them.
    fn offering(choices: &str) -> String {
        SAMPLE
            .replace(
                "  unet: unet.safetensors\n",
                &if choices.is_empty() {
                    String::new()
                } else {
                    format!("  choices:\n{choices}")
                },
            )
            .replace("  steps: 8\n  sampler: euler\n  scheduler: simple\n", "")
    }

    const TWO: &str = "    - name: 本体 A
      unet: model-a.safetensors
      steps: 8
      sampler: lcm
      scheduler: simple
    - unet: sub/model-b.safetensors
      steps: 20
      sampler: euler
      scheduler: beta
";

    #[test]
    fn several_models_are_offered_in_the_order_they_are_written() {
        let config = parse(&offering(TWO)).expect("two models");
        assert_eq!(config.model.video_vae, "vae.safetensors", "shared");
        assert_eq!(
            config.model.choices,
            [
                Choice {
                    name: "本体 A".into(),
                    unet: "model-a.safetensors".into(),
                    steps: 8,
                    sampler: "lcm".into(),
                    scheduler: "simple".into(),
                    volume_db: 0,
                },
                Choice {
                    name: "model-b".into(),
                    unet: "sub/model-b.safetensors".into(),
                    steps: 20,
                    sampler: "euler".into(),
                    scheduler: "beta".into(),
                    volume_db: 0,
                },
            ],
            "a model without a name is called by its file"
        );
    }

    #[test]
    fn mistakes_in_the_models_on_offer_are_named() {
        refused(&offering("    []\n"), "model.choices is empty");
        refused(
            &SAMPLE.replace("  steps: 8\n", &format!("  steps: 8\n  choices:\n{TWO}")),
            "not both",
        );
        refused(&SAMPLE.replace("  sampler: euler\n", ""), "model.sampler");
        refused(&offering(""), "model.choices is missing");
        refused(
            &offering(&TWO.replace("steps: 20", "steps: 0")),
            "model.choices[2].steps",
        );
        refused(
            &offering(&TWO.replace("unet: model-a.safetensors", "unet: ''")),
            "model.choices[1].unet",
        );
        refused(
            &offering(&TWO.replace("name: 本体 A", "name: ' '")),
            "model.choices[1].name",
        );
        refused(
            &offering(&TWO.replace("name: 本体 A", "name: model-b")),
            "two models are named \"model-b\"",
        );
        refused(
            &offering(&TWO.replace("      sampler: lcm\n", "      sampler: lcm\n      cfg: 1\n")),
            "cfg",
        );
        let same_file = TWO.replace("sub/model-b.safetensors", "model-a.safetensors");
        let config = parse(&offering(
            &same_file.replace("- unet", "- name: 本体 A 20\n      unet"),
        ))
        .expect("one file may be offered with other settings");
        assert_eq!(config.model.choices[1].unet, config.model.choices[0].unet);
    }

    /// `TWO` with 本体 A called 本体 A2, and called by `before` before.
    fn renamed(before: &str) -> String {
        TWO.replace(
            "    - name: 本体 A\n",
            &format!("    - name: 本体 A2\n      formerly: {before}\n"),
        )
    }

    #[test]
    fn a_model_is_known_by_the_names_it_had_before() {
        for (yaml, form) in [(SAMPLE.to_owned(), "one model"), (offering(TWO), "a list")] {
            let config = parse(&yaml).expect(form);
            assert_eq!(
                config.model.formerly,
                Formerly::new(),
                "none written: {form}"
            );
        }
        let config = parse(&offering(&renamed("[本体 A, ' 本体 A1 ']"))).expect("names before");
        assert_eq!(config.model.choices[0].name, "本体 A2");
        assert_eq!(
            config.model.formerly,
            Formerly::from([
                ("本体 A".to_owned(), "本体 A2".to_owned()),
                ("本体 A1".to_owned(), "本体 A2".to_owned()),
            ]),
            "each name before is that of the model now"
        );
        let stills = STILLS.replace(
            "    - name: 画像 A\n",
            "    - name: 画像 A2\n      formerly: [画像 A]\n",
        );
        let image = parse(&with_images(&stills)).unwrap().image.unwrap();
        assert_eq!(
            image.formerly,
            Formerly::from([("画像 A".to_owned(), "画像 A2".to_owned())])
        );
        // a video model's name before may be an image model's name: they are not mixed
        let across = with_images(&STILLS.replace("name: 画像 A", "name: 本体 A"));
        let config = parse(&offering_in(&across, &renamed("[本体 A]"))).expect("two kinds");
        assert_eq!(config.model.formerly.len(), 1);
    }

    /// `yaml` with its one video model replaced by a list of them.
    fn offering_in(yaml: &str, choices: &str) -> String {
        yaml.replace(
            "  unet: unet.safetensors\n",
            &format!("  choices:\n{choices}"),
        )
        .replace("  steps: 8\n  sampler: euler\n  scheduler: simple\n", "")
    }

    #[test]
    fn mistakes_in_the_names_before_are_named() {
        refused(
            &offering(&renamed("[model-b]")),
            "model.choices[1].formerly: \"model-b\" is the name of a model on offer",
        );
        refused(
            &offering(&renamed("[本体 A2]")),
            "model.choices[1].formerly: \"本体 A2\" is the name of a model on offer",
        );
        refused(
            &offering(
                &renamed("[本体 X]")
                    .replace("    - unet:", "    - formerly: [本体 X]\n      unet:"),
            ),
            "model.choices[2].formerly: \"本体 X\" was the name of \"本体 A2\" as well",
        );
        refused(
            &offering(&renamed("['']")),
            "model.choices[1].formerly: a name is empty",
        );
        let stills = STILLS.replace(
            "    - name: 画像 A\n",
            "    - name: 画像 A2\n      formerly: [image-b]\n",
        );
        refused(
            &with_images(&stills),
            "image.choices[1].formerly: \"image-b\" is the name of a model on offer",
        );
    }

    #[test]
    fn a_model_turns_the_sound_of_its_videos_down_by_the_decibels_it_is_given() {
        let quiet = TWO.replace(
            "      scheduler: beta\n",
            "      scheduler: beta\n      volume_db: -6\n",
        );
        let config = parse(&offering(&quiet)).expect("a volume");
        let volumes: Vec<i32> = config.model.choices.iter().map(|c| c.volume_db).collect();
        assert_eq!(volumes, [0, -6], "as it is, where none is written");
        for edge in ["-100", "100"] {
            let yaml = offering(&quiet.replace("-6", edge));
            assert!(parse(&yaml).is_ok(), "{edge}");
        }
        for outside in ["-101", "101"] {
            refused(
                &offering(&quiet.replace("-6", outside)),
                &format!("model.choices[2].volume_db: {outside} is outside -100 to 100"),
            );
        }
        refused(&offering(&quiet.replace("-6", "-6.5")), "volume_db");

        // the one model written directly under `model`
        let alone = SAMPLE.replace("  steps: 8\n", "  steps: 8\n  volume_db: -6\n");
        let config = parse(&alone).expect("a volume beside unet");
        assert_eq!(config.model.choices[0].volume_db, -6);
        assert_eq!(parse(SAMPLE).expect("valid").model.choices[0].volume_db, 0);
        refused(
            &alone.replace("-6", "101"),
            "model.volume_db: 101 is outside",
        );
        refused(
            &offering(TWO).replace("  text_encoder", "  volume_db: -6\n  text_encoder"),
            "not both",
        );
    }

    fn refused(yaml: &str, part: &str) {
        let error = parse(yaml).expect_err(part);
        assert!(error.contains(part), "{error:?} does not name {part:?}");
    }

    #[test]
    fn mistakes_are_named() {
        refused(
            &SAMPLE.replace("http://127.0.0.1:8188/", "127.0.0.1:8188"),
            "comfyui",
        );
        refused(&SAMPLE.replace("steps: 8", "steps: 0"), "steps");
        refused(
            &SAMPLE.replace("unet: unet.safetensors", "unet: ''"),
            "model.unet",
        );
        refused(&format!("{SAMPLE}surprise: 1\n"), "surprise");
        refused(&format!("{SAMPLE}output_dir: /tmp\n"), "output_dir");
        refused(&format!("{SAMPLE}depot: http://127.0.0.1:5015\n"), "depot");
        refused(
            &format!("{SAMPLE}gpu:\n  switch: http://127.0.0.1:5017\n"),
            "gpu",
        );
    }

    #[test]
    fn the_lengths_on_offer_are_checked() {
        let with = |video: &str| format!("{SAMPLE}video:\n{video}");
        refused(&with("  seconds: []\n"), "seconds is empty");
        refused(&with("  seconds: [5, 61]\n"), "61 is outside");
        refused(&with("  seconds: [0, 5]\n"), "0 is outside");
        refused(&with("  seconds: [3, 8]\n"), "default_seconds");
        refused(&with("  megapixels: 4\n"), "megapixels");
        refused(&with("  max_refs: 10\n"), "max_refs");
        let config = parse(&with(
            "  seconds: [4, 10, 22, 60]\n  default_seconds: 10\n  max_refs: 2\n",
        ))
        .expect("valid lengths");
        assert_eq!(config.video.seconds, vec![4, 10, 22, 60]);
        assert_eq!(config.video.max_refs, 2);
        let short = parse(&with("  seconds: [1, 15]\n  default_seconds: 1\n"))
            .expect("one second is a length");
        assert_eq!(short.video.default_seconds, 1);
    }

    /// The sample with image models beside the video model.
    fn with_images(image: &str) -> String {
        format!("{SAMPLE}image:\n{image}")
    }

    const STILLS: &str = "  megapixels: 2
  choices:
    - name: 画像 A
      family: minimax-h3-image
      unet: image-a.safetensors
      text_encoder: te.safetensors
      vae: image-a-vae.safetensors
      steps: 6
      sampler: euler
      scheduler: simple
    - family: p-h3-image
      unet: sub/image-b.safetensors
      text_encoder: image-b-te.safetensors
      vae: image-b-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
      megapixels: 1.5
";

    #[test]
    fn a_file_without_image_models_makes_videos_only() {
        let config = parse(SAMPLE).expect("the sample is valid");
        assert_eq!(config.image, None, "no stills on offer");
    }

    #[test]
    fn image_models_are_offered_in_the_order_they_are_written() {
        let config = parse(&with_images(STILLS)).expect("two image models");
        let image = config.image.expect("stills are on offer");
        assert_eq!(
            image.choices,
            [
                ImageChoice {
                    name: "画像 A".into(),
                    family: Family::MinimaxH3Image,
                    unet: "image-a.safetensors".into(),
                    text_encoder: "te.safetensors".into(),
                    vae: "image-a-vae.safetensors".into(),
                    sampler: "euler".into(),
                    steps: Some(6),
                    scheduler: Some("simple".into()),
                    sigmas: None,
                    megapixels: 2.0,
                    cfg: None,
                    pixel_head: None,
                    loras: Vec::new(),
                },
                ImageChoice {
                    name: "image-b".into(),
                    family: Family::PH3Image,
                    unet: "sub/image-b.safetensors".into(),
                    text_encoder: "image-b-te.safetensors".into(),
                    vae: "image-b-vae.safetensors".into(),
                    sampler: "euler".into(),
                    steps: None,
                    scheduler: None,
                    sigmas: Some(vec![1.0, 0.9, 0.5, 0.0]),
                    megapixels: 1.5,
                    cfg: None,
                    pixel_head: None,
                    loras: Vec::new(),
                },
            ],
            "a model without a name is called by its file, one without a size has the shared one"
        );
        // the video models are read as before
        assert_eq!(config.model.choices.len(), 1);
    }

    #[test]
    fn one_image_model_is_enough_and_its_size_has_a_default() {
        let one = "  choices:
    - family: p-h3-image
      unet: image-b.safetensors
      text_encoder: image-b-te.safetensors
      vae: image-b-vae.safetensors
      sampler: euler
      sigmas: [1, 0]
";
        let image = parse(&with_images(one))
            .expect("one image model")
            .image
            .expect("stills are on offer");
        assert_eq!(image.choices.len(), 1);
        assert!(
            (image.choices[0].megapixels - STILL_MEGAPIXELS).abs() < f64::EPSILON,
            "{}",
            image.choices[0].megapixels
        );
    }

    #[test]
    fn mistakes_in_the_image_models_on_offer_are_named() {
        let bad = |from: &str, to: &str, part: &str| {
            assert!(STILLS.contains(from), "{from:?} is in the sample");
            refused(&with_images(&STILLS.replace(from, to)), part);
        };
        refused(&with_images("  megapixels: 2\n"), "choices");
        refused(&with_images("  choices: []\n"), "image.choices is empty");
        bad("family: p-h3-image", "family: other", "family");
        bad(
            "unet: image-a.safetensors",
            "unet: ''",
            "image.choices[1].unet",
        );
        bad(
            "vae: image-b-vae.safetensors",
            "vae: ''",
            "image.choices[2].vae",
        );
        bad("name: 画像 A", "name: ' '", "image.choices[1].name");
        bad(
            "name: 画像 A",
            "name: image-b",
            "two image models are named \"image-b\"",
        );
        // each family is stepped in its own way
        bad("      steps: 6\n", "", "image.choices[1].steps");
        bad(
            "      scheduler: simple\n",
            "",
            "image.choices[1].scheduler",
        );
        bad("steps: 6", "steps: 0", "image.choices[1].steps");
        bad(
            "      scheduler: simple\n",
            "      scheduler: simple\n      sigmas: [1, 0]\n",
            "image.choices[1].sigmas",
        );
        bad(
            "      sigmas: [1.0, 0.9, 0.5, 0.0]\n",
            "",
            "image.choices[2].sigmas",
        );
        bad(
            "sigmas: [1.0, 0.9, 0.5, 0.0]",
            "sigmas: [1.0]",
            "image.choices[2].sigmas",
        );
        bad(
            "sigmas: [1.0, 0.9, 0.5, 0.0]",
            "sigmas: [0.5, 0.9, 0.0]",
            "image.choices[2].sigmas",
        );
        bad(
            "      sigmas: [1.0, 0.9, 0.5, 0.0]\n",
            "      sigmas: [1.0, 0.9, 0.5, 0.0]\n      steps: 8\n",
            "image.choices[2].steps",
        );
        bad(
            "megapixels: 1.5",
            "megapixels: 40",
            "image.choices[2].megapixels",
        );
        bad("  megapixels: 2\n", "  megapixels: 0\n", "image.megapixels");
        bad(
            "      sampler: euler\n      sigmas",
            "      cfg: 1\n      sampler: euler\n      sigmas",
            "cfg",
        );
    }

    const QWEN: &str = "  megapixels: 2
  choices:
    - name: 画像 Q
      family: qwen-image-2.1
      unet: image-q.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
      pixel_head: head.safetensors
    - name: 画像 Q 35
      family: qwen-image-2.1
      unet: image-q-full.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: euler
      steps: 35
      scheduler: simple
      cfg: 5
      megapixels: 1
      loras:
        - file: sub/fast.safetensors
          strength: 0.8
        - file: look.safetensors
";

    #[test]
    fn a_model_of_the_third_family_is_sampled_along_sigmas_or_in_steps() {
        let image = parse(&with_images(QWEN))
            .expect("two models of the third family")
            .image
            .expect("stills are on offer");
        let turbo = &image.choices[0];
        assert_eq!(turbo.family, Family::QwenImage21);
        assert_eq!(turbo.sigmas, Some(vec![1.0, 0.9, 0.5, 0.0]));
        assert_eq!((turbo.steps, turbo.scheduler.as_deref()), (None, None));
        assert_eq!(turbo.cfg, None, "left to the graph: 1");
        assert_eq!(turbo.pixel_head.as_deref(), Some("head.safetensors"));
        assert!(turbo.loras.is_empty());
        let full = &image.choices[1];
        assert_eq!(
            (full.steps, full.scheduler.as_deref()),
            (Some(35), Some("simple"))
        );
        assert_eq!(full.sigmas, None);
        assert_eq!(full.cfg, Some(5.0));
        assert_eq!(full.pixel_head, None, "decoded by the VAE");
        assert_eq!(
            full.loras,
            [
                Lora {
                    file: "sub/fast.safetensors".into(),
                    strength: 0.8
                },
                Lora {
                    file: "look.safetensors".into(),
                    strength: 1.0
                },
            ],
            "in the order they are written; a LoRA without a strength has all of it"
        );
    }

    #[test]
    fn mistakes_in_a_model_of_the_third_family_are_named() {
        let bad = |from: &str, to: &str, part: &str| {
            assert!(QWEN.contains(from), "{from:?} is in the sample");
            refused(&with_images(&QWEN.replace(from, to)), part);
        };
        // sigmas, or steps and a scheduler: one of the two
        bad(
            "      sigmas: [1.0, 0.9, 0.5, 0.0]\n",
            "      sigmas: [1.0, 0.9, 0.5, 0.0]\n      steps: 8\n      scheduler: simple\n",
            "image.choices[1].sigmas",
        );
        bad(
            "      sigmas: [1.0, 0.9, 0.5, 0.0]\n",
            "",
            "image.choices[1]: a qwen-image-2.1 model needs",
        );
        bad(
            "sigmas: [1.0, 0.9, 0.5, 0.0]",
            "sigmas: [0.5, 1.0, 0.0]",
            "image.choices[1].sigmas",
        );
        bad(
            "      scheduler: simple\n",
            "",
            "image.choices[2].scheduler",
        );
        bad("      steps: 35\n", "", "image.choices[2].steps");
        bad("steps: 35", "steps: 0", "image.choices[2].steps");
        bad("cfg: 5", "cfg: -1", "image.choices[2].cfg");
        bad("cfg: 5", "cfg: 100.5", "image.choices[2].cfg");
        bad(
            "strength: 0.8",
            "strength: 101",
            "image.choices[2].loras[1].strength",
        );
        bad(
            "strength: 0.8",
            "strength: -100.5",
            "image.choices[2].loras[1].strength",
        );
        bad("cfg: 5", "cfg: .nan", "image.choices[2].cfg");
        bad(
            "pixel_head: head.safetensors",
            "pixel_head: ''",
            "image.choices[1].pixel_head",
        );
        bad(
            "file: look.safetensors",
            "file: ''",
            "image.choices[2].loras[2].file",
        );
        bad(
            "strength: 0.8",
            "strength: .inf",
            "image.choices[2].loras[1].strength",
        );
        bad("strength: 0.8", "weight: 0.8", "weight");
        bad("      loras:\n", "      loras: []\n      extra:\n", "extra");
    }

    #[test]
    fn a_pixel_head_is_left_out_where_the_still_is_smaller_than_it_draws_cleanly() {
        let sized = |megapixels: &str| {
            let yaml = QWEN.replace(
                "      pixel_head: head.safetensors\n",
                &format!("      pixel_head: head.safetensors\n      megapixels: {megapixels}\n"),
            );
            let image = parse(&with_images(&yaml)).expect("valid").image;
            image.expect("stills").choices.swap_remove(0)
        };
        for small in ["0.25", "0.5", "0.99"] {
            let choice = sized(small);
            assert_eq!(
                choice.pixel_head, None,
                "{small} megapixels: under 1 the head draws a mesh over the picture, the VAE does not"
            );
            assert!(resolution(choice.megapixels) < 1024);
        }
        for large in ["1", "2", "4"] {
            assert_eq!(
                sized(large).pixel_head.as_deref(),
                Some("head.safetensors"),
                "{large} megapixels"
            );
        }
    }

    #[test]
    fn a_model_of_the_third_family_is_no_larger_than_the_family_makes() {
        let yaml = QWEN.replace("megapixels: 1\n", "megapixels: 16\n");
        let image = parse(&with_images(&yaml)).expect("valid").image;
        let choices = image.expect("stills").choices;
        assert!(
            (choices[1].megapixels - 4.0).abs() < f64::EPSILON,
            "{}",
            choices[1].megapixels
        );
        assert_eq!(resolution(choices[1].megapixels), LARGEST_SIDE);
        // the other families are as large as they are written
        let yaml = STILLS.replace("megapixels: 1.5", "megapixels: 16");
        let image = parse(&with_images(&yaml)).expect("valid").image;
        assert!((image.expect("stills").choices[1].megapixels - 16.0).abs() < f64::EPSILON);
    }

    #[test]
    fn what_only_the_third_family_takes_is_refused_for_the_others() {
        for (key, written) in [
            ("cfg", "      cfg: 1\n"),
            ("pixel_head", "      pixel_head: head.safetensors\n"),
        ] {
            for (n, sampler) in [
                (1, "      sampler: euler\n      scheduler"),
                (2, "      sampler: euler\n      sigmas"),
            ] {
                assert!(STILLS.contains(sampler), "{sampler:?} is in the sample");
                let yaml = STILLS.replace(sampler, &format!("{written}{sampler}"));
                refused(&with_images(&yaml), &format!("image.choices[{n}].{key}"));
            }
        }
        let sampler = "      sampler: euler\n      sigmas";
        assert!(STILLS.contains(sampler), "{sampler:?} is in the sample");
        let yaml = STILLS.replace(
            sampler,
            &format!("      loras:\n        - file: look.safetensors\n{sampler}"),
        );
        refused(&with_images(&yaml), "image.choices[2].loras");
    }

    #[test]
    fn minimax_h3_image_accepts_and_validates_loras() {
        let anchor = "      sampler: euler\n      scheduler";
        assert!(STILLS.contains(anchor));
        let with_loras = STILLS.replace(
            anchor,
            &format!(
                "      loras:\n        - file: H3/fidelity.safetensors\n        - file: H3/style.safetensors\n          strength: 0.75\n{anchor}"
            ),
        );
        let image = parse(&with_images(&with_loras))
            .expect("minimax-h3-image accepts loras")
            .image
            .expect("stills");
        assert_eq!(
            image.choices[0].loras,
            [
                Lora {
                    file: "H3/fidelity.safetensors".into(),
                    strength: 1.0,
                },
                Lora {
                    file: "H3/style.safetensors".into(),
                    strength: 0.75,
                },
            ]
        );
        refused(
            &with_images(&with_loras.replace("file: H3/fidelity.safetensors", "file: ''")),
            "image.choices[1].loras[1].file",
        );
        refused(
            &with_images(&with_loras.replace("strength: 0.75", "strength: 101")),
            "image.choices[1].loras[2].strength",
        );
    }

    #[test]
    fn the_models_of_the_third_family_read_their_pictures_under_tags_of_another_form() {
        assert_eq!(Family::MinimaxH3Image.tags(), Tags::Picture);
        assert_eq!(Family::PH3Image.tags(), Tags::Picture);
        assert_eq!(Family::QwenImage21.tags(), Tags::Image);
        assert_eq!(Family::QwenImage21.name(), "qwen-image-2.1");
    }

    #[test]
    fn megapixels_give_the_side_of_a_square_of_that_size() {
        for (megapixels, side) in [
            (1.0, 1024),
            (2.0, 1408),
            (4.0, 2048),
            (0.25, 512),
            (1.5, 1216),
            (3.0, 1728),
            (16.0, 2048),
        ] {
            assert_eq!(resolution(megapixels), side, "{megapixels} megapixels");
        }
    }

    #[test]
    fn a_model_is_written_down_without_what_its_family_does_not_take() {
        let image = parse(&with_images(STILLS)).expect("valid").image;
        let kept = serde_json::to_value(&image.expect("stills").choices[1]).expect("JSON");
        let keys: Vec<&str> = kept
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "family",
                "megapixels",
                "name",
                "sampler",
                "scheduler",
                "sigmas",
                "steps",
                "text_encoder",
                "unet",
                "vae"
            ],
            "as before there was a third family"
        );
        // and a record from before is read
        let read: ImageChoice = serde_json::from_value(kept).expect("an old record");
        assert_eq!(
            (read.cfg, read.pixel_head, read.loras.len()),
            (None, None, 0)
        );

        let image = parse(&with_images(QWEN)).expect("valid").image;
        let choices = image.expect("stills").choices;
        let kept = serde_json::to_value(&choices[1]).expect("JSON");
        assert_eq!(kept["family"], "qwen-image-2.1");
        assert_eq!(kept["cfg"], 5.0);
        assert_eq!(kept["loras"][0]["file"], "sub/fast.safetensors");
        assert_eq!(kept["loras"][1]["strength"], 1.0);
        let read: ImageChoice = serde_json::from_value(kept).expect("its own record");
        assert_eq!(read, choices[1]);
        let turbo = serde_json::to_value(&choices[0]).expect("JSON");
        assert_eq!(turbo["pixel_head"], "head.safetensors");
        assert!(
            turbo.get("cfg").is_none() && turbo.get("loras").is_none(),
            "{turbo}"
        );
    }

    #[test]
    fn upscale_settings_are_read_with_defaults_and_validated() {
        let yaml = format!(
            "{SAMPLE}upscale:\n  unet: seedvr2_7b_int8_convrot.safetensors\n  vae: seedvr2_ema_vae_fp16.safetensors\n"
        );
        let config = parse(&yaml).expect("valid");
        let expected = Upscale {
            unet: "seedvr2_7b_int8_convrot.safetensors".into(),
            draft_unet: None,
            vae: "seedvr2_ema_vae_fp16.safetensors".into(),
            multiplier: 2.0,
            color_correction: "wavelet".into(),
            temporal_overlap: 0,
            choices: Vec::new(),
            default_rough: None,
            default_cut: None,
        };
        assert_eq!(config.upscale, Some(expected.clone()));
        assert_eq!(
            expected.unet_for(None),
            "seedvr2_7b_int8_convrot.safetensors"
        );
        assert_eq!(
            expected.unet_for(Some(1.0)),
            "seedvr2_7b_int8_convrot.safetensors"
        );

        let with_draft = format!(
            "{SAMPLE}upscale:\n  unet: seedvr2_7b_int8_convrot.safetensors\n  draft_unet: seedvr2_3b_int8_convrot.safetensors\n  vae: seedvr2_ema_vae_fp16.safetensors\n"
        );
        let parsed = parse(&with_draft).expect("valid").upscale.expect("upscale");
        assert_eq!(
            parsed.draft_unet.as_deref(),
            Some("seedvr2_3b_int8_convrot.safetensors")
        );
        assert_eq!(parsed.unet_for(None), "seedvr2_7b_int8_convrot.safetensors");
        assert_eq!(
            parsed.unet_for(Some(1.0)),
            "seedvr2_3b_int8_convrot.safetensors"
        );

        for bad in [
            format!("{SAMPLE}upscale:\n  unet: \"\"\n  vae: v.safetensors\n"),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  draft_unet: \"\"\n  vae: v.safetensors\n"
            ),
            format!("{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: \"\"\n"),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  multiplier: 0.5\n"
            ),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  temporal_overlap: 32\n"
            ),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  color_correction: bogus\n"
            ),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn upscale_presets_support_seedvr2_and_lightweight_models_and_validate_defaults() {
        let yaml = format!(
            "{SAMPLE}upscale:
  unet: seedvr2_3b_int8_convrot.safetensors
  vae: seedvr2_ema_vae_fp16.safetensors
  default_rough: SeedVR2 3B (FP16)
  default_cut: SeedVR2 7B (FP16 / lab)
  choices:
    - name: SeedVR2 3B (FP16)
      unet: seedvr2_3b_fp16.safetensors
      color_correction: none
    - name: SeedVR2 7B (FP16 / lab)
      unet: seedvr2_7b_fp16.safetensors
      color_correction: lab
      scale_method: bicubic
    - name: SPAN 2x
      kind: model
      model: 2xNomosUni_span_multijpg_ldl.safetensors
    - name: RelayVSR 2x
      kind: relay_vsr
      unet: relayvsr_x2_lightx2v_int8_convrot.safetensors
      vae: relayvsr_flash_vae_x2_fp32.safetensors
      detail: 0.8
"
        );
        let up = parse(&yaml)
            .expect("valid presets")
            .upscale
            .expect("upscale");
        assert_eq!(up.choices.len(), 4);
        assert_eq!(up.default_preset(true), Some("SeedVR2 3B (FP16)"));
        assert_eq!(up.default_preset(false), Some("SeedVR2 7B (FP16 / lab)"));
        assert_eq!(
            up.resolve(None, Some(1.0)),
            ResolvedUpscale::Seedvr2 {
                unet: "seedvr2_3b_fp16.safetensors".into(),
                vae: "seedvr2_ema_vae_fp16.safetensors".into(),
                multiplier: 2.0,
                color_correction: "none".into(),
                scale_method: "lanczos".into(),
            }
        );
        assert_eq!(
            up.resolve(Some("SeedVR2 7B (FP16 / lab)"), None),
            ResolvedUpscale::Seedvr2 {
                unet: "seedvr2_7b_fp16.safetensors".into(),
                vae: "seedvr2_ema_vae_fp16.safetensors".into(),
                multiplier: 2.0,
                color_correction: "lab".into(),
                scale_method: "bicubic".into(),
            }
        );
        assert_eq!(
            up.resolve(Some("SPAN 2x"), None),
            ResolvedUpscale::Model {
                model: "2xNomosUni_span_multijpg_ldl.safetensors".into(),
                multiplier: 2.0,
                model_scale: 2.0,
            }
        );
        assert_eq!(
            up.resolve(Some("RelayVSR 2x"), None),
            ResolvedUpscale::RelayVsr {
                unet: "relayvsr_x2_lightx2v_int8_convrot.safetensors".into(),
                vae: "relayvsr_flash_vae_x2_fp32.safetensors".into(),
                multiplier: 2.0,
                model_scale: 2.0,
                detail: 0.8,
            }
        );
        assert!(up.validate_preset(Some("RelayVSR 2x"), false).is_ok());
        assert!(up.validate_preset(Some("SPAN 2x"), false).is_ok());
        assert!(up.validate_preset(Some("missing"), false).is_err());

        for bad in [
            // duplicate preset name
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: A\n    - name: A\n"
            ),
            // unknown default_cut
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  default_cut: Ghost\n  choices:\n    - name: A\n"
            ),
            // kind: model without model file
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: Broken\n      kind: model\n"
            ),
            // invalid color_correction on preset
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: BadColor\n      color_correction: neon\n"
            ),
            // kind: relay_vsr missing vae or out-of-range detail
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: NoVae\n      kind: relay_vsr\n      unet: r.safetensors\n"
            ),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: BadDetail\n      kind: relay_vsr\n      unet: r.safetensors\n      vae: rv.safetensors\n      detail: 1.5\n"
            ),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn recavsr_preset_parses_resolves_and_validates() {
        let yaml = format!(
            "{SAMPLE}upscale:
  unet: seedvr2_3b_int8_convrot.safetensors
  vae: seedvr2_ema_vae_fp16.safetensors
  choices:
    - name: ReCaVSR
      kind: recavsr
      unet: transformer_int8_convrot.safetensors
    - name: ReCaVSR wavelet
      kind: recavsr
      unet: transformer_int8_convrot.safetensors
      color_correction: wavelet
"
        );
        let up = parse(&yaml)
            .expect("valid recavsr presets")
            .upscale
            .expect("upscale");
        assert_eq!(
            up.resolve(Some("ReCaVSR"), None),
            ResolvedUpscale::Recavsr {
                unet: "transformer_int8_convrot.safetensors".into(),
                multiplier: 2.0,
                color_correction: "none".into(),
            }
        );
        assert_eq!(
            up.resolve(Some("ReCaVSR wavelet"), None),
            ResolvedUpscale::Recavsr {
                unet: "transformer_int8_convrot.safetensors".into(),
                multiplier: 2.0,
                color_correction: "wavelet".into(),
            }
        );
        assert_eq!(
            up.resolve(Some("ReCaVSR"), None).model_file(),
            "transformer_int8_convrot.safetensors"
        );
        for bad in [
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: NoUnet\n      kind: recavsr\n"
            ),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: BadColor\n      kind: recavsr\n      unet: t.safetensors\n      color_correction: lab\n"
            ),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: ExtraVae\n      kind: recavsr\n      unet: t.safetensors\n      vae: v.safetensors\n"
            ),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn kandinsky_vsr_preset_parses_resolves_and_validates() {
        let yaml = format!(
            "{SAMPLE}upscale:
  unet: seedvr2_3b_int8_convrot.safetensors
  vae: seedvr2_ema_vae_fp16.safetensors
  choices:
    - name: Kandinsky 6.0 VSR 2.0
      kind: kandinsky_vsr
      unet: kandinsky-sr/kandinsky6_vsr_2.0_distilled2steps_int8_convrot.safetensors
      vae: kandinsky-sr/kandinsky_kvae_3d_2.0_t4s16_bf16.safetensors
      upscaler_x2: kandinsky-sr/kandinsky6_sr_latent_upscaler_x2_bf16.safetensors
      upscaler_x4: kandinsky-sr/kandinsky6_sr_latent_upscaler_x4_bf16.safetensors
    - name: Kandinsky 6.0 VSR 2.0 (pixels)
      kind: kandinsky_vsr
      unet: kandinsky-sr/kandinsky6_vsr_2.0_distilled2steps_int8_convrot.safetensors
      vae: kandinsky-sr/kandinsky_kvae_3d_2.0_t4s16_bf16.safetensors
      upscaler_x2: kandinsky-sr/kandinsky6_sr_latent_upscaler_x2_bf16.safetensors
      upscaler_x4: kandinsky-sr/kandinsky6_sr_latent_upscaler_x4_bf16.safetensors
      model_scale: 2.25
      stitch: pixels
      window_frames: 241
"
        );
        let up = parse(&yaml)
            .expect("valid kandinsky_vsr presets")
            .upscale
            .expect("upscale");
        assert_eq!(
            up.resolve(Some("Kandinsky 6.0 VSR 2.0"), None),
            ResolvedUpscale::KandinskyVsr {
                unet: "kandinsky-sr/kandinsky6_vsr_2.0_distilled2steps_int8_convrot.safetensors"
                    .into(),
                vae: "kandinsky-sr/kandinsky_kvae_3d_2.0_t4s16_bf16.safetensors".into(),
                upscaler_x2: "kandinsky-sr/kandinsky6_sr_latent_upscaler_x2_bf16.safetensors"
                    .into(),
                upscaler_x4: "kandinsky-sr/kandinsky6_sr_latent_upscaler_x4_bf16.safetensors"
                    .into(),
                multiplier: 2.0,
                model_scale: 2.0,
                stitch: "latent".into(),
                window_frames: 121,
            }
        );
        assert_eq!(
            up.resolve(Some("Kandinsky 6.0 VSR 2.0 (pixels)"), None),
            ResolvedUpscale::KandinskyVsr {
                unet: "kandinsky-sr/kandinsky6_vsr_2.0_distilled2steps_int8_convrot.safetensors"
                    .into(),
                vae: "kandinsky-sr/kandinsky_kvae_3d_2.0_t4s16_bf16.safetensors".into(),
                upscaler_x2: "kandinsky-sr/kandinsky6_sr_latent_upscaler_x2_bf16.safetensors"
                    .into(),
                upscaler_x4: "kandinsky-sr/kandinsky6_sr_latent_upscaler_x4_bf16.safetensors"
                    .into(),
                multiplier: 2.0,
                model_scale: 2.25,
                stitch: "pixels".into(),
                window_frames: 241,
            }
        );
        assert_eq!(
            up.resolve(Some("Kandinsky 6.0 VSR 2.0"), None).model_file(),
            "kandinsky-sr/kandinsky6_vsr_2.0_distilled2steps_int8_convrot.safetensors"
        );
        for bad in [
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: NoX4\n      kind: kandinsky_vsr\n      unet: d.safetensors\n      vae: k.safetensors\n      upscaler_x2: x2.safetensors\n"
            ),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: BadScale\n      kind: kandinsky_vsr\n      unet: d.safetensors\n      vae: k.safetensors\n      upscaler_x2: x2.safetensors\n      upscaler_x4: x4.safetensors\n      model_scale: 3.0\n"
            ),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: BadStitch\n      kind: kandinsky_vsr\n      unet: d.safetensors\n      vae: k.safetensors\n      upscaler_x2: x2.safetensors\n      upscaler_x4: x4.safetensors\n      stitch: magic\n"
            ),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: BadWindow\n      kind: kandinsky_vsr\n      unet: d.safetensors\n      vae: k.safetensors\n      upscaler_x2: x2.safetensors\n      upscaler_x4: x4.safetensors\n      window_frames: 120\n"
            ),
            format!(
                "{SAMPLE}upscale:\n  unet: u.safetensors\n  vae: v.safetensors\n  choices:\n    - name: BadSeed\n      stitch: latent\n"
            ),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn video_loras_parse_and_validate() {
        let yaml = format!(
            "{SAMPLE}video:
  loras:
    - name: 360° ターンテーブル
      file: minimax_h3_flf2v_lora_v1.safetensors
      orbit: true
    - name: Soft Style
      file: soft_style.safetensors
      strength: 0.65
"
        );
        let cfg = parse(&yaml).expect("valid video.loras");
        assert_eq!(cfg.video.loras.len(), 2);
        assert_eq!(cfg.video.loras[0].name, "360° ターンテーブル");
        assert!((cfg.video.loras[0].strength - 1.0).abs() < f64::EPSILON);
        assert!(cfg.video.loras[0].orbit);
        assert!(!cfg.video.loras[1].orbit);
        assert!((cfg.video.loras[1].strength - 0.65).abs() < f64::EPSILON);
        assert_eq!(cfg.video.loras[0].description, None);
        assert_eq!(cfg.video.loras[0].source, None);

        let with_meta = format!(
            "{SAMPLE}video:
  loras:
    - name: 参照忠実度 LoRA
      file: H3/H3_Image_Fidelity_E10.safetensors
      description: \"  設定画の顔立ち・肌色の崩れを抑える  \"
      source: \"  banyenbkk/H3_Image_Reference_Fidelity  \"
    - name: Blank Meta
      file: blank.safetensors
      description: \"   \"
      source: \"\"
"
        );
        let meta_cfg = parse(&with_meta).expect("valid video.loras with description and source");
        assert_eq!(
            meta_cfg.video.loras[0].description.as_deref(),
            Some("設定画の顔立ち・肌色の崩れを抑える")
        );
        assert_eq!(
            meta_cfg.video.loras[0].source.as_deref(),
            Some("banyenbkk/H3_Image_Reference_Fidelity")
        );
        assert_eq!(meta_cfg.video.loras[1].description, None);
        assert_eq!(meta_cfg.video.loras[1].source, None);

        for bad in [
            format!("{SAMPLE}video:\n  loras:\n    - name: \"\"\n      file: a.safetensors\n"),
            format!("{SAMPLE}video:\n  loras:\n    - name: A\n      file: \"\"\n"),
            format!(
                "{SAMPLE}video:\n  loras:\n    - name: A\n      file: a.safetensors\n    - name: A\n      file: b.safetensors\n"
            ),
            format!(
                "{SAMPLE}video:\n  loras:\n    - name: A\n      file: a.safetensors\n      strength: 999\n"
            ),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn still_upscale_parses_with_defaults_and_validates() {
        let base = format!(
            "{SAMPLE}image:
  choices:
    - name: 画像 Q
      family: qwen-image-2.1
      unet: q.safetensors
      text_encoder: qte.safetensors
      vae: qvae.safetensors
      sampler: euler
      steps: 8
      scheduler: simple
"
        );
        let ok = format!(
            "{base}  upscale:
    model: kandinsky_imagesr_2.0.safetensors
    vae: ae.safetensors
"
        );
        let cfg = parse(&ok).expect("valid still upscale");
        let up = cfg.image.expect("image").upscale.expect("still upscale");
        assert_eq!(up.model, "kandinsky_imagesr_2.0.safetensors");
        assert_eq!(up.vae, "ae.safetensors");
        assert_eq!(up.factor, 2);
        assert_eq!(up.creativity, 4);
        assert!((up.overlap - 0.25).abs() < f64::EPSILON);
        assert_eq!(up.tile_batch_size, 1);
        assert_eq!(up.weight_dtype, "fp8_e4m3fn");

        for bad in [
            format!("{base}  upscale:\n    model: \"\"\n    vae: ae.safetensors\n"),
            format!("{base}  upscale:\n    model: k.safetensors\n    vae: \"\"\n"),
            format!(
                "{base}  upscale:\n    model: k.safetensors\n    vae: ae.safetensors\n    factor: 3\n"
            ),
            format!(
                "{base}  upscale:\n    model: k.safetensors\n    vae: ae.safetensors\n    creativity: 9\n"
            ),
            format!(
                "{base}  upscale:\n    model: k.safetensors\n    vae: ae.safetensors\n    weight_dtype: int4\n"
            ),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn still_background_removal_parses_with_defaults_and_validates() {
        let base = format!(
            "{SAMPLE}image:
  choices:
    - name: 画像 Q
      family: qwen-image-2.1
      unet: q.safetensors
      text_encoder: qte.safetensors
      vae: qvae.safetensors
      sampler: euler
      steps: 8
      scheduler: simple
"
        );
        let ok = format!(
            "{base}  background_removal:
    model: ben3.pth
"
        );
        let cfg = parse(&ok).expect("valid still background removal");
        let bg = cfg
            .image
            .expect("image")
            .background_removal
            .expect("still background_removal");
        assert_eq!(bg.model, "ben3.pth");
        assert_eq!(bg.background, "transparent");
        assert_eq!(bg.precision, "fp16");

        for bad in [
            format!("{base}  background_removal:\n    model: \"\"\n"),
            format!("{base}  background_removal:\n    model: ben3.pth\n    background: red\n"),
            format!("{base}  background_removal:\n    model: ben3.pth\n    precision: bf16\n"),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn video_refmod_zoning_defaults_normalizes_and_validates() {
        let base = parse(SAMPLE).expect("defaults");
        assert_eq!(base.video.refmods_dir, None);
        assert_eq!(base.video.refmod_dirs, vec![String::new()]);
        assert_eq!(base.video.refmod_save_dir, "");

        let custom = parse(&format!(
            "{SAMPLE}video:
  refmods_dir: /tmp/refmods
  refmod_dirs: [\"\", \"alt/\", \"alt\"]
  refmod_save_dir: \"alt/\"
"
        ))
        .expect("valid custom refmod zoning");
        assert_eq!(
            custom.video.refmods_dir,
            Some(PathBuf::from("/tmp/refmods"))
        );
        assert_eq!(custom.video.refmod_dirs, vec!["", "alt"]);
        assert_eq!(custom.video.refmod_save_dir, "alt");

        for bad in [
            format!("{SAMPLE}video:\n  refmods_dir: \"\"\n"),
            format!("{SAMPLE}video:\n  refmod_dirs: []\n"),
            format!("{SAMPLE}video:\n  refmod_dirs: [\"../escape\"]\n"),
            format!("{SAMPLE}video:\n  refmod_dirs: [\"\"]\n  refmod_save_dir: \"alt\"\n"),
            format!("{SAMPLE}video:\n  refmod_dirs: [\"alt\"]\n"),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn env_overrides_allow_sharing_one_config_across_isolated_instances() {
        let mut cfg = parse(SAMPLE).expect("sample");
        let env = |k: &str| match k {
            "DESK_CLEAN_COMFYUI" => Some("true".to_owned()),
            "DESK_REFMOD_DIRS" => Some(",desk-2/".to_owned()),
            "DESK_REFMOD_SAVE_DIR" => Some("desk-2".to_owned()),
            _ => None,
        };
        apply_env(&mut cfg, env).expect("valid env overrides");
        assert!(cfg.clean_comfyui);
        assert_eq!(cfg.video.refmod_dirs, vec!["", "desk-2"]);
        assert_eq!(cfg.video.refmod_save_dir, "desk-2");

        let mut bad_bool = parse(SAMPLE).expect("sample");
        assert!(
            apply_env(&mut bad_bool, |k| {
                (k == "DESK_CLEAN_COMFYUI").then(|| "maybe".to_owned())
            })
            .is_err()
        );

        let mut bad_save = parse(SAMPLE).expect("sample");
        assert!(
            apply_env(&mut bad_save, |k| {
                (k == "DESK_REFMOD_SAVE_DIR").then(|| "unlisted".to_owned())
            })
            .is_err()
        );
    }

    #[test]
    fn env_sets_or_clears_the_image_desk_and_the_voice_studio_of_one_instance() {
        let linked = format!(
            "{SAMPLE}voice:\n  url: http://127.0.0.1:7860\nimage_desk:\n  url: http://127.0.0.1:5020\n"
        );
        let applied = |yaml: &str, vars: &[(&str, &str)]| {
            let mut cfg = parse(yaml).expect("settings");
            apply_env(&mut cfg, |k| {
                vars.iter()
                    .find(|(key, _)| *key == k)
                    .map(|(_, value)| (*value).to_owned())
            })
            .map(|()| cfg)
        };
        let urls = |cfg: &Config| {
            (
                cfg.image_desk.as_ref().map(|one| one.url.clone()),
                cfg.voice.as_ref().map(|one| one.url.clone()),
            )
        };

        // without the variables, the settings file says
        let kept = applied(&linked, &[]).expect("no override");
        assert_eq!(
            urls(&kept),
            (
                Some("http://127.0.0.1:5020".to_owned()),
                Some("http://127.0.0.1:7860".to_owned())
            )
        );

        // another address in the place of the file's, checked and trimmed as the file's are
        let other = applied(
            &linked,
            &[
                ("DESK_IMAGE_DESK_URL", " http://127.0.0.1:5021/ "),
                ("DESK_VOICE_URL", "http://127.0.0.1:7863/"),
            ],
        )
        .expect("overrides");
        assert_eq!(
            urls(&other),
            (
                Some("http://127.0.0.1:5021".to_owned()),
                Some("http://127.0.0.1:7863".to_owned())
            )
        );

        // an address where the file names none links the instance all the same
        let added = applied(
            SAMPLE,
            &[
                ("DESK_IMAGE_DESK_URL", "http://127.0.0.1:5021"),
                ("DESK_VOICE_URL", "https://voice.example"),
            ],
        )
        .expect("links added");
        assert_eq!(
            urls(&added),
            (
                Some("http://127.0.0.1:5021".to_owned()),
                Some("https://voice.example".to_owned())
            )
        );

        // an empty value unlinks this instance alone
        let unlinked = applied(
            &linked,
            &[("DESK_IMAGE_DESK_URL", ""), ("DESK_VOICE_URL", "  ")],
        )
        .expect("unlinked");
        assert_eq!(urls(&unlinked), (None, None));

        // a value that is no http(s) address stops the start, naming the variable
        for (key, value) in [
            ("DESK_IMAGE_DESK_URL", "127.0.0.1:5021"),
            ("DESK_VOICE_URL", "ftp://127.0.0.1:7863"),
        ] {
            let error = applied(&linked, &[(key, value)]).expect_err(key);
            assert!(error.starts_with(key), "{error:?} names {key}");
        }
    }

    #[test]
    fn merge_video_loras_yaml_appends_and_validates_instance_loras() {
        let base_yaml = format!(
            "{SAMPLE}video:\n  loras:\n    - name: 360° ターンテーブル\n      file: orbit.safetensors\n      orbit: true\n"
        );
        let mut cfg = parse(&base_yaml).expect("base config");
        let extra = r#"
- name: " Motion Boost (+) "
  file: H3/extra/motion_boost.safetensors
  strength: 1.5
- name: Motion Boost (-)
  file: H3/extra/motion_boost.safetensors
  strength: -1.5
- name: Default Strength
  file: H3/extra/default.safetensors
"#;
        merge_video_loras_yaml(&mut cfg, extra).expect("valid extra loras");
        assert_eq!(cfg.video.loras.len(), 4);
        assert_eq!(cfg.video.loras[0].name, "360° ターンテーブル");
        assert!(cfg.video.loras[0].orbit);
        assert_eq!(cfg.video.loras[1].name, "Motion Boost (+)");
        assert_eq!(cfg.video.loras[1].file, "H3/extra/motion_boost.safetensors");
        assert!((cfg.video.loras[1].strength - 1.5).abs() < f64::EPSILON);
        assert_eq!(cfg.video.loras[2].name, "Motion Boost (-)");
        assert!((cfg.video.loras[2].strength - (-1.5)).abs() < f64::EPSILON);
        assert_eq!(cfg.video.loras[3].name, "Default Strength");
        assert!((cfg.video.loras[3].strength - 1.0).abs() < f64::EPSILON);

        // empty or comment-only YAML appends nothing
        let mut empty_cfg = parse(&base_yaml).expect("base config");
        merge_video_loras_yaml(&mut empty_cfg, "# no extra loras\n").expect("empty extra");
        assert_eq!(empty_cfg.video.loras.len(), 1);

        // duplicate against base config is rejected
        let mut dup_base = parse(&base_yaml).expect("base config");
        assert!(
            merge_video_loras_yaml(
                &mut dup_base,
                "- name: 360° ターンテーブル\n  file: other.safetensors\n"
            )
            .is_err()
        );

        // invalid entries inside extra YAML are rejected
        for bad in [
            "- name: \"\"\n  file: a.safetensors\n",
            "- name: A\n  file: \"\"\n",
            "- name: A\n  file: a.safetensors\n- name: A\n  file: b.safetensors\n",
            "- name: A\n  file: a.safetensors\n  strength: 999\n",
            "- name: A\n  file: a.safetensors\n  unknown_key: 1\n",
        ] {
            let mut c = parse(&base_yaml).expect("base");
            assert!(merge_video_loras_yaml(&mut c, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn apply_env_loads_extra_video_loras_from_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let extra_path = dir.path().join("extra-loras.yaml");
        std::fs::write(
            &extra_path,
            "- name: Extra Style\n  file: H3/extra/style.safetensors\n  strength: 0.75\n",
        )
        .expect("write extra");

        let mut cfg = parse(SAMPLE).expect("sample");
        apply_env(&mut cfg, |k| {
            (k == "DESK_VIDEO_LORAS_FILE").then(|| extra_path.display().to_string())
        })
        .expect("load extra loras file");
        assert_eq!(cfg.video.loras.len(), 1);
        assert_eq!(cfg.video.loras[0].name, "Extra Style");
        assert!((cfg.video.loras[0].strength - 0.75).abs() < f64::EPSILON);

        // blank value is ignored
        let mut blank = parse(SAMPLE).expect("sample");
        apply_env(&mut blank, |k| {
            (k == "DESK_VIDEO_LORAS_FILE").then(|| "   ".to_owned())
        })
        .expect("blank ignored");
        assert!(blank.video.loras.is_empty());

        // missing file fails naming DESK_VIDEO_LORAS_FILE
        let missing = dir.path().join("missing.yaml");
        let mut bad = parse(SAMPLE).expect("sample");
        let err = apply_env(&mut bad, |k| {
            (k == "DESK_VIDEO_LORAS_FILE").then(|| missing.display().to_string())
        })
        .expect_err("missing file");
        assert!(
            err.starts_with("DESK_VIDEO_LORAS_FILE"),
            "{err:?} names DESK_VIDEO_LORAS_FILE"
        );
    }

    #[test]
    fn video_controlnet_parses_and_validates() {
        let base = parse(SAMPLE).expect("sample");
        assert_eq!(base.video.controlnet, None);

        let with_ctrl = parse(&format!(
            "{SAMPLE}video:\n  controlnet:\n    model_patch: h3_fun_cn_2.0.safetensors\n"
        ))
        .expect("default strength");
        assert_eq!(
            with_ctrl.video.controlnet,
            Some(ControlNet {
                model_patch: "h3_fun_cn_2.0.safetensors".into(),
                default_strength: 1.0,
            })
        );

        let custom = parse(&format!(
            "{SAMPLE}video:\n  controlnet:\n    model_patch: cn.safetensors\n    default_strength: 0.85\n"
        ))
        .expect("custom strength");
        assert_eq!(
            custom.video.controlnet.as_ref().map(|c| c.default_strength),
            Some(0.85)
        );

        for bad in [
            format!("{SAMPLE}video:\n  controlnet:\n    model_patch: \"  \"\n"),
            format!(
                "{SAMPLE}video:\n  controlnet:\n    model_patch: cn.safetensors\n    default_strength: -0.1\n"
            ),
            format!(
                "{SAMPLE}video:\n  controlnet:\n    model_patch: cn.safetensors\n    default_strength: 2.5\n"
            ),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn video_ripple_parses_and_validates() {
        let base = parse(SAMPLE).expect("base config");
        assert_eq!(base.video.ripple, None);

        let minimal = parse(&format!(
            "{SAMPLE}video:\n  ripple:\n    lora: H3/minimax_H3_Ripple-v1.safetensors\n"
        ))
        .expect("minimal ripple");
        assert_eq!(
            minimal.video.ripple,
            Some(Ripple {
                lora: "H3/minimax_H3_Ripple-v1.safetensors".into(),
                unet: None,
                pika_lora: None,
                strength: 1.0,
                pika_strength: 1.0,
                steps: None,
                sampler: None,
                scheduler: None,
            })
        );

        let full = parse(&format!(
            "{SAMPLE}video:\n  ripple:\n    lora: H3/minimax_H3_Ripple-v1.safetensors\n    unet: minimax_h3_fl2va_pruned_fp8_Q4_0.gguf\n    pika_lora: H3/pika_h3_flex_fl2va_v1_bf16.safetensors\n    steps: 6\n    sampler: lcm\n    scheduler: simple\n    strength: 0.95\n    pika_strength: 1.0\n"
        ))
        .expect("full ripple");
        let r = full.video.ripple.as_ref().expect("ripple");
        assert_eq!(
            r.unet.as_deref(),
            Some("minimax_h3_fl2va_pruned_fp8_Q4_0.gguf")
        );
        assert_eq!(r.steps, Some(6));
        assert_eq!(r.sampler.as_deref(), Some("lcm"));

        for bad in [
            format!("{SAMPLE}video:\n  ripple:\n    lora: \"  \"\n"),
            format!("{SAMPLE}video:\n  ripple:\n    lora: r.safetensors\n    strength: 2.5\n"),
            format!("{SAMPLE}video:\n  ripple:\n    lora: r.safetensors\n    steps: 0\n"),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn model_sparse_attention_parses_defaults_and_validates() {
        let base = parse(SAMPLE).expect("base config");
        assert_eq!(base.model.sparse_attention, None);

        let with_defaults = parse(&SAMPLE.replace(
            "  audio_vae: audio.safetensors\n",
            "  audio_vae: audio.safetensors\n  sparse_attention: {}\n",
        ))
        .expect("default sparse attention");
        assert_eq!(
            with_defaults.model.sparse_attention,
            Some(SparseAttention {
                tau: 1.3,
                start_percent: 0.1,
                end_percent: 1.0,
                min_tokens: 8192,
                extra_tokens: 256,
                sink_conditioning: "exact_kv_and_rows".into(),
                dense_blocks: String::new(),
                dense_after: 24,
            })
        );

        let custom = parse(&SAMPLE.replace(
            "  audio_vae: audio.safetensors\n",
            "  audio_vae: audio.safetensors\n  sparse_attention:\n    tau: 1.5\n    start_percent: 0.2\n    end_percent: 0.9\n    min_tokens: 12288\n    extra_tokens: 128\n    sink_conditioning: exact_kv\n    dense_blocks: \"0, 1, 48-49\"\n    dense_after: 32\n",
        ))
        .expect("custom sparse attention");
        assert_eq!(
            custom.model.sparse_attention,
            Some(SparseAttention {
                tau: 1.5,
                start_percent: 0.2,
                end_percent: 0.9,
                min_tokens: 12288,
                extra_tokens: 128,
                sink_conditioning: "exact_kv".into(),
                dense_blocks: "0, 1, 48-49".into(),
                dense_after: 32,
            })
        );

        for (bad_block, needle) in [
            ("    tau: 4.5\n", "model.sparse_attention.tau"),
            (
                "    start_percent: 0.8\n    end_percent: 0.5\n",
                "model.sparse_attention.start_percent",
            ),
            (
                "    extra_tokens: 100\n",
                "model.sparse_attention.extra_tokens",
            ),
            (
                "    sink_conditioning: bogus\n",
                "model.sparse_attention.sink_conditioning",
            ),
            (
                "    dense_after: 121\n",
                "model.sparse_attention.dense_after",
            ),
        ] {
            let yaml = SAMPLE.replace(
                "  audio_vae: audio.safetensors\n",
                &format!("  audio_vae: audio.safetensors\n  sparse_attention:\n{bad_block}"),
            );
            refused(&yaml, needle);
        }
    }

    #[test]
    fn voice_studio_url_is_optional_and_validated() {
        let base = parse(SAMPLE).expect("sample parses");
        assert!(base.voice.is_none());

        let with_voice = format!("{SAMPLE}\nvoice:\n  url: http://127.0.0.1:7860/\n");
        let parsed = parse(&with_voice).expect("voice config parses");
        assert_eq!(
            parsed.voice,
            Some(Voice {
                url: "http://127.0.0.1:7860".into()
            })
        );

        refused(&format!("{SAMPLE}\nvoice:\n  url: ''\n"), "voice.url");
        refused(
            &format!("{SAMPLE}\nvoice:\n  url: ftp://127.0.0.1:7860\n"),
            "voice.url",
        );
    }

    #[test]
    fn image_desk_url_is_optional_and_validated() {
        assert!(parse(SAMPLE).expect("sample parses").image_desk.is_none());

        let with = format!("{SAMPLE}\nimage_desk:\n  url: http://127.0.0.1:5020/\n");
        assert_eq!(
            parse(&with).expect("image_desk parses").image_desk,
            Some(ImageDesk {
                url: "http://127.0.0.1:5020".into()
            })
        );

        refused(
            &format!("{SAMPLE}\nimage_desk:\n  url: ''\n"),
            "image_desk.url",
        );
        refused(
            &format!("{SAMPLE}\nimage_desk:\n  url: 127.0.0.1:5020\n"),
            "image_desk.url",
        );
        refused(
            &format!("{SAMPLE}\nimage_desk:\n  url: http://127.0.0.1:5020\n  token: x\n"),
            "token",
        );
    }

    #[test]
    fn hosts_are_optional_validated_and_extendable_via_env() {
        let base = parse(SAMPLE).expect("sample parses");
        assert!(base.hosts.is_empty(), "empty by default");

        let with_hosts = format!("{SAMPLE}\nhosts:\n  - desk.example.ts.net\n  - my-pc\n");
        let mut parsed = parse(&with_hosts).expect("hosts parse");
        assert_eq!(
            parsed.hosts,
            ["desk.example.ts.net", "my-pc"],
            "yaml hosts parsed"
        );

        for bad in [
            "hosts: ['']",
            "hosts: [http://desk.example]",
            "hosts: ['desk:5018']",
            "hosts: ['a b']",
        ] {
            refused(&format!("{SAMPLE}\n{bad}\n"), "hosts");
        }

        apply_env(&mut parsed, |k| {
            (k == "DESK_HOSTS").then(|| "extra.example.ts.net, my-pc".to_owned())
        })
        .expect("valid DESK_HOSTS");
        assert_eq!(
            parsed.hosts,
            ["desk.example.ts.net", "my-pc", "extra.example.ts.net"],
            "env appends unique hosts"
        );

        let err = apply_env(&mut parsed, |k| {
            (k == "DESK_HOSTS").then(|| "bad:5018".to_owned())
        })
        .expect_err("invalid DESK_HOSTS rejected");
        assert!(err.contains("DESK_HOSTS"), "error names DESK_HOSTS: {err}");
    }
}
