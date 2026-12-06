//! One request for a video, or for a still, and where it stands.
use crate::{
    config::{Choice, Formerly, Image, ImageChoice, Model},
    label,
    model::{self, Offer},
    shot::{RefImageSize, Shape},
    tags::Tags,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Queued,
    /// The LLM is writing the prompt.
    Writing,
    /// The GPU is being handed over, or someone else is in the middle of a job on it.
    Waiting,
    Generating,
    Done,
    Failed,
    Cancelled,
}

impl Phase {
    #[must_use]
    pub fn finished(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

/// A picture kept with the job. Its small copy is `thumb()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub file: String,
    pub width: u32,
    pub height: u32,
    /// The name of the file it was handed in as. `None` in the records of older versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The local asset ID this picture was chosen from or registered as.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}

/// The name of the small copy the page shows for `file`.
#[must_use]
pub fn thumb(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    format!("{stem}.thumb.jpg")
}

/// What a job makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Video,
    /// One picture, made by an image model: from words, or from a picture that is changed.
    Still,
}

impl Kind {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "video" => Some(Self::Video),
            "still" => Some(Self::Still),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    First,
    Last,
    /// The picture a still changes.
    Base,
    /// From 1, the number the prompt calls the picture by.
    Reference(usize),
    /// Reference picture `n` (from 1) of step `step` (from 2) of a still: the prompt of that
    /// step calls it by the number after the picture it changes.
    StepReference(usize, usize),
}

impl Slot {
    /// The file a picture in this slot is kept as.
    #[must_use]
    pub fn file(self, ext: &str) -> String {
        match self {
            Self::First => format!("first.{ext}"),
            Self::Last => format!("last.{ext}"),
            Self::Base => format!("base.{ext}"),
            Self::Reference(n) => format!("ref{n}.{ext}"),
            Self::StepReference(step, n) => format!("step{step}-ref{n}.{ext}"),
        }
    }

    /// How the API names the slot.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::First => "first".into(),
            Self::Last => "last".into(),
            Self::Base => "base".into(),
            Self::Reference(n) => format!("ref{n}"),
            Self::StepReference(step, n) => format!("step{step}-ref{n}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Pictures {
    pub first: Option<Picture>,
    pub last: Option<Picture>,
    /// The picture a still changes. `None` for a video, and for a still made from words.
    #[serde(default)]
    pub base: Option<Picture>,
    pub refs: Vec<Picture>,
}

impl Pictures {
    /// Every picture with its slot, in the order the LLM and the page see them. For a still
    /// that is also the order its model counts them in: the picture to change is the first.
    #[must_use]
    pub fn all(&self) -> Vec<(Slot, &Picture)> {
        let mut all = Vec::new();
        if let Some(first) = &self.first {
            all.push((Slot::First, first));
        }
        if let Some(last) = &self.last {
            all.push((Slot::Last, last));
        }
        if let Some(base) = &self.base {
            all.push((Slot::Base, base));
        }
        for (n, picture) in self.refs.iter().enumerate() {
            all.push((Slot::Reference(n + 1), picture));
        }
        all
    }

    /// Whether `file` is one of the pictures or one of their small copies.
    #[must_use]
    pub fn has(&self, file: &str) -> bool {
        self.all()
            .iter()
            .any(|(_, picture)| picture.file == file || thumb(&picture.file) == file)
    }
}

/// A step of a still after its first: what it asks of the picture the step before it made,
/// with reference pictures of its own. The first step is the job's own words, reference
/// pictures and prompt, so a still of one step is written down as before there were steps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// What the user wrote for the step.
    pub instruction: String,
    #[serde(default)]
    pub refs: Vec<Picture>,
    /// What the model is given for the step, written with the prompt of the job.
    #[serde(default)]
    pub prompt: Option<String>,
    /// The image model the step is made with, as the settings had it when it was ordered: a
    /// step a template made has the template's. `None`: that of its take ([`Job::made_with`]),
    /// as every step had before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ImageChoice>,
}

/// Where a job stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Llm,
    Gpu,
    Comfyui,
    /// The server stopped while the job was under way.
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub at: Stage,
    pub message: String,
}

/// Seconds each stage took.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Took {
    pub writing: Option<f64>,
    pub waiting: Option<f64>,
    /// How long ComfyUI took to let go of another video model, from the moment it was
    /// asked: the job waits meanwhile. `None` when it held no other one. After a swap the
    /// job loads its own model, which `generating` includes.
    pub swapping: Option<f64>,
    pub generating: Option<f64>,
}

/// The prompts of a still the LLM wrote for image models of one form of tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worded {
    pub tags: Tags,
    /// The prompt of each step, in their order.
    pub prompts: Vec<String>,
}

/// What the LLM is to write for a job next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Words {
    /// The job's own prompts, in the form of the tags of its model.
    Own,
    /// Its prompts again, for the takes of models whose tags are of this form.
    In(Tags),
}

/// How a job comes by its prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Wording {
    /// It is written from the instruction: by the LLM, or, for a `raw` job, by taking the
    /// instruction as it is.
    #[default]
    Written,
    /// It came with the order, beside the instruction, and is used as it is.
    Given,
}

/// What the worker still owes a take, written down with it: a server that stops before it is
/// done does it when it starts again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Owed {
    /// To stop it: it was under way when that was asked, and ends as cancelled.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopping: bool,
    /// To let it go once it ends, however it ends: it was under way when it was deleted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub discard: bool,
    /// To take its prompt and uploaded inputs back out of ComfyUI when `clean_comfyui` is enabled.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub leftovers: bool,
}

/// One making of a job: the job's words, pictures and prompt, with a seed of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Take {
    /// Its number in the job, from 1. A number is given once: one that is deleted is not
    /// given again.
    pub n: u32,
    /// When it was asked for, in microseconds: the worker makes the takes of all the jobs in
    /// this order.
    pub asked_micros: u64,
    pub seed: u64,
    pub phase: Phase,
    pub phase_since_unix: u64,
    /// While waiting: `ComfyUI` while prompts of others are queued there.
    #[serde(default)]
    pub waiting_for: Vec<String>,
    #[serde(default)]
    pub failure: Option<Failure>,
    /// What was made, the video or the still: relative to ComfyUI's output directory, or the
    /// name of a file in the job's directory ([`kept`]) when it lies with the job.
    #[serde(default)]
    pub video: Option<String>,
    #[serde(default)]
    pub took: Took,
    /// The id ComfyUI queued the take under.
    #[serde(default)]
    pub prompt_id: Option<String>,
    /// How often its graph was queued in ComfyUI under `prompt_id`: once, and a second time
    /// when ComfyUI lost it. 0 in the records from before this was counted.
    #[serde(default)]
    pub sends: u32,
    /// What the worker still owes the take.
    #[serde(flatten)]
    pub owed: Owed,
    /// The video model it is made with, as the settings had it when it was asked for; `None`:
    /// that of its job ([`Job::made_with`]), as in the records from before a take had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Choice>,
    /// The image model a still's take is made with, in the same way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_model: Option<ImageChoice>,
    /// What the steps of a still before its last made, in their order, where they lie as
    /// [`Self::video`] does: in ComfyUI's output directory, or with the job ([`kept_midway`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub midway: Vec<String>,
    /// Sampling steps overriding the video model's default (`None`: the model's own steps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_steps: Option<u32>,
    /// Frame size in megapixels overriding `video.megapixels` (`None`: the settings default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub megapixels: Option<f64>,
    /// Reference image sizing mode for `MiniMaxH3ReferenceToVideo` (`match` default, or `max`).
    #[serde(default, skip_serializing_if = "RefImageSize::is_default")]
    pub ref_image_size: RefImageSize,
    /// The draft take number this take was refined from (`None`: generated anew as a gacha/cut).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refined_from: Option<u32>,
    /// The take number this take was 2x-upscaled from with `SeedVR2` (`None`: generated anew).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upscaled_from: Option<u32>,
    /// The still take number this take had its background removed from with `BEN3`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutout_from: Option<u32>,
    /// Whether this take chains full-step generation into 2x `SeedVR2` upscaling in two stages.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub upscale: bool,
    /// Target megapixels for `SeedVR2` upscaling (e.g. `1.0`). When `upscaled_from` is `None`,
    /// the take runs in two stages: standard video generation followed by `SeedVR2` to this size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upscale_megapixels: Option<f64>,
    /// Named upscaling preset from `upscale.choices` used for this take (`None`: legacy/default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upscale_preset: Option<String>,
    /// Whether the take is currently in the second (`SeedVR2` upscaling) stage of a two-stage run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub upscaling: bool,
}

/// Provenance of a keyframe candidate/still extracted directly from a video take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameSource {
    pub job_id: String,
    pub take: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_secs: Option<f64>,
}

/// Reference 24 fps video clip kept with a video job for `MiniMaxH3ReferenceToVideo` (`<Video N>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefVideo {
    /// Filename stored inside the job directory (e.g. `ref_video_1.mp4`).
    pub file: String,
    /// Original filename or catalog title shown in the UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Catalog video ID when chosen from the local motion catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_id: Option<String>,
    /// Probed picture width in pixels.
    pub width: u32,
    /// Probed picture height in pixels.
    pub height: u32,
    /// Probed frame count at 24 fps.
    pub frames: u32,
    /// Duration in milliseconds.
    pub duration_ms: u64,
    /// Whether the stored clip contains an audio stream.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_audio: bool,
    /// Whether the audio stream is wired into `MiniMaxH3ReferenceToVideo` (`<Audio j>`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub use_audio: bool,
}

/// Motion-control reference video kept with a video job for `MiniMaxH3FunControlNetApply`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlVideo {
    /// Filename stored inside the job directory (e.g. `control.mp4`).
    pub file: String,
    /// Original filename or source label shown in the UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Optional HTTP(S) URL the control video was imported from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    /// Probed picture width in pixels.
    pub width: u32,
    /// Probed picture height in pixels.
    pub height: u32,
    /// Probed frame count normalized to 24 fps.
    pub frames: u32,
    /// `ControlNet` guidance strength (`0.0..=2.0`).
    pub strength: f64,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

/// Optional BGM audio track kept with a video job and muxed onto each finished take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bgm {
    /// Filename stored inside the job directory (e.g. `bgm.m4a`).
    pub file: String,
    /// Original filename or title shown in the UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Optional HTTP(S) URL the BGM was imported from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    /// Start offset in seconds when muxing onto the finished video (default `0.0`).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub start_secs: f64,
}

/// Optional locked lip-sync speech audio kept with a video job and anchored into `MiniMax` H3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Speech {
    /// Filename stored inside the job directory (e.g. `speech.wav`).
    pub file: String,
    /// Original filename or display title shown in the UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Spoken line text when imported or synthesized from the voice studio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Speaker display name when synthesized or imported from the voice studio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    /// Voice studio registered speaker ID when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_id: Option<u64>,
    /// Voice studio generation ID when imported/synthesized from `irodori-server`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_id: Option<u64>,
    /// Probed duration of the speech audio in seconds.
    pub duration_secs: f64,
    /// Start offset in seconds on the video timeline (default `0.0`).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub start_secs: f64,
}

/// One edited anchor frame for an `H3 Ripple` frame-edit propagation retake.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RippleAnchor {
    /// 0-based frame index on the 24 fps timeline of the source video.
    pub frame: u32,
    /// Timestamp in seconds (for display).
    pub time_secs: f64,
    /// Filename saved inside the job directory (e.g. `ripple_anchor_1.png`).
    pub file: String,
    /// Optional original filename or source still title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Self-contained specification for an `H3 Ripple` frame-edit propagation video job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RippleSpec {
    /// Local copy of the source take video kept in the job directory (`ripple_source.mp4`).
    pub video_file: String,
    /// Source video width in pixels.
    pub width: u32,
    /// Source video height in pixels.
    pub height: u32,
    /// Total frame count of the source video.
    pub total_frames: u32,
    /// 1 or 2 edited anchor frames.
    pub anchors: Vec<RippleAnchor>,
}

/// The models a take is made with, as [`Job::made_with`] answers: a video model, and for a
/// still an image model.
pub type Models<'a> = (Option<&'a Choice>, Option<&'a ImageChoice>);

/// The models a take is added with, as the settings have them: a video model, or for a
/// still an image model. Neither: those of its job.
pub type Chosen = (Option<Choice>, Option<ImageChoice>);

/// A model a job is made with that the settings call by another name now ([`Job::rename`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renamed {
    pub before: String,
    pub now: String,
    /// Whether it is a take's model, or the job's own.
    pub take: bool,
}

/// Calls the model of file `unet` called `name` by the name the settings have for it now, where
/// it had another before ([`model::renamed`]), and notes it in `renamed`.
fn call_by_name_now<T: Offer>(
    (choices, formerly): (&[T], &Formerly),
    name: &mut String,
    unet: &str,
    take: bool,
    renamed: &mut Vec<Renamed>,
) {
    if let Some(now) = model::renamed(choices, formerly, name, unet) {
        let now = now.to_owned();
        let before = std::mem::replace(name, now.clone());
        renamed.push(Renamed { before, now, take });
    }
}

impl Take {
    pub fn enter(&mut self, phase: Phase, now_unix: u64) {
        self.phase = phase;
        self.phase_since_unix = now_unix;
        self.waiting_for.clear();
        if phase.finished() {
            self.owed.stopping = false;
            self.upscaling = false;
        }
    }

    /// Whether this take is a standalone upscale of an already-finished take.
    #[must_use]
    pub fn is_pure_upscale(&self) -> bool {
        self.upscaled_from.is_some()
    }

    /// Whether this take is a standalone background-removal cutout of a finished still take.
    #[must_use]
    pub fn is_cutout(&self) -> bool {
        self.cutout_from.is_some()
    }

    /// Whether this take runs a standalone post-processing pass on a finished take (no LLM prompt
    /// needed; eligible for the parallel upscale/post lane).
    #[must_use]
    pub fn is_post_pass(&self) -> bool {
        self.upscaled_from.is_some() || self.cutout_from.is_some()
    }

    /// Whether this take is a refine, upscale, or cutout finish pass (preempts queued gachas).
    #[must_use]
    pub fn is_finish(&self) -> bool {
        self.refined_from.is_some()
            || self.upscaled_from.is_some()
            || self.cutout_from.is_some()
            || self.upscale
            || self.upscale_megapixels.is_some()
    }

    /// Whether this take runs two stages in ComfyUI: standard video generation, then `SeedVR2`.
    #[must_use]
    pub fn two_stage_upscale(&self) -> bool {
        self.upscaled_from.is_none() && (self.upscale || self.upscale_megapixels.is_some())
    }

    /// Whether this take uploads a source video to ComfyUI for `SeedVR2`.
    #[must_use]
    pub fn uses_upscale(&self) -> bool {
        self.upscaled_from.is_some() || self.upscale || self.upscale_megapixels.is_some()
    }

    pub fn fail(&mut self, at: Stage, message: impl Into<String>, now_unix: u64) {
        self.enter(Phase::Failed, now_unix);
        self.failure = Some(Failure {
            at,
            message: message.into(),
        });
    }

    /// It is on the GPU's side: waiting for it, or being made.
    #[must_use]
    pub fn under_way(&self) -> bool {
        matches!(self.phase, Phase::Waiting | Phase::Generating)
    }

    /// It waits for its turn, or for the prompt of its job.
    #[must_use]
    pub fn waits(&self) -> bool {
        matches!(self.phase, Phase::Queued | Phase::Writing)
    }
}

/// Why a take was not deleted, or not chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Untaken {
    NoSuchTake,
    /// The take was not made: it is under way, failed or was stopped.
    NotMade,
    /// The take has not ended in failure or stopped: it was made, waits, is under way or is
    /// being stopped, or still owes ComfyUI that what it left there is taken out.
    NotOver,
}

/// The takes of a job that are let go ([`Job::forget`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// Take `n`.
    Take(u32),
    /// Every take: the job goes with the last of them.
    All,
    /// Every take but `n`, which was made: it becomes the chosen one.
    AllBut(u32),
}

/// What letting takes of a job go came to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Forgotten {
    /// The takes that had ended or waited: out of the job now, with what they made still to
    /// be removed.
    pub gone: Vec<Take>,
    /// The numbers of the takes that are under way: they stay, to be stopped, and go once they
    /// end.
    pub stopping: Vec<u32>,
}

/// Background generation mode separating full-scene videos/stills from character-focused
/// solid/chroma-key backdrops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Background {
    /// Standard scene-integrated generation (default).
    #[default]
    Scene,
    /// Character-focused flat uniform chroma-key green (`#00FF00`) backdrop.
    Green,
    /// Character-focused flat uniform pure white studio backdrop.
    White,
}

impl Background {
    const GREEN_DIRECTIVE: &'static str = "Keep the background a completely flat, solid uniform \
        chroma-key bright green (#00FF00) studio backdrop with no background objects, no walls, \
        no floor lines, and no cast shadows.";
    const WHITE_DIRECTIVE: &'static str = "Keep the background a completely flat, solid uniform \
        pure white studio backdrop with no background objects, no walls, and no floor lines.";

    #[allow(clippy::trivially_copy_pass_by_ref)]
    #[must_use]
    pub const fn is_scene(&self) -> bool {
        matches!(self, Self::Scene)
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "" | "scene" => Some(Self::Scene),
            "green" => Some(Self::Green),
            "white" => Some(Self::White),
            _ => None,
        }
    }

    /// Extra constraint line passed to the video prompt rewriter when non-default.
    #[must_use]
    pub const fn video_hint(self) -> Option<&'static str> {
        match self {
            Self::Scene => None,
            Self::Green => Some(
                "Background mode: character-focused on a completely flat, solid uniform \
                 chroma-key bright green (#00FF00) studio backdrop with no background objects, \
                 no walls, no floor lines, and no cast shadows. Do not invent room or scenery.",
            ),
            Self::White => Some(
                "Background mode: character-focused on a completely flat, solid uniform pure \
                 white studio backdrop with no background objects, no walls, and no floor lines. \
                 Do not invent room or scenery.",
            ),
        }
    }

    /// Extra constraint line passed to the still prompt rewriter when non-default.
    #[must_use]
    pub const fn still_hint(self, has_base: bool) -> Option<&'static str> {
        match (self, has_base) {
            (Self::Scene, _) => None,
            (Self::Green, false) => Some(
                "Background mode: completely flat, solid uniform chroma-key bright green \
                 (#00FF00) studio backdrop with no background objects, no walls, and no cast \
                 shadows. Do not invent room or scenery.",
            ),
            (Self::White, false) => Some(
                "Background mode: completely flat, solid uniform pure white studio backdrop \
                 with no background objects, no walls, and no floor lines. Do not invent room \
                 or scenery.",
            ),
            (Self::Green, true) => Some(
                "Note: the background will be replaced with a completely flat, solid uniform \
                 chroma-key bright green (#00FF00) studio backdrop, so omit the old background, \
                 room, and background lighting from \"keeps\".",
            ),
            (Self::White, true) => Some(
                "Note: the background will be replaced with a completely flat, solid uniform \
                 pure white studio backdrop, so omit the old background, room, and background \
                 lighting from \"keeps\".",
            ),
        }
    }

    /// Applies the background backdrop constraint to an assembled video prompt (idempotent).
    #[must_use]
    pub fn apply_video(self, prompt: &str) -> String {
        let directive = match self {
            Self::Scene => return prompt.to_owned(),
            Self::Green => Self::GREEN_DIRECTIVE,
            Self::White => Self::WHITE_DIRECTIVE,
        };
        if prompt.contains(directive) {
            return prompt.to_owned();
        }
        if let Some(pos) = prompt.find("\n\noverall_soundscape:") {
            let head = prompt[..pos].trim_end();
            let tail = &prompt[pos..];
            return format!("{head} {directive}{tail}");
        }
        let no_music = crate::rewrite::NO_MUSIC;
        if let Some(prefix) = prompt.strip_suffix(no_music) {
            let trimmed = prefix.trim_end();
            format!("{trimmed}\n\n{directive}\n\n{no_music}")
        } else if prompt.trim().is_empty() {
            directive.to_owned()
        } else {
            format!("{}\n\n{directive}", prompt.trim_end())
        }
    }

    /// Applies the background backdrop sentence to an assembled still prompt (idempotent).
    #[must_use]
    pub fn apply_still(self, prompt: &str, has_base: bool) -> String {
        let sentence = match (self, has_base) {
            (Self::Scene, _) => return prompt.to_owned(),
            (Self::Green, true) => {
                "Replace the background with a completely flat, solid uniform chroma-key bright \
                 green (#00FF00) studio backdrop with no background objects, no walls, and no \
                 cast shadows."
            }
            (Self::White, true) => {
                "Replace the background with a completely flat, solid uniform pure white studio \
                 backdrop with no background objects, no walls, and no floor lines."
            }
            (Self::Green, false) => {
                "The background is a completely flat, solid uniform chroma-key bright green \
                 (#00FF00) studio backdrop with no background objects, no walls, and no cast \
                 shadows."
            }
            (Self::White, false) => {
                "The background is a completely flat, solid uniform pure white studio backdrop \
                 with no background objects, no walls, and no floor lines."
            }
        };
        if prompt.contains(sentence) {
            return prompt.to_owned();
        }
        if prompt.trim().is_empty() {
            sentence.to_owned()
        } else {
            format!("{} {sentence}", prompt.trim_end())
        }
    }
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Record")]
pub struct Job {
    pub id: String,
    pub created_unix: u64,
    /// When it was ordered, in microseconds: what tells the jobs of one second apart when
    /// they are read again. 0 in the records of older versions.
    pub created_micros: u64,
    /// What the user wrote: for a video, its timeline, what happens in its order.
    pub instruction: String,
    /// For a video, what the user wrote apart from the timeline: what stays the whole video
    /// (the place, how things look, the camera). Empty for a still, and in the records from
    /// before it was written apart: the instruction holds all their words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub setting: String,
    /// The instruction is the prompt as it is; the LLM is not asked.
    pub raw: bool,
    pub seconds: u32,
    /// When true, the LLM selects the optimal duration from `video.seconds` while writing the prompt.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_seconds: bool,
    pub shape: Shape,
    /// Background mode (`scene` default, or `green`/`white` character-focused solid backdrop).
    #[serde(default, skip_serializing_if = "Background::is_scene")]
    pub background: Background,
    pub pictures: Pictures,
    /// What the model is given, the same for every take. A job that came with its prompt has
    /// it from the start; the LLM writes the others once.
    pub prompt: Option<String>,
    /// Per-clip prompts for a multi-clip chained video (`H3-Motion-Context`). Empty for single-clip
    /// videos and stills.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip_prompts: Vec<String>,
    /// How the job comes by its prompt.
    pub wording: Wording,
    /// The label the job is under.
    pub label: String,
    /// Where the job stands among the jobs under its label ([`crate::order`]): the page
    /// lists them, and an export joins their videos, from the smallest to the largest. 0 in
    /// the records from before the order could be changed.
    pub place: u64,
    /// The video model the job is made with, as the settings had it when it was ordered.
    /// `None` in the records from before there was a choice.
    pub model: Option<Choice>,
    /// What the job makes. A video in the records from before there were stills.
    pub kind: Kind,
    /// The image model a still is made with, as the settings had it when it was ordered.
    pub image_model: Option<ImageChoice>,
    /// The steps of a still after its first, in their order: each is made from the picture
    /// the one before it made. None for a video, and for a still of one step.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    /// Its makings, by their numbers. Never empty: a job goes with its last take.
    pub takes: Vec<Take>,
    /// The take the user chose to be the job's video: what an export joins. `None` until one
    /// is chosen, and once the chosen one is deleted.
    pub chosen: Option<u32>,
    /// The number the newest take was given.
    pub last_take: u32,
    /// What its takes uploaded to ComfyUI is still to be overwritten when `clean_comfyui` is
    /// enabled. Done once no take of it is under way or waits.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pictures_left: bool,
    /// The prompts of a still written again for the takes whose image model reads its
    /// pictures under tags of another form than the job's model ([`Job::told_in`]): one for
    /// each such form, written once the first take of it asks. Empty in the records from
    /// before, and for the jobs no take of another form was added to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<Worded>,
    /// The ids of the templates of its label its steps were made of, in their order, each step
    /// with the template's prompt, pictures and model: its takes are made with the models of
    /// the steps, and no other. Empty for the jobs of words.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<String>,
    /// Pinned as a confirmed Storyboard asset (keyframe still or confirmed video cut) of its label.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub milestone: bool,
    /// Manually moved to the label's archive (hidden from the active workbench, never auto-set).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// Explicitly created in `本動画カット` (production cut) mode rather than `ラフ動画` mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// For a Storyboard video cut bridging two keyframes: `[start_keyframe_id, end_keyframe_id]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub between: Option<[String; 2]>,
    /// Video take this keyframe candidate/still was extracted from, when created directly from a video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<FrameSource>,
    /// Pre-encoded `RefMod` names applied to video takes (`MiniMaxH3RefModsLoader`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refmods: Vec<String>,
    /// Named video `LoRAs` applied via `LoraLoaderModelOnly`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loras: Vec<String>,
    /// Optional `ControlNet` motion-guide video kept in the job directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_video: Option<ControlVideo>,
    /// Optional 24 fps reference videos (`<Video 1>`..`<Video 3>`) for `MiniMaxH3ReferenceToVideo`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ref_videos: Vec<RefVideo>,
    /// Optional BGM audio track kept in the job directory and muxed onto finished video takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bgm: Option<Bgm>,
    /// Optional locked lip-sync speech audio kept in the job directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<Speech>,
    /// Optional `H3 Ripple` frame-edit propagation spec (source video + 1..=2 edited anchors).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ripple: Option<RippleSpec>,
}

/// A job as it lies on the disk: as this version writes it, with its takes, or as the
/// versions before it did, as one take whose fields lie beside the job's.
#[allow(clippy::struct_excessive_bools)]
#[derive(Deserialize)]
struct Record {
    id: String,
    created_unix: u64,
    #[serde(default)]
    created_micros: u64,
    instruction: String,
    #[serde(default)]
    setting: String,
    raw: bool,
    seconds: u32,
    #[serde(default)]
    auto_seconds: bool,
    shape: Shape,
    #[serde(default)]
    background: Background,
    pictures: Pictures,
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    clip_prompts: Vec<String>,
    /// `Written` in the records from before an order could bring a prompt.
    #[serde(default)]
    wording: Wording,
    #[serde(default = "label::default_id")]
    label: String,
    #[serde(default)]
    place: u64,
    #[serde(default)]
    model: Option<Choice>,
    #[serde(default)]
    kind: Kind,
    #[serde(default)]
    image_model: Option<ImageChoice>,
    #[serde(default)]
    steps: Vec<Step>,
    #[serde(default)]
    takes: Option<Vec<Take>>,
    #[serde(default)]
    others: Vec<Worded>,
    #[serde(default)]
    chosen: Option<u32>,
    #[serde(default)]
    last_take: u32,
    #[serde(default)]
    pictures_left: bool,
    #[serde(default)]
    templates: Vec<String>,
    #[serde(default)]
    milestone: bool,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    cut: bool,
    #[serde(default)]
    between: Option<[String; 2]>,
    #[serde(default)]
    source: Option<FrameSource>,
    #[serde(default)]
    refmods: Vec<String>,
    #[serde(default)]
    loras: Vec<String>,
    #[serde(default)]
    control_video: Option<ControlVideo>,
    #[serde(default)]
    ref_videos: Vec<RefVideo>,
    #[serde(default)]
    bgm: Option<Bgm>,
    #[serde(default)]
    speech: Option<Speech>,
    #[serde(default)]
    ripple: Option<RippleSpec>,
    // the take of a record from before there were takes
    #[serde(default)]
    seed: Option<u64>,
    #[serde(default)]
    phase: Option<Phase>,
    #[serde(default)]
    phase_since_unix: Option<u64>,
    #[serde(default)]
    waiting_for: Vec<String>,
    #[serde(default)]
    failure: Option<Failure>,
    #[serde(default)]
    video: Option<String>,
    #[serde(default)]
    took: Took,
    #[serde(default)]
    prompt_id: Option<String>,
    #[serde(default)]
    sends: u32,
    #[serde(flatten)]
    owed: Owed,
}

impl TryFrom<Record> for Job {
    type Error = String;

    fn try_from(record: Record) -> Result<Self, String> {
        let earlier = record.takes.is_none();
        let takes = match record.takes {
            Some(takes) if takes.is_empty() => return Err("a job without takes".into()),
            Some(takes) => takes,
            // one job was one making: it is the first take, asked for when the job was
            None => vec![Take {
                n: 1,
                asked_micros: asked(record.created_unix, record.created_micros),
                seed: record.seed.ok_or("a job without a seed")?,
                phase: record.phase.ok_or("a job without a phase")?,
                phase_since_unix: record.phase_since_unix.unwrap_or(record.created_unix),
                waiting_for: record.waiting_for,
                failure: record.failure,
                video: record.video,
                took: record.took,
                prompt_id: record.prompt_id,
                sends: record.sends,
                owed: record.owed,
                model: None,
                image_model: None,
                midway: Vec::new(),
                sample_steps: None,
                megapixels: None,
                ref_image_size: RefImageSize::Match,
                refined_from: None,
                upscaled_from: None,
                cutout_from: None,
                upscale: false,
                upscale_megapixels: None,
                upscale_preset: None,
                upscaling: false,
            }],
        };
        let numbered = takes.iter().map(|take| take.n).max().unwrap_or(0);
        Ok(Self {
            id: record.id,
            created_unix: record.created_unix,
            created_micros: record.created_micros,
            instruction: record.instruction,
            setting: record.setting,
            raw: record.raw,
            seconds: record.seconds,
            auto_seconds: record.auto_seconds,
            shape: record.shape,
            background: record.background,
            pictures: record.pictures,
            prompt: record.prompt,
            clip_prompts: record.clip_prompts,
            wording: record.wording,
            label: record.label,
            place: record.place,
            model: record.model,
            kind: record.kind,
            image_model: record.image_model,
            steps: record.steps,
            chosen: record.chosen,
            last_take: record.last_take.max(numbered),
            // what a job owed then was its pictures as well
            pictures_left: record.pictures_left || (earlier && record.owed.leftovers),
            others: record.others,
            takes,
            templates: record.templates,
            milestone: record.milestone,
            archived: record.archived,
            cut: record.cut,
            between: record.between,
            source: record.source,
            refmods: record.refmods,
            loras: record.loras,
            control_video: record.control_video,
            ref_videos: record.ref_videos,
            bgm: record.bgm,
            speech: record.speech,
            ripple: record.ripple,
        })
    }
}

/// When the first take of a job from before there were takes was asked for: when the job
/// was ordered, as far as its record tells.
fn asked(created_unix: u64, created_micros: u64) -> u64 {
    if created_micros > 0 {
        created_micros
    } else {
        created_unix.saturating_mul(1_000_000)
    }
}

impl Job {
    /// The prompt the takes are made from, once there is one: the one the job came with or
    /// the LLM wrote, or for a `raw` job its own words.
    /// For a still of steps, once each of them has its prompt as well: they are written
    /// together.
    /// Whether this job is a production cut (`本動画カット` / `本編カット`) rather than a
    /// standalone rough video (`ラフ動画`). Matches the web and Android workbench classification.
    #[must_use]
    pub const fn is_cut(&self) -> bool {
        matches!(self.kind, Kind::Video)
            && (self.cut
                || self.between.is_some()
                || self.milestone
                || self.pictures.last.is_some())
    }

    /// Whether this job is a standalone rough video (`ラフ動画`) that uses rough (`1MP 化`)
    /// upscale defaults rather than production-cut (`2 倍化`) defaults.
    #[must_use]
    pub const fn is_rough_video(&self) -> bool {
        matches!(self.kind, Kind::Video) && !self.is_cut()
    }

    /// Exact target frame count at 24 fps when a `ControlNet` motion video drives this video job.
    #[must_use]
    pub fn control_target_frames(&self) -> Option<u32> {
        let ctrl = self.control_video.as_ref()?;
        if self.kind != Kind::Video {
            return None;
        }
        let rounded_ctrl_secs = ((ctrl.frames + crate::shot::FPS / 2) / crate::shot::FPS).max(1);
        if self.auto_seconds || self.seconds == rounded_ctrl_secs {
            Some(ctrl.frames.max(22))
        } else {
            Some(self.seconds.saturating_mul(crate::shot::FPS).max(22))
        }
    }

    /// Exact target frame count at 24 fps when locked lip-sync speech drives an auto-length video.
    #[must_use]
    pub fn speech_target_frames(&self) -> Option<u32> {
        let speech = self.speech.as_ref()?;
        if self.kind != Kind::Video || self.control_video.is_some() || !self.auto_seconds {
            return None;
        }
        let total_secs = (speech.start_secs.max(0.0) + speech.duration_secs.max(0.0)).max(0.1);
        let max_frames = crate::shot::effective_chain_frames(crate::shot::MAX_CHAIN_CLIPS, false);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let raw_frames = (total_secs * f64::from(crate::shot::FPS)).ceil() as u32;
        let clamped = raw_frames.clamp(22, max_frames);
        let single_max = crate::shot::frames(crate::shot::SINGLE_CLIP_MAX_SECONDS);
        if clamped <= single_max {
            Some(crate::shot::single_clip_frames_covering(clamped))
        } else {
            Some(clamped)
        }
    }

    /// Number of sequential `H3-Motion-Context` clips for this video job (`1` for a standard
    /// single-clip video or a still).
    #[must_use]
    pub fn chain_clips(&self) -> usize {
        if self.kind != Kind::Video || self.ripple.is_some() {
            return 1;
        }
        if let Some(target_frames) = self
            .control_target_frames()
            .or_else(|| self.speech_target_frames())
        {
            return crate::shot::chain_clips_for_frames(
                target_frames,
                self.pictures.last.is_some(),
                self.clip_prompts.len(),
            );
        }
        crate::shot::chain_clips(
            self.seconds,
            self.pictures.last.is_some(),
            self.clip_prompts.len(),
        )
    }

    #[must_use]
    pub fn ready(&self) -> Option<&str> {
        let first = self
            .prompt
            .as_deref()
            .or_else(|| self.clip_prompts.first().map(String::as_str))
            .or_else(|| self.raw.then_some(self.instruction.as_str()))?;
        self.steps
            .iter()
            .all(|step| step.prompt.is_some())
            .then_some(first)
    }

    /// The prompts of every step (or every clip of a chained video), in their order, once the
    /// job is [`Self::ready`]: none before.
    #[must_use]
    pub fn prompts(&self) -> Vec<&str> {
        let Some(first) = self.ready() else {
            return Vec::new();
        };
        if self.kind == Kind::Video && !self.clip_prompts.is_empty() {
            return self.clip_prompts.iter().map(String::as_str).collect();
        }
        let after = self.steps.iter().filter_map(|step| step.prompt.as_deref());
        std::iter::once(first).chain(after).collect()
    }

    /// Every picture of the job with its slot: those of [`Pictures::all`], then the reference
    /// pictures of its steps, step by step.
    #[must_use]
    pub fn every_picture(&self) -> Vec<(Slot, &Picture)> {
        let mut all = self.pictures.all();
        for (k, step) in self.steps.iter().enumerate() {
            for (n, picture) in step.refs.iter().enumerate() {
                all.push((Slot::StepReference(k + 2, n + 1), picture));
            }
        }
        all
    }

    /// Whether `file` is one of the job's pictures or one of their small copies.
    #[must_use]
    pub fn has(&self, file: &str) -> bool {
        self.every_picture()
            .iter()
            .any(|(_, picture)| picture.file == file || thumb(&picture.file) == file)
            || self.ripple.as_ref().is_some_and(|ripple| {
                ripple
                    .anchors
                    .iter()
                    .any(|anchor| anchor.file == file || thumb(&anchor.file) == file)
            })
    }

    /// Every reference picture of the job: its own, then those of its steps.
    pub fn refs(&self) -> impl Iterator<Item = &Picture> {
        let after = self.steps.iter().flat_map(|step| step.refs.iter());
        self.pictures.refs.iter().chain(after)
    }

    /// The name of the file what take `n` made has once it lies with the job.
    #[must_use]
    pub fn kept(&self, n: u32) -> String {
        kept(self.kind, n)
    }

    #[must_use]
    pub fn take(&self, n: u32) -> Option<&Take> {
        self.takes.iter().find(|take| take.n == n)
    }

    pub fn take_mut(&mut self, n: u32) -> Option<&mut Take> {
        self.takes.iter_mut().find(|take| take.n == n)
    }

    /// The take that is the job's video, or still: the one an export joins, and the next
    /// order takes a still of. The chosen one, or while none is, the first that was made.
    #[must_use]
    pub fn using(&self) -> Option<&Take> {
        let made = |take: &&Take| take.phase == Phase::Done && take.video.is_some();
        let chosen = self.chosen.and_then(|n| self.take(n)).filter(made);
        chosen.or_else(|| self.takes.iter().filter(made).min_by_key(|take| take.n))
    }

    /// The take a page that shows one take of a job shows: the one in use, or while none is
    /// made, the one that is furthest on its way, or else the newest.
    #[must_use]
    pub fn shown(&self) -> Option<&Take> {
        let first = |phase: Phase| {
            self.takes
                .iter()
                .filter(move |take| take.phase == phase)
                .min_by_key(|take| take.n)
        };
        self.using()
            .or_else(|| first(Phase::Generating))
            .or_else(|| first(Phase::Waiting))
            .or_else(|| first(Phase::Writing))
            .or_else(|| first(Phase::Queued))
            .or_else(|| self.takes.iter().max_by_key(|take| take.n))
    }

    /// Whether a take of the job is under way or waits.
    #[must_use]
    pub fn unfinished(&self) -> bool {
        self.takes.iter().any(|take| !take.phase.finished())
    }

    /// Whether the LLM is to write the job's prompt: it has none, and a take waits for it.
    #[must_use]
    pub fn unworded(&self) -> bool {
        self.takes
            .iter()
            .any(|take| take.waits() && !self.ready_for(take))
    }

    /// The form of the tags `take` is sent prompts written for, where they are not the job's
    /// own: that of its image model, where the job's model reads another and the LLM is
    /// shown pictures of the still (the rules it writes by differ with the form then). `None`
    /// for the takes sent the job's prompts, their tags rewritten: a video, a still from
    /// words alone, and a job whose prompt came with the order or is its words.
    #[must_use]
    pub fn told_in(&self, take: &Take) -> Option<Tags> {
        let shows = self.pictures.base.is_some()
            || !self.pictures.refs.is_empty()
            // a step after the first is told of the picture the one before it made
            || !self.steps.is_empty();
        let written = self.kind == Kind::Still && !self.raw && self.wording == Wording::Written;
        let own = self.image_model.as_ref()?.family.tags();
        let its = take.image_model.as_ref()?.family.tags();
        (written && shows && its != own).then_some(its)
    }

    /// Whether `take` has the prompts it is made from ([`Self::prompts_for`]). Standalone
    /// post-processing takes (upscale / background removal) need no prompt of their own.
    #[must_use]
    pub fn ready_for(&self, take: &Take) -> bool {
        if take.is_post_pass() {
            return true;
        }
        self.ready().is_some()
            && self
                .told_in(take)
                .is_none_or(|tags| self.others.iter().any(|other| other.tags == tags))
    }

    /// The prompts `take` is made from, those of every step in their order: the job's
    /// ([`Self::prompts`]), or those written in the form of its tags ([`Self::told_in`]).
    /// None before they are written.
    #[must_use]
    pub fn prompts_for(&self, take: &Take) -> Vec<&str> {
        match self.told_in(take) {
            None => self.prompts(),
            Some(tags) if self.ready().is_some() => self
                .others
                .iter()
                .find(|other| other.tags == tags)
                .map(|other| other.prompts.iter().map(String::as_str).collect())
                .unwrap_or_default(),
            Some(_) => Vec::new(),
        }
    }

    /// The prompt of its first step `take` of a still is sent: one of [`Self::prompts_for`],
    /// its tags in the form of its image model. `None` for a video, and before it is written.
    #[must_use]
    pub fn sent(&self, take: &Take) -> Option<String> {
        if self.kind != Kind::Still {
            return None;
        }
        let first = *self.prompts_for(take).first()?;
        let tags = self.made_with(take).1?.family.tags();
        Some(tags.rewritten(first))
    }

    /// What the LLM is to write for the job next: its own prompts first, then those of the
    /// form of the take that waits for them and was asked for first. `None` while no take
    /// waits for any.
    #[must_use]
    pub fn wanted(&self) -> Option<Words> {
        if self.ready().is_none() {
            return self.takes.iter().any(Take::waits).then_some(Words::Own);
        }
        self.takes
            .iter()
            .filter(|take| take.waits() && !self.ready_for(take))
            .min_by_key(|take| (take.asked_micros, take.n))
            .and_then(|take| self.told_in(take))
            .map(Words::In)
    }

    /// Adds a take, waiting in the queue, made with the job's models, and answers with its
    /// number.
    pub fn add_take(&mut self, seed: u64, asked_micros: u64, now_unix: u64) -> u32 {
        self.last_take += 1;
        self.takes.push(Take {
            n: self.last_take,
            asked_micros,
            seed,
            phase: Phase::Queued,
            phase_since_unix: now_unix,
            waiting_for: Vec::new(),
            failure: None,
            video: None,
            took: Took::default(),
            prompt_id: None,
            sends: 0,
            owed: Owed::default(),
            model: None,
            image_model: None,
            midway: Vec::new(),
            sample_steps: None,
            megapixels: None,
            ref_image_size: RefImageSize::Match,
            refined_from: None,
            upscaled_from: None,
            cutout_from: None,
            upscale: false,
            upscale_megapixels: None,
            upscale_preset: None,
            upscaling: false,
        });
        self.last_take
    }

    /// Adds a take for each of `models`, last and in their order, all asked for at once, and
    /// answers with their numbers. Each has `seed`, or without one a fresh one that no other
    /// take of the job has, sought from what `fresh` gives.
    pub fn add_takes(
        &mut self,
        models: Vec<Chosen>,
        seed: Option<u64>,
        mut fresh: impl FnMut() -> u64,
        asked_micros: u64,
        now_unix: u64,
    ) -> Vec<u32> {
        let mut added = Vec::with_capacity(models.len());
        for (model, image_model) in models {
            let seed = seed.unwrap_or_else(|| untaken(&self.seeds(), fresh()));
            let n = self.add_take(seed, asked_micros, now_unix);
            if let Some(take) = self.take_mut(n) {
                take.model = model;
                take.image_model = image_model;
            }
            added.push(n);
        }
        added
    }

    /// The models take `take` is made with: those it was added with, or where it has none,
    /// those of the job.
    #[must_use]
    pub fn made_with<'a>(&'a self, take: &'a Take) -> Models<'a> {
        (
            take.model.as_ref().or(self.model.as_ref()),
            take.image_model.as_ref().or(self.image_model.as_ref()),
        )
    }

    /// Whether its steps were made of templates ([`Self::templates`]).
    #[must_use]
    pub fn templated(&self) -> bool {
        !self.templates.is_empty()
    }

    /// The image model each step of a still is made with, in their order: a step's own, or
    /// where it has none, that of `take` ([`Self::made_with`]), or of the job without one.
    #[must_use]
    pub fn step_models<'a>(&'a self, take: Option<&'a Take>) -> Vec<Option<&'a ImageChoice>> {
        let first = match take {
            Some(take) => self.made_with(take).1,
            None => self.image_model.as_ref(),
        };
        let after = self.steps.iter().map(|step| step.model.as_ref().or(first));
        std::iter::once(first).chain(after).collect()
    }

    /// The parts `take` is made in, one graph each ([`parts`]): one for a regular video, `N`
    /// sequential clips for a chained video (plus an optional final stage for two-stage
    /// `SeedVR2` upscaling), one for a standalone upscale, and for a still a part for each run
    /// of its steps of one image model.
    #[must_use]
    pub fn parts(&self, take: &Take) -> Vec<Part> {
        if take.is_post_pass() {
            return vec![Part { from: 1, to: 1 }];
        }
        match self.kind {
            Kind::Video => {
                let clips = self.chain_clips();
                let mut parts: Vec<Part> = (1..=clips).map(|k| Part { from: k, to: k }).collect();
                if take.two_stage_upscale() {
                    let next = clips + 1;
                    parts.push(Part {
                        from: next,
                        to: next,
                    });
                }
                parts
            }
            Kind::Still => parts(&self.step_models(Some(take))),
        }
    }

    /// Calls the models it is made with by the names the settings have for them now, where they
    /// had others before: the job's own and its takes', video models and image models. Nothing
    /// else of them changes. Answers with each model that was renamed.
    pub fn rename(&mut self, video: &Model, image: Option<&Image>) -> Vec<Renamed> {
        let mut renamed = Vec::new();
        let videos = std::iter::once((&mut self.model, false))
            .chain(self.takes.iter_mut().map(|take| (&mut take.model, true)));
        for (choice, take) in videos {
            if let Some(choice) = choice {
                let offered = (&video.choices[..], &video.formerly);
                call_by_name_now(offered, &mut choice.name, &choice.unet, take, &mut renamed);
            }
        }
        if let Some(image) = image {
            let images = std::iter::once((&mut self.image_model, false))
                .chain(self.steps.iter_mut().map(|step| (&mut step.model, false)))
                .chain(
                    self.takes
                        .iter_mut()
                        .map(|take| (&mut take.image_model, true)),
                );
            for (choice, take) in images {
                if let Some(choice) = choice {
                    let offered = (&image.choices[..], &image.formerly);
                    call_by_name_now(offered, &mut choice.name, &choice.unet, take, &mut renamed);
                }
            }
        }
        renamed
    }

    /// Puts take `n`, which failed or was stopped, back in the queue as it is: its number, its
    /// seed and its models stay, and it waits behind the takes asked for before
    /// `asked_micros`. Nothing of the making before is kept: why it failed, how long it took,
    /// what ComfyUI queued it under and how often, and what its steps made on the way. Nothing
    /// changes when this answers with why not.
    pub fn retake(&mut self, n: u32, asked_micros: u64, now_unix: u64) -> Result<(), Untaken> {
        let take = self.take_mut(n).ok_or(Untaken::NoSuchTake)?;
        let ended = matches!(take.phase, Phase::Failed | Phase::Cancelled);
        if !ended || take.owed.stopping || take.owed.leftovers {
            return Err(Untaken::NotOver);
        }
        take.enter(Phase::Queued, now_unix);
        take.asked_micros = asked_micros;
        take.failure = None;
        take.video = None;
        take.took = Took::default();
        take.prompt_id = None;
        take.sends = 0;
        take.midway.clear();
        take.upscaling = false;
        Ok(())
    }

    /// Chooses the take that is the job's video, or, with `None`, none.
    pub fn choose(&mut self, n: Option<u32>) -> Result<(), Untaken> {
        if let Some(n) = n {
            let take = self.take(n).ok_or(Untaken::NoSuchTake)?;
            if take.phase != Phase::Done || take.video.is_none() {
                return Err(Untaken::NotMade);
            }
        }
        self.chosen = n;
        Ok(())
    }

    /// Lets `which` takes go. One that has ended or waits is taken out of the job at once; one
    /// under way stays, to be stopped and to go once it ends, which it is marked for. A chosen
    /// take that goes is no longer chosen, and the numbers of those that go are not given
    /// again. To let every take but `n` go, `n` is to have been made, and becomes the chosen
    /// one. A job whose takes all went is left without any. Nothing changes when this answers
    /// with why not.
    pub fn forget(&mut self, which: Which) -> Result<Forgotten, Untaken> {
        match which {
            Which::Take(n) => {
                self.take(n).ok_or(Untaken::NoSuchTake)?;
            }
            Which::AllBut(n) => self.choose(Some(n))?,
            Which::All => {}
        }
        let goes = |n: u32| match which {
            Which::Take(only) => n == only,
            Which::All => true,
            Which::AllBut(kept) => n != kept,
        };
        let mut forgotten = Forgotten::default();
        let mut kept = Vec::with_capacity(self.takes.len());
        for mut take in std::mem::take(&mut self.takes) {
            if !goes(take.n) {
                kept.push(take);
            } else if take.under_way() {
                take.owed.stopping = true;
                take.owed.discard = true;
                forgotten.stopping.push(take.n);
                kept.push(take);
            } else {
                if self.chosen == Some(take.n) {
                    self.chosen = None;
                }
                forgotten.gone.push(take);
            }
        }
        self.takes = kept;
        Ok(forgotten)
    }

    /// The seeds its takes have.
    #[must_use]
    pub fn seeds(&self) -> Vec<u64> {
        self.takes.iter().map(|take| take.seed).collect()
    }
}

/// Steps `from` to `to` (from 1) of a take: made in one graph, with one model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub from: usize,
    pub to: usize,
}

/// The parts steps made with `models`, in their order, fall into: each run of steps of the
/// same model is one. ComfyUI holds one model at a time, so a step of another model begins a
/// graph of its own, which changes the picture the step before it made.
#[must_use]
pub fn parts<T: PartialEq>(models: &[T]) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    for (k, model) in models.iter().enumerate() {
        match parts.last_mut() {
            Some(part) if models[part.to - 1] == *model => part.to = k + 1,
            _ => parts.push(Part {
                from: k + 1,
                to: k + 1,
            }),
        }
    }
    parts
}

/// The largest seed and one: what the page can show and take back without losing digits.
pub const SEEDS: u64 = 1 << 53;

/// `start`, or the next seed after it that no take in `taken` has.
#[must_use]
pub fn untaken(taken: &[u64], start: u64) -> u64 {
    let mut seed = start % SEEDS;
    while taken.contains(&seed) {
        seed = (seed + 1) % SEEDS;
    }
    seed
}

/// What the files of take `n` of job `id` are named after. The first take's are named after
/// the job, as all were before there were takes.
#[must_use]
pub fn stem(id: &str, n: u32) -> String {
    if n == 1 {
        id.to_owned()
    } else {
        format!("{id}-t{n}")
    }
}

/// The name of the file what take `n` of a job of `kind` made has once it lies with the job.
#[must_use]
pub fn kept(kind: Kind, n: u32) -> String {
    let (name, ext) = match kind {
        Kind::Video => ("video", "mp4"),
        Kind::Still => ("still", "png"),
    };
    if n == 1 {
        format!("{name}.{ext}")
    } else {
        format!("{name}-{n}.{ext}")
    }
}

/// The id a take's graph is queued in ComfyUI under: a UUID, in the form ComfyUI takes from
/// the one who queues (lowercase, with hyphens), made from the take's [`stem`] and the moment.
#[must_use]
pub fn prompt_id(job: &str, nanos: u128) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    let digest = Sha256::new()
        .chain_update(job.as_bytes())
        .chain_update(nanos.to_be_bytes())
        .finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    // version 8, the one for UUIDs made in a way of one's own, and the variant of RFC 9562
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Whether `text` can be a job's id. Ids become directory and file names.
#[must_use]
pub fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 40
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// An id from a timestamp such as `20261124-153012` and some noise.
#[must_use]
pub fn id(stamp: &str, noise: u32) -> String {
    format!("{stamp}-{:04x}", noise & 0xffff)
}

/// Which kind of takes a worker lane is allowed to claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    /// Single-lane mode: claim any ready take (default).
    Any,
    /// Generation lane: claim video and still generation takes (non-pure-upscale).
    Generate,
    /// Upscale lane: claim standalone upscale takes in parallel with generation.
    Upscale,
}

impl Lane {
    #[must_use]
    pub fn accepts(self, take: &Take) -> bool {
        match self {
            Self::Any => true,
            Self::Generate => !take.is_post_pass(),
            Self::Upscale => take.is_post_pass(),
        }
    }
}

/// Queue scheduling priority for a ready take (lower rank runs first; ties break FIFO):
/// - `0`: rough or cut video finish (8-step refine, two-stage refine+upscale, or standalone upscale)
/// - `1`: still repair / polish (still with a base image)
/// - `2`: still generation from text (keyframe candidate without a base image)
/// - `3`: rough video gacha
/// - `4`: production cut video gacha
#[must_use]
pub fn queue_priority(job: &Job, take: &Take) -> u8 {
    if take.is_finish() {
        return 0;
    }
    wording_priority(job)
}

/// Queue scheduling priority for LLM prompt writing (lower rank runs first).
#[must_use]
fn wording_priority(job: &Job) -> u8 {
    match job.kind {
        Kind::Still if job.pictures.base.is_some() => 1,
        Kind::Still => 2,
        Kind::Video if job.is_rough_video() => 3,
        Kind::Video => 4,
    }
}

/// The take to make next, and its job: one the server was making when it stopped, which goes
/// on from where it was; else, of the takes whose job has its prompt, the highest-priority
/// take (ties broken by when it was asked for). A take that waits for the prompt of its job
/// lets the ones behind it go first. While the queue is `held`, the take under way alone.
/// `jobs` is oldest first.
#[must_use]
pub fn next(jobs: &[Job], held: bool) -> Option<(&Job, &Take)> {
    next_in(jobs, held, Lane::Any, &[])
}

/// Like [`next`], restricted to takes accepted by `lane` and skipping any `(job_id, take_n)`
/// currently owned by an active worker.
#[must_use]
pub fn next_in<'a>(
    jobs: &'a [Job],
    held: bool,
    lane: Lane,
    skip: &[(String, u32)],
) -> Option<(&'a Job, &'a Take)> {
    let takes = || {
        jobs.iter().enumerate().flat_map(|(at, job)| {
            job.takes
                .iter()
                .filter(move |take| {
                    lane.accepts(take) && !skip.iter().any(|(id, n)| id == &job.id && *n == take.n)
                })
                .map(move |take| (at, job, take))
        })
    };
    let under_way = takes().find(|(_, _, take)| take.under_way());
    let turn = || {
        takes()
            .filter(|(_, job, take)| take.waits() && job.ready_for(take))
            .min_by_key(|(at, job, take)| {
                (queue_priority(job, take), take.asked_micros, *at, take.n)
            })
    };
    let turn = || if held { None } else { turn() };
    under_way.or_else(turn).map(|(_, job, take)| (job, take))
}

/// The job the LLM writes a prompt for next: one already in `Phase::Writing` when the server
/// stopped, else of those whose takes wait for a prompt, the highest-priority job (ties broken
/// by when its earliest waiting take was asked for). `jobs` is oldest first.
#[must_use]
pub fn to_word(jobs: &[Job]) -> Option<&Job> {
    let resuming = jobs
        .iter()
        .find(|job| job.unworded() && job.takes.iter().any(|take| take.phase == Phase::Writing));
    if resuming.is_some() {
        return resuming;
    }
    let asked = |job: &Job| {
        let waiting = job.takes.iter().filter(|take| take.waits());
        waiting.map(|take| take.asked_micros).min()
    };
    jobs.iter()
        .enumerate()
        .filter(|(_, job)| job.unworded())
        .min_by_key(|(at, job)| (wording_priority(job), asked(job), *at))
        .map(|(_, job)| job)
}

/// A job as the API shows it: the job, its takes, each with the models it is made with
/// ([`Job::made_with`]) and for a still the prompt it is sent ([`Job::sent`]), the take in use (`using`), and, beside the job's own fields, those of
/// the take it shows ([`Job::shown`]), under `take` its number, its models among them. A page
/// that knows one making to a job reads those as before.
#[must_use]
pub fn card(job: &Job) -> serde_json::Value {
    let mut card = serde_json::to_value(job).unwrap_or_default();
    let Some(fields) = card.as_object_mut() else {
        return card;
    };
    let models = |take: &Take| {
        let (model, image_model) = job.made_with(take);
        [
            ("model", serde_json::to_value(model).unwrap_or_default()),
            (
                "image_model",
                serde_json::to_value(image_model).unwrap_or_default(),
            ),
        ]
    };
    if let Some(takes) = fields
        .get_mut("takes")
        .and_then(serde_json::Value::as_array_mut)
    {
        for (shown, take) in takes.iter_mut().zip(&job.takes) {
            if let Some(shown) = shown.as_object_mut() {
                shown.extend(models(take).map(|(key, value)| (key.to_owned(), value)));
                if let Some(sent) = job.sent(take) {
                    shown.insert("prompt".into(), sent.into());
                }
            }
        }
    }
    fields.insert("using".into(), job.using().map(|take| take.n).into());
    let chain_clips = job.chain_clips();
    if chain_clips > 1 {
        fields.insert("chain_clips".into(), chain_clips.into());
    }
    if let Some(shown) = job.shown() {
        if let Ok(serde_json::Value::Object(take)) = serde_json::to_value(shown) {
            for (key, value) in take {
                match key.as_str() {
                    "n" => {
                        fields.insert("take".into(), value);
                    }
                    "asked_micros" => {}
                    _ => {
                        fields.insert(key, value);
                    }
                }
            }
        }
        fields.extend(models(shown).map(|(key, value)| (key.to_owned(), value)));
        // the prompts it is made from, where they were written for it
        let other = job
            .told_in(shown)
            .and_then(|tags| job.others.iter().find(|other| other.tags == tags));
        if let Some(other) = other {
            let mut prompts = other.prompts.iter();
            if let Some(prompt) = prompts.next() {
                fields.insert("prompt".into(), prompt.clone().into());
            }
            if let Some(steps) = fields
                .get_mut("steps")
                .and_then(serde_json::Value::as_array_mut)
            {
                for (step, prompt) in steps.iter_mut().zip(prompts) {
                    step["prompt"] = prompt.clone().into();
                }
            }
        }
    }
    card
}

/// Hidden ComfyUI output subfolder for completed videos and stills before fetching via `GET /view`.
pub const OUTPUT_DIR: &str = ".video-desk";
/// Hidden ComfyUI output subfolder for intermediate clips of chained videos.
pub const CHAIN_CLIPS_DIR: &str = ".video-desk-clips";
/// Hidden ComfyUI output subfolder for portable `H3-Motion-Context` latents.
pub const CHAIN_LATENTS_DIR: &str = ".video-desk-latents";

/// The ComfyUI output subfolders this desk writes into (or previously wrote into) before fetching
/// via `GET /view`. `SAVED_IN[0]` is used for all new outputs; legacy `"video-desk"` remains
/// recognized so prompts queued before an upgrade still complete cleanly.
pub const SAVED_IN: [&str; 3] = [OUTPUT_DIR, CHAIN_CLIPS_DIR, "video-desk"];

/// Output `filename_prefix` for clip `k` (from 1) of a chained video take with [`stem`].
#[must_use]
pub fn chain_clip_prefix(stem: &str, k: usize) -> String {
    format!("{CHAIN_CLIPS_DIR}/{stem}{MIDWAY}{k}")
}

/// Output `filename_prefix` for `MiniMaxH3MotionContextSaveLatent` of a chained video take.
#[must_use]
pub fn chain_latent_prefix(stem: &str) -> String {
    format!("{CHAIN_LATENTS_DIR}/{stem}")
}

/// Whether `file` (relative to ComfyUI's output directory) is a portable motion-context latent
/// saved under [`CHAIN_LATENTS_DIR`].
#[must_use]
pub fn is_chain_latent(file: &str) -> bool {
    let Some(name) = file
        .strip_prefix(CHAIN_LATENTS_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return false;
    };
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && name != "."
        && name != ".."
        && name.ends_with(".safetensors")
}

/// Where ComfyUI saves what a take makes, without the counter and the extension: `stem` is
/// the take's [`stem`]. A still is saved beside the videos.
#[must_use]
pub fn prefix(stem: &str) -> String {
    format!("{}/{stem}", SAVED_IN[0])
}

/// Whether `video` is a ComfyUI output relative path that this desk wrote.
#[must_use]
pub fn owns(video: &str) -> bool {
    let inside = video
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..");
    inside && !video.contains('\\') && saved_name(video).is_some()
}

/// The name `file`, relative to ComfyUI's output directory, has in the one of [`SAVED_IN`]
/// it lies in.
fn saved_name(file: &str) -> Option<&str> {
    SAVED_IN
        .iter()
        .find_map(|dir| file.strip_prefix(dir)?.strip_prefix('/'))
}

/// The name of the video the first take of a job has once it lies with its job, in the job's
/// directory. The takes after it number theirs ([`kept`]).
pub const KEPT: &str = "video.mp4";
/// The name of the still the first take of a job has once it lies with its job.
pub const KEPT_STILL: &str = "still.png";

/// Whether `name` is one [`kept`] gives.
fn is_kept(name: &str) -> bool {
    let numbered = |rest: &str, ext: &str| {
        let n = rest
            .strip_prefix('-')
            .and_then(|rest| rest.strip_suffix(ext));
        n.is_some_and(|n| n.parse::<u32>().is_ok_and(|v| v > 1 && v.to_string() == n))
    };
    name == KEPT
        || name == KEPT_STILL
        || name
            .strip_prefix("video")
            .is_some_and(|rest| numbered(rest, ".mp4"))
        || name
            .strip_prefix("still")
            .is_some_and(|rest| numbered(rest, ".png"))
}

/// Whether `name` is a safe kept output filename belonging inside a job's directory.
#[must_use]
pub fn is_kept_output(name: &str) -> bool {
    is_kept(name) || is_kept_midway(name) || is_kept_chain(name)
}

/// Local filename inside the job directory for clip `k` (from 1) of chained take `n`.
#[must_use]
pub fn kept_chain_clip(n: u32, k: usize) -> String {
    format!("chain-t{n}-c{k}.mp4")
}

/// Local filename inside the job directory for the portable motion-context latent saved by
/// clip `k` (from 1) of chained take `n`.
#[must_use]
pub fn kept_chain_latent(n: u32, k: usize) -> String {
    format!("chain-t{n}-c{k}.safetensors")
}

/// Local filename inside the job directory for the concatenated chained video fed into Stage 2
/// upscaling of take `n`.
#[must_use]
pub fn kept_chain_joined(n: u32) -> String {
    format!("chain-t{n}-joined.mp4")
}

/// Whether `name` is one of [`kept_chain_clip`], [`kept_chain_latent`], or [`kept_chain_joined`].
fn is_kept_chain(name: &str) -> bool {
    let plain = |text: &str| {
        text.parse::<u64>()
            .is_ok_and(|v| v >= 1 && v.to_string() == text)
    };
    let Some(rest) = name.strip_prefix("chain-t") else {
        return false;
    };
    if let Some(n) = rest.strip_suffix("-joined.mp4") {
        return plain(n);
    }
    let trimmed = rest
        .strip_suffix(".mp4")
        .or_else(|| rest.strip_suffix(".safetensors"));
    let Some((n, k)) = trimmed.and_then(|s| s.split_once("-c")) else {
        return false;
    };
    plain(n) && plain(k)
}

/// Whether `file`, a name in the directory ComfyUI saves this desk's videos to, was saved for
/// the take whose [`stem`] is `stem`.
#[must_use]
pub fn saved_for(stem: &str, file: &str) -> bool {
    // ids hold no underscore, so the stem of one take is never the start of another's file
    is_id(stem)
        && file
            .strip_prefix(stem)
            .is_some_and(|rest| rest.starts_with('_'))
}

/// Whether `file`, as [`saved_for`] tells, is what the take made itself, and not a picture one
/// of its steps made on the way ([`midway_prefix`]).
#[must_use]
pub fn made_for(stem: &str, file: &str) -> bool {
    saved_for(stem, file) && !file[stem.len()..].starts_with(MIDWAY)
}

/// What ComfyUI's files of the picture step `k` (from 1) of a still's take makes on the way
/// begin with: they lie beside the take's still, and are saved for the take ([`saved_for`]).
#[must_use]
pub fn midway_prefix(stem: &str, k: usize) -> String {
    prefix(&format!("{stem}{MIDWAY}{k}"))
}

/// The step (from 1) that made `file`, relative to ComfyUI's output directory, on the way to
/// the still of the take whose [`stem`] is `stem`. `None` for any other file.
#[must_use]
pub fn midway_step(stem: &str, file: &str) -> Option<usize> {
    let name = saved_name(file)?;
    let rest = name.strip_prefix(stem)?.strip_prefix(MIDWAY)?;
    let (k, _) = rest.split_once('_')?;
    let number = k.parse::<usize>().ok()?;
    (number > 0 && number.to_string() == k && is_id(stem)).then_some(number)
}

/// What the name of a picture made on the way has after the take's stem, before its step.
const MIDWAY: &str = "_step";

/// The name of the file the picture step `k` (from 1) made on the way to the still of take
/// `n` has once it lies with the job.
#[must_use]
pub fn kept_midway(n: u32, k: usize) -> String {
    if n == 1 {
        format!("still-step{k}.png")
    } else {
        format!("still-{n}-step{k}.png")
    }
}

/// Whether `name` is one [`kept_midway`] gives.
fn is_kept_midway(name: &str) -> bool {
    let plain = |text: &str, least: u64| {
        text.parse::<u64>()
            .is_ok_and(|v| v >= least && v.to_string() == text)
    };
    let Some((still, k)) = name
        .strip_suffix(".png")
        .and_then(|stem| stem.rsplit_once("-step"))
    else {
        return false;
    };
    plain(k, 1) && (still == "still" || still.strip_prefix("still-").is_some_and(|n| plain(n, 2)))
}

#[cfg(test)]
pub(crate) fn sample(id: &str, phase: Phase) -> Job {
    Job {
        id: id.into(),
        created_unix: 100,
        created_micros: 0,
        instruction: "猫が振り向く".into(),
        setting: String::new(),
        raw: false,
        seconds: 5,
        auto_seconds: false,
        shape: Shape::Wide,
        background: Background::Scene,
        pictures: Pictures::default(),
        prompt: None,
        clip_prompts: Vec::new(),
        wording: Wording::Written,
        label: label::DEFAULT.into(),
        place: 0,
        model: None,
        kind: Kind::Video,
        image_model: None,
        takes: vec![Take {
            n: 1,
            asked_micros: 100_000_000,
            seed: 7,
            phase,
            phase_since_unix: 100,
            waiting_for: Vec::new(),
            failure: None,
            video: None,
            took: Took::default(),
            prompt_id: None,
            sends: 0,
            owed: Owed::default(),
            model: None,
            image_model: None,
            midway: Vec::new(),
            sample_steps: None,
            megapixels: None,
            ref_image_size: RefImageSize::Match,
            refined_from: None,
            upscaled_from: None,
            cutout_from: None,
            upscale: false,
            upscale_megapixels: None,
            upscale_preset: None,
            upscaling: false,
        }],
        steps: Vec::new(),
        chosen: None,
        last_take: 1,
        pictures_left: false,
        others: Vec::new(),
        templates: Vec::new(),
        milestone: false,
        archived: false,
        cut: false,
        between: None,
        source: None,
        refmods: Vec::new(),
        loras: Vec::new(),
        control_video: None,
        ref_videos: Vec::new(),
        bgm: None,
        speech: None,
        ripple: None,
    }
}

/// A job made of takes in these phases, numbered from 1 and asked for in that order, at
/// `asked` microseconds and one apart. A take that is done has its video.
#[cfg(test)]
pub(crate) fn with_takes(id: &str, asked: u64, phases: &[Phase]) -> Job {
    let mut job = sample(id, Phase::Queued);
    job.takes.clear();
    job.last_take = 0;
    for (k, phase) in phases.iter().enumerate() {
        let n = job.add_take(7 + k as u64, asked + k as u64, 100);
        let take = job.take_mut(n).expect("added");
        take.phase = *phase;
        if *phase == Phase::Done {
            take.video = Some(format!("video/desk/{}_00001_.mp4", stem(id, n)));
        }
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phase_of(job: &Job, n: u32) -> Phase {
        job.take(n).expect("a take").phase
    }

    #[test]
    fn a_job_that_came_with_its_prompt_or_has_one_written_needs_no_llm() {
        let written = sample("a", Phase::Queued);
        assert_eq!(written.ready(), None, "the LLM writes it");
        assert!(written.unworded(), "its take waits for it");
        let raw = Job {
            raw: true,
            ..sample("b", Phase::Queued)
        };
        assert_eq!(
            raw.ready(),
            Some("猫が振り向く"),
            "its words are the prompt"
        );
        assert!(!raw.unworded());
        let given = Job {
            wording: Wording::Given,
            prompt: Some("A cat turns around.".into()),
            ..sample("c", Phase::Queued)
        };
        assert_eq!(given.ready(), Some("A cat turns around."));
        let made = Job {
            prompt: Some("A cat turns around.".into()),
            ..sample("d", Phase::Done)
        };
        assert_eq!(
            made.ready(),
            Some("A cat turns around."),
            "a prompt the LLM wrote serves every take after it"
        );
        let failed = sample("e", Phase::Failed);
        assert!(!failed.unworded(), "no take waits for a prompt");
    }

    #[test]
    fn done_failed_and_cancelled_are_the_ends() {
        for (phase, finished) in [
            (Phase::Queued, false),
            (Phase::Writing, false),
            (Phase::Waiting, false),
            (Phase::Generating, false),
            (Phase::Done, true),
            (Phase::Failed, true),
            (Phase::Cancelled, true),
        ] {
            assert_eq!(phase.finished(), finished, "{phase:?}");
        }
    }

    #[test]
    fn pictures_are_kept_under_the_name_of_their_slot() {
        assert_eq!(Slot::First.file("png"), "first.png");
        assert_eq!(Slot::Last.file("jpg"), "last.jpg");
        assert_eq!(Slot::Reference(2).file("webp"), "ref2.webp");
        assert_eq!(Slot::Reference(2).name(), "ref2");
        assert_eq!(thumb("first.png"), "first.thumb.jpg");
        assert_eq!(thumb("ref2.webp"), "ref2.thumb.jpg");
    }

    #[test]
    fn a_job_serves_only_its_own_pictures() {
        let picture = |file: &str| Picture {
            file: file.into(),
            width: 1,
            height: 1,
            name: None,
            asset: None,
        };
        let pictures = Pictures {
            first: Some(picture("first.png")),
            refs: vec![picture("ref1.jpg"), picture("ref2.png")],
            ..Pictures::default()
        };
        let slots: Vec<Slot> = pictures.all().iter().map(|(slot, _)| *slot).collect();
        assert_eq!(slots, [Slot::First, Slot::Reference(1), Slot::Reference(2)]);
        for file in ["first.png", "first.thumb.jpg", "ref2.png", "ref1.thumb.jpg"] {
            assert!(pictures.has(file), "{file}");
        }
        for file in ["last.png", "job.json", "../first.png", "ref3.png", ""] {
            assert!(!pictures.has(file), "{file}");
        }
    }

    #[test]
    fn ids_are_safe_as_file_names() {
        assert_eq!(id("20261124-153012", 0x1_2abc), "20261124-153012-2abc");
        assert!(is_id("20261124-153012-2abc"));
        for bad in ["", "..", "a/b", "a.b", "a b", &"x".repeat(41)] {
            assert!(!is_id(bad), "{bad:?}");
        }
    }

    fn picked(jobs: &[Job]) -> Option<(String, u32)> {
        next(jobs, false).map(|(job, take)| (job.id.clone(), take.n))
    }

    fn picked_held(jobs: &[Job]) -> Option<(String, u32)> {
        next(jobs, true).map(|(job, take)| (job.id.clone(), take.n))
    }

    fn worded(jobs: &mut [Job]) {
        for job in jobs {
            job.prompt = Some("A cat.".into());
        }
    }

    #[test]
    fn the_take_that_was_asked_for_first_is_made_next() {
        let mut jobs = [
            sample("a", Phase::Done),
            with_takes("b", 200, &[Phase::Queued]),
            with_takes("c", 300, &[Phase::Queued]),
        ];
        worded(&mut jobs);
        assert_eq!(picked(&jobs), Some(("b".into(), 1)));
        assert_eq!(picked(&jobs[..1]), None);
        // a take added to an older job later on waits behind the jobs ordered before it
        jobs[0].add_take(8, 400, 100);
        jobs[1].take_mut(1).expect("a take").phase = Phase::Done;
        assert_eq!(picked(&jobs), Some(("c".into(), 1)));
        jobs[2].take_mut(1).expect("a take").phase = Phase::Done;
        assert_eq!(picked(&jobs), Some(("a".into(), 2)));
    }

    #[test]
    fn the_takes_of_one_job_are_made_in_the_order_they_were_asked_for() {
        let mut jobs = [with_takes(
            "a",
            100,
            &[Phase::Done, Phase::Queued, Phase::Queued, Phase::Queued],
        )];
        worded(&mut jobs);
        assert_eq!(picked(&jobs), Some(("a".into(), 2)));
        jobs[0].take_mut(2).expect("a take").phase = Phase::Failed;
        assert_eq!(picked(&jobs), Some(("a".into(), 3)));
    }

    #[test]
    fn a_take_that_failed_or_was_stopped_is_made_again_as_it_was_behind_the_takes_that_wait() {
        for ended in [Phase::Failed, Phase::Cancelled] {
            let mut jobs = [
                with_takes("a", 100, &[ended, Phase::Done]),
                with_takes("b", 200, &[Phase::Queued]),
            ];
            worded(&mut jobs);
            let job = &mut jobs[0];
            let take = job.take_mut(1).expect("a take");
            take.seed = (1 << 53) + 1;
            take.failure = Some(Failure {
                at: Stage::Comfyui,
                message: "it broke".into(),
            });
            take.took.generating = Some(3.0);
            take.prompt_id = Some("p".into());
            take.sends = 2;
            take.waiting_for = vec!["ComfyUI".into()];
            take.midway = vec!["video/desk/a_step1_00001_.png".into()];
            take.image_model = Some(image_choice());
            let before = job.clone();
            assert_eq!(job.retake(1, 300, 77), Ok(()), "{ended:?}");
            let take = job.take(1).expect("the same take");
            assert_eq!(
                (
                    take.n,
                    take.seed,
                    take.phase,
                    take.asked_micros,
                    take.phase_since_unix
                ),
                (1, (1 << 53) + 1, Phase::Queued, 300, 77)
            );
            assert_eq!(take.image_model, Some(image_choice()), "its own model");
            assert_eq!(take.failure, None);
            assert_eq!(take.took, Took::default());
            assert_eq!((take.prompt_id.as_deref(), take.sends), (None, 0));
            assert!(take.waiting_for.is_empty() && take.midway.is_empty());
            assert_eq!(
                (job.takes.len(), job.last_take),
                (before.takes.len(), before.last_take)
            );
            assert_eq!(
                picked(&jobs),
                Some(("b".into(), 1)),
                "behind the take that waited"
            );
            jobs[1].take_mut(1).expect("a take").phase = Phase::Done;
            assert_eq!(picked(&jobs), Some(("a".into(), 1)));
        }
    }

    #[test]
    fn only_a_take_that_failed_or_was_stopped_and_is_not_being_stopped_is_made_again() {
        let phases = [
            Phase::Done,
            Phase::Queued,
            Phase::Writing,
            Phase::Waiting,
            Phase::Generating,
        ];
        for phase in phases {
            let mut job = with_takes("a", 100, &[phase]);
            let before = job.clone();
            assert_eq!(job.retake(1, 300, 77), Err(Untaken::NotOver), "{phase:?}");
            assert_eq!(job, before);
        }
        let mut job = with_takes("a", 100, &[Phase::Failed]);
        assert_eq!(job.retake(2, 300, 77), Err(Untaken::NoSuchTake));
        // stopped while it was under way, and not ended yet; or ended, owing ComfyUI what it left
        for owed in [
            Owed {
                stopping: true,
                ..Owed::default()
            },
            Owed {
                leftovers: true,
                ..Owed::default()
            },
        ] {
            job.take_mut(1).expect("a take").owed = owed;
            let before = job.clone();
            assert_eq!(job.retake(1, 300, 77), Err(Untaken::NotOver), "{owed:?}");
            assert_eq!(job, before);
        }
    }

    #[test]
    fn a_take_that_was_under_way_when_the_server_stopped_goes_on_before_the_queue() {
        for phase in [Phase::Waiting, Phase::Generating] {
            let mut jobs = [
                sample("a", Phase::Failed),
                with_takes("b", 200, &[Phase::Queued]),
                with_takes("c", 300, &[Phase::Done, Phase::Queued, phase]),
                with_takes("d", 400, &[Phase::Queued]),
            ];
            worded(&mut jobs);
            assert_eq!(picked(&jobs), Some(("c".into(), 3)), "{phase:?}");
        }
    }

    #[test]
    fn a_held_queue_goes_on_with_the_take_under_way_and_begins_no_other() {
        let mut jobs = [
            with_takes("a", 100, &[Phase::Done, Phase::Queued]),
            with_takes("b", 200, &[Phase::Queued]),
        ];
        worded(&mut jobs);
        assert_eq!(picked_held(&jobs), None, "nothing is begun");
        for phase in [Phase::Waiting, Phase::Generating] {
            jobs[1].take_mut(1).expect("a take").phase = phase;
            assert_eq!(
                picked_held(&jobs),
                Some(("b".into(), 1)),
                "made to its end: {phase:?}"
            );
        }
        jobs[1].take_mut(1).expect("a take").phase = Phase::Done;
        assert_eq!(picked_held(&jobs), None);
        assert_eq!(
            picked(&jobs),
            Some(("a".into(), 2)),
            "the queue goes on where it was once it is not held"
        );
    }

    #[test]
    fn a_take_that_waits_for_its_prompt_lets_the_ones_behind_it_go_first() {
        let mut jobs = [
            with_takes("a", 100, &[Phase::Writing, Phase::Queued]),
            with_takes("b", 200, &[Phase::Queued]),
            with_takes("c", 300, &[Phase::Queued]),
        ];
        jobs[1].wording = Wording::Given;
        jobs[1].prompt = Some("A dog.".into());
        jobs[2].raw = true;
        assert_eq!(
            picked(&jobs),
            Some(("b".into(), 1)),
            "it brought its prompt"
        );
        jobs[1].take_mut(1).expect("a take").phase = Phase::Done;
        assert_eq!(picked(&jobs), Some(("c".into(), 1)), "its words are it");
        jobs[2].take_mut(1).expect("a take").phase = Phase::Done;
        assert_eq!(picked(&jobs), None, "nothing to make until it is written");
        jobs[0].prompt = Some("A cat.".into());
        assert_eq!(
            picked(&jobs),
            Some(("a".into(), 1)),
            "written: a take that showed it waited for the LLM goes next"
        );
    }

    #[test]
    fn the_llm_writes_for_the_job_whose_take_was_asked_for_first() {
        let mut jobs = [
            with_takes("a", 300, &[Phase::Queued]),
            with_takes("b", 100, &[Phase::Failed, Phase::Queued]),
            with_takes("c", 200, &[Phase::Queued]),
            with_takes("d", 50, &[Phase::Cancelled]),
        ];
        jobs[2].raw = true;
        let worded = |jobs: &[Job]| to_word(jobs).map(|job| job.id.clone());
        // b's waiting take was asked for at 101, after its first one failed
        assert_eq!(worded(&jobs), Some("b".into()));
        jobs[1].prompt = Some("A cat.".into());
        assert_eq!(
            worded(&jobs),
            Some("a".into()),
            "c needs none, d waits for nothing"
        );
        jobs[0].take_mut(1).expect("a take").phase = Phase::Writing;
        assert_eq!(
            worded(&jobs),
            Some("a".into()),
            "one being written when the server stopped is written again"
        );
        jobs[0].prompt = Some("A dog.".into());
        assert_eq!(worded(&jobs), None);
    }

    #[test]
    fn the_take_in_use_is_the_chosen_one_or_the_first_that_was_made() {
        let mut job = with_takes(
            "a",
            100,
            &[Phase::Failed, Phase::Done, Phase::Generating, Phase::Done],
        );
        let using = |job: &Job| job.using().map(|take| take.n);
        assert_eq!(using(&job), Some(2), "the smallest number that was made");
        job.choose(Some(4)).expect("made");
        assert_eq!(using(&job), Some(4));
        job.take_mut(3).expect("a take").phase = Phase::Done;
        job.take_mut(3).expect("a take").video = Some("video/desk/a-t3_00001_.mp4".into());
        assert_eq!(using(&job), Some(4), "a take made later changes nothing");
        job.choose(None).expect("none");
        assert_eq!(using(&job), Some(2));
        let none = with_takes("b", 100, &[Phase::Failed, Phase::Queued]);
        assert_eq!(using(&none), None, "nothing was made");
    }

    #[test]
    fn only_a_take_that_was_made_is_chosen() {
        let mut job = with_takes(
            "a",
            100,
            &[
                Phase::Done,
                Phase::Failed,
                Phase::Generating,
                Phase::Cancelled,
            ],
        );
        for (n, refused) in [
            (2, Untaken::NotMade),
            (3, Untaken::NotMade),
            (4, Untaken::NotMade),
            (5, Untaken::NoSuchTake),
            (0, Untaken::NoSuchTake),
        ] {
            assert_eq!(job.choose(Some(n)), Err(refused), "{n}");
            assert_eq!(job.chosen, None, "unchanged");
        }
        job.choose(Some(1)).expect("made");
        assert_eq!(job.chosen, Some(1));
    }

    /// The numbers of a job's takes, in their order.
    fn numbers(job: &Job) -> Vec<u32> {
        job.takes.iter().map(|take| take.n).collect()
    }

    /// The numbers of the takes that went.
    fn gone(forgotten: &Forgotten) -> Vec<u32> {
        forgotten.gone.iter().map(|take| take.n).collect()
    }

    #[test]
    fn a_deleted_take_is_no_longer_chosen_and_its_number_is_not_given_again() {
        let mut job = with_takes("a", 100, &[Phase::Done, Phase::Done, Phase::Done]);
        job.choose(Some(3)).expect("made");
        let forgotten = job.forget(Which::Take(3)).expect("there");
        assert_eq!((gone(&forgotten), forgotten.stopping), (vec![3], vec![]));
        assert_eq!(job.chosen, None, "chosen no longer");
        assert_eq!(job.using().map(|take| take.n), Some(1));
        assert_eq!(job.add_take(9, 200, 100), 4, "3 is not given again");
        assert_eq!(job.forget(Which::Take(3)), Err(Untaken::NoSuchTake));
        assert_eq!(numbers(&job), [1, 2, 4]);
        assert_eq!(job.take(4).map(|take| take.phase), Some(Phase::Queued));
    }

    /// A job with a take in each phase, numbered from 1 in this order.
    fn every_phase() -> Job {
        use Phase::{Cancelled, Done, Failed, Generating, Queued, Waiting, Writing};
        let phases = [
            Done, Failed, Cancelled, Queued, Writing, Waiting, Generating, Done,
        ];
        with_takes("a", 100, &phases)
    }

    #[test]
    fn a_take_that_ended_or_waits_goes_at_once_and_one_under_way_is_stopped_to_go_when_it_ends() {
        for n in 1..=8 {
            let mut job = every_phase();
            let under_way = job.take(n).is_some_and(Take::under_way);
            let forgotten = job.forget(Which::Take(n)).expect("there");
            if under_way {
                assert_eq!(gone(&forgotten), [] as [u32; 0], "{n}");
                assert_eq!(forgotten.stopping, [n], "{n}");
                let take = job.take(n).expect("it stays until it ends");
                assert!(take.owed.stopping && take.owed.discard, "{n}: {take:?}");
            } else {
                assert_eq!(gone(&forgotten), [n], "{n}");
                assert!(forgotten.stopping.is_empty(), "{n}");
                assert!(job.take(n).is_none(), "{n}");
            }
            assert_eq!(job.takes.len(), if under_way { 8 } else { 7 }, "{n}");
            assert_eq!(job.last_take, 8, "{n}: numbers are not given again");
            let others = job.takes.iter().filter(|take| take.n != n);
            assert!(others.clone().all(|take| take.owed == Owed::default()));
        }
    }

    #[test]
    fn every_take_of_a_job_goes_but_those_under_way_which_go_when_they_end() {
        let mut job = every_phase();
        job.choose(Some(8)).expect("made");
        let forgotten = job.forget(Which::All).expect("a job");
        assert_eq!(gone(&forgotten), [1, 2, 3, 4, 5, 8]);
        assert_eq!(forgotten.stopping, [6, 7]);
        assert_eq!(numbers(&job), [6, 7]);
        assert!(job.takes.iter().all(|take| take.owed.discard));
        assert_eq!(job.chosen, None, "the chosen one went");
        assert_eq!(job.last_take, 8);
        let mut made = with_takes("b", 100, &[Phase::Done, Phase::Queued]);
        let forgotten = made.forget(Which::All).expect("a job");
        assert_eq!((gone(&forgotten), forgotten.stopping), (vec![1, 2], vec![]));
        assert!(made.takes.is_empty(), "nothing is left to go later");
    }

    #[test]
    fn settling_on_a_take_that_was_made_chooses_it_and_lets_every_other_go() {
        let mut job = every_phase();
        job.choose(Some(1)).expect("made");
        let forgotten = job.forget(Which::AllBut(8)).expect("made");
        assert_eq!(gone(&forgotten), [1, 2, 3, 4, 5]);
        assert_eq!(forgotten.stopping, [6, 7]);
        assert_eq!(numbers(&job), [6, 7, 8]);
        assert_eq!(job.chosen, Some(8));
        assert_eq!(job.take(8).map(|take| take.owed), Some(Owed::default()));
        assert_eq!(job.last_take, 8);
        let mut alone = with_takes("b", 100, &[Phase::Done]);
        let forgotten = alone.forget(Which::AllBut(1)).expect("made");
        assert_eq!(forgotten, Forgotten::default(), "nothing else to let go");
        assert_eq!(alone.chosen, Some(1));
        assert_eq!(numbers(&alone), [1]);
    }

    #[test]
    fn takes_are_let_go_only_as_far_as_they_are_there_and_settled_on_only_once_made() {
        let before = every_phase();
        for (which, refused) in [
            (Which::Take(9), Untaken::NoSuchTake),
            (Which::Take(0), Untaken::NoSuchTake),
            (Which::AllBut(9), Untaken::NoSuchTake),
            (Which::AllBut(2), Untaken::NotMade),
            (Which::AllBut(3), Untaken::NotMade),
            (Which::AllBut(4), Untaken::NotMade),
            (Which::AllBut(5), Untaken::NotMade),
            (Which::AllBut(6), Untaken::NotMade),
            (Which::AllBut(7), Untaken::NotMade),
        ] {
            let mut job = before.clone();
            assert_eq!(job.forget(which), Err(refused), "{which:?}");
            assert_eq!(job, before, "{which:?}: nothing changed");
        }
    }

    #[test]
    fn a_take_that_is_to_go_already_is_let_go_once() {
        let mut job = every_phase();
        let first = job.forget(Which::Take(7)).expect("there");
        let after = job.clone();
        let again = job.forget(Which::Take(7)).expect("there still");
        assert_eq!(again, first, "the same answer");
        assert_eq!(job, after, "and nothing more changed");
        let all = job.forget(Which::All).expect("a job");
        assert_eq!(all.stopping, [6, 7], "7 once among the others");
    }

    #[test]
    fn the_take_a_page_shows_is_the_one_in_use_or_the_furthest_on_its_way() {
        use Phase::{Cancelled, Done, Failed, Generating, Queued, Waiting, Writing};
        let shown = |phases: &[Phase]| with_takes("a", 100, phases).shown().map(|take| take.n);
        assert_eq!(shown(&[Failed, Generating, Done]), Some(3), "in use");
        assert_eq!(shown(&[Queued, Generating]), Some(2));
        assert_eq!(shown(&[Queued, Waiting, Writing]), Some(2));
        assert_eq!(shown(&[Failed, Writing, Queued]), Some(2));
        assert_eq!(shown(&[Failed, Queued, Queued]), Some(2));
        assert_eq!(shown(&[Failed, Cancelled]), Some(2), "the newest");
        assert_eq!(shown(&[Done]), Some(1));
    }

    #[test]
    fn a_fresh_seed_is_one_no_other_take_of_the_job_has() {
        assert_eq!(untaken(&[1, 2], 5), 5);
        assert_eq!(untaken(&[5, 6, 8], 5), 7);
        assert_eq!(untaken(&[SEEDS - 1], SEEDS - 1), 0, "it goes round");
        assert_eq!(untaken(&[], SEEDS + 3), 3, "within what the page shows");
    }

    #[test]
    fn the_files_of_a_take_after_the_first_are_numbered() {
        assert_eq!(stem("j1", 1), "j1", "as before there were takes");
        assert_eq!(stem("j1", 2), "j1-t2");
        assert_eq!(prefix(&stem("j1", 12)), ".video-desk/j1-t12");
        assert!(saved_for(&stem("j1", 2), "j1-t2_00001_.mp4"));
        assert!(
            !saved_for("j1", "j1-t2_00001_.mp4"),
            "the first take's are not"
        );
        assert!(!saved_for(&stem("j1", 1), "j1-t1_00001_.mp4"));
        assert!(!saved_for(&stem("j1", 2), "j1-t20_00001_.mp4"));
        assert_eq!(kept(Kind::Video, 1), KEPT);
        assert_eq!(kept(Kind::Still, 1), KEPT_STILL);
        assert_eq!(kept(Kind::Video, 3), "video-3.mp4");
        assert_eq!(kept(Kind::Still, 10), "still-10.png");
        for name in ["video-3.mp4", "still-10.png", KEPT, KEPT_STILL] {
            assert!(is_kept_output(name), "{name}");
        }
        for other in [
            "video-1.mp4",
            "video-03.mp4",
            "video-.mp4",
            "video-3.png",
            "still-3.mp4",
            "video-+3.mp4",
            "video-3x.mp4",
            "../video-3.mp4",
            "job.json",
        ] {
            assert!(!is_kept_output(other), "{other}");
        }
    }

    #[test]
    fn a_job_that_ends_is_no_longer_being_stopped() {
        let mut job = sample("a", Phase::Generating);
        let take = job.take_mut(1).expect("a take");
        take.owed.stopping = true;
        take.enter(Phase::Waiting, 200);
        assert!(take.owed.stopping, "still to be stopped");
        take.enter(Phase::Cancelled, 210);
        assert!(!take.owed.stopping);
        let mut job = sample("b", Phase::Generating);
        let take = job.take_mut(1).expect("a take");
        take.owed.stopping = true;
        take.fail(Stage::Comfyui, "failed", 220);
        assert!(!take.owed.stopping, "it failed before it was stopped");
        let mut job = sample("c", Phase::Generating);
        let take = job.take_mut(1).expect("a take");
        take.owed.stopping = true;
        take.owed.discard = true;
        take.enter(Phase::Cancelled, 230);
        assert!(
            take.owed.discard,
            "it is still to go, whichever way it ended"
        );
    }

    /// A job.json as the versions before takes wrote it.
    fn earlier(phase: &str) -> serde_json::Value {
        serde_json::json!({
            "id": "20261125-101500-1aaa", "created_unix": 1_795_000_000_u64,
            "created_micros": 1_795_000_000_123_456_u64, "instruction": "猫が振り向く",
            "raw": false, "seconds": 5, "shape": "wide", "seed": 3,
            "pictures": {"first": {"file": "first.png", "width": 64, "height": 36}, "last": null, "base": null, "refs": []},
            "phase": phase, "phase_since_unix": 1_795_000_090_u64, "waiting_for": [],
            "failure": null, "prompt": "A cat turns around.", "wording": "written",
            "gist": "猫が振り向きます。", "video": null,
            "took": {"writing": 9.5, "waiting": 1.0, "swapping": null, "generating": null},
            "label": "20261125-101000-2bbb", "prompt_id": "5b0c1f0e-2f7c-4a43-9f0e-7d1a2b3c4d5e",
            "place": 3, "sends": 1,
            "model": {"name": "unet", "unet": "unet.safetensors", "steps": 8, "sampler": "euler", "scheduler": "simple"},
            "kind": "video", "image_model": null
        })
    }

    #[test]
    fn a_job_of_an_earlier_version_is_read_as_one_take() {
        for phase in [
            "queued",
            "writing",
            "waiting",
            "generating",
            "done",
            "failed",
            "cancelled",
        ] {
            let mut old = earlier(phase);
            if phase == "done" {
                old["video"] = "video/desk/20261125-101500-1aaa_00001_.mp4".into();
            }
            if phase == "failed" {
                old["failure"] = serde_json::json!({"at": "comfyui", "message": "it broke"});
            }
            let job: Job = serde_json::from_value(old.clone()).expect("readable");
            assert_eq!(job.takes.len(), 1, "{phase}");
            assert_eq!(job.last_take, 1);
            assert_eq!(job.chosen, None);
            let take = &job.takes[0];
            assert_eq!(take.n, 1);
            assert_eq!(serde_json::to_value(take.phase).expect("JSON"), phase);
            assert_eq!(take.seed, 3);
            assert_eq!(
                take.asked_micros, 1_795_000_000_123_456,
                "when it was ordered"
            );
            assert_eq!(take.phase_since_unix, 1_795_000_090);
            assert_eq!(
                take.prompt_id.as_deref(),
                Some("5b0c1f0e-2f7c-4a43-9f0e-7d1a2b3c4d5e")
            );
            assert_eq!(take.sends, 1);
            assert_eq!(take.took.writing, Some(9.5));
            assert_eq!(
                serde_json::to_value(&take.video).expect("JSON"),
                old["video"]
            );
            assert_eq!(
                serde_json::to_value(&take.failure).expect("JSON"),
                old["failure"]
            );
            assert_eq!(job.label, "20261125-101000-2bbb");
            assert_eq!(job.place, 3);
            assert_eq!(job.prompt.as_deref(), Some("A cat turns around."));
            assert_eq!(job.pictures.first.as_ref().map(|p| p.width), Some(64));
            assert_eq!(
                job.model.as_ref().map(|m| m.unet.as_str()),
                Some("unet.safetensors")
            );
            assert!(!job.pictures_left);
        }
    }

    #[test]
    fn what_a_job_of_an_earlier_version_owed_is_owed_by_its_take() {
        let mut old = earlier("generating");
        old["stopping"] = true.into();
        let job: Job = serde_json::from_value(old).expect("readable");
        assert!(job.takes[0].owed.stopping);
        assert!(!job.pictures_left);
        let mut old = earlier("done");
        old["leftovers"] = true.into();
        let job: Job = serde_json::from_value(old).expect("readable");
        assert!(job.takes[0].owed.leftovers, "its prompt");
        assert!(job.pictures_left, "and its pictures");
    }

    #[test]
    fn a_job_is_written_with_its_takes_and_read_back_as_it_was() {
        let mut job = with_takes("a", 100, &[Phase::Done, Phase::Failed, Phase::Generating]);
        job.choose(Some(1)).expect("made");
        job.pictures_left = true;
        let take = job.take_mut(3).expect("a take");
        take.owed.stopping = true;
        take.owed.discard = true;
        take.prompt_id = Some("p".into());
        take.sends = 2;
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        for field in [
            "phase",
            "seed",
            "video",
            "took",
            "stopping",
            "discard",
            "leftovers",
            "prompt_id",
            "sends",
            "zoned",
        ] {
            assert!(kept.get(field).is_none(), "{field} is the takes': {kept}");
        }
        assert_eq!(kept["chosen"], 1);
        assert_eq!(kept["last_take"], 3);
        assert_eq!(kept["pictures_left"], true);
        assert_eq!(kept["takes"][2]["stopping"], true);
        assert_eq!(kept["takes"][2]["discard"], true);
        for field in ["stopping", "discard"] {
            assert!(
                kept["takes"][0].get(field).is_none(),
                "{field} while it is owed only"
            );
        }
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert_eq!(read, job);
        let quiet = serde_json::to_value(sample("b", Phase::Done)).expect("JSON");
        assert!(quiet.get("pictures_left").is_none(), "{quiet}");
    }

    #[test]
    fn where_a_picture_came_from_is_kept_and_legacy_fields_are_ignored() {
        let mut job = sample("a", Phase::Queued);
        job.pictures.refs = vec![
            Picture {
                file: "ref1.png".into(),
                width: 1,
                height: 1,
                name: Some("猫.png".into()),
                asset: None,
            },
            Picture {
                file: "ref2.jpg".into(),
                width: 1,
                height: 1,
                name: Some("a.jpg".into()),
                asset: Some("0123456789abcdef".into()),
            },
        ];
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(kept["pictures"]["refs"][0]["name"], "猫.png");
        assert!(kept["pictures"]["refs"][0].get("asset").is_none(), "{kept}");
        assert_eq!(kept["pictures"]["refs"][1]["asset"], "0123456789abcdef");
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert_eq!(read, job);

        // legacy records with filing / depot fields deserialize cleanly
        let mut earlier = serde_json::to_value(sample("b", Phase::Done)).expect("JSON");
        earlier["filing"] = serde_json::json!(["ref1.png"]);
        earlier["pictures"]["first"] = serde_json::json!({"file": "first.png", "width": 2, "height": 1, "depot": "legacy/a.png"});
        let read: Job = serde_json::from_value(earlier).expect("readable");
        let first = read.pictures.first.expect("a picture");
        assert_eq!((first.name, first.asset), (None, None));
    }

    #[test]
    fn a_job_with_takes_from_before_they_could_be_let_go_is_read_and_written_as_it_was() {
        let kept = serde_json::json!({
            "id": "20261126-101500-1aaa", "created_unix": 1_795_000_000_u64,
            "created_micros": 1_795_000_000_123_456_u64, "instruction": "猫が振り向く",
            "raw": false, "seconds": 5, "shape": "wide",
            "pictures": {"first": null, "last": null, "base": null, "refs": []},
            "prompt": "A cat turns around.", "wording": "written",
            "label": "default", "place": 1, "model": null, "kind": "video",
            "image_model": null,
            "takes": [
                {"n": 1, "asked_micros": 1_795_000_000_123_456_u64, "seed": 3,
                 "phase": "done", "phase_since_unix": 1_795_000_090_u64, "waiting_for": [],
                 "failure": null, "video": "video/desk/20261126-101500-1aaa_00001_.mp4",
                 "took": {"writing": 9.5, "waiting": 1.0, "swapping": null, "generating": 30.0},
                 "prompt_id": "5b0c1f0e-2f7c-4a43-9f0e-7d1a2b3c4d5e", "sends": 1},
                {"n": 2, "asked_micros": 1_795_000_100_000_000_u64, "seed": 4,
                 "phase": "generating", "phase_since_unix": 1_795_000_120_u64,
                 "waiting_for": [], "failure": null, "video": null,
                 "took": {"writing": null, "waiting": 0.5, "swapping": null, "generating": null},
                 "prompt_id": "6c1d2f0e-2f7c-4a43-9f0e-7d1a2b3c4d5e", "sends": 1,
                 "stopping": true}
            ],
            "chosen": 1, "last_take": 2
        });
        let job: Job = serde_json::from_value(kept.clone()).expect("readable");
        assert!(job.takes.iter().all(|take| !take.owed.discard));
        assert!(job.takes[1].owed.stopping);
        let again = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(again, kept, "written as it was, without discard");
    }

    #[test]
    fn a_record_without_takes_or_a_phase_is_not_read() {
        let mut empty = serde_json::to_value(sample("a", Phase::Done)).expect("JSON");
        empty["takes"] = serde_json::json!([]);
        assert!(serde_json::from_value::<Job>(empty).is_err());
        let mut old = earlier("done");
        old.as_object_mut().expect("an object").remove("phase");
        assert!(serde_json::from_value::<Job>(old).is_err());
    }

    #[test]
    fn a_job_file_without_the_later_fields_is_still_read() {
        let old = serde_json::json!({
            "id": "a", "created_unix": 1, "instruction": "x", "raw": false, "seconds": 5,
            "shape": "tall", "seed": 3, "pictures": {"first": null, "last": null, "refs": []},
            "phase": "done", "phase_since_unix": 2
        });
        let job: Job = serde_json::from_value(old).expect("readable");
        assert_eq!(job.shape, Shape::Tall);
        assert_eq!(job.takes[0].took, Took::default());
        assert_eq!(job.takes[0].video, None);
        assert_eq!(
            job.takes[0].asked_micros, 1_000_000,
            "from the second it was ordered"
        );
        assert_eq!(job.label, label::DEFAULT, "a job from before the labels");
        assert_eq!(job.takes[0].prompt_id, None);
        assert_eq!(job.place, 0, "a job from before the order could be changed");
        assert_eq!(job.model, None, "a job from before there was a choice");
        assert_eq!(job.kind, Kind::Video);
        assert_eq!(job.pictures.base, None, "no picture to change");
    }

    #[test]
    fn a_job_that_failed_as_an_earlier_version_stopped_is_read_as_it_was() {
        let old = serde_json::json!({
            "id": "a", "created_unix": 1, "instruction": "x", "raw": false, "seconds": 5,
            "shape": "wide", "seed": 3, "pictures": {"first": null, "last": null, "refs": []},
            "phase": "failed", "phase_since_unix": 2, "prompt_id": "p1",
            "failure": {"at": "interrupted", "message": "the server stopped while this was under way"}
        });
        let job: Job = serde_json::from_value(old).expect("readable");
        let take = &job.takes[0];
        assert_eq!(
            take.failure.as_ref().map(|failure| failure.at),
            Some(Stage::Interrupted)
        );
        assert_eq!(take.prompt_id.as_deref(), Some("p1"));
        assert_eq!(take.sends, 0, "not counted then");
        assert_eq!(take.owed, Owed::default(), "nothing owed");
    }

    #[test]
    fn a_record_with_the_pause_of_an_earlier_version_is_read_and_written_without_it() {
        for pause in [true, false] {
            let mut kept = earlier("done");
            kept["pause"] = pause.into();
            let read: Job = serde_json::from_value(kept).expect("readable");
            let again = serde_json::to_value(&read).expect("a job is JSON");
            assert_eq!(again.get("pause"), None, "{again}");
        }
    }

    #[test]
    fn a_record_without_a_setting_is_read_as_one_and_a_setting_is_kept() {
        let read: Job = serde_json::from_value(earlier("done")).expect("readable");
        assert_eq!(read.setting, "", "all of its words are its timeline");
        let again = serde_json::to_value(&read).expect("a job is JSON");
        assert_eq!(again.get("setting"), None, "written as it was: {again}");
        let mut set = sample("a", Phase::Done);
        set.setting = "夕方の海辺。".into();
        let kept = serde_json::to_value(&set).expect("a job is JSON");
        assert_eq!(kept["setting"], "夕方の海辺。");
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert_eq!(read.setting, "夕方の海辺。");
    }

    #[test]
    fn the_api_shows_a_job_with_its_takes_and_the_fields_of_the_one_it_shows_beside_its_own() {
        let mut job = with_takes("a", 100, &[Phase::Failed, Phase::Done, Phase::Generating]);
        job.take_mut(3).expect("a take").owed.stopping = true;
        let shown = card(&job);
        assert_eq!(shown["id"], "a");
        assert_eq!(shown["takes"].as_array().map(Vec::len), Some(3));
        assert_eq!(shown["using"], 2);
        assert_eq!(shown["take"], 2, "the one in use");
        assert_eq!(shown["phase"], "done");
        assert_eq!(shown["seed"], 8);
        assert_eq!(shown["video"], "video/desk/a-t2_00001_.mp4");
        assert_eq!(shown["chosen"], serde_json::Value::Null);
        assert_eq!(shown["last_take"], 3);
        for field in ["n", "asked_micros", "stopping"] {
            assert!(shown.get(field).is_none(), "{field}: {shown}");
        }
        let under_way = card(&with_takes("b", 100, &[Phase::Failed, Phase::Generating]));
        assert_eq!(under_way["phase"], "generating");
        assert_eq!(under_way["take"], 2);
        assert_eq!(under_way["using"], serde_json::Value::Null);
    }

    #[test]
    fn a_prompt_id_is_a_uuid_as_comfyui_takes_one() {
        let id = prompt_id("20261124-153012-2abc", 1_795_000_000_123_456_789);
        assert_eq!(id.len(), 36, "{id}");
        for (n, letter) in id.char_indices() {
            if [8, 13, 18, 23].contains(&n) {
                assert_eq!(letter, '-', "{id}");
            } else {
                assert!(matches!(letter, '0'..='9' | 'a'..='f'), "{id}");
            }
        }
        assert_eq!(&id[14..15], "8", "a version 8 UUID: {id}");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"), "{id}");
        assert_ne!(
            id,
            prompt_id("20261124-153012-2abc", 1_795_000_000_123_456_790),
            "another moment"
        );
        assert_ne!(
            id,
            prompt_id("20261124-153012-2abc-t2", 1_795_000_000_123_456_789),
            "another take"
        );
    }

    #[test]
    fn only_videos_saved_for_the_desk_are_its_own() {
        assert_eq!(prefix("j1"), ".video-desk/j1");
        assert!(
            prefix("j1").starts_with('.'),
            "saved under a hidden dot-folder so external output watchers ignore it"
        );
        for own in [
            ".video-desk/j1_00001_.mp4",
            ".video-desk/j1_00001_.png",
            ".video-desk-clips/j1_step1_00001_.mp4",
            "video-desk/j1_00001_.mp4",
            "video-desk/j1_00001_.png",
        ] {
            assert!(owns(own), "{own}");
        }
        for other in [
            "video/other/a.mp4",
            ".video-desk/../../etc/passwd",
            "/.video-desk/a.mp4",
            ".video-desk//a.mp4",
            ".video-desk/a\\b.mp4",
            "video-desk/../../etc/passwd",
            "/video-desk/a.mp4",
            "video-desk//a.mp4",
            "video-desk/a\\b.mp4",
            "tmp/a.png",
            ".video-desk",
            "video-desk",
            "",
        ] {
            assert!(!owns(other), "{other:?}");
        }
    }

    #[test]
    fn the_times_of_a_job_from_before_the_swaps_are_read() {
        let took: Took = serde_json::from_value(serde_json::json!({
            "writing": 9.5, "waiting": 1.0, "generating": 180.0
        }))
        .expect("readable");
        assert_eq!(took.swapping, None, "no swap is known of");
        assert_eq!(took.generating, Some(180.0));
    }

    #[test]
    fn the_model_a_job_is_made_with_is_written_down_with_its_values() {
        let mut job = sample("a", Phase::Queued);
        job.model = Some(Choice {
            name: "本体 B".into(),
            unet: "model-b.safetensors".into(),
            steps: 20,
            sampler: "euler".into(),
            scheduler: "beta".into(),
            volume_db: 0,
        });
        job.takes[0].took.swapping = Some(2.5);
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(
            kept["model"],
            serde_json::json!({
                "name": "本体 B", "unet": "model-b.safetensors", "steps": 20,
                "sampler": "euler", "scheduler": "beta"
            })
        );
        assert_eq!(kept["takes"][0]["took"]["swapping"], 2.5);
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert_eq!(read, job);

        // made quieter: the record keeps by how much
        job.model.as_mut().expect("a model").volume_db = -6;
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(kept["model"]["volume_db"], -6);
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert_eq!(read, job);
    }

    #[test]
    fn a_model_of_a_record_from_before_volumes_leaves_the_sound_be_and_is_written_as_it_was() {
        let kept = serde_json::json!({
            "id": "20261127-101500-1aaa", "created_unix": 1_795_000_000_u64,
            "created_micros": 1_795_000_000_123_456_u64, "instruction": "猫が振り向く",
            "raw": false, "seconds": 5, "shape": "wide",
            "pictures": {"first": null, "last": null, "base": null, "refs": []},
            "prompt": "A cat turns around.", "wording": "written",
            "label": "default", "place": 1,
            "model": {"name": "本体 B", "unet": "model-b.safetensors", "steps": 20,
                      "sampler": "lcm", "scheduler": "beta"},
            "kind": "video", "image_model": null,
            "takes": [
                {"n": 1, "asked_micros": 1_795_000_000_123_456_u64, "seed": 3,
                 "phase": "done", "phase_since_unix": 1_795_000_090_u64, "waiting_for": [],
                 "failure": null, "video": "video/desk/20261127-101500-1aaa_00001_.mp4",
                 "took": {"writing": 9.5, "waiting": 1.0, "swapping": null, "generating": 30.0},
                 "prompt_id": "5b0c1f0e-2f7c-4a43-9f0e-7d1a2b3c4d5e", "sends": 1}
            ],
            "chosen": null, "last_take": 1
        });
        let job: Job = serde_json::from_value(kept.clone()).expect("readable");
        assert_eq!(job.model.as_ref().expect("a model").volume_db, 0);
        let again = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(again, kept, "written as it was");
    }

    #[test]
    fn a_video_is_kept_with_its_job() {
        assert!(is_kept_output(KEPT));
        for other in [
            "",
            "video/desk/j1_00001_.mp4",
            "video/other/a.mp4",
            "../video.mp4",
            "jobs/video.mp4",
        ] {
            assert!(!is_kept_output(other), "{other:?}");
        }
    }

    #[test]
    fn the_files_comfyui_saved_for_a_job_are_told_by_their_name() {
        assert!(saved_for(
            "20261124-153012-2abc",
            "20261124-153012-2abc_00001_.mp4"
        ));
        assert!(saved_for("j1", "j1_00002_.mp4"), "a second file");
        for (id, file) in [
            ("j1", "j10_00001_.mp4"),
            ("j1", "j1.mp4"),
            ("j1", "xj1_00001_.mp4"),
            ("", "_00001_.mp4"),
        ] {
            assert!(!saved_for(id, file), "{id:?} {file:?}");
        }
    }

    fn image_choice() -> ImageChoice {
        ImageChoice {
            name: "画像 B".into(),
            family: crate::config::Family::PH3Image,
            unet: "image-b.safetensors".into(),
            text_encoder: "image-b-te.safetensors".into(),
            vae: "image-b-vae.safetensors".into(),
            sampler: "euler".into(),
            steps: None,
            scheduler: None,
            sigmas: Some(vec![1.0, 0.5, 0.0]),
            megapixels: 2.0,
            cfg: None,
            pixel_head: None,
            loras: Vec::new(),
        }
    }

    fn qwen_choice() -> ImageChoice {
        ImageChoice {
            name: "画像 Q".into(),
            family: crate::config::Family::QwenImage21,
            ..image_choice()
        }
    }

    /// A still with a picture to change, ordered with image model B (of the tags
    /// `<Picture N>`), its prompt written: take 1 made, take 2 waits, added with model Q (of
    /// the tags `<imageN>`).
    fn a_still_of_two_forms() -> Job {
        let mut job = with_takes("a", 100, &[Phase::Done, Phase::Queued]);
        job.kind = Kind::Still;
        job.image_model = Some(image_choice());
        job.pictures.base = Some(Picture {
            file: "base.png".into(),
            width: 864,
            height: 480,
            name: None,
            asset: None,
        });
        job.prompt = Some("Make the cat in <Picture 1> white.".into());
        job.take_mut(2).expect("a take").image_model = Some(qwen_choice());
        job
    }

    fn told_in_image() -> Worded {
        Worded {
            tags: Tags::Image,
            prompts: vec!["Make the cat white. Keep the rest unchanged.".into()],
        }
    }

    #[test]
    fn a_take_of_a_model_of_the_other_form_of_tags_waits_for_prompts_written_in_its_form() {
        let mut job = a_still_of_two_forms();
        let told = |job: &Job, n| job.told_in(job.take(n).expect("a take"));
        let ready = |job: &Job, n| job.ready_for(job.take(n).expect("a take"));
        assert_eq!(told(&job, 1), None, "the job's own prompts");
        assert_eq!(told(&job, 2), Some(Tags::Image), "those of its own form");
        assert!(ready(&job, 1));
        assert!(!ready(&job, 2), "not written yet");
        assert!(job.unworded());
        assert_eq!(job.wanted(), Some(Words::In(Tags::Image)));
        assert!(
            next(std::slice::from_ref(&job), false).is_none(),
            "it waits for its prompts"
        );

        job.others.push(told_in_image());
        assert!(ready(&job, 2));
        assert!(!job.unworded());
        assert_eq!(job.wanted(), None);
        assert_eq!(
            job.prompts_for(job.take(2).expect("a take")),
            ["Make the cat white. Keep the rest unchanged."]
        );
        assert_eq!(
            job.prompts_for(job.take(1).expect("a take")),
            ["Make the cat in <Picture 1> white."]
        );
        let (_, take) = next(std::slice::from_ref(&job), false).expect("a take to make");
        assert_eq!(take.n, 2);

        // another take of that form finds them written
        let n = job.add_takes(vec![(None, Some(qwen_choice()))], None, || 9, 300, 3)[0];
        assert!(ready(&job, n));
        assert!(!job.unworded());
    }

    #[test]
    fn a_take_of_a_still_is_sent_the_prompt_of_its_first_step_in_the_tags_of_its_model() {
        let mut job = a_still_of_two_forms();
        let take = |job: &Job, n| job.take(n).expect("a take").clone();
        assert_eq!(
            job.sent(&take(&job, 1)).as_deref(),
            Some("Make the cat in <Picture 1> white.")
        );
        assert_eq!(job.sent(&take(&job, 2)), None, "not written for it yet");
        job.others.push(told_in_image());
        assert_eq!(
            job.sent(&take(&job, 2)).as_deref(),
            Some("Make the cat white. Keep the rest unchanged."),
            "written in its form"
        );
        // a prompt that came with the order is sent to every take, its tags in their form
        job.others.clear();
        job.wording = Wording::Given;
        assert_eq!(
            job.sent(&take(&job, 2)).as_deref(),
            Some("Make the cat in <image1> white.")
        );
        job.kind = Kind::Video;
        assert_eq!(job.sent(&take(&job, 1)), None, "a video");
    }

    #[test]
    fn the_job_writes_its_own_prompts_before_those_of_another_form() {
        let mut job = a_still_of_two_forms();
        job.prompt = None;
        job.take_mut(1).expect("a take").phase = Phase::Queued;
        assert_eq!(job.wanted(), Some(Words::Own));
        assert!(!job.ready_for(job.take(1).expect("a take")));
    }

    #[test]
    fn a_take_of_the_same_form_or_a_job_with_nothing_to_tell_apart_shares_the_jobs_prompts() {
        let told = |job: &Job| job.told_in(job.take(2).expect("a take"));
        // another family of the same form of tags
        let mut same = a_still_of_two_forms();
        same.take_mut(2).expect("a take").image_model = Some(ImageChoice {
            family: crate::config::Family::MinimaxH3Image,
            ..image_choice()
        });
        assert_eq!(told(&same), None);
        // a prompt that came with the order, and words that are the prompt: sent as they are
        let given = Job {
            wording: Wording::Given,
            ..a_still_of_two_forms()
        };
        assert_eq!(told(&given), None);
        let raw = Job {
            raw: true,
            ..a_still_of_two_forms()
        };
        assert_eq!(told(&raw), None);
        // a still from words alone: the LLM is told the same in either form
        let mut words = a_still_of_two_forms();
        words.pictures.base = None;
        assert_eq!(told(&words), None);
        // a still of steps shows the steps after the first a picture to change
        words.steps.push(Step {
            instruction: "帽子をかぶせる".into(),
            refs: Vec::new(),
            prompt: Some("Put a hat on it.".into()),
            model: None,
        });
        assert_eq!(told(&words), Some(Tags::Image));
        assert!(
            !words.ready_for(words.take(2).expect("a take")),
            "a prompt for every step"
        );
    }

    #[test]
    fn the_card_shows_the_prompts_of_the_take_on_show() {
        let mut job = a_still_of_two_forms();
        job.others.push(told_in_image());
        job.chosen = None;
        let shown = card(&job);
        assert_eq!(shown["take"], 1, "the one made");
        assert_eq!(shown["prompt"], "Make the cat in <Picture 1> white.");
        job.take_mut(1).expect("a take").phase = Phase::Failed;
        job.take_mut(2).expect("a take").phase = Phase::Done;
        job.chosen = Some(2);
        let shown = card(&job);
        assert_eq!(shown["take"], 2);
        assert_eq!(
            shown["prompt"],
            "Make the cat white. Keep the rest unchanged."
        );
        assert!(shown.get("gist").is_none());
        // every take of a still says the prompt it is sent, in the tags of its model
        assert_eq!(
            shown["takes"][0]["prompt"],
            "Make the cat in <Picture 1> white."
        );
        assert_eq!(
            shown["takes"][1]["prompt"],
            "Make the cat white. Keep the rest unchanged."
        );
    }

    #[test]
    fn prompts_written_in_another_form_are_written_down_and_read_back_as_they_were() {
        let mut job = a_still_of_two_forms();
        job.others.push(told_in_image());
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(
            kept["others"],
            serde_json::json!([{
                "tags": "image",
                "prompts": ["Make the cat white. Keep the rest unchanged."],
            }])
        );
        let read: Job = serde_json::from_value(kept.clone()).expect("readable");
        assert_eq!(read.others, job.others);
        assert_eq!(serde_json::to_value(&read).expect("a job is JSON"), kept);
        // Legacy records on disk carrying gist/gists still deserialize cleanly
        let mut legacy = kept.clone();
        legacy["gist"] = serde_json::json!("猫を白くします。");
        legacy["others"][0]["gists"] = serde_json::json!(["猫を白くします（Q）。"]);
        let from_legacy: Job = serde_json::from_value(legacy).expect("legacy gist ignored");
        assert_eq!(from_legacy.others, job.others);
        let none = serde_json::to_value(a_still_of_two_forms()).expect("a job is JSON");
        assert!(none.get("others").is_none(), "nothing written without them");
    }

    #[test]
    fn a_still_is_written_down_with_its_kind_and_the_image_model_it_is_made_with() {
        let mut job = sample("a", Phase::Queued);
        job.kind = Kind::Still;
        job.image_model = Some(image_choice());
        job.pictures.base = Some(Picture {
            file: "base.png".into(),
            width: 864,
            height: 480,
            name: None,
            asset: None,
        });
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(kept["kind"], "still");
        assert_eq!(kept["model"], serde_json::Value::Null, "no video model");
        assert_eq!(kept["image_model"]["name"], "画像 B");
        assert_eq!(kept["image_model"]["family"], "p-h3-image");
        assert_eq!(
            kept["image_model"]["sigmas"],
            serde_json::json!([1.0, 0.5, 0.0])
        );
        assert_eq!(kept["pictures"]["base"]["file"], "base.png");
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert_eq!(read, job);
        assert_eq!(job.kept(1), KEPT_STILL);
        assert_eq!(job.kept(2), "still-2.png");
        assert_eq!(
            serde_json::to_value(sample("b", Phase::Queued)).expect("JSON")["kind"],
            "video"
        );
    }

    #[test]
    fn the_picture_a_still_changes_comes_before_its_reference_pictures() {
        let picture = |file: &str| Picture {
            file: file.into(),
            width: 1,
            height: 1,
            name: None,
            asset: None,
        };
        let pictures = Pictures {
            base: Some(picture("base.png")),
            refs: vec![picture("ref1.jpg")],
            ..Pictures::default()
        };
        let slots: Vec<Slot> = pictures.all().iter().map(|(slot, _)| *slot).collect();
        assert_eq!(slots, [Slot::Base, Slot::Reference(1)]);
        assert_eq!(Slot::Base.file("webp"), "base.webp");
        assert_eq!(Slot::Base.name(), "base");
        assert!(pictures.has("base.png") && pictures.has("base.thumb.jpg"));
    }

    #[test]
    fn a_still_is_kept_with_its_job_like_a_video() {
        assert!(is_kept_output(KEPT_STILL));
        assert!(!is_kept_output("video/desk/j1_00001_.png"));
        assert!(!is_kept_output("jobs/still.png"));
        assert!(saved_for("j1", "j1_00001_.png"));
    }

    #[test]
    fn a_kinds_name_is_read() {
        assert_eq!(Kind::parse("video"), Some(Kind::Video));
        assert_eq!(Kind::parse("still"), Some(Kind::Still));
        assert_eq!(Kind::parse("picture"), None);
    }

    #[test]
    fn a_job_is_unfinished_while_one_of_its_takes_is() {
        assert!(!with_takes("a", 1, &[Phase::Done, Phase::Failed, Phase::Cancelled]).unfinished());
        for phase in [
            Phase::Queued,
            Phase::Writing,
            Phase::Waiting,
            Phase::Generating,
        ] {
            assert!(
                with_takes("a", 1, &[Phase::Done, phase]).unfinished(),
                "{phase:?}"
            );
        }
        assert_eq!(
            phase_of(&with_takes("a", 1, &[Phase::Done]), 1),
            Phase::Done
        );
    }

    fn video_choice(name: &str, unet: &str, volume_db: i32) -> Choice {
        Choice {
            name: name.into(),
            unet: unet.into(),
            steps: 8,
            sampler: "euler".into(),
            scheduler: "simple".into(),
            volume_db,
        }
    }

    #[test]
    fn a_take_is_made_with_the_models_it_was_added_with_or_else_with_its_jobs() {
        let mut job = with_takes("a", 100, &[Phase::Done, Phase::Queued]);
        job.model = Some(video_choice("本体 A", "model-a.safetensors", 0));
        let b = video_choice("本体 B", "model-b.safetensors", -6);
        job.take_mut(2).expect("a take").model = Some(b.clone());
        let first = job.take(1).expect("a take");
        assert_eq!(
            job.made_with(first),
            (job.model.as_ref(), None),
            "the job's"
        );
        let second = job.take(2).expect("a take");
        assert_eq!(job.made_with(second), (Some(&b), None), "its own");

        let mut still = with_takes("b", 100, &[Phase::Done, Phase::Done]);
        still.kind = Kind::Still;
        still.image_model = Some(image_choice());
        let mut q = image_choice();
        q.name = "画像 Q".into();
        q.family = crate::config::Family::QwenImage21;
        still.take_mut(2).expect("a take").image_model = Some(q.clone());
        let first = still.take(1).expect("a take");
        assert_eq!(still.made_with(first), (None, still.image_model.as_ref()));
        let second = still.take(2).expect("a take");
        assert_eq!(still.made_with(second), (None, Some(&q)));

        // a job from before there was a choice: neither, as before
        let old = sample("c", Phase::Done);
        assert_eq!(old.made_with(&old.takes[0]), (None, None));
    }

    #[test]
    fn takes_added_at_once_go_last_in_their_order_with_their_models_and_seeds_of_their_own() {
        let mut job = with_takes("a", 100, &[Phase::Done]);
        job.model = Some(video_choice("本体 A", "model-a.safetensors", 0));
        let b = video_choice("本体 B", "model-b.safetensors", -6);
        let c = video_choice("本体 C", "model-c.safetensors", 0);
        // fresh seeds that come up taken: 7 is take 1's, and 9 comes twice
        let mut fresh = [7, 9, 9].into_iter();
        let added = job.add_takes(
            vec![
                (None, None),
                (Some(b.clone()), None),
                (Some(c.clone()), None),
            ],
            None,
            || fresh.next().expect("a seed"),
            500,
            60,
        );
        assert_eq!(added, [2, 3, 4]);
        assert_eq!(job.last_take, 4);
        let models: Vec<Option<&str>> = (job.takes.iter())
            .map(|take| take.model.as_ref().map(|m| m.name.as_str()))
            .collect();
        assert_eq!(models, [None, None, Some("本体 B"), Some("本体 C")]);
        assert_eq!(job.seeds(), [7, 8, 9, 10], "none taken twice");
        for take in &job.takes[1..] {
            assert_eq!(
                (take.phase, take.asked_micros, take.phase_since_unix),
                (Phase::Queued, 500, 60)
            );
        }

        // a seed that is given goes to each of them, taken or not
        let added = job.add_takes(
            vec![(Some(b), None), (Some(c), None)],
            Some(7),
            || unreachable!("no fresh seed"),
            600,
            70,
        );
        assert_eq!(added, [5, 6]);
        assert_eq!(&job.seeds()[4..], [7, 7]);
    }

    /// A job.json as v0.1.43 wrote it: takes without models of their own, the job's video
    /// model with the volume it is made at.
    fn before_takes_had_models() -> serde_json::Value {
        serde_json::json!({
            "id": "20261127-091500-1aaa", "created_unix": 1_795_000_000_u64,
            "created_micros": 1_795_000_000_123_456_u64, "instruction": "猫が振り向く",
            "raw": false, "seconds": 5, "shape": "wide",
            "pictures": {"first": {"file": "first.png", "width": 64, "height": 36,
                                   "name": "猫.png"},
                         "last": null, "base": null, "refs": []},
            "prompt": "A cat turns around.", "wording": "written",
            "label": "default", "place": 2,
            "model": {"name": "本体 B", "unet": "model-b.safetensors", "steps": 20,
                      "sampler": "lcm", "scheduler": "beta", "volume_db": -6},
            "kind": "video", "image_model": null,
            "takes": [
                {"n": 1, "asked_micros": 1_795_000_000_123_456_u64, "seed": 3,
                 "phase": "done", "phase_since_unix": 1_795_000_090_u64, "waiting_for": [],
                 "failure": null, "video": "video/desk/20261127-091500-1aaa_00001_.mp4",
                 "took": {"writing": 9.5, "waiting": 1.0, "swapping": 2.5, "generating": 30.0},
                 "prompt_id": "5b0c1f0e-2f7c-4a43-9f0e-7d1a2b3c4d5e", "sends": 1},
                {"n": 3, "asked_micros": 1_795_000_100_000_000_u64, "seed": 9_007_199_254_740_993_u64,
                 "phase": "generating", "phase_since_unix": 1_795_000_120_u64,
                 "waiting_for": [], "failure": null, "video": null,
                 "took": {"writing": null, "waiting": 0.5, "swapping": null, "generating": null},
                 "prompt_id": "6c1d2f0e-2f7c-4a43-9f0e-7d1a2b3c4d5e", "sends": 1,
                 "stopping": true, "discard": true}
            ],
            "chosen": 1, "last_take": 3
        })
    }

    #[test]
    fn a_record_from_before_takes_had_models_is_made_with_its_jobs_and_written_as_it_was() {
        let kept = before_takes_had_models();
        let job: Job = serde_json::from_value(kept.clone()).expect("readable");
        for take in &job.takes {
            assert_eq!((&take.model, &take.image_model), (&None, &None));
            let (model, image) = job.made_with(take);
            assert_eq!(
                model.map(|m| (m.name.as_str(), m.volume_db)),
                Some(("本体 B", -6))
            );
            assert_eq!(image, None);
        }
        let again = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(again, kept, "written as it was");

        // a still, of the third family, and its takes
        let mut still = kept;
        still["kind"] = "still".into();
        still["model"] = serde_json::Value::Null;
        still["seconds"] = 0.into();
        still["image_model"] = serde_json::json!({
            "name": "画像 Q", "family": "qwen-image-2.1", "unet": "image-q.safetensors",
            "text_encoder": "image-q-te.safetensors", "vae": "image-q-vae.safetensors",
            "sampler": "euler", "steps": null, "scheduler": null, "sigmas": [1.0, 0.5, 0.0],
            "megapixels": 2.0, "pixel_head": "head.safetensors",
            "loras": [{"file": "fast.safetensors", "strength": 1.0}]
        });
        let job: Job = serde_json::from_value(still.clone()).expect("readable");
        let (_, image) = job.made_with(&job.takes[1]);
        assert_eq!(image.map(|m| m.name.as_str()), Some("画像 Q"));
        let again = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(again, still, "written as it was");
    }

    #[test]
    fn a_take_added_with_a_model_writes_it_down_beside_the_jobs_and_is_read_back_as_it_was() {
        let mut job: Job = serde_json::from_value(before_takes_had_models()).expect("readable");
        let b = video_choice("本体 A", "model-a.safetensors", 3);
        job.add_takes(
            vec![(Some(b), None)],
            Some(5),
            || 0,
            1_795_000_200_000_000,
            200,
        );
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(
            kept["takes"][2]["model"],
            serde_json::json!({
                "name": "本体 A", "unet": "model-a.safetensors", "steps": 8,
                "sampler": "euler", "scheduler": "simple", "volume_db": 3
            }),
            "with the volume it is made at"
        );
        assert!(kept["takes"][2].get("image_model").is_none(), "{kept}");
        for n in [0, 1] {
            assert_eq!(
                kept["takes"][n],
                before_takes_had_models()["takes"][n],
                "the others as they were"
            );
        }
        assert_eq!(
            kept["model"],
            before_takes_had_models()["model"],
            "the job's too"
        );
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert_eq!(read, job);
    }

    #[test]
    fn the_api_shows_each_take_with_its_models_and_the_job_with_those_of_the_take_it_shows() {
        let mut job = with_takes("a", 100, &[Phase::Done, Phase::Done, Phase::Queued]);
        let a = video_choice("本体 A", "model-a.safetensors", 0);
        let b = video_choice("本体 B", "model-b.safetensors", -6);
        job.model = Some(a.clone());
        job.take_mut(2).expect("a take").model = Some(b.clone());
        let a = serde_json::to_value(&a).expect("JSON");
        let b = serde_json::to_value(&b).expect("JSON");
        let shown = card(&job);
        let models: Vec<&serde_json::Value> = (shown["takes"].as_array().expect("takes").iter())
            .map(|take| &take["model"])
            .collect();
        assert_eq!(models, [&a, &b, &a], "the job's where a take has none");
        for take in shown["takes"].as_array().expect("takes") {
            assert_eq!(take["image_model"], serde_json::Value::Null, "{take}");
        }
        assert_eq!(shown["take"], 1);
        assert_eq!(shown["model"], a, "that of the take it shows");
        job.choose(Some(2)).expect("made");
        let shown = card(&job);
        assert_eq!(shown["take"], 2);
        assert_eq!(shown["model"], b);
        assert_eq!(shown["image_model"], serde_json::Value::Null);
        assert_eq!(
            serde_json::to_value(&job).expect("JSON")["model"],
            a,
            "the record keeps the job's"
        );

        let mut still = with_takes("b", 100, &[Phase::Done, Phase::Done]);
        still.kind = Kind::Still;
        still.image_model = Some(image_choice());
        let shown = card(&still);
        assert_eq!(shown["image_model"]["name"], "画像 B");
        assert_eq!(shown["takes"][1]["image_model"]["name"], "画像 B");
        assert_eq!(shown["takes"][1]["model"], serde_json::Value::Null);
    }

    /// A still of three steps as this version writes it: the first step is the job's own
    /// words, picture and prompt, the steps after it lie under `steps`, and each take keeps
    /// the pictures its steps before the last made.
    fn of_three_steps() -> serde_json::Value {
        let mut still = a_still_of_v0_1_47();
        still["steps"] = serde_json::json!([
            {"instruction": "帽子をかぶせる",
             "refs": [{"file": "step2-ref1.png", "width": 80, "height": 40, "name": "帽子.png"}],
             "prompt": "Put the hat of <Picture 2> on the cat in <Picture 1>."},
            {"instruction": "背景を海にする", "refs": [], "prompt": null}
        ]);
        still["takes"][0]["midway"] = serde_json::json!([
            "video/desk/20261127-091500-1aaa_step1_00001_.png",
            "video/desk/20261127-091500-1aaa_step2_00001_.png"
        ]);
        still
    }

    /// A job.json of a still as v0.1.47 wrote it: one step, takes with models of their own.
    fn a_still_of_v0_1_47() -> serde_json::Value {
        let mut still = before_takes_had_models();
        still["kind"] = "still".into();
        still["model"] = serde_json::Value::Null;
        still["seconds"] = 0.into();
        still["pictures"] = serde_json::json!({
            "first": null, "last": null,
            "base": {"file": "base.png", "width": 864, "height": 480, "name": "猫.png"},
            "refs": [{"file": "ref1.png", "width": 80, "height": 40, "asset": "0123456789abcdef"}]
        });
        still["image_model"] = serde_json::to_value(image_choice()).expect("JSON");
        still["takes"][0]["video"] = "video/desk/20261127-091500-1aaa_00001_.png".into();
        still["takes"][1]["image_model"] = serde_json::to_value(image_choice()).expect("JSON");
        still
    }

    #[test]
    fn a_still_of_one_step_of_the_last_version_is_read_and_written_as_it_was() {
        let kept = a_still_of_v0_1_47();
        let job: Job = serde_json::from_value(kept.clone()).expect("readable");
        assert!(job.steps.is_empty());
        assert!(job.takes.iter().all(|take| take.midway.is_empty()));
        assert_eq!(
            serde_json::to_value(&job).expect("a job is JSON"),
            kept,
            "written as it was: no step and no picture on the way are written for one step"
        );
    }

    #[test]
    fn a_still_of_steps_is_written_down_with_them_and_read_back_as_it_was() {
        let kept = of_three_steps();
        let job: Job = serde_json::from_value(kept.clone()).expect("readable");
        assert_eq!(job.steps.len(), 2);
        assert_eq!(job.steps[0].instruction, "帽子をかぶせる");
        assert_eq!(job.steps[0].refs[0].file, "step2-ref1.png");
        assert_eq!(job.steps[1].prompt, None, "not written yet");
        assert_eq!(job.takes[0].midway.len(), 2);
        assert!(job.takes[1].midway.is_empty());
        assert_eq!(serde_json::to_value(&job).expect("a job is JSON"), kept);
    }

    #[test]
    fn a_still_of_steps_is_ready_once_every_step_has_its_prompt() {
        let mut job: Job = serde_json::from_value(of_three_steps()).expect("readable");
        job.takes[1].phase = Phase::Queued;
        assert_eq!(job.ready(), None, "the third step has no prompt yet");
        assert!(job.unworded());
        job.steps[1].prompt = Some("Make the background the sea.".into());
        assert_eq!(job.ready(), Some("A cat turns around."));
        assert_eq!(
            job.prompts(),
            [
                "A cat turns around.",
                "Put the hat of <Picture 2> on the cat in <Picture 1>.",
                "Make the background the sea.",
            ]
        );
        assert!(!job.unworded());
        let one = sample("a", Phase::Queued);
        assert!(one.prompts().is_empty(), "no prompt yet");
    }

    #[test]
    fn the_pictures_of_the_steps_follow_those_of_the_job_and_are_served_with_them() {
        let job: Job = serde_json::from_value(of_three_steps()).expect("readable");
        let slots: Vec<Slot> = job.every_picture().iter().map(|(slot, _)| *slot).collect();
        assert_eq!(
            slots,
            [Slot::Base, Slot::Reference(1), Slot::StepReference(2, 1)]
        );
        assert_eq!(Slot::StepReference(2, 1).file("png"), "step2-ref1.png");
        assert_eq!(Slot::StepReference(3, 4).name(), "step3-ref4");
        for file in [
            "base.png",
            "ref1.png",
            "step2-ref1.png",
            "step2-ref1.thumb.jpg",
        ] {
            assert!(job.has(file), "{file}");
        }
        assert!(!job.has("step3-ref1.png"));
        let refs: Vec<&str> = job.refs().map(|kept| kept.file.as_str()).collect();
        assert_eq!(
            refs,
            ["ref1.png", "step2-ref1.png"],
            "every reference picture"
        );
    }

    #[test]
    fn steps_of_one_model_are_one_part_and_another_model_begins_the_next() {
        let part = |from, to| Part { from, to };
        assert_eq!(parts(&["A"]), [part(1, 1)], "one step");
        assert_eq!(parts(&["A", "A", "A"]), [part(1, 3)], "all of one model");
        assert_eq!(parts(&["A", "A", "B"]), [part(1, 2), part(3, 3)]);
        assert_eq!(
            parts(&["A", "B", "A", "B"]),
            [part(1, 1), part(2, 2), part(3, 3), part(4, 4)],
            "turn and turn about"
        );
        assert!(parts::<&str>(&[]).is_empty());
    }

    /// A still of three steps made from templates: each step has its model, the third
    /// another one than the first two.
    fn of_templates() -> serde_json::Value {
        let mut still = of_three_steps();
        still["wording"] = "given".into();
        still["templates"] = serde_json::json!(["t1", "t2", "t3"]);
        still["steps"][0]["model"] = serde_json::to_value(image_choice()).expect("JSON");
        still["steps"][1]["model"] = serde_json::to_value(qwen_choice()).expect("JSON");
        still["steps"][1]["prompt"] = "Make the sky of <image1> blue.".into();
        still
    }

    #[test]
    fn a_still_of_templates_is_written_down_with_the_model_of_each_step_and_read_back_as_it_was() {
        let kept = of_templates();
        let job: Job = serde_json::from_value(kept.clone()).expect("readable");
        assert!(job.templated());
        let models = |n: u32| -> Vec<String> {
            let take = job.take(n).expect("a take");
            job.step_models(Some(take))
                .iter()
                .map(|model| model.expect("a model").name.clone())
                .collect()
        };
        assert_eq!(models(1), ["画像 B", "画像 B", "画像 Q"]);
        assert_eq!(job.parts(job.take(1).expect("a take")).len(), 2);
        assert_eq!(serde_json::to_value(&job).expect("a job is JSON"), kept);

        // a still of steps from before has the model of its take in every step, in one part
        let before: Job = serde_json::from_value(of_three_steps()).expect("readable");
        assert!(!before.templated());
        let take = before.take(3).expect("a take");
        assert_eq!(before.step_models(Some(take)).len(), 3);
        assert_eq!(before.parts(take), [Part { from: 1, to: 3 }]);
        let written = serde_json::to_value(&before).expect("JSON");
        assert!(written.get("templates").is_none(), "{written}");
        assert!(written["steps"][0].get("model").is_none(), "{written}");
    }

    #[test]
    fn the_pictures_on_the_way_are_saved_and_kept_apart_from_the_still_of_a_take() {
        assert_eq!(midway_prefix("j1", 2), ".video-desk/j1_step2");
        assert_eq!(midway_prefix("j1-t3", 1), ".video-desk/j1-t3_step1");
        for dir in SAVED_IN {
            let file = format!("{dir}/j1_step2_00001_.png");
            assert_eq!(midway_step("j1", &file), Some(2), "{file}");
        }
        for file in [
            ".video-desk/x/j1_step1_00001_.png",
            ".video-desk/j1_00001_.png",
            ".video-desk/j1-t2_step1_00001_.png",
            ".video-desk/j10_step1_00001_.png",
            ".video-desk/j1_step0_00001_.png",
            ".video-desk/j1_stepx_00001_.png",
            "video-desk/x/j1_step1_00001_.png",
            "video-desk/j1_00001_.png",
            "j1_step1_00001_.png",
        ] {
            assert_eq!(midway_step("j1", file), None, "{file}");
        }
        // they go with the take, and are no still of it
        assert!(saved_for("j1", "j1_step1_00001_.png"));
        assert!(made_for("j1", "j1_00001_.png"));
        assert!(!made_for("j1", "j1_step1_00001_.png"));
        assert!(!made_for("j1", "j10_00001_.png"));
        // taken in with the job, numbered as the still is
        assert_eq!(kept_midway(1, 1), "still-step1.png");
        assert_eq!(kept_midway(3, 2), "still-3-step2.png");
        for name in ["still-step1.png", "still-3-step2.png"] {
            assert!(is_kept_output(name), "{name}");
        }
        for name in [
            "still-1-step1.png",
            "still-step0.png",
            "still-2-step.png",
            "video-step1.mp4",
        ] {
            assert!(!is_kept_output(name), "{name}");
        }
    }

    #[test]
    fn milestone_and_take_options_omit_defaults_and_keep_backward_compatibility() {
        let job = sample("j1", Phase::Done);
        let json = serde_json::to_value(&job).expect("json");
        assert!(json.get("milestone").is_none(), "false omitted");
        assert!(json["takes"][0].get("sample_steps").is_none());
        assert!(json["takes"][0].get("megapixels").is_none());
        assert!(json["takes"][0].get("ref_image_size").is_none());
        assert!(json["takes"][0].get("upscaled_from").is_none());
        let read: Job = serde_json::from_value(json).expect("old record");
        assert!(!read.milestone);
        assert_eq!(read.takes[0].sample_steps, None);
        assert_eq!(read.takes[0].megapixels, None);
        assert_eq!(read.takes[0].ref_image_size, RefImageSize::Match);
        assert_eq!(read.takes[0].upscaled_from, None);

        let mut maxed = read;
        maxed.takes[0].ref_image_size = RefImageSize::Max;
        let maxed_json = serde_json::to_value(&maxed).expect("json");
        assert_eq!(maxed_json["takes"][0]["ref_image_size"], "max");
        let maxed_read: Job = serde_json::from_value(maxed_json).expect("max record");
        assert_eq!(maxed_read.takes[0].ref_image_size, RefImageSize::Max);

        let mut upscale_job = sample("j2", Phase::Queued);
        upscale_job.prompt = None;
        upscale_job.takes[0].upscaled_from = Some(1);
        assert!(
            upscale_job.ready_for(&upscale_job.takes[0]),
            "upscale takes do not wait for an LLM prompt"
        );

        let mut cutout_job = sample("j3", Phase::Queued);
        cutout_job.kind = Kind::Still;
        cutout_job.prompt = None;
        cutout_job.takes[0].cutout_from = Some(1);
        assert!(cutout_job.ready_for(&cutout_job.takes[0]));
        assert!(cutout_job.takes[0].is_cutout());
        assert!(cutout_job.takes[0].is_post_pass());
        assert!(cutout_job.takes[0].is_finish());
        assert!(Lane::Upscale.accepts(&cutout_job.takes[0]));
        assert!(!Lane::Generate.accepts(&cutout_job.takes[0]));
        assert_eq!(
            cutout_job.parts(&cutout_job.takes[0]),
            vec![Part { from: 1, to: 1 }]
        );
        let cutout_json = serde_json::to_value(&cutout_job).expect("json");
        assert_eq!(cutout_json["takes"][0]["cutout_from"], 1);
        let cutout_read: Job = serde_json::from_value(cutout_json).expect("roundtrip");
        assert_eq!(cutout_read.takes[0].cutout_from, Some(1));
    }

    #[test]
    fn archive_source_and_two_stage_upscale_preserve_defaults_and_split_parts() {
        let job = sample("j1", Phase::Done);
        let json = serde_json::to_value(&job).expect("json");
        assert!(json.get("archived").is_none());
        assert!(json.get("source").is_none());
        assert!(json["takes"][0].get("upscale").is_none());
        assert!(json["takes"][0].get("upscale_megapixels").is_none());
        assert!(json["takes"][0].get("upscaling").is_none());
        let read: Job = serde_json::from_value(json).expect("old record");
        assert!(!read.archived);
        assert_eq!(read.source, None);
        assert!(!read.takes[0].upscale);
        assert_eq!(read.takes[0].upscale_megapixels, None);
        assert!(!read.takes[0].upscaling);

        let mut two_stage = sample("j3", Phase::Queued);
        two_stage.takes[0].megapixels = Some(0.2);
        two_stage.takes[0].upscale_megapixels = Some(1.0);
        assert!(two_stage.takes[0].two_stage_upscale());
        assert!(two_stage.takes[0].uses_upscale());
        assert_eq!(
            two_stage.parts(&two_stage.takes[0]),
            vec![Part { from: 1, to: 1 }, Part { from: 2, to: 2 }]
        );
        // Entering a finished phase clears `upscaling`.
        two_stage.takes[0].upscaling = true;
        two_stage.takes[0].enter(Phase::Done, 200);
        assert!(!two_stage.takes[0].upscaling);

        // Two-stage 2x refine (`upscale: true`) splits into 2 parts, exposes `upscale` on
        // `card()`, and preserves `upscale` across retake.
        let mut chained = sample("j4", Phase::Queued);
        chained.takes[0].upscale = true;
        chained.takes[0].upscale_preset = Some("SeedVR2 7B (FP16 / lab)".into());
        assert!(chained.takes[0].two_stage_upscale());
        assert!(chained.takes[0].uses_upscale());
        assert_eq!(
            chained.parts(&chained.takes[0]),
            vec![Part { from: 1, to: 1 }, Part { from: 2, to: 2 }]
        );
        let shown = card(&chained);
        assert_eq!(shown["upscale"], serde_json::json!(true));
        assert_eq!(
            shown["upscale_preset"],
            serde_json::json!("SeedVR2 7B (FP16 / lab)")
        );
        chained.takes[0].upscaling = true;
        chained.takes[0].fail(Stage::Comfyui, "boom", 250);
        assert!(!chained.takes[0].upscaling);
        chained.retake(1, 300, 301).expect("retake chained");
        assert!(chained.takes[0].upscale);
        assert_eq!(
            chained.takes[0].upscale_preset.as_deref(),
            Some("SeedVR2 7B (FP16 / lab)")
        );
        assert!(chained.takes[0].two_stage_upscale());

        // Source provenance round-trips cleanly.
        let mut kf = sample("kf1", Phase::Done);
        kf.kind = Kind::Still;
        kf.archived = true;
        kf.source = Some(FrameSource {
            job_id: "j3".into(),
            take: 2,
            time_secs: Some(1.25),
        });
        let back: Job =
            serde_json::from_value(serde_json::to_value(&kf).expect("json")).expect("round-trip");
        assert!(back.archived);
        assert_eq!(back.source, kf.source);
    }

    #[test]
    fn cut_and_rough_video_role_follows_job_role_not_take_megapixels() {
        let mut rough = sample("r1", Phase::Done);
        assert!(rough.is_rough_video(), "plain video starts as rough");
        assert!(!rough.is_cut(), "plain video is not a cut");
        assert!(card(&rough).get("cut").is_none(), "false cut is omitted");

        // Explicit cut flag, bridging `between`, `milestone`, or `last` picture makes it a cut
        rough.cut = true;
        assert!(rough.is_cut(), "cut flag marks production cut");
        assert!(!rough.is_rough_video(), "cut is not rough");
        assert_eq!(card(&rough)["cut"], serde_json::json!(true));
        let back: Job =
            serde_json::from_value(serde_json::to_value(&rough).expect("json")).expect("round");
        assert!(back.cut, "cut round-trips through JSON");

        let mut bridging = sample("b1", Phase::Done);
        bridging.between = Some(["kf1".into(), "kf2".into()]);
        assert!(bridging.is_cut(), "bridging video is a cut");

        let mut promoted = sample("p1", Phase::Done);
        promoted.milestone = true;
        assert!(promoted.is_cut(), "milestone video is a cut");

        let mut paired = sample("l1", Phase::Done);
        paired.pictures.last = Some(Picture {
            file: "last.png".into(),
            name: Some("end.png".into()),
            width: 864,
            height: 480,
            asset: None,
        });
        assert!(paired.is_cut(), "video with last picture is a cut");

        let mut still = sample("s1", Phase::Done);
        still.kind = Kind::Still;
        still.milestone = true;
        assert!(!still.is_cut(), "stills are neither cut nor rough video");
        assert!(!still.is_rough_video(), "stills are not rough videos");
    }

    #[test]
    fn lanes_separate_generation_from_pure_upscale_without_head_of_line_blocking() {
        let mut gen_job = sample("g1", Phase::Queued);
        gen_job.prompt = Some("scene one".into());
        gen_job.takes[0].asked_micros = 100;
        let mut gen_job2 = sample("g2", Phase::Queued);
        gen_job2.prompt = Some("scene two".into());
        gen_job2.takes[0].asked_micros = 200;

        let mut up_job = sample("u1", Phase::Done);
        let mut up_take = up_job.takes[0].clone();
        up_take.n = 2;
        up_take.phase = Phase::Queued;
        up_take.asked_micros = 300;
        up_take.upscaled_from = Some(1);
        up_job.takes.push(up_take);

        let jobs = [gen_job, gen_job2, up_job];

        let (gj, gt) = next_in(&jobs, false, Lane::Generate, &[]).expect("generate lane");
        assert_eq!(
            (gj.id.as_str(), gt.n),
            ("g1", 1),
            "earliest generation take"
        );

        let (uj, ut) = next_in(&jobs, false, Lane::Upscale, &[]).expect("upscale lane");
        assert_eq!(
            (uj.id.as_str(), ut.n),
            ("u1", 2),
            "upscale lane bypasses queued generation takes"
        );

        let skip = vec![("g1".to_owned(), 1)];
        let (gj2, gt2) = next_in(&jobs, false, Lane::Generate, &skip).expect("skip active");
        assert_eq!((gj2.id.as_str(), gt2.n), ("g2", 1), "skips active take");
        assert!(
            next_in(&jobs, false, Lane::Upscale, &[("u1".to_owned(), 2)]).is_none(),
            "skips active upscale take"
        );
    }

    #[test]
    fn queue_priority_puts_finishes_above_still_repair_above_rough_gacha_above_cut_gacha() {
        let mut cut_gacha = sample("cut-gacha", Phase::Queued);
        cut_gacha.cut = true;
        cut_gacha.prompt = Some("cut gacha".into());
        cut_gacha.takes[0].asked_micros = 100;

        let mut rough_gacha = sample("rough-gacha", Phase::Queued);
        rough_gacha.prompt = Some("rough gacha".into());
        rough_gacha.takes[0].asked_micros = 200;

        let mut full_step_gacha = sample("rough-8step-gacha", Phase::Queued);
        full_step_gacha.prompt = Some("voice gacha".into());
        full_step_gacha.takes[0].asked_micros = 250;

        let mut still_t2i = sample("still-t2i", Phase::Queued);
        still_t2i.kind = Kind::Still;
        still_t2i.prompt = Some("still t2i".into());
        still_t2i.takes[0].asked_micros = 300;

        let mut still_repair = sample("still-repair", Phase::Queued);
        still_repair.kind = Kind::Still;
        still_repair.pictures.base = Some(Picture {
            file: "base.png".into(),
            width: 864,
            height: 480,
            name: None,
            asset: None,
        });
        still_repair.prompt = Some("still repair".into());
        still_repair.takes[0].asked_micros = 400;

        let mut cut_upscale = sample("cut-upscale", Phase::Done);
        cut_upscale.cut = true;
        cut_upscale.prompt = Some("cut up".into());
        let mut up_take = cut_upscale.takes[0].clone();
        up_take.n = 2;
        up_take.phase = Phase::Queued;
        up_take.asked_micros = 450;
        up_take.upscaled_from = Some(1);
        cut_upscale.takes.push(up_take);

        let mut rough_refine = sample("rough-refine-8step", Phase::Done);
        rough_refine.prompt = Some("rough refine".into());
        let mut ref_take = rough_refine.takes[0].clone();
        ref_take.n = 2;
        ref_take.phase = Phase::Queued;
        ref_take.asked_micros = 500;
        ref_take.refined_from = Some(1);
        rough_refine.takes.push(ref_take);

        let mut cut_refine = sample("cut-refine-2stage", Phase::Done);
        cut_refine.cut = true;
        cut_refine.prompt = Some("cut refine".into());
        let mut cut_ref_take = cut_refine.takes[0].clone();
        cut_ref_take.n = 2;
        cut_ref_take.phase = Phase::Queued;
        cut_ref_take.asked_micros = 550;
        cut_ref_take.refined_from = Some(1);
        cut_ref_take.upscale = true;
        cut_refine.takes.push(cut_ref_take);

        let mut jobs = [
            cut_gacha,
            rough_gacha,
            full_step_gacha,
            still_t2i,
            still_repair,
            cut_upscale,
            rough_refine,
            cut_refine,
        ];

        let mut order = Vec::new();
        while let Some((job, take)) = next(&jobs, false) {
            let id = job.id.clone();
            let n = take.n;
            order.push((id.clone(), n));
            jobs.iter_mut()
                .find(|j| j.id == id)
                .unwrap()
                .take_mut(n)
                .unwrap()
                .phase = Phase::Done;
        }

        assert_eq!(
            order,
            vec![
                ("cut-upscale".into(), 2),
                ("rough-refine-8step".into(), 2),
                ("cut-refine-2stage".into(), 2),
                ("still-repair".into(), 1),
                ("still-t2i".into(), 1),
                ("rough-gacha".into(), 1),
                ("rough-8step-gacha".into(), 1),
                ("cut-gacha".into(), 1),
            ],
            "rough & cut finishes share top priority (FIFO), followed by still repair, still t2i, rough gacha, and cut gacha"
        );
    }

    #[test]
    fn to_word_prioritizes_still_repair_over_rough_and_cut_video_gachas() {
        let mut cut_gacha = sample("cut-gacha", Phase::Queued);
        cut_gacha.cut = true;
        cut_gacha.takes[0].asked_micros = 100;

        let mut rough_gacha = sample("rough-gacha", Phase::Queued);
        rough_gacha.takes[0].asked_micros = 200;

        let mut still_t2i = sample("still-t2i", Phase::Queued);
        still_t2i.kind = Kind::Still;
        still_t2i.takes[0].asked_micros = 300;

        let mut still_repair = sample("still-repair", Phase::Queued);
        still_repair.kind = Kind::Still;
        still_repair.pictures.base = Some(Picture {
            file: "base.png".into(),
            width: 864,
            height: 480,
            name: None,
            asset: None,
        });
        still_repair.takes[0].asked_micros = 400;

        let mut jobs = [cut_gacha, rough_gacha, still_t2i, still_repair];
        let mut order = Vec::new();
        while let Some(job) = to_word(&jobs) {
            let id = job.id.clone();
            order.push(id.clone());
            jobs.iter_mut().find(|j| j.id == id).unwrap().prompt = Some("written".into());
        }
        assert_eq!(
            order,
            vec![
                "still-repair".to_owned(),
                "still-t2i".to_owned(),
                "rough-gacha".to_owned(),
                "cut-gacha".to_owned(),
            ]
        );

        // An interrupted Writing take still resumes ahead of higher-priority Queued jobs.
        let mut writing_cut = sample("writing-cut", Phase::Writing);
        writing_cut.cut = true;
        writing_cut.takes[0].asked_micros = 50;
        let mut waiting_still = sample("waiting-still", Phase::Queued);
        waiting_still.kind = Kind::Still;
        waiting_still.pictures.base = Some(Picture {
            file: "base.png".into(),
            width: 864,
            height: 480,
            name: None,
            asset: None,
        });
        waiting_still.takes[0].asked_micros = 500;
        assert_eq!(
            to_word(&[writing_cut, waiting_still]).map(|j| j.id.as_str()),
            Some("writing-cut")
        );
    }

    #[test]
    fn chained_video_parts_prompts_and_files_follow_clip_count_and_two_stage_upscale() {
        let mut job = sample("long1", Phase::Queued);
        job.seconds = 22;
        job.wording = Wording::Given;
        job.prompt = Some("Clip 1 prompt".into());
        job.clip_prompts = vec![
            "Clip 1 prompt".into(),
            "Clip 2 prompt".into(),
            "Clip 3 prompt".into(),
            "Clip 4 prompt".into(),
            "Clip 5 prompt".into(),
        ];
        assert_eq!(job.chain_clips(), 5);
        assert_eq!(job.ready(), Some("Clip 1 prompt"));
        assert!(!job.unworded());
        assert_eq!(job.prompts().len(), 5);
        assert_eq!(job.prompts()[4], "Clip 5 prompt");
        assert_eq!(
            job.parts(&job.takes[0]),
            vec![
                Part { from: 1, to: 1 },
                Part { from: 2, to: 2 },
                Part { from: 3, to: 3 },
                Part { from: 4, to: 4 },
                Part { from: 5, to: 5 },
            ]
        );
        let mut upscaled = job.takes[0].clone();
        upscaled.upscale = true;
        assert_eq!(job.parts(&upscaled).len(), 6);
        assert_eq!(job.parts(&upscaled)[5], Part { from: 6, to: 6 });

        let mut pure = job.takes[0].clone();
        pure.upscaled_from = Some(1);
        assert_eq!(job.parts(&pure), vec![Part { from: 1, to: 1 }]);

        let shown = card(&job);
        assert_eq!(shown["chain_clips"], 5);
        assert_eq!(shown["clip_prompts"].as_array().map(Vec::len), Some(5));

        assert_eq!(
            chain_clip_prefix("long1", 2),
            ".video-desk-clips/long1_step2"
        );
        assert_eq!(chain_latent_prefix("long1"), ".video-desk-latents/long1");
        assert!(owns(".video-desk-clips/long1_step2_00001_.mp4"));
        assert_eq!(
            midway_step("long1", ".video-desk-clips/long1_step2_00001_.mp4"),
            Some(2)
        );
        assert!(is_chain_latent(
            ".video-desk-latents/long1_00002.safetensors"
        ));
        assert!(!is_chain_latent(".video-desk-latents/../x.safetensors"));
        assert!(!owns(".video-desk-latents/long1_00002.safetensors"));
        assert!(is_kept_output(&kept_chain_clip(1, 3)));
        assert!(is_kept_output(&kept_chain_latent(2, 1)));
        assert!(is_kept_output(&kept_chain_joined(1)));
        assert!(!is_kept_output("chain-t0-c1.mp4"));
        assert!(!is_kept_output("chain-t1-c0.mp4"));
    }

    #[test]
    fn background_mode_parses_and_applies_idempotently_to_video_and_still_prompts() {
        assert_eq!(Background::parse(""), Some(Background::Scene));
        assert_eq!(Background::parse("scene"), Some(Background::Scene));
        assert_eq!(Background::parse("green"), Some(Background::Green));
        assert_eq!(Background::parse("WHITE"), Some(Background::White));
        assert_eq!(Background::parse("blue"), None);

        let video = "A girl waves.\n\nnon_diegetic_music: N/A";
        assert_eq!(Background::Scene.apply_video(video), video);
        let green = Background::Green.apply_video(video);
        assert!(green.contains("chroma-key bright green (#00FF00)"));
        assert!(green.ends_with("non_diegetic_music: N/A"));
        assert_eq!(Background::Green.apply_video(&green), green, "idempotent");

        let official = "integrated_multimodal_description: [Shot 1] A girl waves.\n\noverall_soundscape: Soft footsteps.\n\nnon_diegetic_music: N/A";
        let official_green = Background::Green.apply_video(official);
        assert!(
            official_green.contains("A girl waves. Keep the background a completely flat, solid uniform chroma-key bright green (#00FF00)"),
            "directive placed inside description before overall_soundscape:\n{official_green}"
        );
        assert!(
            official_green
                .ends_with("\n\noverall_soundscape: Soft footsteps.\n\nnon_diegetic_music: N/A"),
            "preserves official section order:\n{official_green}"
        );
        assert_eq!(
            Background::Green.apply_video(&official_green),
            official_green,
            "idempotent on official format"
        );

        let still = "Change the hat to red.";
        assert_eq!(Background::Scene.apply_still(still, true), still);
        let white_edit = Background::White.apply_still(still, true);
        assert!(
            white_edit.contains(
                "Replace the background with a completely flat, solid uniform pure white"
            )
        );
        assert_eq!(Background::White.apply_still(&white_edit, true), white_edit);
        let green_new = Background::Green.apply_still("A cat sits.", false);
        assert!(green_new.contains(
            "The background is a completely flat, solid uniform chroma-key bright green"
        ));
    }

    #[test]
    fn speech_target_frames_and_chain_clips_fit_auto_seconds_speech_audio() {
        let mut job = sample("j1", Phase::Queued);
        job.auto_seconds = true;
        job.speech = Some(Speech {
            file: "speech.wav".into(),
            name: Some("Aoi #1.wav".into()),
            text: Some("こんにちは".into()),
            character: Some("Aoi".into()),
            voice_id: Some(1),
            generation_id: Some(10),
            duration_secs: 3.72,
            start_secs: 0.0,
        });
        assert_eq!(job.speech_target_frames(), Some(90));
        assert_eq!(job.chain_clips(), 1);

        // Explicit seconds overrides auto frame fitting
        job.auto_seconds = false;
        assert_eq!(job.speech_target_frames(), None);

        // Long speech (> 8s) with auto_seconds triggers chaining
        job.auto_seconds = true;
        job.speech.as_mut().unwrap().duration_secs = 9.5;
        assert_eq!(job.speech_target_frames(), Some(228));
        assert_eq!(job.chain_clips(), 3);
    }
}
