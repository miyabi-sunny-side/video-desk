//! The desk: the jobs, the labels they are under, the local asset library, and the workers
//! that make videos and stills through ComfyUI and an OpenAI-compatible LLM.
mod catalog;
mod export;
mod holding;

pub use catalog::{NewCatalogVideo, RefVideoOrder};
pub use export::{At, Export, Step, Stopped, Unstarted};
pub use holding::Unheld;

use crate::{
    assets::{self, Asset, Library},
    check,
    comfy::{Comfy, Progress, Unsent, Work},
    config::{
        Choice, Config, ImageChoice, ResolvedUpscale, STILL_PICTURES, STILL_STEPS,
        StillBackgroundRemoval, StillUpscale,
    },
    depict,
    follow::{self, Next},
    job::{
        self, Failure, Job, Kind, Part, Phase, Picture, Pictures, Slot, Stage, Step as Stepped,
        Take, Which, Wording, Words,
    },
    join,
    label::{self, Label, Shelf},
    model::{self, Before, Held, Mark, Since},
    order, picture, refmod, rewrite,
    shot::{self, RefImageSize, Shape, Shot},
    still::{self, Still, Then},
    tags::Tags,
    upscale,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Notify;
use tracing::{info, warn};

/// How often ComfyUI is asked where a video stands.
const POLL: Duration = Duration::from_secs(1);

/// Prompts produced by the LLM, plus an optional auto-selected video duration.
type WordedOutput = (Vec<String>, Option<u32>);
/// Who a take waits for while prompts of others are in ComfyUI's queue.
const COMFYUI: &str = "ComfyUI";
/// How many polls in a row ComfyUI may leave unanswered before the job is given up.
const MISSES: u32 = 20;
/// How long the LLM may take to write a prompt.
const WRITING: Duration = Duration::from_mins(5);
/// How long the LLM may take to read a prompt against the request ([`check`]): a prompt it
/// does not read in time is used as it was written.
const CHECKING: Duration = Duration::from_mins(1);
/// The file, under the state directory, the labels are kept in.
const LABELS: &str = "labels.json";
/// The directory, under the state directory, that holds what deleted jobs still owe ComfyUI
/// cleanup when `clean_comfyui` is enabled.
const OWED: &str = "owed";

/// What a deleted job or take still owes ComfyUI cleanup when `clean_comfyui` is enabled.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Owing {
    /// The prompts to take out of ComfyUI's queue and history.
    prompts: Vec<String>,
    /// The names the job's pictures were uploaded under, to be overwritten.
    uploads: Vec<String>,
}

impl Owing {
    fn of(job: &Job, takes: &[&Take], uploads: impl FnOnce() -> Vec<String>) -> Self {
        let prompts = takes
            .iter()
            .filter(|take| take.owed.leftovers)
            .filter_map(|take| take.prompt_id.clone())
            .collect();
        Self {
            prompts,
            uploads: if job.pictures_left {
                uploads()
            } else {
                Vec::new()
            },
        }
    }

    fn is_empty(&self) -> bool {
        self.prompts.is_empty() && self.uploads.is_empty()
    }
}

/// The names the pictures of `job` (and any uploaded source videos, midway stills, or portable
/// motion-context latents) are uploaded to ComfyUI under, read from the job's directory `dir`.
fn upload_names(dir: &Path, job: &Job) -> Vec<String> {
    let read = |file: &str| std::fs::read(dir.join(file)).ok();
    let mut names: Vec<String> = job
        .every_picture()
        .into_iter()
        .filter_map(|(_, kept)| {
            Some(picture::upload_name(
                &read(&kept.file)?,
                picture::ext(&kept.file),
            ))
        })
        .collect();
    let clips = job.chain_clips();
    for take in &job.takes {
        for midway in &take.midway {
            if let Some(bytes) = read(midway) {
                let name = picture::upload_name(&bytes, picture::ext(midway));
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        if take.uses_upscale() {
            names.push(upscale::upload_name(&job.id, take.n));
        }
        if clips > 1 && !take.is_post_pass() {
            for k in 1..clips {
                names.push(shot::chain_latent_upload_name(&job.id, take.n, k));
            }
        }
        if job.control_video.is_some() && !take.is_post_pass() {
            for k in 1..=clips {
                names.push(shot::control_slice_upload_name(&job.id, take.n, k));
            }
        }
        if !job.ref_videos.is_empty() && !take.is_post_pass() {
            for idx in 1..=job.ref_videos.len().min(shot::MAX_REF_VIDEOS) {
                names.push(shot::ref_video_upload_name(&job.id, take.n, idx));
            }
        }
        if let Some(speech) = job.speech.as_ref()
            && !take.is_post_pass()
        {
            let ext = speech.file.rsplit_once('.').map_or("wav", |(_, ext)| ext);
            if clips > 1 {
                for k in 1..=clips {
                    names.push(shot::speech_upload_name(&job.id, take.n, Some(k), "wav"));
                }
            } else {
                names.push(shot::speech_upload_name(&job.id, take.n, None, ext));
            }
        }
    }
    names
}

/// The files a take made: its video or still, and the pictures its steps made on the way.
fn made_files(take: &Take) -> impl Iterator<Item = &str> {
    let midway = take.midway.iter().map(String::as_str);
    take.video.as_deref().into_iter().chain(midway)
}

/// Optional `SeedVR2` upscaling chained onto the end of a refined take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RefineUpscale {
    /// 2x upscale using `upscale.multiplier` and the primary `upscale.unet`.
    Factor,
    /// Target megapixel size (e.g. `1.0` for rough-video finish), using `draft_unet` if set.
    Megapixels(f64),
}

/// Where a picture comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A file handed in with the order, with the name it was handed in as.
    Upload {
        bytes: Vec<u8>,
        name: Option<String>,
    },
    /// A picture of an earlier job.
    Job { id: String, file: String },
    /// A picture in the local asset library.
    Asset { id: String },
    /// The still an earlier job made: that of its take `take`, or of the take it uses.
    Still { id: String, take: Option<u32> },
}

impl Source {
    /// Reads `job:<id>/<file>`, `still:<id>`, `still:<id>/<take>` and `asset:<id>`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if let Some(rest) = text.strip_prefix("still:") {
            let (id, take) = match rest.split_once('/') {
                Some((id, n)) => (id, Some(take_number(n)?)),
                None => (rest, None),
            };
            return job::is_id(id).then(|| Self::Still {
                id: id.to_owned(),
                take,
            });
        }
        if let Some(rest) = text.strip_prefix("job:") {
            let (id, file) = rest.split_once('/')?;
            return (job::is_id(id) && !file.is_empty() && !file.contains('/')).then(|| {
                Self::Job {
                    id: id.to_owned(),
                    file: file.to_owned(),
                }
            });
        }
        let id = text.strip_prefix("asset:")?;
        assets::is_id(id).then(|| Self::Asset { id: id.to_owned() })
    }
}

/// Where a picture of an order came from: original filename and optional local asset ID.
struct Origin {
    name: Option<String>,
    asset: Option<String>,
}

/// Why the picture of a source was not had.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Unread {
    /// It is not there any more: the job, its picture, its still, or the asset was deleted.
    Gone(String),
    /// It is there, and could not be read as a picture.
    Unusable(String),
}

impl Unread {
    /// What a file that could not be read says of its picture.
    fn of_file(error: &std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::NotFound {
            Self::Gone(error.to_string())
        } else {
            Self::Unusable(error.to_string())
        }
    }

    /// Why an order whose picture for `slot` was not had is refused.
    fn refusal(self, slot: String) -> Refusal {
        match self {
            Self::Gone(message) => Refusal::PictureGone { slot, message },
            Self::Unusable(message) => Refusal::Picture { slot, message },
        }
    }
}

/// Maximum custom sampling steps allowed for a video take.
pub const MAX_SAMPLE_STEPS: u32 = 50;
/// Range of frame sizes allowed for a video take, in megapixels.
pub const VIDEO_MEGAPIXELS: std::ops::RangeInclusive<f64> = 0.1..=2.0;
/// Maximum gacha rounds allowed in a single order or take-addition request.
pub const MAX_ROUNDS: u32 = 10;
/// Maximum total takes queued in a single order or take-addition request (`models.len() * count`).
pub const MAX_BATCH_TAKES: usize = 30;

/// Source of a `ControlNet` motion video or BGM audio track attached to an order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaSource {
    /// Bytes uploaded directly with the request.
    Upload {
        bytes: Vec<u8>,
        name: Option<String>,
    },
    /// Remote HTTP(S) URL (direct file, depot URL, or YouTube/web URL for BGM).
    Url(String),
    /// Copied from an existing job's kept media file (`job:<id>/<file>`).
    Job { id: String, file: String },
    /// Reused from the local motion/pose/composition catalog (`catalog:<id>`).
    Catalog(String),
}

impl MediaSource {
    /// Parses a text reference (`catalog:<id>`, `job:<id>/<file>`, or an `http://`/`https://` URL).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if let Some(id) = trimmed.strip_prefix("catalog:") {
            return assets::is_id(id).then(|| Self::Catalog(id.to_owned()));
        }
        if let Some(rest) = trimmed.strip_prefix("job:") {
            let (id, file) = rest.split_once('/')?;
            if job::is_id(id)
                && !file.is_empty()
                && !file.contains('/')
                && !file.contains('\\')
                && !file.contains("..")
            {
                return Some(Self::Job {
                    id: id.to_owned(),
                    file: file.to_owned(),
                });
            }
            return None;
        }
        if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
            && !trimmed.chars().any(char::is_control)
        {
            return Some(Self::Url(trimmed.to_owned()));
        }
        None
    }
}

/// Where a locked lip-sync speech audio track comes from when ordering a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeechSource {
    /// Audio file uploaded in the multipart order (`speech`).
    Upload {
        bytes: Vec<u8>,
        name: Option<String>,
    },
    /// Saved generation in the decoupled voice studio (`voice_gen:<id>`).
    VoiceGeneration(u64),
    /// Reuse a speech audio file already stored on an existing job (`job:<id>/<file>`).
    Job { id: String, file: String },
}

impl SpeechSource {
    /// Parses a text reference (`voice_gen:<id>` or `job:<id>/<file>`).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if let Some(rest) = trimmed.strip_prefix("voice_gen:") {
            let id = rest.trim().parse::<u64>().ok().filter(|&id| id > 0)?;
            return Some(Self::VoiceGeneration(id));
        }
        if let Some(rest) = trimmed.strip_prefix("job:") {
            let (id, file) = rest.split_once('/')?;
            if job::is_id(id)
                && !file.is_empty()
                && !file.contains('/')
                && !file.contains('\\')
                && !file.contains("..")
            {
                return Some(Self::Job {
                    id: id.to_owned(),
                    file: file.to_owned(),
                });
            }
        }
        None
    }
}

/// Optional metadata accompanying a speech audio order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpeechMeta {
    pub text: Option<String>,
    pub character: Option<String>,
    pub voice_id: Option<u64>,
}

struct ResolvedSpeech {
    bytes: Vec<u8>,
    ext: String,
    name: Option<String>,
    text: Option<String>,
    character: Option<String>,
    voice_id: Option<u64>,
    generation_id: Option<u64>,
}

/// What the page asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    /// What is made: a video, or a still.
    pub kind: Kind,
    /// The words of the order: of a video, its timeline.
    pub instruction: String,
    /// Of a video, what stays the whole video, written apart from the timeline.
    pub setting: String,
    pub raw: bool,
    pub seconds: u32,
    /// When true, the LLM selects the optimal duration from `video.seconds` while writing the prompt
    /// (or, when `control_video` is set, the duration is locked to the control video's exact length).
    pub auto_seconds: bool,
    pub shape: Shape,
    pub background: crate::job::Background,
    pub seed: Option<u64>,
    pub first: Option<Source>,
    pub last: Option<Source>,
    /// The picture a still changes.
    pub base: Option<Source>,
    pub refs: Vec<Source>,
    /// The label the job goes under; the default label when none is named.
    pub label: Option<String>,
    /// The names of the models it is made with, video models or, for a still, image models:
    /// a take is made with each, in their order, and the job is made with the first. None: one
    /// take, with the one offered first.
    pub models: Vec<String>,
    /// The prompt for the model, to be used as it is; the LLM writes one when none comes.
    pub prompt: Option<String>,
    /// Per-clip prompts for a chained long video, to be used as they are without the LLM.
    pub clip_prompts: Vec<String>,
    /// For a still, the steps after the first, in their order: the first is the order's own
    /// words and reference pictures.
    pub steps: Vec<OrderStep>,
    /// The ids of templates of its label, in the order of the steps: a still made of them,
    /// each step with its prompt, pictures and model, and nothing of the LLM.
    pub templates: Vec<String>,
    /// How many takes an order of templates is made in: one when it does not say.
    pub takes: Option<u32>,
    /// For a video, custom sampling steps overriding each model's default.
    pub sample_steps: Option<u32>,
    /// For a video, custom frame size in megapixels overriding `video.megapixels`.
    pub megapixels: Option<f64>,
    /// For a video, how `MiniMaxH3ReferenceToVideo` scales reference images (`match` or `max`).
    pub ref_image_size: RefImageSize,
    /// For a video, pre-encoded `RefMod` names loaded via `MiniMaxH3RefModsLoader`.
    pub refmods: Vec<String>,
    /// For a video, named `LoRAs` from `video.loras` loaded via `LoraLoaderModelOnly`.
    pub loras: Vec<String>,
    /// For a video, optional `ControlNet` motion-guide video (`MiniMaxH3FunControlNetApply`).
    pub control_video: Option<MediaSource>,
    /// For a video, optional 24 fps reference videos (`MiniMaxH3ReferenceToVideo`, up to 3).
    pub ref_videos: Vec<RefVideoOrder>,
    /// For a video with `control_video`, optional `ControlNet` strength (`0.0..=2.0`).
    pub control_strength: Option<f64>,
    /// For a video, optional BGM audio track muxed onto finished takes.
    pub bgm: Option<MediaSource>,
    /// Start offset in seconds when muxing `bgm` onto finished takes (default `0.0`).
    pub bgm_start: f64,
    /// For a video, optional locked lip-sync speech audio anchored onto the H3 audio stream.
    pub speech: Option<SpeechSource>,
    /// Start offset in seconds on the video timeline for `speech` (default `0.0`).
    pub speech_start: f64,
    /// Optional transcript/speaker metadata accompanying `speech`.
    pub speech_meta: SpeechMeta,
    /// How many rounds of the selected model(s) to queue at once (`1..=MAX_ROUNDS`; default 1).
    pub count: u32,
    /// For a video, explicitly ordered in `本動画カット` (production cut) mode rather than `ラフ動画`.
    pub cut: bool,
    /// For a Storyboard video cut bridging two keyframes: `[start_keyframe_id, end_keyframe_id]`.
    pub between: Option<[String; 2]>,
}

/// A step of a still after the first, as it is ordered.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OrderStep {
    pub instruction: String,
    pub refs: Vec<Source>,
}

/// Whether the steps of an order of `kind` can be made: as many as a still may have, each of
/// them saying something, with no more reference pictures than fit
/// beside the picture each changes, from words worded by the LLM. An order of one step is
/// not looked at.
fn steps_offered(order: &Order) -> Result<(), Refusal> {
    if order.steps.is_empty() {
        return Ok(());
    }
    if order.kind != Kind::Still {
        return Err(Refusal::StepsNotOffered);
    }
    if order.raw || order.prompt.is_some() {
        return Err(Refusal::StepsWorded);
    }
    if 1 + order.steps.len() > STILL_STEPS {
        return Err(Refusal::TooManySteps(STILL_STEPS));
    }
    for (k, step) in order.steps.iter().enumerate() {
        let step_no = k + 2;
        // a step of pictures alone says nothing either: the LLM would be given no words
        if step.instruction.trim().is_empty() {
            return Err(Refusal::StepEmpty(step_no));
        }
        // each changes the picture the one before made
        let most = STILL_PICTURES - 1;
        if step.refs.len() > most {
            return Err(Refusal::StepTooFull {
                step: step_no,
                most,
            });
        }
    }
    Ok(())
}

/// Reads the number of a take as a path names it: a whole number from 1, written plainly.
#[must_use]
pub fn take_number(text: &str) -> Option<u32> {
    text.parse::<u32>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == text)
}

/// What an order's words are, and which of them the video model is given.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Worded {
    /// What the user wrote: for a video, its timeline.
    instruction: String,
    /// What the user wrote of a video apart from its timeline, for the LLM.
    setting: String,
    /// The instruction is the prompt as it is.
    raw: bool,
    /// The prompt the order came with, beside its instruction.
    prompt: Option<String>,
    /// Per-clip prompts for a chained video, when two or more were given directly.
    clip_prompts: Vec<String>,
}

impl Worded {
    /// Reads the words of `order` ([`Self::of_with_clips`]).
    fn of_order(order: &Order) -> Result<Self, Refusal> {
        let prompt = order.prompt.as_deref();
        Self::of_with_clips(
            &order.setting,
            &order.instruction,
            order.raw,
            prompt,
            &order.clip_prompts,
        )
    }

    /// Reads the words of an order without per-clip prompts.
    #[cfg(test)]
    fn of(
        setting: &str,
        instruction: &str,
        raw: bool,
        prompt: Option<&str>,
    ) -> Result<Self, Refusal> {
        Self::of_with_clips(setting, instruction, raw, prompt, &[])
    }

    /// Reads the words of an order. A prompt (or per-clip prompts) that comes with an instruction
    /// is used as it is and the instruction stays what the user wrote; one that comes alone is
    /// words used as they are. A setting is words for the LLM: it goes with a timeline or alone,
    /// and never with a prompt used as it is, which would leave it out. Refused when there is
    /// nothing to make a video of.
    fn of_with_clips(
        setting: &str,
        instruction: &str,
        raw: bool,
        prompt: Option<&str>,
        clip_prompts: &[String],
    ) -> Result<Self, Refusal> {
        let setting = setting.trim();
        let words = instruction.trim();
        let prompt = prompt.map(str::trim).filter(|prompt| !prompt.is_empty());
        if !clip_prompts.is_empty() {
            if prompt.is_some() {
                return Err(Refusal::ClipPromptsConflict);
            }
            if !setting.is_empty() {
                return Err(Refusal::SettingNotTaken);
            }
            if clip_prompts.len() > shot::MAX_CHAIN_CLIPS {
                return Err(Refusal::TooManyClips(shot::MAX_CHAIN_CLIPS));
            }
            let mut trimmed = Vec::with_capacity(clip_prompts.len());
            for (i, clip) in clip_prompts.iter().enumerate() {
                let text = clip.trim();
                if text.is_empty() {
                    return Err(Refusal::ClipPromptEmpty(i + 1));
                }
                trimmed.push(text.to_owned());
            }
            if trimmed.len() == 1 {
                return Self::of_with_clips("", words, raw, Some(&trimmed[0]), &[]);
            }
            let first = trimmed[0].clone();
            return Ok(Self {
                instruction: if words.is_empty() {
                    first.clone()
                } else {
                    words.to_owned()
                },
                setting: String::new(),
                raw: false,
                prompt: Some(first),
                clip_prompts: trimmed,
            });
        }
        if !setting.is_empty() && (raw || prompt.is_some()) {
            return Err(Refusal::SettingNotTaken);
        }
        match (words.is_empty() && setting.is_empty(), prompt) {
            (true, None) => Err(Refusal::InstructionEmpty),
            (true, Some(prompt)) => Ok(Self {
                instruction: prompt.to_owned(),
                setting: String::new(),
                raw: true,
                prompt: None,
                clip_prompts: Vec::new(),
            }),
            (false, prompt) => Ok(Self {
                instruction: words.to_owned(),
                setting: setting.to_owned(),
                raw: raw && prompt.is_none(),
                prompt: prompt.map(str::to_owned),
                clip_prompts: Vec::new(),
            }),
        }
    }
}

/// What a picture is to the LLM, by the slot it was handed in for.
fn role(slot: Slot) -> rewrite::Role {
    match slot {
        Slot::First => rewrite::Role::First,
        Slot::Last => rewrite::Role::Last,
        Slot::Base => rewrite::Role::Base,
        Slot::Reference(n) | Slot::StepReference(_, n) => rewrite::Role::Reference(n),
    }
}

/// Failure kind returned by [`Desk::carried_up_to`] so callers can adaptively bisect only on
/// omissions or output truncation, not on transport or unrelated errors.
enum CarriedError {
    Missed(Vec<String>),
    Length(String),
    Other(String),
}

impl CarriedError {
    const fn splittable(&self) -> bool {
        matches!(self, Self::Missed(_) | Self::Length(_))
    }

    fn into_message(self) -> String {
        match self {
            Self::Missed(missed) => rewrite::unfinished(&missed),
            Self::Length(msg) | Self::Other(msg) => msg,
        }
    }
}

/// Shared state across sequential setting and timeline section calls for one video job.
struct SectionRun<'a> {
    ask: &'a rewrite::Ask<'a>,
    first_and_refs: Vec<rewrite::Sight>,
    last_frame: Option<&'a rewrite::Sight>,
    seed_cursor: u64,
}

impl<'a> SectionRun<'a> {
    fn new(ask: &'a rewrite::Ask<'a>, seed_offset: u64) -> Self {
        let first_and_refs = ask
            .sights
            .iter()
            .filter(|s| s.role != rewrite::Role::Last)
            .cloned()
            .collect();
        let last_frame = ask.sights.iter().find(|s| s.role == rewrite::Role::Last);
        Self {
            ask,
            first_and_refs,
            last_frame,
            seed_cursor: ask.seed.wrapping_add(seed_offset),
        }
    }

    const fn take_seeds(&mut self, count: u64) -> u64 {
        let start = self.seed_cursor;
        self.seed_cursor = self.seed_cursor.wrapping_add(count);
        start
    }
}

/// Plans section chunks for `text`, forcing an initial bisection when falling back from a failed
/// single-shot attempt on a medium-length prompt.
fn planned_chunks(text: &str, force_bisect: bool) -> Vec<String> {
    let planned = rewrite::plan_sections(text);
    if force_bisect
        && planned.len() == 1
        && let Some((left, right)) = rewrite::bisect_section(&planned[0])
    {
        return vec![left, right];
    }
    planned
}

/// Why an order was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    InstructionEmpty,
    /// A setting came with an order that does not take one: a still, or a prompt used as it is.
    SettingNotTaken,
    SecondsNotOffered(u32),
    TooManyRefs(usize),
    /// The picture for `slot` could not be used.
    Picture {
        slot: String,
        message: String,
    },
    /// The picture for `slot` is not there any more: the job, still, or asset it names is gone.
    PictureGone {
        slot: String,
        message: String,
    },
    NoSuchLabel,
    /// No model of that name is on offer for what is ordered.
    NoSuchModel,
    /// A still was ordered: stills are made in image-desk now, and the desk makes videos only.
    StillsMoved,
    /// A picture was handed in for a slot that what is ordered does not have.
    Misplaced(&'static str),
    /// Steps were ordered for a video: a video is ordered in one.
    StepsNotOffered,
    /// Steps were ordered with a prompt, or with words used as they are.
    StepsWorded,
    /// More steps were ordered than a still may have: this many at most.
    TooManySteps(usize),
    /// Step `n` (from 2) says nothing, whatever pictures it brings.
    StepEmpty(usize),
    /// A step brings more reference pictures than fit beside the picture it changes.
    StepTooFull {
        step: usize,
        most: usize,
    },
    /// Video sampling steps outside `1..=MAX_SAMPLE_STEPS`.
    SampleStepsOutOfRange(u32),
    /// Video megapixels outside 0.1..=2.0.
    MegapixelsOutOfRange,
    /// Video-only options (`steps`, `megapixels`, `between`) passed on a still order.
    VideoOptionsNotOffered,
    /// Rounds count outside `1..=MAX_ROUNDS`.
    CountOutOfRange(u32),
    /// Total batch takes (`models * count`) exceeds `MAX_BATCH_TAKES`.
    TooManyBatchTakes(usize),
    /// Clip prompt `n` (from 1) is empty.
    ClipPromptEmpty(usize),
    /// More clip prompts were given than a chain allows.
    TooManyClips(usize),
    /// Both `prompt` and `clip_prompt` were given together.
    ClipPromptsConflict,
    /// More `RefMod`s were attached than `MiniMaxH3RefModsLoader` supports.
    TooManyRefmods(usize),
    /// A `RefMod` name is empty or contains invalid path characters.
    InvalidRefmod,
    /// A requested video `LoRA` name is not configured in `video.loras`.
    NoSuchLora(String),
    /// `seconds=auto` requires LLM prompt writing (incompatible with `raw` or explicit prompts).
    AutoSecondsNeedsLlm,
    /// `ControlNet` motion video was requested without `video.controlnet` configured.
    ControlNetNotOffered,
    /// `ControlNet` strength outside `0.0..=2.0`.
    ControlStrengthOutOfRange,
    /// `ControlNet` motion video could not be fetched or probed as a valid video.
    ControlVideoUnusable(String),
    /// Too many 24 fps reference videos attached to one order.
    TooManyRefVideos(usize),
    /// Reference video or catalog video could not be fetched, normalized, or validated.
    RefVideoUnusable(String),
    /// BGM audio could not be fetched or saved.
    BgmUnusable(String),
    /// BGM start offset is negative or non-finite.
    BgmStartOutOfRange,
    /// Locked lip-sync speech audio could not be read, fetched, or validated.
    SpeechUnusable(String),
    /// Speech start offset is negative or non-finite.
    SpeechStartOutOfRange,
    /// A voice studio generation was requested when `voice.url` is not configured.
    VoiceStudioNotOffered,
    /// A picture of image-desk was asked for when `image_desk.url` is not configured.
    ImageDeskNotOffered,
    /// image-desk gave no picture to copy.
    ImageDesk(crate::image_desk::Trouble),
    /// `ffmpeg`/`ffprobe` is required for `ControlNet` slicing and BGM muxing.
    NoFfmpegForMedia,
    Storage(String),
}

/// Why creating, re-baking, or decoding a `RefMod` bundle failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefmodCreateError {
    BadName,
    NotAllowed,
    NotManaged,
    AlreadyExists,
    EmptyImages,
    TooManyImages(usize),
    BadResolution,
    Picture { slot: String, message: String },
    PictureGone { slot: String, message: String },
    Llm(String),
    Comfyui(String),
}

/// One source asset picture linked to a `RefMod` created via `video-desk`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefmodAsset {
    pub id: String,
    pub name: String,
    pub url: String,
    pub thumb: String,
}

/// Enriched `RefMod` entry returned by `/api/refmods`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefmodItem {
    pub name: String,
    pub dir: String,
    pub kind: String,
    pub tokens: usize,
    pub members: usize,
    pub resolution: u32,
    pub description: String,
    pub assets: Vec<RefmodAsset>,
    pub category: String,
    pub tags: Vec<String>,
    pub can_manage: bool,
    pub can_overwrite: bool,
    pub can_decode: bool,
    pub updated_unix: u64,
}

/// Why updating or deleting a `RefMod` via `PATCH`/`DELETE /api/refmods/{*name}` failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefmodManageError {
    BadName,
    NotAllowed,
    NotManaged,
    AlreadyExists,
    Storage(String),
}

/// Where the versions that made stills kept the templates of each label: `<label>.json` and a
/// directory of their pictures, `<label>/`.
const PHRASES: &str = "phrases";

/// Why a still that was under way when the desk stopped is not made: stills are made in
/// image-desk now.
pub const STILLS_MOVED: &str = "stills are made in image-desk now: this take was not made";

/// Why a job or one of its takes was not deleted, chosen, added to or stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    NoSuchJob,
    NoSuchTake,
    /// The take was not made: it is under way, failed or was stopped.
    NotMade,
    /// A take is to be made again that has not failed or stopped ([`job::Untaken::NotOver`]).
    NotOver,
    /// A take is to be made with a model that is not on offer for its job.
    NoSuchModel,
    /// An operation or option for videos alone was asked on a still.
    NotVideo,
    /// An operation for stills alone was asked on a video.
    NotStill,
    /// A still was to be made again, refined, upscaled or cut out: stills are made in
    /// image-desk now.
    StillsMoved,
    /// A take cannot be refined, upscaled, or have its background removed further.
    NotRefinable,
    /// Video upscaling is not enabled in the settings.
    UpscaleNotOffered,
    /// Named upscaling preset is not in `upscale.choices`.
    NoSuchUpscalePreset,
    /// Custom video sampling steps outside `1..=MAX_SAMPLE_STEPS`.
    SampleStepsOutOfRange(u32),
    /// Custom video megapixels outside 0.1..=2.0.
    MegapixelsOutOfRange,
    /// Rounds count outside `1..=MAX_ROUNDS`.
    CountOutOfRange(u32),
    /// Total batch takes (`models * count`) exceeds `MAX_BATCH_TAKES`.
    TooManyBatchTakes(usize),
    /// A confirmed Storyboard milestone asset cannot be moved to the archive.
    MilestoneArchived,
    Storage(String),
}

/// Parameters for importing an existing image directly as a finished keyframe/candidate still.
pub struct KeyframeImport {
    pub label: Option<String>,
    pub source: Source,
    pub title: Option<String>,
    pub milestone: bool,
    pub source_frame: Option<job::FrameSource>,
}

impl From<job::Untaken> for Missing {
    fn from(untaken: job::Untaken) -> Self {
        match untaken {
            job::Untaken::NoSuchTake => Self::NoSuchTake,
            job::Untaken::NotMade => Self::NotMade,
            job::Untaken::NotOver => Self::NotOver,
        }
    }
}

/// The seed of a take that is added to a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewSeed {
    /// A fresh one, which none of the job's takes has.
    Fresh,
    /// This one, whichever take has it already.
    Given(u64),
}

/// The takes that are added to a job at once.
#[derive(Debug, Clone, PartialEq)]
pub struct NewTakes {
    /// The seed of each of them.
    pub seed: NewSeed,
    /// The names of the models they are made with, one take for each, in their order: models
    /// on offer for the kind of the job, recorded with the take as the settings have them.
    /// None: one take, made with the models of the job.
    pub models: Vec<String>,
    /// For a video, custom sampling steps overriding each model's default.
    pub sample_steps: Option<u32>,
    /// For a video, custom frame size in megapixels overriding `video.megapixels`.
    pub megapixels: Option<f64>,
    /// For a video, how `MiniMaxH3ReferenceToVideo` scales reference images (`match` or `max`).
    pub ref_image_size: RefImageSize,
    /// How many rounds of the selected model(s) to queue at once (`1..=MAX_ROUNDS`; default 1).
    pub count: u32,
}

/// What is left to remove of takes that went, once the book is let go: their job, as it is
/// now, and whether it went with them.
struct Gone {
    job: Job,
    takes: Vec<Take>,
    whole: bool,
}

/// Why a label was not changed, or a job not put under another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unchanged {
    NoSuchJob,
    Label(label::Refusal),
    Storage(String),
}

impl From<label::Refusal> for Unchanged {
    fn from(refusal: label::Refusal) -> Self {
        Self::Label(refusal)
    }
}

/// The order of a label: the ids of the jobs under it, first to last, and of those among
/// them whose videos an export joins (the take each uses), in the order it joins them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Arrangement {
    pub jobs: Vec<String>,
    pub videos: Vec<String>,
}

/// The order `label` has among `jobs`.
fn arrangement(jobs: &[Job], label: &str) -> Arrangement {
    let ids = |jobs: Vec<&Job>| jobs.into_iter().map(|job| job.id.clone()).collect();
    let joined = join::sequence(jobs, label).into_iter();
    Arrangement {
        jobs: ids(order::arranged(jobs, label)),
        videos: joined.map(|(job, _)| job.id.clone()).collect(),
    }
}

/// The take the worker makes.
struct Running {
    id: String,
    take: u32,
    cancel: Arc<Notify>,
}

/// The job whose prompt the LLM writes, and what breaks that off: no take of it waits for
/// the prompt any more.
struct Writing {
    id: String,
    stop: Arc<Notify>,
}

/// What a take has put into ComfyUI so far.
#[derive(Default)]
struct Ran {
    /// It got as far as ComfyUI.
    began: bool,
    /// The names its pictures were uploaded under.
    uploads: Vec<String>,
    /// The id it was queued under.
    prompt: Option<String>,
}

/// What the desk knows.
struct Book {
    /// Oldest first.
    jobs: Vec<Job>,
    shelf: Shelf,
}

pub struct Desk {
    pub config: Config,
    /// Where the desk keeps what it keeps.
    state_dir: PathBuf,
    jobs_dir: PathBuf,
    labels_file: PathBuf,
    book: Mutex<Book>,
    /// Local reusable reference image library under `<state_dir>/assets/`.
    assets_dir: PathBuf,
    assets: Mutex<Library>,
    /// Local 24 fps motion/pose/composition video catalog under `<state_dir>/catalog/`.
    catalog_dir: PathBuf,
    catalog: Mutex<crate::catalog::VideoLibrary>,
    /// Local `RefMod` metadata (appearance summaries, source assets, hidden built-ins).
    refmods_file: PathBuf,
    refmods: Mutex<refmod::Store>,
    /// Jobs whose finished takes owe ComfyUI cleanup when `clean_comfyui` is enabled.
    traces: Mutex<Vec<String>>,
    /// Where what deleted jobs owe ComfyUI cleanup is kept until ComfyUI answers.
    owed_dir: PathBuf,
    owing: Mutex<Vec<PathBuf>>,
    /// Wakes the worker that makes the takes (generation / single lane).
    wake: Notify,
    /// Wakes the dedicated upscale worker when `parallel_upscale` is enabled.
    wake_upscale: Notify,
    running: Mutex<Vec<Running>>,
    /// Wakes the worker that has the LLM write the prompts.
    words: Notify,
    writing: Mutex<Option<Writing>>,
    http: reqwest::Client,
    comfy: Comfy,
    /// Optional decoupled voice studio (`irodori-server`) HTTP client.
    voice: Option<crate::voice::VoiceClient>,
    /// Optional decoupled still desk (`image-desk`) HTTP client: its shelf of finished pictures.
    image_shelf: Option<crate::image_desk::Client>,
    /// The sections of the settings that are there but no longer used.
    unused_settings: Vec<&'static str>,
    /// The video model ComfyUI holds, as far as the desk knows.
    held: Mutex<Held>,
    /// What the desk saw of ComfyUI's work before it queued its last prompt: what others have
    /// made since shows against it.
    seen: Mutex<Mark>,
    /// Where the videos of a label are joined for browser download.
    exports_dir: PathBuf,
    /// The exports of the labels: the ones under way, and where the last of each stands.
    exports: Mutex<export::Ledger>,
    /// Held while the videos of a label are joined: one label at a time.
    joining: tokio::sync::Mutex<()>,
    /// `ffmpeg` and `ffprobe` were found when the desk was opened.
    ffmpeg: bool,
    /// Those who hold the queue: the worker begins no next take while one is left. Kept in
    /// [`holding::HOLDS`] as well.
    queue_holds: Mutex<crate::hold::Holds>,
    holds_file: PathBuf,
    /// Told when a take ends: what waits for the desk to be idle looks again.
    stirs: tokio::sync::watch::Sender<()>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

fn now_micros() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

fn failure(at: Stage) -> impl Fn(String) -> Failure {
    move |message| Failure { at, message }
}

/// A seed the page can show and take back without losing digits (below 2^53).
fn fresh_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    #[allow(clippy::cast_possible_truncation)]
    let mixed = (nanos as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed >> 11
}

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

fn noise() -> u32 {
    std::process::id() ^ u32::try_from(fresh_seed() & 0xffff_ffff).unwrap_or(0)
}

/// Writes `bytes` to `file` whole or not at all: into a file beside it, which is flushed to
/// the disk and then put in its place. A stop at any moment leaves the old file or the new one.
fn keep_file(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut name = file.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let unfinished = file.with_file_name(name);
    let mut out = std::fs::File::create(&unfinished)?;
    out.write_all(bytes)?;
    out.sync_all()?;
    std::fs::rename(&unfinished, file)
}

/// The files in `dir` that say what deleted jobs owe ComfyUI cleanup.
fn owed(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let files = entries.map(|entry| entry.path());
    files
        .filter(|file| file.extension().is_some_and(|ext| ext == "json"))
        .collect()
}

/// Builds one enriched [`RefmodItem`] by merging disk headers, ComfyUI library stats, and
/// `<state_dir>/refmods.json`.
fn build_refmod_item(
    name: String,
    root: Option<&Path>,
    save_dir: &str,
    store: &refmod::Store,
    assets: &Library,
    lib_entry: Option<&crate::comfy::RefmodLibraryEntry>,
) -> RefmodItem {
    let mod_file = root.and_then(|r| refmod::safe_mod_file(r, &name));
    let can_manage = mod_file.as_ref().is_some_and(|p| p.is_file());
    let can_overwrite = refmod::can_overwrite(&name, can_manage, save_dir);
    let file_meta = mod_file
        .as_deref()
        .filter(|p| p.is_file())
        .and_then(refmod::read_safetensors_meta_file);
    let file_updated = mod_file
        .as_deref()
        .filter(|p| p.is_file())
        .and_then(refmod::file_modified_unix)
        .unwrap_or(0);
    let store_entry = store.get(&name);
    let item_assets: Vec<RefmodAsset> = store_entry
        .map(|entry| {
            entry
                .assets
                .iter()
                .filter_map(|id| {
                    let asset = assets.get(id)?;
                    Some(RefmodAsset {
                        id: asset.id.clone(),
                        name: asset.name.clone(),
                        url: format!("/api/assets/{}", asset.id),
                        thumb: format!("/api/assets/{}/thumb", asset.id),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let members = file_meta
        .as_ref()
        .and_then(|m| m.members)
        .unwrap_or(0)
        .max(item_assets.len());
    let kind = file_meta
        .as_ref()
        .and_then(|m| m.kind.as_deref())
        .filter(|k| !k.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            lib_entry
                .filter(|e| !e.kind.is_empty())
                .map(|e| e.kind.clone())
        })
        .unwrap_or_else(|| {
            if members > 1 {
                "bundle".into()
            } else {
                String::new()
            }
        });
    let tokens = lib_entry.filter(|e| e.tokens > 0).map_or_else(
        || {
            file_meta
                .as_ref()
                .and_then(|m| m.tokens)
                .and_then(|t| usize::try_from(t).ok())
                .unwrap_or(0)
        },
        |e| e.tokens,
    );
    let resolution = store_entry.and_then(|e| e.resolution).unwrap_or(0);
    let description = if let Some(entry) = store_entry {
        entry.description.clone()
    } else if let Some(desc) = file_meta
        .as_ref()
        .and_then(|m| m.description.as_deref())
        .filter(|d| !d.is_empty())
    {
        desc.to_owned()
    } else if let Some(entry) = lib_entry
        && entry.kind != "bundle"
        && !entry.description.is_empty()
    {
        entry.description.clone()
    } else {
        String::new()
    };
    let can_decode = file_meta
        .as_ref()
        .map_or_else(|| kind != "audio", |m| !m.visual_indices.is_empty());
    let store_updated = store_entry.map_or(0, |e| e.updated_unix.max(e.created_unix));
    let updated_unix = store_updated.max(file_updated);
    RefmodItem {
        dir: refmod::dir_of(&name).to_owned(),
        name,
        kind,
        tokens,
        members,
        resolution,
        description,
        assets: item_assets,
        category: store_entry.map_or_else(String::new, |e| e.category.clone()),
        tags: store_entry.map_or_else(Vec::new, |e| e.tags.clone()),
        can_manage,
        can_overwrite,
        can_decode,
        updated_unix,
    }
}

fn load_assets_library(assets_dir: &Path) -> std::io::Result<Library> {
    match std::fs::read_to_string(assets_dir.join(assets::INDEX)) {
        Ok(text) => Ok(Library::read(&text).unwrap_or_else(|e| {
            warn!("unreadable asset index: {e}");
            Library::new()
        })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Library::new()),
        Err(e) => Err(e),
    }
}

fn load_catalog_library(catalog_dir: &Path) -> std::io::Result<crate::catalog::VideoLibrary> {
    match std::fs::read_to_string(catalog_dir.join(crate::catalog::INDEX)) {
        Ok(text) => Ok(
            crate::catalog::VideoLibrary::read(&text).unwrap_or_else(|e| {
                warn!("unreadable video catalog index: {e}");
                crate::catalog::VideoLibrary::new()
            }),
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(crate::catalog::VideoLibrary::new())
        }
        Err(e) => Err(e),
    }
}

fn load_refmods_store(refmods_file: &Path) -> std::io::Result<refmod::Store> {
    match std::fs::read_to_string(refmods_file) {
        Ok(text) => Ok(refmod::Store::read(&text).unwrap_or_else(|e| {
            warn!("unreadable refmods store: {e}");
            refmod::Store::new()
        })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(refmod::Store::new()),
        Err(e) => Err(e),
    }
}

/// The jobs kept in `dir`. One that cannot be read is left out, and said.
fn kept(dir: &Path) -> std::io::Result<Vec<Job>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut jobs = Vec::new();
    for entry in entries {
        let file = entry?.path().join("job.json");
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        match serde_json::from_str::<Job>(&text) {
            Ok(job) => jobs.push(job),
            Err(e) => warn!(file = %file.display(), "unreadable job: {e}"),
        }
    }
    Ok(jobs)
}

impl Desk {
    /// Reads the jobs kept under `state`. What a stopped server left under way goes on when
    /// the worker runs ([`Desk::run`]).
    pub fn open(mut config: Config, state: &Path) -> std::io::Result<Arc<Self>> {
        // stills are made in image-desk now: the image models of the settings are not used
        let mut unused_settings = Vec::new();
        if config.image.take().is_some() {
            unused_settings.push("image");
            warn!(
                "the settings name image models (image), which are no longer used: stills are \
                 made in image-desk, whose finished pictures image_desk.url offers"
            );
        }
        let jobs_dir = state.join("jobs");
        let assets_dir = state.join(assets::DIR);
        let catalog_dir = state.join(crate::catalog::DIR);
        let refmods_file = state.join(refmod::STORE_FILE);
        let labels_file = state.join(LABELS);
        let holds_file = state.join(holding::HOLDS);
        let owed_dir = state.join(OWED);
        std::fs::create_dir_all(&jobs_dir)?;
        let holds = holding::kept(&holds_file)?;
        export::clear(state);
        let ffmpeg = export::tools();
        if !ffmpeg {
            info!("ffmpeg or ffprobe was not found: label export joining is unavailable");
        }
        let shelf = match std::fs::read_to_string(&labels_file) {
            Ok(text) => Shelf::read(&text).map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("{}: {e}", labels_file.display()),
                )
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Shelf::new(),
            Err(e) => return Err(e),
        };
        let assets_lib = load_assets_library(&assets_dir)?;
        let catalog_lib = load_catalog_library(&catalog_dir)?;
        let refmods_store = load_refmods_store(&refmods_file)?;
        let mut jobs = kept(&jobs_dir)?;
        jobs.sort_by(|a, b| {
            (a.created_unix, a.created_micros, &a.id).cmp(&(
                b.created_unix,
                b.created_micros,
                &b.id,
            ))
        });
        let http = reqwest::Client::new();
        let voice = config
            .voice
            .as_ref()
            .map(|cfg| crate::voice::VoiceClient::new(http.clone(), &cfg.url));
        let image_shelf = config
            .image_desk
            .as_ref()
            .map(|cfg| crate::image_desk::Client::new(http.clone(), &cfg.url));
        let desk = Self {
            comfy: Comfy::new(http.clone(), &config.comfyui),
            voice,
            image_shelf,
            unused_settings,
            config,
            state_dir: state.to_owned(),
            jobs_dir,
            labels_file,
            book: Mutex::new(Book { jobs, shelf }),
            assets_dir,
            assets: Mutex::new(assets_lib),
            catalog_dir,
            catalog: Mutex::new(catalog_lib),
            refmods_file,
            refmods: Mutex::new(refmods_store),
            traces: Mutex::new(Vec::new()),
            owing: Mutex::new(owed(&owed_dir)),
            owed_dir,
            wake: Notify::new(),
            wake_upscale: Notify::new(),
            running: Mutex::new(Vec::new()),
            words: Notify::new(),
            writing: Mutex::new(None),
            http,
            held: Mutex::new(Held::Unknown),
            seen: Mutex::new(Mark::Blind),
            exports_dir: state.join(export::DIR),
            exports: Mutex::new(export::Ledger::default()),
            joining: tokio::sync::Mutex::new(()),
            ffmpeg,
            queue_holds: Mutex::new(holds),
            holds_file,
            stirs: tokio::sync::watch::Sender::new(()),
        };
        desk.tidy()?;
        desk.let_go_of_ended();
        Ok(Arc::new(desk))
    }

    fn assets_lock(&self) -> MutexGuard<'_, Library> {
        self.assets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn keep_assets(&self, lib: &Library) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.assets_dir)?;
        keep_file(&self.assets_dir.join(assets::INDEX), lib.json().as_bytes())
    }

    /// Lists local reusable reference images, optionally filtered by `label`.
    #[must_use]
    pub fn assets(&self, label: Option<&str>) -> Vec<Asset> {
        self.assets_lock().list(label)
    }

    /// Returns the path of an asset image or its JPEG thumbnail.
    #[must_use]
    pub fn asset_file(&self, id: &str, thumb: bool) -> Option<PathBuf> {
        if !assets::is_id(id) {
            return None;
        }
        let lib = self.assets_lock();
        let asset = lib.get(id)?;
        let file = if thumb {
            asset.thumb()
        } else {
            asset.file.clone()
        };
        Some(self.assets_dir.join(file))
    }

    /// Adds a picture to the local asset library (deduplicating by SHA-256 content ID) and
    /// optionally tags it under `label`.
    pub async fn add_asset(
        &self,
        bytes: Vec<u8>,
        name: Option<String>,
        label: Option<&str>,
    ) -> Result<Asset, Refusal> {
        if let Some(label_id) = label
            && self.lock().shelf.get(label_id).is_none()
        {
            return Err(Refusal::NoSuchLabel);
        }
        let prepared = tokio::task::spawn_blocking(move || -> Result<_, String> {
            let kind = picture::inspect(&bytes)?;
            let small = picture::jpeg(&bytes, picture::THUMB_EDGE)?;
            let id = assets::id_of(&bytes);
            let file = format!("{id}.{}", kind.ext);
            let display = assets::clean_name(name.as_deref(), &file);
            Ok((id, file, display, kind, bytes, small))
        })
        .await
        .map_err(|e| Refusal::Picture {
            slot: "file".into(),
            message: e.to_string(),
        })?
        .map_err(|message| Refusal::Picture {
            slot: "file".into(),
            message,
        })?;
        let (id, file, display, kind, bytes, small) = prepared;
        self.register_asset_prepared(id, file, display, kind, &bytes, &small, label)
            .map_err(|e| Refusal::Storage(e.to_string()))
    }

    /// The templates a label kept of its stills, from the versions that made them, go with the
    /// label, and their pictures.
    fn drop_phrases(&self, id: &str) {
        let not_there = |e: std::io::Error| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Ok(())
            } else {
                Err(e)
            }
        };
        let phrases = self.state_dir.join(PHRASES);
        let gone = std::fs::remove_file(phrases.join(format!("{id}.json")))
            .or_else(not_there)
            .and_then(|()| std::fs::remove_dir_all(phrases.join(id)))
            .or_else(not_there);
        if let Err(e) = gone {
            warn!(label = %id, "the templates of a removed label are left: {e}");
        }
    }

    /// The sections of the settings that are there but no longer used (`image`).
    #[must_use]
    pub fn unused_settings(&self) -> &[&'static str] {
        &self.unused_settings
    }

    /// The decoupled still desk (`image_desk.url`), when it is configured.
    #[must_use]
    pub fn image_desk(&self) -> Option<&crate::image_desk::Client> {
        self.image_shelf.as_ref()
    }

    /// Copies the finished pictures `ids` of image-desk, in their order, into the local asset
    /// library under `label`: one asset for each picture, however often it is taken. A job
    /// that uses one keeps working whatever image-desk does with the picture later.
    pub async fn import_from_image_desk(
        &self,
        ids: &[u64],
        label: Option<&str>,
    ) -> Result<Vec<Asset>, Refusal> {
        let client = self
            .image_shelf
            .as_ref()
            .ok_or(Refusal::ImageDeskNotOffered)?;
        if let Some(label_id) = label
            && self.lock().shelf.get(label_id).is_none()
        {
            return Err(Refusal::NoSuchLabel);
        }
        let mut assets = Vec::with_capacity(ids.len());
        for &id in ids {
            let picture = client.whole(id).await.map_err(Refusal::ImageDesk)?;
            let name = format!("image-desk-{id}.png");
            assets.push(self.add_asset(picture.bytes, Some(name), label).await?);
        }
        Ok(assets)
    }

    /// Hands the picture of `source` in to image-desk's inbox, from `sender`, with what is asked
    /// of it (`note`), telling where it came from: the still or asset it is, or for a picture
    /// handed in by the page, the frame of a video it was drawn from (`frame`).
    pub async fn deposit_to_image_desk(
        &self,
        source: Source,
        frame: Option<&job::FrameSource>,
        note: &str,
        sender: &str,
    ) -> Result<crate::image_desk::Deposited, Refusal> {
        use crate::image_desk::{Handing, Whence, told};
        let client = self
            .image_shelf
            .as_ref()
            .ok_or(Refusal::ImageDeskNotOffered)?;
        let still = match &source {
            Source::Still { id, take } => Some((id.clone(), *take)),
            _ => None,
        };
        let (bytes, origin) = self
            .bytes(source)
            .map_err(|unread| unread.refusal("picture".into()))?;
        let refuse = |message: String| Refusal::Picture {
            slot: "picture".into(),
            message,
        };
        let kind = picture::inspect(&bytes).map_err(refuse)?;
        let name = origin.name.as_deref();
        let whence = if let Some((job, take)) = &still {
            Whence::Still { job, take: *take }
        } else if let Some(frame) = frame {
            Whence::Frame {
                job: &frame.job_id,
                take: frame.take,
                time: frame.time_secs,
            }
        } else if origin.asset.is_some() {
            Whence::Asset {
                name: name.unwrap_or_default(),
            }
        } else {
            Whence::Handed
        };
        let media = match kind.ext {
            "jpg" => "image/jpeg",
            "webp" => "image/webp",
            _ => "image/png",
        };
        let source = told(&whence);
        client
            .deposit(
                bytes,
                media,
                Handing {
                    sender,
                    note,
                    source: source.as_deref(),
                    name,
                },
            )
            .await
            .map_err(Refusal::ImageDesk)
    }

    /// Downloads an image from an HTTP(S) URL (automatically upgrading depot `/view/` and
    /// `/thumbs/` URLs to full-resolution `/files/` originals) and stores it in the local asset
    /// library under `label`.
    pub async fn add_asset_from_url(
        &self,
        url: &str,
        label: Option<&str>,
    ) -> Result<Asset, Refusal> {
        if let Some(label_id) = label
            && self.lock().shelf.get(label_id).is_none()
        {
            return Err(Refusal::NoSuchLabel);
        }
        let (primary, fallback) =
            export::resolve_picture_url(url).map_err(|message| Refusal::Picture {
                slot: "url".into(),
                message,
            })?;
        let fetched = match export::fetch_remote_bytes(&self.http, &primary).await {
            Ok(got) => Ok(got),
            Err(err) => {
                if let Some(alt) = fallback {
                    export::fetch_remote_bytes(&self.http, &alt)
                        .await
                        .map_err(|_| err)
                } else {
                    Err(err)
                }
            }
        };
        let (bytes, name) = fetched.map_err(|message| Refusal::Picture {
            slot: "url".into(),
            message,
        })?;
        self.add_asset(bytes, name, label).await
    }

    #[allow(clippy::too_many_arguments)]
    fn register_asset_prepared(
        &self,
        id: String,
        file: String,
        display: String,
        kind: picture::Kind,
        bytes: &[u8],
        small: &[u8],
        label: Option<&str>,
    ) -> std::io::Result<Asset> {
        let mut lib = self.assets_lock();
        let before = lib.clone();
        let (asset, is_new, changed) =
            lib.upsert(id, file, display, kind.width, kind.height, label, now());
        if is_new {
            std::fs::create_dir_all(&self.assets_dir)?;
            let main_path = self.assets_dir.join(&asset.file);
            let thumb_path = self.assets_dir.join(asset.thumb());
            if !main_path.is_file() {
                keep_file(&main_path, bytes)?;
            }
            if !thumb_path.is_file() {
                keep_file(&thumb_path, small)?;
            }
        }
        if changed && let Err(e) = self.keep_assets(&lib) {
            *lib = before;
            return Err(e);
        }
        Ok(asset)
    }

    /// Removes an asset from the local library and deletes its image and thumbnail files.
    pub fn delete_asset(&self, id: &str) -> Result<bool, String> {
        if !assets::is_id(id) {
            return Ok(false);
        }
        let mut lib = self.assets_lock();
        let before = lib.clone();
        let Some(removed) = lib.remove(id) else {
            return Ok(false);
        };
        if let Err(e) = self.keep_assets(&lib) {
            *lib = before;
            return Err(e.to_string());
        }
        let _ = std::fs::remove_file(self.assets_dir.join(&removed.file));
        let _ = std::fs::remove_file(self.assets_dir.join(removed.thumb()));
        Ok(true)
    }

    /// Lets go of the takes that were deleted while they were under way, and have ended
    /// without going: their job was not written down without them.
    fn let_go_of_ended(&self) {
        let ended: Vec<(String, u32)> = self
            .lock()
            .jobs
            .iter()
            .flat_map(|job| {
                let deleted = job.takes.iter();
                let ended = deleted.filter(|take| take.owed.discard && take.phase.finished());
                ended.map(|take| (job.id.clone(), take.n))
            })
            .collect();
        for (id, n) in ended {
            if let Err(e) = self.forget(&id, Which::Take(n)) {
                warn!(job = %id, take = n, "a take that ended stays, though it was deleted: {e:?}");
            }
        }
    }

    /// Puts in order what a stopped server left: a job under a label that is gone falls back to
    /// the default label, `formerly` model aliases are migrated, and unfinished ComfyUI cleanups
    /// are scheduled.
    fn tidy(&self) -> std::io::Result<()> {
        let mut book = self.lock();
        let Book { jobs, shelf } = &mut *book;
        let known = shelf.clone();
        let mut renamed = std::collections::BTreeMap::<(String, String), (usize, usize)>::new();
        for job in jobs.iter_mut() {
            let mut changed = false;
            for model in job.rename(&self.config.model, self.config.image.as_ref()) {
                let (jobs, takes) = renamed.entry((model.before, model.now)).or_default();
                *if model.take { takes } else { jobs } += 1;
                changed = true;
            }
            if shelf.get(&job.label).is_none() {
                job.label = label::default_id();
                changed = true;
            }
            let ready: Vec<u32> = job
                .takes
                .iter()
                .filter(|take| take.phase == Phase::Writing && job.ready_for(take))
                .map(|take| take.n)
                .collect();
            for take in &mut job.takes {
                if ready.contains(&take.n) {
                    take.phase = Phase::Queued;
                }
            }
            // a still that was being made when the desk stopped is not made any more
            if job.kind == Kind::Still {
                for take in &mut job.takes {
                    if !take.phase.finished() {
                        take.fail(Stage::Interrupted, STILLS_MOVED, now());
                        changed = true;
                    }
                }
            }
            if job.pictures_left
                || job
                    .takes
                    .iter()
                    .any(|take| take.owed.leftovers && take.phase.finished())
            {
                self.owe(job);
            }
            if changed {
                self.save(job);
            }
        }
        for ((before, now), (jobs, takes)) in renamed {
            info!(%before, %now, jobs, takes, "a model is called by its new name in the records");
        }
        if *shelf != known {
            self.keep_shelf(shelf)?;
        }
        Ok(())
    }

    /// Notes that a job's traces are to be taken out of ComfyUI when `clean_comfyui` is enabled.
    /// The worker does it between two jobs: a picture written over while ComfyUI makes another
    /// video with it would spoil that video.
    fn owe(&self, job: &Job) {
        self.traces
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(job.id.clone());
        self.wake_workers();
    }

    fn lock(&self) -> MutexGuard<'_, Book> {
        self.book
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// All jobs, newest first: the list that names no label.
    #[must_use]
    pub fn jobs(&self) -> Vec<Job> {
        let book = self.lock();
        book.jobs
            .iter()
            .rev()
            .filter(|job| book.shelf.shows(&job.label, None))
            .cloned()
            .collect()
    }

    /// The jobs under `label` in the order of the label, first to last, and that order;
    /// `None` when there is no such label.
    #[must_use]
    pub fn under(&self, label: &str) -> Option<(Vec<Job>, Arrangement)> {
        let book = self.lock();
        book.shelf.get(label)?;
        let jobs = order::arranged(&book.jobs, label);
        Some((
            jobs.into_iter().cloned().collect(),
            arrangement(&book.jobs, label),
        ))
    }

    /// Puts the jobs under a label in the order asked for, as far as it names them
    /// ([`order::settled`]), and answers with the order they have then. The places are
    /// written into the jobs' own records.
    pub fn rearrange(&self, label: &str, asked: &[String]) -> Result<Arrangement, Unchanged> {
        let mut book = self.lock();
        let Book { jobs, shelf } = &mut *book;
        shelf.get(label).ok_or(label::Refusal::NoSuchLabel)?;
        let before: Vec<(String, u64)> = order::arranged(jobs, label)
            .into_iter()
            .map(|job| (job.id.clone(), job.place))
            .collect();
        let current: Vec<&str> = before.iter().map(|(id, _)| id.as_str()).collect();
        let wanted = order::settled(&current, asked);
        let mut kept = Ok(());
        for (id, place) in order::places(&wanted) {
            let job = jobs.iter_mut().find(|job| job.id == id);
            let Some(job) = job.filter(|job| job.place != place) else {
                continue;
            };
            job.place = place;
            kept = self.record(job);
            if kept.is_err() {
                break;
            }
        }
        if let Err(e) = kept {
            // the order is as it was, here and in the records that were written
            for (id, place) in &before {
                let job = jobs.iter_mut().find(|job| job.id == *id);
                if let Some(job) = job.filter(|job| job.place != *place) {
                    job.place = *place;
                    self.save(job);
                }
            }
            return Err(Unchanged::Storage(e.to_string()));
        }
        Ok(arrangement(jobs, label))
    }

    /// Whether the decoupled voice studio (`voice.url`) is configured.
    #[must_use]
    pub fn voice_studio(&self) -> bool {
        self.voice.is_some()
    }

    /// Lists registered speakers from the configured voice studio (`irodori-server`).
    pub async fn voice_voices(&self) -> Result<Vec<crate::voice::VoiceItem>, String> {
        let Some(client) = self.voice.as_ref() else {
            return Err("voice studio is not configured".into());
        };
        client.voices().await
    }

    /// Lists saved speech generations from the configured voice studio (`irodori-server`).
    pub async fn voice_generations(&self) -> Result<Vec<crate::voice::VoiceGeneration>, String> {
        let Some(client) = self.voice.as_ref() else {
            return Err("voice studio is not configured".into());
        };
        client.generations().await
    }

    /// Fetches a saved generation's WAV audio bytes from the voice studio.
    pub async fn voice_generation_audio(&self, id: u64) -> Result<Vec<u8>, String> {
        let Some(client) = self.voice.as_ref() else {
            return Err("voice studio is not configured".into());
        };
        client.generation_audio(id).await
    }

    /// Fetches a registered speaker's sample WAV bytes from the voice studio.
    pub async fn voice_voice_audio(&self, id: u64) -> Result<Vec<u8>, String> {
        let Some(client) = self.voice.as_ref() else {
            return Err("voice studio is not configured".into());
        };
        client.voice_audio(id).await
    }

    /// Synthesizes a fixed-voice speech WAV via `POST /api/speech` on `irodori-server`.
    pub async fn voice_speech(
        &self,
        req: &crate::voice::SpeechRequest,
    ) -> Result<crate::voice::SpeechGenerated, String> {
        let Some(client) = self.voice.as_ref() else {
            return Err("voice studio is not configured".into());
        };
        client.speech(req).await
    }

    /// The video models on offer, and the one among them that is offered first: the first
    /// the settings name.
    #[must_use]
    pub fn models(&self) -> (&[Choice], &Choice) {
        let choices = &self.config.model.choices;
        // the settings are refused without a model
        let first = model::offered(choices).unwrap_or(&choices[0]);
        (choices, first)
    }

    /// The image models on offer, and the one among them that is offered first: the first
    /// the settings name. `None` when the settings offer no stills.
    #[must_use]
    pub fn image_models(&self) -> Option<(&[ImageChoice], &ImageChoice)> {
        let choices = &self.config.image.as_ref()?.choices;
        let first = model::offered(choices)?;
        Some((choices, first))
    }

    /// How many models the settings offer, video models, image models and upscaler together.
    fn on_offer(&self) -> usize {
        let images = self.config.image.as_ref();
        self.config.model.choices.len()
            + images.map_or(0, |image| {
                image.choices.len()
                    + usize::from(image.upscale.is_some())
                    + usize::from(image.background_removal.is_some())
            })
            + usize::from(self.config.upscale.is_some())
    }

    /// Notes what the desk knows about the model in ComfyUI's memory.
    fn holds(&self, held: Held) {
        *self
            .held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = held;
    }

    fn seen(&self) -> MutexGuard<'_, Mark> {
        self.seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Notes that the desk queued prompt `id` after it last looked at ComfyUI: it is the desk's
    /// own also when the take is deleted.
    fn note_queued(&self, id: &str) {
        if let Mark::Seen { queued, .. } = &mut *self.seen() {
            *queued = Some(id.to_owned());
        }
    }

    /// Notes that ComfyUI holds nothing of prompt `id`, neither in its queue nor in its
    /// history: what the desk saw before it queued that is on top of the history again.
    fn gone_from_comfyui(&self, id: &str) {
        let mut seen = self.seen();
        *seen = model::took_out(seen.clone(), id);
    }

    /// Whether prompt `id` is one the desk queued for a take.
    fn ours(&self, id: &str) -> bool {
        let book = self.lock();
        let takes = book.jobs.iter().flat_map(|job| &job.takes);
        takes
            .filter_map(|take| take.prompt_id.as_deref())
            .any(|prompt| prompt == id)
    }

    /// How many jobs there are, under all the labels.
    #[must_use]
    pub fn count(&self) -> usize {
        self.lock().jobs.len()
    }

    #[must_use]
    pub fn job(&self, id: &str) -> Option<Job> {
        self.lock().jobs.iter().find(|job| job.id == id).cloned()
    }

    /// How many takes the jobs have, under all the labels.
    #[must_use]
    pub fn takes(&self) -> usize {
        self.lock().jobs.iter().map(|job| job.takes.len()).sum()
    }

    /// Every label, in the order of the tabs, with the number of jobs under it and the
    /// number of finished videos among them: the ones an export joins.
    #[must_use]
    pub fn labels(&self) -> Vec<(Label, usize, usize)> {
        let book = self.lock();
        book.shelf
            .all()
            .iter()
            .map(|label| {
                let jobs = book.jobs.iter().filter(|job| job.label == label.id).count();
                let videos = join::sequence(&book.jobs, &label.id).len();
                (label.clone(), jobs, videos)
            })
            .collect()
    }

    fn keep_shelf(&self, labels: &Shelf) -> std::io::Result<()> {
        keep_file(&self.labels_file, labels.json().as_bytes())
    }

    pub fn add_label(&self, name: &str) -> Result<Label, Unchanged> {
        let mut book = self.lock();
        let id = book.shelf.fresh_id(&stamp(), noise());
        let label = book.shelf.add(id, name)?;
        if let Err(e) = self.keep_shelf(&book.shelf) {
            let _ = book.shelf.remove(&label.id, 0);
            return Err(Unchanged::Storage(e.to_string()));
        }
        Ok(label)
    }

    /// Gives a label another name.
    pub fn change_label(&self, id: &str, name: Option<&str>) -> Result<Label, Unchanged> {
        let mut book = self.lock();
        let before = book.shelf.clone();
        let label = book.shelf.change(id, name)?;
        if before.get(id) != Some(&label) {
            self.stop_exports(|order| order.label == id);
        }
        if let Err(e) = self.keep_shelf(&book.shelf) {
            book.shelf = before;
            return Err(Unchanged::Storage(e.to_string()));
        }
        Ok(label)
    }

    /// Reorders the labels by id and persists the new tab order.
    pub fn rearrange_labels(
        &self,
        order: &[String],
    ) -> Result<Vec<(Label, usize, usize)>, Unchanged> {
        let mut book = self.lock();
        let before = book.shelf.clone();
        if book.shelf.reorder(order)
            && let Err(e) = self.keep_shelf(&book.shelf)
        {
            book.shelf = before;
            return Err(Unchanged::Storage(e.to_string()));
        }
        Ok(book
            .shelf
            .all()
            .iter()
            .map(|label| {
                let jobs = book.jobs.iter().filter(|job| job.label == label.id).count();
                let videos = join::sequence(&book.jobs, &label.id).len();
                (label.clone(), jobs, videos)
            })
            .collect())
    }

    /// Removes a label no job is under.
    pub fn remove_label(&self, id: &str) -> Result<(), Unchanged> {
        let mut book = self.lock();
        let Book { jobs, shelf } = &mut *book;
        let before = shelf.clone();
        shelf.remove(id, jobs.iter().filter(|job| job.label == id).count())?;
        if let Err(e) = self.keep_shelf(shelf) {
            *shelf = before;
            return Err(Unchanged::Storage(e.to_string()));
        }
        self.drop_exports(id);
        self.drop_phrases(id);
        drop(book);
        let mut lib = self.assets_lock();
        if lib.drop_label(id)
            && let Err(e) = self.keep_assets(&lib)
        {
            warn!(label = %id, "asset labels could not be updated after label removal: {e}");
        }
        Ok(())
    }

    /// Puts a job under another label, after the jobs that are under it.
    pub fn relabel(&self, id: &str, label: &str) -> Result<Job, Unchanged> {
        let mut book = self.lock();
        let Book { jobs, shelf } = &mut *book;
        shelf.get(label).ok_or(label::Refusal::NoSuchLabel)?;
        let last = order::entering(jobs, label);
        let job = jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Unchanged::NoSuchJob)?;
        let (from, place) = (job.label.clone(), job.place);
        if from != label {
            self.stop_exports(|order| order.joins(id).is_some());
            job.place = last;
        }
        label.clone_into(&mut job.label);
        if let Err(e) = self.record(job) {
            job.label = from;
            job.place = place;
            return Err(Unchanged::Storage(e.to_string()));
        }
        Ok(job.clone())
    }

    /// Where a job's files are.
    fn dir(&self, job: &Job) -> PathBuf {
        self.jobs_dir.join(&job.id)
    }

    /// Removes local intermediate clip/latent/joined files kept in `job`'s directory for take `n`.
    fn remove_chain_files(&self, job: &Job, n: u32) {
        let dir = self.dir(job);
        let prefix = format!("chain-t{n}-");
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&prefix) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// Reads one of a job's files, wherever the job lies at the moment.
    fn read(&self, id: &str, file: &str) -> std::io::Result<Vec<u8>> {
        let book = self.lock();
        let job = book
            .jobs
            .iter()
            .find(|job| job.id == id)
            .ok_or(std::io::ErrorKind::NotFound)?;
        std::fs::read(self.dir(job).join(file))
    }

    /// Writes the job down, where its files are.
    fn record(&self, job: &Job) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(job)?;
        keep_file(&self.dir(job).join("job.json"), text.as_bytes())
    }

    fn save(&self, job: &Job) {
        if let Err(e) = self.record(job) {
            warn!(job = %job.id, "could not keep the job: {e}");
        }
    }

    fn update(&self, id: &str, change: impl FnOnce(&mut Job)) -> Option<Job> {
        let mut book = self.lock();
        let job = book.jobs.iter_mut().find(|job| job.id == id)?;
        change(job);
        self.save(job);
        Some(job.clone())
    }

    /// Changes take `n` of a job, and writes the job down.
    fn update_take(&self, id: &str, n: u32, change: impl FnOnce(&mut Take)) -> Option<Take> {
        let mut book = self.lock();
        let job = book.jobs.iter_mut().find(|job| job.id == id)?;
        let take = job.take_mut(n)?;
        change(take);
        let take = take.clone();
        self.save(job);
        Some(take)
    }

    /// The file of one of a job's pictures, or of its small copy.
    #[must_use]
    pub fn picture(&self, id: &str, file: &str) -> Option<PathBuf> {
        let job = self.job(id)?;
        job.has(file).then(|| self.dir(&job).join(file))
    }

    /// The file a job made, when the job is one of `kind`: the video, or the still, of its
    /// take `take`, or of the take it uses.
    #[must_use]
    pub fn made(&self, id: &str, take: Option<u32>, kind: Kind) -> Option<PathBuf> {
        let job = self.job(id).filter(|job| job.kind == kind)?;
        let take = match take {
            Some(n) => job.take(n).filter(|take| take.phase == Phase::Done)?,
            None => job.using()?,
        };
        self.video_of(&job, take)
    }

    /// Where what a take made lies, a video or a still.
    fn video_of(&self, job: &Job, take: &Take) -> Option<PathBuf> {
        self.lies(job, take.video.as_deref()?)
    }

    /// Where a file a take made lies: always inside the job's directory.
    fn lies(&self, job: &Job, made: &str) -> Option<PathBuf> {
        job::is_kept_output(made).then(|| self.dir(job).join(made))
    }

    /// The picture step `k` (from 1) of a still of steps made on the way to the still of its
    /// take `n`, once the take is made.
    #[must_use]
    pub fn midway(&self, id: &str, n: u32, k: usize) -> Option<PathBuf> {
        let job = self.job(id)?;
        let take = job.take(n).filter(|take| take.phase == Phase::Done)?;
        let made = take.midway.get(k.checked_sub(1)?)?;
        self.lies(&job, made)
    }

    fn refmods_lock(&self) -> MutexGuard<'_, refmod::Store> {
        self.refmods
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn keep_refmods(&self, store: &refmod::Store) -> std::io::Result<()> {
        keep_file(&self.refmods_file, store.json().as_bytes())
    }

    /// Lists available `RefMod` bundles visible under `video.refmod_dirs` (excluding hidden
    /// built-ins), enriched with `.safetensors` header info, ComfyUI library stats, and local
    /// `refmods.json` metadata.
    pub async fn refmods(&self) -> (bool, Vec<RefmodItem>) {
        let (available, raw_names) = self.comfy.refmods().await;
        if !available {
            return (false, Vec::new());
        }
        let lib_entries = self.comfy.refmods_library().await;
        let lib_map: std::collections::HashMap<&str, &crate::comfy::RefmodLibraryEntry> =
            lib_entries.iter().map(|e| (e.name.as_str(), e)).collect();
        let store = self.refmods_lock().clone();
        let assets = self.assets_lock().clone();
        let allowed_dirs = &self.config.video.refmod_dirs;
        let save_dir = self.config.video.refmod_save_dir.as_str();
        let root = self.config.video.refmods_dir.as_deref();

        let items = raw_names
            .into_iter()
            .filter(|name| refmod::allowed_in_dirs(name, allowed_dirs) && !store.is_hidden(name))
            .map(|name| {
                let lib_entry = lib_map.get(name.as_str()).copied();
                build_refmod_item(name, root, save_dir, &store, &assets, lib_entry)
            })
            .collect();
        (true, items)
    }

    async fn wait_refmod_prompt(&self, queued_id: &str) -> Result<Vec<String>, RefmodCreateError> {
        let deadline = tokio::time::Instant::now() + Duration::from_mins(3);
        loop {
            match self.comfy.look(queued_id).await {
                Ok(crate::comfy::Progress::Done(files)) => return Ok(files),
                Ok(crate::comfy::Progress::Failed(msg)) => {
                    return Err(RefmodCreateError::Comfyui(msg));
                }
                Ok(crate::comfy::Progress::Working | crate::comfy::Progress::Unknown) => {
                    if tokio::time::Instant::now() >= deadline {
                        return Err(RefmodCreateError::Comfyui(
                            "timed out waiting for RefMod prompt".into(),
                        ));
                    }
                    crate::pace::wait(Duration::from_millis(250)).await;
                }
                Err(msg) => return Err(RefmodCreateError::Comfyui(msg)),
            }
        }
    }

    async fn clean_refmod_comfy(&self, queued_id: &str, uploaded: &[String]) {
        if !self.config.clean_comfyui {
            return;
        }
        let _ = self.comfy.forget(queued_id).await;
        for name in uploaded {
            let _ = self.comfy.upload(name, picture::blank()).await;
        }
    }

    async fn describe_refmod(&self, name: &str, sights: &[rewrite::Sight]) -> String {
        if sights.is_empty() {
            return String::new();
        }
        let body = rewrite::describe_refmod_body(self.config.llm.model.as_deref(), name, sights);
        match self.chat(&body, Duration::from_secs(45)).await {
            Ok(reply) => match rewrite::read_refmod_description(&reply) {
                Ok(desc) => desc,
                Err(err) => {
                    warn!(refmod = %name, "could not parse auto RefMod description: {err}");
                    String::new()
                }
            },
            Err(err) => {
                warn!(refmod = %name, "could not generate auto RefMod description: {err}");
                String::new()
            }
        }
    }

    /// Resolves `(name, description)` appearance hints for active `RefMod`s on a video job.
    async fn refmod_hints(&self, names: &[String]) -> Vec<(String, String)> {
        if names.is_empty() {
            return Vec::new();
        }
        let store = self.refmods_lock().clone();
        let root = self.config.video.refmods_dir.as_deref();
        let mut hints: Vec<(String, Option<String>)> = Vec::with_capacity(names.len());
        let mut need_lib = false;
        for name in names {
            if let Some(entry) = store.get(name) {
                hints.push((name.clone(), Some(entry.description.clone())));
                continue;
            }
            if let Some(desc) = root
                .and_then(|r| refmod::safe_mod_file(r, name))
                .filter(|p| p.is_file())
                .and_then(|p| refmod::read_safetensors_meta_file(&p))
                .and_then(|m| m.description)
                .filter(|d| !d.is_empty())
            {
                hints.push((name.clone(), Some(desc)));
                continue;
            }
            need_lib = true;
            hints.push((name.clone(), None));
        }
        if need_lib {
            let lib_entries = self.comfy.refmods_library().await;
            let lib_map: std::collections::HashMap<&str, &crate::comfy::RefmodLibraryEntry> =
                lib_entries.iter().map(|e| (e.name.as_str(), e)).collect();
            for (name, slot) in &mut hints {
                if slot.is_none()
                    && let Some(entry) = lib_map.get(name.as_str())
                    && entry.kind != "bundle"
                    && !entry.description.is_empty()
                {
                    *slot = Some(entry.description.clone());
                }
            }
        }
        hints
            .into_iter()
            .filter_map(|(name, desc)| {
                let d = desc?.trim().to_owned();
                (!d.is_empty()).then_some((name, d))
            })
            .collect()
    }

    /// Encodes 1..=[`shot::MAX_REFMOD_IMAGES`] pictures into a reusable `Full Reference`
    /// `.safetensors` `RefMod` bundle via ComfyUI's `MiniMaxH3RefModExtract` node.
    pub async fn create_refmod(
        &self,
        name: &str,
        sources: Vec<Source>,
        resolution: u32,
        description: Option<&str>,
        auto_describe: bool,
        create_only: bool,
    ) -> Result<(String, Vec<RefmodItem>), RefmodCreateError> {
        let trimmed = name.trim();
        if !shot::valid_new_refmod_name(trimmed) {
            return Err(RefmodCreateError::BadName);
        }
        let save_dir = self.config.video.refmod_save_dir.as_str();
        let qualified = refmod::qualified_name(save_dir, trimmed);
        if create_only {
            let exists_on_disk = self
                .config
                .video
                .refmods_dir
                .as_deref()
                .and_then(|r| refmod::safe_mod_file(r, &qualified))
                .is_some_and(|p| p.is_file());
            if exists_on_disk {
                return Err(RefmodCreateError::AlreadyExists);
            }
            let (_, existing) = self.comfy.refmods().await;
            if existing.iter().any(|n| n == &qualified) {
                return Err(RefmodCreateError::AlreadyExists);
            }
        }
        self.bake_refmod(
            trimmed,
            save_dir,
            &qualified,
            sources,
            resolution,
            description,
            auto_describe,
        )
        .await
    }

    /// Overwrites an existing managed `RefMod` in place by re-running `MiniMaxH3RefModExtract`
    /// with updated source images, resolution, and description.
    pub async fn rebake_refmod(
        &self,
        name: &str,
        sources: Vec<Source>,
        resolution: u32,
        description: Option<&str>,
        auto_describe: bool,
    ) -> Result<(String, Vec<RefmodItem>), RefmodCreateError> {
        if !shot::valid_refmod_name(name) {
            return Err(RefmodCreateError::BadName);
        }
        if !refmod::allowed_in_dirs(name, &self.config.video.refmod_dirs) {
            return Err(RefmodCreateError::NotAllowed);
        }
        let save_dir = self.config.video.refmod_save_dir.as_str();
        if refmod::dir_of(name) != save_dir {
            return Err(RefmodCreateError::NotAllowed);
        }
        let can_manage = self
            .config
            .video
            .refmods_dir
            .as_deref()
            .and_then(|r| refmod::safe_mod_file(r, name))
            .is_some_and(|p| p.is_file());
        if !can_manage {
            return Err(RefmodCreateError::NotManaged);
        }
        let stem = refmod::stem_of(name);
        self.bake_refmod(
            stem,
            save_dir,
            name,
            sources,
            resolution,
            description,
            auto_describe,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn bake_refmod(
        &self,
        stem: &str,
        subfolder: &str,
        qualified: &str,
        sources: Vec<Source>,
        resolution: u32,
        description: Option<&str>,
        auto_describe: bool,
    ) -> Result<(String, Vec<RefmodItem>), RefmodCreateError> {
        if sources.is_empty() {
            return Err(RefmodCreateError::EmptyImages);
        }
        if sources.len() > shot::MAX_REFMOD_IMAGES {
            return Err(RefmodCreateError::TooManyImages(shot::MAX_REFMOD_IMAGES));
        }
        if !(256..=2048).contains(&resolution) || !resolution.is_multiple_of(64) {
            return Err(RefmodCreateError::BadResolution);
        }
        let user_desc = description
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let need_auto = auto_describe && user_desc.is_none();
        let (uploaded, asset_ids, sights) = self
            .prepare_refmod_sources(stem, qualified, sources, need_auto)
            .await?;
        let final_desc = match user_desc {
            Some(d) => d,
            None if need_auto => self.describe_refmod(stem, &sights).await,
            None => String::new(),
        };
        let graph = shot::refmod_extract_graph(
            &self.config.model.video_vae,
            stem,
            subfolder,
            &final_desc,
            &uploaded,
            resolution,
        );
        let pid = job::prompt_id(&format!("refmod-{stem}"), now_nanos());
        let queued_id = match self.comfy.submit(&graph, &pid).await {
            Ok(id) => id,
            Err(unsent) => {
                if self.config.clean_comfyui {
                    for name in &uploaded {
                        let _ = self.comfy.upload(name, picture::blank()).await;
                    }
                }
                let message = match unsent {
                    crate::comfy::Unsent::Refused(m) | crate::comfy::Unsent::Unanswered(m) => m,
                };
                return Err(RefmodCreateError::Comfyui(message));
            }
        };
        let waited = self.wait_refmod_prompt(&queued_id).await;
        self.clean_refmod_comfy(&queued_id, &uploaded).await;
        waited?;
        {
            let now_ts = now();
            let mut store = self.refmods_lock();
            store.upsert(refmod::Entry {
                name: qualified.to_owned(),
                description: final_desc,
                assets: asset_ids,
                resolution: Some(resolution),
                category: String::new(),
                tags: Vec::new(),
                created_unix: now_ts,
                updated_unix: now_ts,
            });
            if let Err(err) = self.keep_refmods(&store) {
                warn!(refmod = %qualified, "could not persist refmods store: {err}");
            }
        }
        let (_, items) = self.refmods().await;
        Ok((qualified.to_owned(), items))
    }

    /// Translates a Japanese appearance memo into English, or revises an existing English `RefMod`
    /// description according to Japanese instructions, returning both English and Japanese preview.
    pub async fn translate_refmod_description(
        &self,
        text: &str,
        current: Option<&str>,
        name: Option<&str>,
    ) -> Result<rewrite::RefmodSummary, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("translation text is empty".into());
        }
        let body = rewrite::translate_refmod_description_body(
            self.config.llm.model.as_deref(),
            trimmed,
            current,
            name,
        );
        let reply = self.chat(&body, Duration::from_secs(45)).await?;
        rewrite::read_refmod_summary(&reply)
    }

    /// Translates a short Japanese directing cue into one concise English timeline sentence for
    /// splicing into an existing video prompt (optionally anchored to `context` for subject naming).
    pub async fn translate_cue(&self, text: &str, context: Option<&str>) -> Result<String, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("cue text is empty".into());
        }
        let body = rewrite::translate_cue_body(self.config.llm.model.as_deref(), trimmed, context);
        let reply = self.chat(&body, Duration::from_secs(45)).await?;
        rewrite::read_translated_cue(&reply)
    }

    /// Inspects up to 4 reference images with the local vision LLM (without baking or uploading to
    /// ComfyUI) to draft an English `RefMod` appearance summary and Japanese confirmation text.
    pub async fn describe_refmod_preview(
        &self,
        sources: Vec<Source>,
        name: Option<&str>,
    ) -> Result<rewrite::RefmodSummary, RefmodCreateError> {
        if sources.is_empty() {
            return Err(RefmodCreateError::EmptyImages);
        }
        if sources.len() > shot::MAX_REFMOD_IMAGES {
            return Err(RefmodCreateError::TooManyImages(shot::MAX_REFMOD_IMAGES));
        }
        let mut sights = Vec::new();
        for (idx, source) in sources.into_iter().take(4).enumerate() {
            let slot = format!("ref{}", idx + 1);
            let (bytes, _) = self.bytes(source).map_err(|unread| match unread {
                Unread::Gone(message) => RefmodCreateError::PictureGone {
                    slot: slot.clone(),
                    message,
                },
                Unread::Unusable(message) => RefmodCreateError::Picture {
                    slot: slot.clone(),
                    message,
                },
            })?;
            let sight_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
                picture::inspect(&bytes)?;
                picture::jpeg(&bytes, picture::SIGHT_EDGE)
            })
            .await
            .map_err(|e| RefmodCreateError::Picture {
                slot: slot.clone(),
                message: e.to_string(),
            })?
            .map_err(|message| RefmodCreateError::Picture { slot, message })?;
            sights.push(rewrite::Sight {
                role: rewrite::Role::Reference(sights.len() + 1),
                data_url: picture::data_url(&sight_bytes),
            });
        }
        let body = rewrite::describe_refmod_body(
            self.config.llm.model.as_deref(),
            name.unwrap_or(""),
            &sights,
        );
        let reply = self
            .chat(&body, Duration::from_mins(1))
            .await
            .map_err(RefmodCreateError::Llm)?;
        rewrite::read_refmod_summary(&reply).map_err(RefmodCreateError::Llm)
    }

    /// Instantly duplicates a managed `RefMod` `.safetensors` file and its stored metadata into
    /// this instance's configured `refmod_save_dir` under `new_name` without re-baking.
    pub async fn clone_refmod(
        &self,
        source_name: &str,
        new_name: &str,
    ) -> Result<(String, Vec<RefmodItem>), RefmodCreateError> {
        if !shot::valid_refmod_name(source_name) {
            return Err(RefmodCreateError::BadName);
        }
        if !refmod::allowed_in_dirs(source_name, &self.config.video.refmod_dirs) {
            return Err(RefmodCreateError::NotAllowed);
        }
        let trimmed = new_name.trim();
        if !shot::valid_new_refmod_name(trimmed) {
            return Err(RefmodCreateError::BadName);
        }
        let Some(root) = self.config.video.refmods_dir.as_deref() else {
            return Err(RefmodCreateError::NotManaged);
        };
        let Some(src_file) = refmod::safe_mod_file(root, source_name).filter(|p| p.is_file())
        else {
            return Err(RefmodCreateError::NotManaged);
        };
        let save_dir = self.config.video.refmod_save_dir.as_str();
        let qualified = refmod::qualified_name(save_dir, trimmed);
        if refmod::safe_mod_file(root, &qualified).is_some_and(|p| p.exists()) {
            return Err(RefmodCreateError::AlreadyExists);
        }
        let (_, existing) = self.comfy.refmods().await;
        if existing.iter().any(|n| n == &qualified) {
            return Err(RefmodCreateError::AlreadyExists);
        }
        let fallback_desc =
            refmod::read_safetensors_meta_file(&src_file).and_then(|m| m.description);
        refmod::clone_mod_files(root, source_name, &qualified)
            .map_err(RefmodCreateError::Comfyui)?;
        {
            let mut store = self.refmods_lock();
            store.clone_entry(source_name, &qualified, fallback_desc.as_deref(), now());
            if let Err(err) = self.keep_refmods(&store) {
                warn!(refmod = %qualified, "could not persist cloned refmod metadata: {err}");
            }
        }
        let (_, items) = self.refmods().await;
        Ok((qualified, items))
    }

    async fn store_decoded_refmod_files(
        &self,
        name: &str,
        stem: &str,
        ordered: &[String],
    ) -> Result<Vec<String>, RefmodCreateError> {
        let mut asset_ids = Vec::with_capacity(ordered.len());
        for (pos, rel) in ordered.iter().enumerate() {
            let bytes = self
                .comfy
                .fetch_view(rel)
                .await
                .map_err(RefmodCreateError::Comfyui)?;
            let display_hint = format!("{stem}_ref{}.png", pos + 1);
            let prepared = tokio::task::spawn_blocking(move || -> Result<_, String> {
                let kind = picture::inspect(&bytes)?;
                let small = picture::jpeg(&bytes, picture::THUMB_EDGE)?;
                let id = assets::id_of(&bytes);
                let file = format!("{id}.{}", kind.ext);
                let display = assets::clean_name(Some(&display_hint), &file);
                Ok((id, file, display, kind, bytes, small))
            })
            .await
            .map_err(|e| RefmodCreateError::Comfyui(e.to_string()))?
            .map_err(RefmodCreateError::Comfyui)?;
            let (id, asset_file, display, kind, bytes, small) = prepared;
            match self.register_asset_prepared(id, asset_file, display, kind, &bytes, &small, None)
            {
                Ok(asset) => asset_ids.push(asset.id),
                Err(err) => {
                    warn!(refmod = %name, "could not register decoded RefMod asset: {err}");
                }
            }
        }
        Ok(asset_ids)
    }

    /// Decodes the visual latent tensors (`ref_0..ref_N`) inside an existing `.safetensors`
    /// `RefMod` through `MiniMaxH3RefModInspect` + `minimax_h3_video_vae_fp16`, registers the
    /// resulting PNGs as local assets, and links them to the `RefMod` in `refmods.json`.
    pub async fn decode_refmod(
        &self,
        name: &str,
    ) -> Result<(String, Vec<RefmodItem>), RefmodCreateError> {
        if !shot::valid_refmod_name(name) {
            return Err(RefmodCreateError::BadName);
        }
        if !refmod::allowed_in_dirs(name, &self.config.video.refmod_dirs) {
            return Err(RefmodCreateError::NotAllowed);
        }
        let (available, known) = self.comfy.refmods().await;
        if !available || !known.iter().any(|n| n == name) {
            return Err(RefmodCreateError::Comfyui(format!(
                "RefMod {name:?} is not available in ComfyUI"
            )));
        }
        let file_meta = self
            .config
            .video
            .refmods_dir
            .as_deref()
            .and_then(|r| refmod::safe_mod_file(r, name))
            .filter(|p| p.is_file())
            .and_then(|p| refmod::read_safetensors_meta_file(&p));
        let mut indices = if let Some(meta) = &file_meta {
            meta.visual_indices.clone()
        } else {
            let lib = self.comfy.refmods_library().await;
            let entry = lib.iter().find(|e| e.name == name);
            if entry.is_some_and(|e| e.kind == "audio") {
                Vec::new()
            } else {
                vec![0]
            }
        };
        if indices.is_empty() {
            return Err(RefmodCreateError::EmptyImages);
        }
        indices.truncate(shot::MAX_REFMOD_IMAGES);

        let stem = refmod::stem_of(name);
        let prefix_stem = format!("refmod-dec-{}", now_nanos());
        let graph =
            shot::refmod_decode_graph(&self.config.model.video_vae, name, &indices, &prefix_stem);
        let pid = job::prompt_id(&format!("refmod-decode-{stem}"), now_nanos());
        let queued_id = self.comfy.submit(&graph, &pid).await.map_err(|unsent| {
            let message = match unsent {
                crate::comfy::Unsent::Refused(m) | crate::comfy::Unsent::Unanswered(m) => m,
            };
            RefmodCreateError::Comfyui(message)
        })?;
        let files = match self.wait_refmod_prompt(&queued_id).await {
            Ok(files) => files,
            Err(err) => {
                self.clean_refmod_comfy(&queued_id, &[]).await;
                return Err(err);
            }
        };
        let ordered = shot::order_decoded_refmod_files(&files, &prefix_stem);
        if ordered.is_empty() {
            self.clean_refmod_comfy(&queued_id, &[]).await;
            return Err(RefmodCreateError::Comfyui(
                "ComfyUI finished decoding RefMod without returning images".into(),
            ));
        }
        let stored = self.store_decoded_refmod_files(name, stem, &ordered).await;
        self.clean_refmod_comfy(&queued_id, &[]).await;
        let asset_ids = stored?;
        if asset_ids.is_empty() {
            return Err(RefmodCreateError::Comfyui(
                "could not store decoded RefMod preview images".into(),
            ));
        }
        {
            let now_ts = now();
            let mut store = self.refmods_lock();
            if store.get(name).is_none()
                && let Some(desc) = file_meta
                    .as_ref()
                    .and_then(|m| m.description.as_deref())
                    .filter(|d| !d.is_empty())
            {
                store.set_description(name, desc, now_ts);
            }
            store.set_assets(name, asset_ids, now_ts);
            if let Err(err) = self.keep_refmods(&store) {
                warn!(refmod = %name, "could not persist decoded refmod assets: {err}");
            }
        }
        let (_, items) = self.refmods().await;
        Ok((name.to_owned(), items))
    }

    /// Renames a managed `RefMod` file and/or updates its saved appearance summary and catalog metadata.
    pub async fn update_refmod(
        &self,
        name: &str,
        new_name: Option<&str>,
        description: Option<&str>,
        category: Option<String>,
        tags: Option<Vec<String>>,
    ) -> Result<(String, Vec<RefmodItem>), RefmodManageError> {
        if !shot::valid_refmod_name(name) {
            return Err(RefmodManageError::BadName);
        }
        if !refmod::allowed_in_dirs(name, &self.config.video.refmod_dirs) {
            return Err(RefmodManageError::NotAllowed);
        }
        let mut current = name.to_owned();
        if let Some(raw_new) = new_name {
            let stem = raw_new.trim();
            if !shot::valid_new_refmod_name(stem) {
                return Err(RefmodManageError::BadName);
            }
            let target = refmod::qualified_name(refmod::dir_of(name), stem);
            if target != current {
                let root = self
                    .config
                    .video
                    .refmods_dir
                    .as_deref()
                    .ok_or(RefmodManageError::NotManaged)?;
                refmod::rename_mod_files(root, &current, &target).map_err(|msg| {
                    if msg.contains("already exists") {
                        RefmodManageError::AlreadyExists
                    } else if msg.contains("not found") {
                        RefmodManageError::NotManaged
                    } else {
                        RefmodManageError::Storage(msg)
                    }
                })?;
                let mut store = self.refmods_lock();
                store.rename(&current, &target);
                self.keep_refmods(&store)
                    .map_err(|e| RefmodManageError::Storage(e.to_string()))?;
                current = target;
            }
        }
        if let Some(desc) = description {
            let mut store = self.refmods_lock();
            store.set_description(&current, desc, now());
            self.keep_refmods(&store)
                .map_err(|e| RefmodManageError::Storage(e.to_string()))?;
        }
        if category.is_some() || tags.is_some() {
            let mut store = self.refmods_lock();
            store.set_catalog(&current, category, tags, now());
            self.keep_refmods(&store)
                .map_err(|e| RefmodManageError::Storage(e.to_string()))?;
        }
        let (_, items) = self.refmods().await;
        Ok((current, items))
    }

    /// Deletes a managed `RefMod` file from disk, or hides a built-in example from this desk.
    pub async fn delete_refmod(&self, name: &str) -> Result<Vec<RefmodItem>, RefmodManageError> {
        if !shot::valid_refmod_name(name) {
            return Err(RefmodManageError::BadName);
        }
        if !refmod::allowed_in_dirs(name, &self.config.video.refmod_dirs) {
            return Err(RefmodManageError::NotAllowed);
        }
        let deleted_file = if let Some(root) = self.config.video.refmods_dir.as_deref() {
            refmod::delete_mod_files(root, name).map_err(RefmodManageError::Storage)?
        } else {
            false
        };
        {
            let mut store = self.refmods_lock();
            if deleted_file {
                store.remove(name);
            } else {
                store.hide(name);
            }
            self.keep_refmods(&store)
                .map_err(|e| RefmodManageError::Storage(e.to_string()))?;
        }
        let (_, items) = self.refmods().await;
        Ok(items)
    }

    async fn prepare_refmod_sources(
        &self,
        trimmed: &str,
        qualified: &str,
        sources: Vec<Source>,
        collect_sights: bool,
    ) -> Result<(Vec<String>, Vec<String>, Vec<rewrite::Sight>), RefmodCreateError> {
        let mut uploaded = Vec::with_capacity(sources.len());
        let mut asset_ids = Vec::with_capacity(sources.len());
        let mut sights = Vec::new();
        for (idx, source) in sources.into_iter().enumerate() {
            let slot = format!("ref{}", idx + 1);
            let (bytes, origin) = self.bytes(source).map_err(|unread| match unread {
                Unread::Gone(message) => RefmodCreateError::PictureGone {
                    slot: slot.clone(),
                    message,
                },
                Unread::Unusable(message) => RefmodCreateError::Picture {
                    slot: slot.clone(),
                    message,
                },
            })?;
            let need_sight = collect_sights && sights.len() < 4;
            let origin_name = origin.name.clone();
            let prepared = tokio::task::spawn_blocking(move || -> Result<_, String> {
                let kind = picture::inspect(&bytes)?;
                let small = picture::jpeg(&bytes, picture::THUMB_EDGE)?;
                let sight = if need_sight {
                    Some(picture::jpeg(&bytes, picture::SIGHT_EDGE)?)
                } else {
                    None
                };
                let id = assets::id_of(&bytes);
                let file = format!("{id}.{}", kind.ext);
                let display = assets::clean_name(origin_name.as_deref(), &file);
                Ok((id, file, display, kind, bytes, small, sight))
            })
            .await
            .map_err(|e| RefmodCreateError::Picture {
                slot: slot.clone(),
                message: e.to_string(),
            })?
            .map_err(|message| RefmodCreateError::Picture { slot, message })?;
            let (id, asset_file, display, kind, bytes, small, sight_bytes) = prepared;
            match self.register_asset_prepared(id, asset_file, display, kind, &bytes, &small, None)
            {
                Ok(asset) => asset_ids.push(asset.id),
                Err(err) => {
                    warn!(refmod = %qualified, "could not register RefMod source asset: {err}");
                }
            }
            if let Some(sb) = sight_bytes {
                sights.push(rewrite::Sight {
                    role: rewrite::Role::Reference(sights.len() + 1),
                    data_url: picture::data_url(&sb),
                });
            }
            let upload_name = format!("vd-refmod-{trimmed}-{}.{}", idx + 1, kind.ext);
            let remote = self
                .comfy
                .upload(&upload_name, bytes)
                .await
                .map_err(RefmodCreateError::Comfyui)?;
            uploaded.push(remote);
        }
        Ok((uploaded, asset_ids, sights))
    }

    /// Reads picture bytes and origin metadata from an upload, earlier job, still, or local asset.
    fn bytes(&self, source: Source) -> Result<(Vec<u8>, Origin), Unread> {
        let gone = |what: &str| Unread::Gone(format!("that {what} is gone"));
        match source {
            Source::Upload { bytes, name } => Ok((bytes, Origin { name, asset: None })),
            Source::Job { id, file } => {
                let known = self.job(&id).and_then(|job| {
                    let all = job.every_picture();
                    let (_, picture) = all.iter().find(|(_, p)| p.file == file)?;
                    Some(Origin {
                        name: picture.name.clone(),
                        asset: picture.asset.clone(),
                    })
                });
                let origin = known.ok_or_else(|| gone("picture"))?;
                let bytes = self.read(&id, &file).map_err(|e| Unread::of_file(&e))?;
                Ok((bytes, origin))
            }
            Source::Still { id, take } => {
                let made = self
                    .made(&id, take, Kind::Still)
                    .ok_or_else(|| gone("still"))?;
                let n = take.or_else(|| Some(self.job(&id)?.using()?.n));
                let name = match n {
                    Some(n) if n > 1 => format!("{id}-{n}.png"),
                    _ => format!("{id}.png"),
                };
                let bytes = std::fs::read(made).map_err(|e| Unread::of_file(&e))?;
                Ok((
                    bytes,
                    Origin {
                        name: Some(name),
                        asset: None,
                    },
                ))
            }
            Source::Asset { id } => {
                let asset = self
                    .assets_lock()
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| gone("asset"))?;
                let path = self.assets_dir.join(&asset.file);
                let bytes = std::fs::read(path).map_err(|e| Unread::of_file(&e))?;
                Ok((
                    bytes,
                    Origin {
                        name: Some(asset.name),
                        asset: Some(asset.id),
                    },
                ))
            }
        }
    }

    /// Keeps the picture of `source` for `slot` of a new job in `dir`. When `register_label` is
    /// `Some(label_id)` (for reference pictures), also registers the image in the local asset
    /// library under that label.
    async fn keep(
        &self,
        dir: &Path,
        slot: Slot,
        source: Source,
        register_label: Option<&str>,
    ) -> Result<Picture, Refusal> {
        let refuse = |message: String| Refusal::Picture {
            slot: slot.name(),
            message,
        };
        let (bytes, origin) = self
            .bytes(source)
            .map_err(|unread| unread.refusal(slot.name()))?;
        let dir = dir.to_owned();
        let need_asset = register_label.is_some();
        let (picture, prepared_asset) =
            tokio::task::spawn_blocking(move || -> Result<_, String> {
                let kind = picture::inspect(&bytes)?;
                let small = picture::jpeg(&bytes, picture::THUMB_EDGE)?;
                let file = slot.file(kind.ext);
                std::fs::write(dir.join(&file), &bytes).map_err(|e| e.to_string())?;
                std::fs::write(dir.join(job::thumb(&file)), &small).map_err(|e| e.to_string())?;
                let asset_prep = if need_asset {
                    let id = assets::id_of(&bytes);
                    let asset_file = format!("{id}.{}", kind.ext);
                    let display = assets::clean_name(origin.name.as_deref(), &asset_file);
                    Some((id, asset_file, display, kind, bytes, small))
                } else {
                    None
                };
                Ok((
                    Picture {
                        file,
                        width: kind.width,
                        height: kind.height,
                        name: origin.name,
                        asset: origin.asset,
                    },
                    asset_prep,
                ))
            })
            .await
            .map_err(|e| refuse(e.to_string()))?
            .map_err(refuse)?;
        let mut picture = picture;
        if let (Some(label_id), Some((id, asset_file, display, kind, bytes, small))) =
            (register_label, prepared_asset)
        {
            match self.register_asset_prepared(
                id,
                asset_file,
                display,
                kind,
                &bytes,
                &small,
                Some(label_id),
            ) {
                Ok(asset) => picture.asset = Some(asset.id),
                Err(e) => {
                    warn!(label = %label_id, "could not register reference picture in local asset library: {e}");
                }
            }
        }
        Ok(picture)
    }

    /// Keeps the reference pictures of the steps of a new still after its first in `dir`, as
    /// [`Self::keep`] keeps the order's own, and answers with the steps.
    async fn keep_steps(
        &self,
        dir: &Path,
        ordered: Vec<OrderStep>,
        label: &str,
    ) -> Result<Vec<Stepped>, Refusal> {
        let mut steps = Vec::with_capacity(ordered.len());
        for (k, step) in ordered.into_iter().enumerate() {
            let mut refs = Vec::with_capacity(step.refs.len());
            for (n, source) in step.refs.into_iter().enumerate() {
                let slot = Slot::StepReference(k + 2, n + 1);
                refs.push(self.keep(dir, slot, source, Some(label)).await?);
            }
            steps.push(Stepped {
                instruction: step.instruction.trim().to_owned(),
                refs,
                prompt: None,
                model: None,
            });
        }
        Ok(steps)
    }

    /// Whether what is ordered is on offer: a video of the order's length, with as many
    /// reference pictures, or a still with as many pictures. Each takes the pictures of its
    /// own slots only.
    #[allow(clippy::too_many_lines)]
    fn offers(&self, order: &Order) -> Result<(), Refusal> {
        match order.kind {
            Kind::Video => {
                if order.base.is_some() {
                    return Err(Refusal::Misplaced("base"));
                }
                if order.auto_seconds
                    && order.control_video.is_none()
                    && order.speech.is_none()
                    && (order.raw || order.prompt.is_some() || !order.clip_prompts.is_empty())
                {
                    return Err(Refusal::AutoSecondsNeedsLlm);
                }
                if order.control_video.is_some() {
                    if self.config.video.controlnet.is_none() {
                        return Err(Refusal::ControlNetNotOffered);
                    }
                    if !self.ffmpeg {
                        return Err(Refusal::NoFfmpegForMedia);
                    }
                }
                if let Some(strength) = order.control_strength
                    && (!strength.is_finite() || !(0.0..=2.0).contains(&strength))
                {
                    return Err(Refusal::ControlStrengthOutOfRange);
                }
                if order.bgm.is_some() && !self.ffmpeg {
                    return Err(Refusal::NoFfmpegForMedia);
                }
                if !order.bgm_start.is_finite() || order.bgm_start < 0.0 {
                    return Err(Refusal::BgmStartOutOfRange);
                }
                if !order.speech_start.is_finite() || order.speech_start < 0.0 {
                    return Err(Refusal::SpeechStartOutOfRange);
                }
                if matches!(order.speech, Some(SpeechSource::VoiceGeneration(_)))
                    && self.voice.is_none()
                {
                    return Err(Refusal::VoiceStudioNotOffered);
                }
                let max_control_secs =
                    shot::effective_chain_frames(shot::MAX_CHAIN_CLIPS, false) / shot::FPS;
                let seconds_ok = if order.auto_seconds {
                    true
                } else if order.control_video.is_some() {
                    (1..=max_control_secs).contains(&order.seconds)
                } else if order.clip_prompts.len() >= 2 {
                    (1..=crate::config::MAX_SECONDS).contains(&order.seconds)
                } else {
                    self.config.video.seconds.contains(&order.seconds)
                };
                if !seconds_ok {
                    return Err(Refusal::SecondsNotOffered(order.seconds));
                }
                if order.refs.len() > self.config.video.max_refs {
                    return Err(Refusal::TooManyRefs(self.config.video.max_refs));
                }
                if order.ref_videos.len() > shot::MAX_REF_VIDEOS {
                    return Err(Refusal::TooManyRefVideos(shot::MAX_REF_VIDEOS));
                }
                if !order.ref_videos.is_empty() && !self.ffmpeg {
                    return Err(Refusal::NoFfmpegForMedia);
                }
                if let Some(steps) = order.sample_steps
                    && !(1..=MAX_SAMPLE_STEPS).contains(&steps)
                {
                    return Err(Refusal::SampleStepsOutOfRange(MAX_SAMPLE_STEPS));
                }
                if let Some(mp) = order.megapixels
                    && (!mp.is_finite() || !VIDEO_MEGAPIXELS.contains(&mp))
                {
                    return Err(Refusal::MegapixelsOutOfRange);
                }
                if order.refmods.len() > shot::MAX_REFMODS {
                    return Err(Refusal::TooManyRefmods(shot::MAX_REFMODS));
                }
                if order.refmods.iter().any(|r| {
                    !shot::valid_refmod_name(r)
                        || !refmod::allowed_in_dirs(r, &self.config.video.refmod_dirs)
                }) {
                    return Err(Refusal::InvalidRefmod);
                }
                for name in &order.loras {
                    let trimmed = name.trim();
                    if !self
                        .config
                        .video
                        .loras
                        .iter()
                        .any(|lora| lora.name == trimmed)
                    {
                        return Err(Refusal::NoSuchLora(trimmed.to_owned()));
                    }
                }
            }
            Kind::Still => {
                if order.sample_steps.is_some()
                    || order.megapixels.is_some()
                    || !order.ref_image_size.is_default()
                    || !order.refmods.is_empty()
                    || !order.loras.is_empty()
                    || order.control_video.is_some()
                    || !order.ref_videos.is_empty()
                    || order.control_strength.is_some()
                    || order.bgm.is_some()
                    || order.bgm_start != 0.0
                    || order.speech.is_some()
                    || order.speech_start != 0.0
                    || order.cut
                    || order.between.is_some()
                    || !order.clip_prompts.is_empty()
                    || order.auto_seconds
                {
                    return Err(Refusal::VideoOptionsNotOffered);
                }
                if self.config.image.is_none() {
                    return Err(Refusal::StillsMoved);
                }
                for (slot, given) in [("first", &order.first), ("last", &order.last)] {
                    if given.is_some() {
                        return Err(Refusal::Misplaced(slot));
                    }
                }
                let room = STILL_PICTURES - usize::from(order.base.is_some());
                if order.refs.len() > room {
                    return Err(Refusal::TooManyRefs(room));
                }
            }
        }
        steps_offered(order)
    }

    /// The model an order is made with: a video model, or for a still an image model. The
    /// one it names, or the one offered first when it names none.
    fn chosen(
        &self,
        kind: Kind,
        named: Option<&str>,
    ) -> Result<(Option<Choice>, Option<ImageChoice>), Refusal> {
        Ok(match kind {
            Kind::Video => {
                let models = &self.config.model;
                let asked = model::asked(&models.choices, &models.formerly, named);
                (Some(asked.ok_or(Refusal::NoSuchModel)?.clone()), None)
            }
            Kind::Still => {
                let image = self.config.image.as_ref();
                let image = image.ok_or(Refusal::StillsMoved)?;
                let asked = model::asked(&image.choices, &image.formerly, named);
                (None, Some(asked.ok_or(Refusal::NoSuchModel)?.clone()))
            }
        })
    }

    /// Takes an order: keeps its pictures and puts the job at the end of the queue.
    pub async fn order(&self, order: Order) -> Result<Job, Refusal> {
        // stills, of words or of templates, are made in image-desk now
        if order.kind == Kind::Still || !order.templates.is_empty() || order.takes.is_some() {
            return Err(Refusal::StillsMoved);
        }
        self.order_words(order).await
    }

    /// Takes an order of words: keeps its pictures and puts the job at the end of the queue.
    #[allow(clippy::too_many_lines)]
    async fn order_words(&self, order: Order) -> Result<Job, Refusal> {
        let worded = Worded::of_order(&order)?;
        self.offers(&order)?;
        // a take for each model it names, repeated `count` rounds: the job is made with the first
        if !(1..=MAX_ROUNDS).contains(&order.count) {
            return Err(Refusal::CountOutOfRange(MAX_ROUNDS));
        }
        let mut names: Vec<Option<&str>> = order.models.iter().map(|n| Some(n.as_str())).collect();
        if names.is_empty() {
            names.push(None);
        }
        let rounds = usize::try_from(order.count).unwrap_or(1);
        if names.len().saturating_mul(rounds) > MAX_BATCH_TAKES {
            return Err(Refusal::TooManyBatchTakes(MAX_BATCH_TAKES));
        }
        let base_chosen = names
            .into_iter()
            .map(|name| self.chosen(order.kind, name))
            .collect::<Result<Vec<_>, _>>()?;
        let mut chosen: Vec<job::Chosen> = Vec::with_capacity(base_chosen.len() * rounds);
        for _ in 0..rounds {
            chosen.extend(base_chosen.iter().cloned());
        }
        let (model, image_model) = chosen.remove(0);
        let label = order.label.unwrap_or_else(label::default_id);
        if self.lock().shelf.get(&label).is_none() {
            return Err(Refusal::NoSuchLabel);
        }
        let storage = |e: std::io::Error| Refusal::Storage(e.to_string());
        let (id, dir) = self.room().map_err(storage)?;
        let kept = async {
            let mut pictures = Pictures::default();
            if let Some(source) = order.first {
                pictures.first = Some(self.keep(&dir, Slot::First, source, None).await?);
            }
            if let Some(source) = order.last {
                pictures.last = Some(self.keep(&dir, Slot::Last, source, None).await?);
            }
            if let Some(source) = order.base {
                pictures.base = Some(self.keep(&dir, Slot::Base, source, None).await?);
            }
            for (n, source) in order.refs.into_iter().enumerate() {
                let slot = Slot::Reference(n + 1);
                pictures
                    .refs
                    .push(self.keep(&dir, slot, source, Some(&label)).await?);
            }
            let steps = self.keep_steps(&dir, order.steps, &label).await?;
            let control_video = match order.control_video {
                Some(source) => {
                    let default_strength = self
                        .config
                        .video
                        .controlnet
                        .as_ref()
                        .map_or(1.0, |c| c.default_strength);
                    let strength = order.control_strength.unwrap_or(default_strength);
                    Some(self.keep_control_video(&dir, source, strength).await?)
                }
                None => None,
            };
            let ref_videos = self.keep_ref_videos(&dir, order.ref_videos).await?;
            let bgm = match order.bgm {
                Some(source) => Some(self.keep_bgm(&dir, source, order.bgm_start).await?),
                None => None,
            };
            let speech = match order.speech {
                Some(source) => Some(
                    self.keep_speech(&dir, source, order.speech_start, order.speech_meta)
                        .await?,
                ),
                None => None,
            };
            Ok::<_, Refusal>((pictures, steps, control_video, ref_videos, bgm, speech))
        }
        .await;
        let (pictures, steps, control_video, ref_videos, bgm, speech) = match kept {
            Ok(kept) => kept,
            Err(refusal) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(refusal);
            }
        };
        // a still has no length, and the shape of the picture it changes; a control video or
        // lip-sync speech track with `seconds=auto` locks to its probed length
        let (seconds, shape) = match (order.kind, &pictures.base, &control_video, &speech) {
            (Kind::Video, _, Some(ctrl), _) if order.auto_seconds => {
                let max_secs =
                    shot::effective_chain_frames(shot::MAX_CHAIN_CLIPS, false) / shot::FPS;
                let auto_secs = ((ctrl.frames + shot::FPS / 2) / shot::FPS).clamp(1, max_secs);
                (auto_secs, Shape::of(ctrl.width, ctrl.height))
            }
            (Kind::Video, _, None, Some(sp)) if order.auto_seconds => {
                let max_secs =
                    shot::effective_chain_frames(shot::MAX_CHAIN_CLIPS, false) / shot::FPS;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let auto_secs = (sp.start_secs + sp.duration_secs)
                    .round()
                    .clamp(1.0, f64::from(max_secs)) as u32;
                (auto_secs, order.shape)
            }
            (Kind::Video, _, _, _) => (order.seconds, order.shape),
            (Kind::Still, None, _, _) => (0, order.shape),
            (Kind::Still, Some(base), _, _) => (0, Shape::of(base.width, base.height)),
        };
        let mut refmods = Vec::with_capacity(order.refmods.len());
        for name in order.refmods {
            let trimmed = name.trim().to_owned();
            if !refmods.contains(&trimmed) {
                refmods.push(trimmed);
            }
        }
        let mut loras = Vec::with_capacity(order.loras.len());
        for name in order.loras {
            let trimmed = name.trim().to_owned();
            if !loras.contains(&trimmed) {
                loras.push(trimmed);
            }
        }
        let micros = now_micros();
        let mut job = Job {
            id,
            created_unix: now(),
            created_micros: micros,
            instruction: worded.instruction,
            setting: worded.setting,
            raw: worded.raw,
            seconds,
            auto_seconds: order.kind == Kind::Video && order.auto_seconds,
            shape,
            background: order.background,
            pictures,
            wording: if worded.prompt.is_some() || !worded.clip_prompts.is_empty() {
                Wording::Given
            } else {
                Wording::Written
            },
            prompt: worded.prompt,
            clip_prompts: worded.clip_prompts,
            label,
            place: 0,
            model,
            kind: order.kind,
            image_model,
            steps,
            takes: Vec::new(),
            chosen: None,
            last_take: 0,
            pictures_left: false,
            others: Vec::new(),
            templates: Vec::new(),
            milestone: false,
            archived: false,
            cut: order.kind == Kind::Video && (order.cut || order.between.is_some()),
            between: order.between,
            source: None,
            refmods,
            loras,
            control_video,
            ref_videos,
            bgm,
            speech,
            ripple: None,
        };
        // the first take is made with the job's models, the others with their own
        let takes = std::iter::once((None, None)).chain(chosen).collect();
        let added = job.add_takes(takes, order.seed, fresh_seed, micros, now());
        if order.kind == Kind::Video {
            self.apply_video_options(
                &mut job,
                &added,
                order.sample_steps,
                order.megapixels,
                order.ref_image_size,
            );
        }
        self.admit(&mut job)?;
        self.words.notify_one();
        self.wake_workers();
        Ok(job)
    }

    /// Keeps a `ControlNet` motion video in `dir` as `control.mp4` and probes its dimensions and
    /// 24 fps frame count via `ffprobe`.
    async fn keep_control_video(
        &self,
        dir: &Path,
        source: MediaSource,
        strength: f64,
    ) -> Result<job::ControlVideo, Refusal> {
        let (bytes, name, source_url) = match source {
            MediaSource::Upload { bytes, name } => {
                if bytes.is_empty() {
                    return Err(Refusal::ControlVideoUnusable(
                        "control video file is empty".into(),
                    ));
                }
                (bytes, name, None)
            }
            MediaSource::Url(url) => {
                let (bytes, name) = export::fetch_remote_bytes(&self.http, &url)
                    .await
                    .map_err(Refusal::ControlVideoUnusable)?;
                (bytes, name, Some(url))
            }
            MediaSource::Job { id, file } => {
                let src = self.media_from_job(&id, &file).ok_or_else(|| {
                    Refusal::ControlVideoUnusable("source control video is gone".into())
                })?;
                let bytes = std::fs::read(&src).map_err(|e| {
                    Refusal::ControlVideoUnusable(format!("{}: {e}", src.display()))
                })?;
                (bytes, Some(file), None)
            }
            MediaSource::Catalog(id) => {
                let (path, name) = {
                    let lib = self.catalog_lock();
                    let item = lib.get(&id).ok_or_else(|| {
                        Refusal::ControlVideoUnusable("catalog video is gone".into())
                    })?;
                    (self.catalog_dir.join(&item.file), item.name.clone())
                };
                let bytes = std::fs::read(&path).map_err(|e| {
                    Refusal::ControlVideoUnusable(format!("{}: {e}", path.display()))
                })?;
                (bytes, Some(name), None)
            }
        };
        let file = "control.mp4".to_owned();
        let dest = dir.join(&file);
        keep_file(&dest, &bytes).map_err(|e| Refusal::Storage(e.to_string()))?;
        let facts = export::probe(&dest)
            .await
            .map_err(|e| Refusal::ControlVideoUnusable(format!("invalid control video: {e}")))?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let frames_24 = (facts.seconds * f64::from(shot::FPS)).round().max(1.0) as u32;
        if frames_24 < 5 {
            return Err(Refusal::ControlVideoUnusable(
                "control video must be at least 5 frames long".into(),
            ));
        }
        let max_frames = shot::effective_chain_frames(shot::MAX_CHAIN_CLIPS, false);
        if frames_24 > max_frames {
            return Err(Refusal::ControlVideoUnusable(format!(
                "control video is {:.1}s ({frames_24} frames), exceeding the {:.0}s ({max_frames} frames) limit",
                facts.seconds,
                f64::from(max_frames) / f64::from(shot::FPS),
            )));
        }
        Ok(job::ControlVideo {
            file,
            name,
            source_url,
            width: facts.frames.width,
            height: facts.frames.height,
            frames: frames_24,
            strength,
        })
    }

    /// Keeps a BGM audio track in `dir` as `bgm.<ext>`.
    async fn keep_bgm(
        &self,
        dir: &Path,
        source: MediaSource,
        start_secs: f64,
    ) -> Result<job::Bgm, Refusal> {
        match source {
            MediaSource::Upload { bytes, name } => {
                if bytes.is_empty() {
                    return Err(Refusal::BgmUnusable("BGM file is empty".into()));
                }
                let ext = name
                    .as_deref()
                    .and_then(|n| n.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()))
                    .filter(|e| {
                        matches!(
                            e.as_str(),
                            "m4a"
                                | "mp3"
                                | "wav"
                                | "ogg"
                                | "flac"
                                | "aac"
                                | "opus"
                                | "mp4"
                                | "webm"
                        )
                    })
                    .unwrap_or_else(|| "m4a".to_owned());
                let file = format!("bgm.{ext}");
                let dest = dir.join(&file);
                keep_file(&dest, &bytes).map_err(|e| Refusal::Storage(e.to_string()))?;
                Ok(job::Bgm {
                    file,
                    name,
                    source_url: None,
                    start_secs,
                })
            }
            MediaSource::Url(url) => {
                let (file, name) = export::fetch_bgm_url(&self.http, &url, dir)
                    .await
                    .map_err(Refusal::BgmUnusable)?;
                Ok(job::Bgm {
                    file,
                    name,
                    source_url: Some(url),
                    start_secs,
                })
            }
            MediaSource::Job { id, file } => {
                let src = self
                    .media_from_job(&id, &file)
                    .ok_or_else(|| Refusal::BgmUnusable("source BGM file is gone".into()))?;
                let bytes = std::fs::read(&src)
                    .map_err(|e| Refusal::BgmUnusable(format!("{}: {e}", src.display())))?;
                let dest = dir.join(&file);
                keep_file(&dest, &bytes).map_err(|e| Refusal::Storage(e.to_string()))?;
                Ok(job::Bgm {
                    file: file.clone(),
                    name: Some(file),
                    source_url: None,
                    start_secs,
                })
            }
            MediaSource::Catalog(_) => Err(Refusal::BgmUnusable(
                "catalog videos cannot be used as BGM".into(),
            )),
        }
    }

    async fn resolve_speech_source(
        &self,
        source: SpeechSource,
        meta: SpeechMeta,
    ) -> Result<ResolvedSpeech, Refusal> {
        match source {
            SpeechSource::Upload { bytes, name } => {
                let ext = crate::voice::valid_audio_ext(name.as_deref(), &bytes)
                    .map_err(Refusal::SpeechUnusable)?;
                Ok(ResolvedSpeech {
                    bytes,
                    ext: ext.to_owned(),
                    name,
                    text: meta.text,
                    character: meta.character,
                    voice_id: meta.voice_id,
                    generation_id: None,
                })
            }
            SpeechSource::VoiceGeneration(gen_id) => {
                let client = self.voice.as_ref().ok_or(Refusal::VoiceStudioNotOffered)?;
                let info = client
                    .generation(gen_id)
                    .await
                    .map_err(Refusal::SpeechUnusable)?;
                let bytes = client
                    .generation_audio(gen_id)
                    .await
                    .map_err(Refusal::SpeechUnusable)?;
                let ext = crate::voice::valid_audio_ext(Some("speech.wav"), &bytes)
                    .map_err(Refusal::SpeechUnusable)?;
                let display_name = info
                    .character
                    .as_deref()
                    .map(|c| format!("{c} #{gen_id}.{ext}"))
                    .or_else(|| Some(format!("voice-{gen_id}.{ext}")));
                let text = meta
                    .text
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| (!info.text.trim().is_empty()).then_some(info.text));
                Ok(ResolvedSpeech {
                    bytes,
                    ext: ext.to_owned(),
                    name: display_name,
                    text,
                    character: meta.character.or(info.character),
                    voice_id: meta.voice_id.or(info.voice_id),
                    generation_id: Some(gen_id),
                })
            }
            SpeechSource::Job { id, file } => {
                let prev = {
                    let book = self.lock();
                    book.jobs
                        .iter()
                        .find(|job| job.id == id)
                        .and_then(|job| job.speech.clone())
                };
                let src = self
                    .media_from_job(&id, &file)
                    .ok_or_else(|| Refusal::SpeechUnusable("source speech file is gone".into()))?;
                let bytes = std::fs::read(&src)
                    .map_err(|e| Refusal::SpeechUnusable(format!("{}: {e}", src.display())))?;
                let ext = crate::voice::valid_audio_ext(Some(&file), &bytes)
                    .map_err(Refusal::SpeechUnusable)?;
                Ok(ResolvedSpeech {
                    bytes,
                    ext: ext.to_owned(),
                    name: prev.as_ref().and_then(|s| s.name.clone()).or(Some(file)),
                    text: meta
                        .text
                        .or_else(|| prev.as_ref().and_then(|s| s.text.clone())),
                    character: meta
                        .character
                        .or_else(|| prev.as_ref().and_then(|s| s.character.clone())),
                    voice_id: meta
                        .voice_id
                        .or_else(|| prev.as_ref().and_then(|s| s.voice_id)),
                    generation_id: prev.as_ref().and_then(|s| s.generation_id),
                })
            }
        }
    }

    /// Keeps a locked lip-sync speech audio track in `dir` as `speech.<ext>`.
    async fn keep_speech(
        &self,
        dir: &Path,
        source: SpeechSource,
        start_secs: f64,
        meta: SpeechMeta,
    ) -> Result<job::Speech, Refusal> {
        let resolved = self.resolve_speech_source(source, meta).await?;
        let file = format!("speech.{}", resolved.ext);
        let dest = dir.join(&file);
        keep_file(&dest, &resolved.bytes).map_err(|e| Refusal::Storage(e.to_string()))?;
        let duration_secs = if let Some(dur) = crate::voice::parse_wav_duration(&resolved.bytes) {
            dur
        } else if self.ffmpeg {
            export::probe_audio_duration(&dest)
                .await
                .map_err(|e| Refusal::SpeechUnusable(format!("invalid speech audio: {e}")))?
        } else {
            return Err(Refusal::SpeechUnusable(
                "speech audio must be a valid WAV file when ffprobe is unavailable".into(),
            ));
        };
        if !(duration_secs.is_finite() && duration_secs > 0.05) {
            return Err(Refusal::SpeechUnusable(
                "speech audio is too short or unreadable".into(),
            ));
        }
        Ok(job::Speech {
            file,
            name: resolved.name,
            text: resolved.text,
            character: resolved.character,
            voice_id: resolved.voice_id,
            generation_id: resolved.generation_id,
            duration_secs,
            start_secs,
        })
    }

    fn media_from_job(&self, id: &str, file: &str) -> Option<PathBuf> {
        let book = self.lock();
        let job = book.jobs.iter().find(|job| job.id == id)?;
        let allowed = job.control_video.as_ref().is_some_and(|c| c.file == file)
            || job.ref_videos.iter().any(|r| r.file == file)
            || job.bgm.as_ref().is_some_and(|b| b.file == file)
            || job.speech.as_ref().is_some_and(|s| s.file == file);
        if !allowed {
            return None;
        }
        let path = self.dir(job).join(file);
        path.is_file().then_some(path)
    }

    /// Returns the path to a job's kept `ControlNet` motion video (`GET /api/jobs/{id}/control`).
    #[must_use]
    pub fn control_file(&self, id: &str) -> Option<PathBuf> {
        let book = self.lock();
        let job = book.jobs.iter().find(|job| job.id == id)?;
        let ctrl = job.control_video.as_ref()?;
        let path = self.dir(job).join(&ctrl.file);
        path.is_file().then_some(path)
    }

    /// Returns the path to a job's kept BGM audio file (`GET /api/jobs/{id}/bgm`).
    #[must_use]
    pub fn bgm_file(&self, id: &str) -> Option<PathBuf> {
        let book = self.lock();
        let job = book.jobs.iter().find(|job| job.id == id)?;
        let bgm = job.bgm.as_ref()?;
        let path = self.dir(job).join(&bgm.file);
        path.is_file().then_some(path)
    }

    /// Returns the path to a job's kept lip-sync speech audio file (`GET /api/jobs/{id}/speech`).
    #[must_use]
    pub fn speech_file(&self, id: &str) -> Option<PathBuf> {
        let book = self.lock();
        let job = book.jobs.iter().find(|job| job.id == id)?;
        let speech = job.speech.as_ref()?;
        let path = self.dir(job).join(&speech.file);
        path.is_file().then_some(path)
    }

    /// Normalizes and writes video sampling options (`sample_steps`, `megapixels`,
    /// `ref_image_size`) onto the added takes of `job`: values matching each take's defaults are
    /// stored as `None` / default.
    fn apply_video_options(
        &self,
        job: &mut Job,
        added: &[u32],
        sample_steps: Option<u32>,
        megapixels: Option<f64>,
        ref_image_size: RefImageSize,
    ) {
        let mp = megapixels.filter(|&v| (v - self.config.video.megapixels).abs() >= 1e-6);
        let fallback_steps = self.models().1.steps;
        for &n in added {
            let default_steps = job
                .take(n)
                .and_then(|take| job.made_with(take).0)
                .map_or(fallback_steps, |choice| choice.steps);
            if let Some(take) = job.take_mut(n) {
                take.sample_steps = sample_steps.filter(|&s| s != default_steps);
                take.megapixels = mp;
                take.ref_image_size = ref_image_size;
            }
        }
    }

    /// Adds takes to a job, last and in their order: its words, pictures and prompt with the
    /// seed and the models `new` says. A job without a prompt has the LLM write one, once for
    /// all its takes. A model that is not on offer for the job adds none of them. The takes are
    /// written down at once, before this answers: all of them, or none.
    pub fn add_takes(&self, id: &str, new: &NewTakes) -> Result<Job, Missing> {
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        if job.kind == Kind::Still {
            return Err(Missing::StillsMoved);
        }
        if new.sample_steps.is_some()
            || new.megapixels.is_some()
            || !new.ref_image_size.is_default()
        {
            if job.kind != Kind::Video {
                return Err(Missing::NotVideo);
            }
            if let Some(steps) = new.sample_steps
                && !(1..=MAX_SAMPLE_STEPS).contains(&steps)
            {
                return Err(Missing::SampleStepsOutOfRange(MAX_SAMPLE_STEPS));
            }
            if let Some(mp) = new.megapixels
                && (!mp.is_finite() || !VIDEO_MEGAPIXELS.contains(&mp))
            {
                return Err(Missing::MegapixelsOutOfRange);
            }
        }
        let seed = match new.seed {
            NewSeed::Fresh => None,
            NewSeed::Given(seed) => Some(seed),
        };
        if !(1..=MAX_ROUNDS).contains(&new.count) {
            return Err(Missing::CountOutOfRange(MAX_ROUNDS));
        }
        let base_models: Vec<job::Chosen> = if new.models.is_empty() {
            vec![(None, None)]
        } else {
            new.models
                .iter()
                .map(|name| self.chosen(job.kind, Some(name)))
                .collect::<Result<_, _>>()
                .map_err(|_| Missing::NoSuchModel)?
        };
        let rounds = usize::try_from(new.count).unwrap_or(1);
        if base_models.len().saturating_mul(rounds) > MAX_BATCH_TAKES {
            return Err(Missing::TooManyBatchTakes(MAX_BATCH_TAKES));
        }
        let mut models: Vec<job::Chosen> = Vec::with_capacity(base_models.len() * rounds);
        for _ in 0..rounds {
            models.extend(base_models.iter().cloned());
        }
        let before = job.clone();
        let added = job.add_takes(models, seed, fresh_seed, now_micros(), now());
        if job.kind == Kind::Video {
            self.apply_video_options(
                job,
                &added,
                new.sample_steps,
                new.megapixels,
                new.ref_image_size,
            );
        }
        // the LLM is writing for the job: the takes that wait for its prompts wait with the
        // others
        if self.writes(id) {
            let unready: Vec<u32> = added
                .into_iter()
                .filter(|&n| job.take(n).is_some_and(|take| !job.ready_for(take)))
                .collect();
            for n in unready {
                if let Some(take) = job.take_mut(n) {
                    take.enter(Phase::Writing, now());
                }
            }
        }
        if let Err(e) = self.record(job) {
            *job = before;
            return Err(Missing::Storage(e.to_string()));
        }
        let added = job.clone();
        drop(book);
        self.words.notify_one();
        self.wake_workers();
        Ok(added)
    }

    /// Puts take `n` of a job, which failed or was stopped, back in the queue as it is
    /// ([`Job::retake`]), behind the takes that wait. A job without a prompt has the LLM write
    /// one again, as for a take that is added. What ComfyUI saved of its making before goes.
    /// The take is written down before this answers: a server that stops makes it when it
    /// starts again.
    pub fn retake(&self, id: &str, n: u32) -> Result<Job, Missing> {
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        if job.kind == Kind::Still {
            return Err(Missing::StillsMoved);
        }
        let before = job.clone();
        job.retake(n, now_micros(), now())?;
        // the LLM is writing for the job: the take waits for its prompts with the others
        if self.writes(id)
            && let Some(take) = job.take(n)
            && !job.ready_for(take)
            && let Some(take) = job.take_mut(n)
        {
            take.enter(Phase::Writing, now());
        }
        if let Err(e) = self.record(job) {
            *job = before;
            return Err(Missing::Storage(e.to_string()));
        }
        // clean up local intermediate files for a chained video before it begins anew
        self.remove_chain_files(job, n);
        let again = job.clone();
        drop(book);
        self.words.notify_one();
        self.wake_workers();
        Ok(again)
    }

    /// Creates a new `H3 Ripple` frame-edit propagation video job from finished video take `take_n`
    /// of `source_job_id` and 1..=2 edited anchor images, enqueueing its first take immediately.
    pub async fn order_ripple(
        &self,
        source_job_id: &str,
        take_n: u32,
        anchors: Vec<RippleAnchorOrder>,
        note: Option<&str>,
        seed: Option<u64>,
    ) -> Result<Job, RippleRefusal> {
        if self.config.video.ripple.is_none() {
            return Err(RippleRefusal::NotOffered);
        }
        if anchors.is_empty() || anchors.len() > crate::ripple::MAX_ANCHORS {
            return Err(RippleRefusal::Invalid(format!(
                "give 1 to {} edited anchor frames",
                crate::ripple::MAX_ANCHORS
            )));
        }
        let source_job = self.job(source_job_id).ok_or(RippleRefusal::NoSuchJob)?;
        if source_job.kind != Kind::Video {
            return Err(RippleRefusal::NotVideo);
        }
        let source_take = source_job
            .take(take_n)
            .ok_or(RippleRefusal::NoSuchTake)?
            .clone();
        if source_take.phase != Phase::Done {
            return Err(RippleRefusal::NotDone);
        }
        let source_video = self
            .video_of(&source_job, &source_take)
            .filter(|p| p.is_file())
            .ok_or(RippleRefusal::NotDone)?;
        let (width, height, total_frames) = self
            .ripple_source_dims(&source_job, &source_take, &source_video)
            .await;

        let (id, dir) = self
            .room()
            .map_err(|e| RippleRefusal::Storage(e.to_string()))?;
        let spec = match self
            .stage_ripple_files(&dir, &source_video, width, height, total_frames, anchors)
            .await
        {
            Ok(spec) => spec,
            Err(err) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(err);
            }
        };

        let mut job = self.build_ripple_job(id, &source_job, &source_take, take_n, note, spec);
        job.add_takes(
            vec![(None, None)],
            seed,
            fresh_seed,
            job.created_micros,
            job.created_unix,
        );
        self.admit(&mut job).map_err(|e| match e {
            Refusal::Storage(msg) => RippleRefusal::Storage(msg),
            _ => RippleRefusal::NoSuchJob,
        })?;
        self.wake_workers();
        Ok(job)
    }

    async fn ripple_source_dims(
        &self,
        source_job: &Job,
        source_take: &Take,
        source_video: &Path,
    ) -> (u32, u32, u32) {
        let probed = if self.ffmpeg {
            export::probe(source_video).await.ok()
        } else {
            None
        };
        let declared_mp = source_take
            .megapixels
            .unwrap_or(self.config.video.megapixels);
        let (width, height) = probed.as_ref().map_or_else(
            || upscale::fallback_size(source_job.shape, declared_mp),
            |f| (f.frames.width, f.frames.height),
        );
        let total_frames = probed.as_ref().map_or_else(
            || shot::frames(source_job.seconds),
            join::Facts::frame_count,
        );
        (width, height, total_frames)
    }

    async fn stage_ripple_files(
        &self,
        dir: &Path,
        source_video: &Path,
        width: u32,
        height: u32,
        total_frames: u32,
        anchors: Vec<RippleAnchorOrder>,
    ) -> Result<job::RippleSpec, RippleRefusal> {
        let kept_anchors = self.save_ripple_anchors(dir, total_frames, anchors).await?;
        let anchor_frames: Vec<u32> = kept_anchors.iter().map(|a| a.frame).collect();
        let plan = crate::ripple::plan_window(total_frames, &anchor_frames)
            .map_err(RippleRefusal::Invalid)?;
        if plan.needs_splice && !self.ffmpeg {
            return Err(RippleRefusal::Invalid(
                "ffmpeg is required to ripple videos longer than 5.8s".into(),
            ));
        }
        let video_file = "ripple_source.mp4".to_owned();
        std::fs::copy(source_video, dir.join(&video_file))
            .map_err(|e| RippleRefusal::Storage(e.to_string()))?;
        Ok(job::RippleSpec {
            video_file,
            width,
            height,
            total_frames,
            anchors: kept_anchors,
        })
    }

    fn build_ripple_job(
        &self,
        id: String,
        source_job: &Job,
        source_take: &Take,
        take_n: u32,
        note: Option<&str>,
        spec: job::RippleSpec,
    ) -> Job {
        let base_title = source_job.instruction.trim();
        let note = note.map(str::trim).filter(|s| !s.is_empty());
        let instruction = match (base_title.is_empty(), note) {
            (false, Some(n)) => format!("{base_title}（コマ編集: {n}）"),
            (false, None) => format!("{base_title}（コマ編集）"),
            (true, Some(n)) => format!("コマ編集: {n}"),
            (true, None) => "コマ編集".into(),
        };
        let model = source_job
            .made_with(source_take)
            .0
            .cloned()
            .or_else(|| Some(self.models().1.clone()));
        let first_time = spec.anchors.first().map(|a| a.time_secs);
        let micros = now_micros();
        Job {
            id,
            created_unix: now(),
            created_micros: micros,
            instruction,
            setting: String::new(),
            raw: false,
            seconds: source_job.seconds,
            auto_seconds: false,
            shape: source_job.shape,
            background: source_job.background,
            pictures: Pictures::default(),
            wording: Wording::Given,
            prompt: Some(crate::ripple::DEFAULT_PROMPT.to_owned()),
            clip_prompts: Vec::new(),
            label: source_job.label.clone(),
            place: 0,
            model,
            kind: Kind::Video,
            image_model: None,
            steps: Vec::new(),
            takes: Vec::new(),
            chosen: None,
            last_take: 0,
            pictures_left: false,
            others: Vec::new(),
            templates: Vec::new(),
            milestone: false,
            archived: false,
            cut: source_job.cut,
            between: None,
            source: Some(job::FrameSource {
                job_id: source_job.id.clone(),
                take: take_n,
                time_secs: first_time,
            }),
            refmods: Vec::new(),
            loras: Vec::new(),
            control_video: None,
            ref_videos: Vec::new(),
            bgm: None,
            speech: None,
            ripple: Some(spec),
        }
    }

    async fn save_ripple_anchors(
        &self,
        dir: &Path,
        total_frames: u32,
        anchors: Vec<RippleAnchorOrder>,
    ) -> Result<Vec<job::RippleAnchor>, RippleRefusal> {
        let mut kept = Vec::with_capacity(anchors.len());
        let max_idx = total_frames.saturating_sub(1);
        for (idx, item) in anchors.into_iter().enumerate() {
            let slot = format!("anchor_{}", idx + 1);
            let (bytes, origin) = self.bytes(item.source).map_err(|u| match u {
                Unread::Gone(message) => RippleRefusal::PictureGone {
                    slot: slot.clone(),
                    message,
                },
                Unread::Unusable(message) => RippleRefusal::Picture {
                    slot: slot.clone(),
                    message,
                },
            })?;
            let frame = if let Some(f) = item.frame {
                f.min(max_idx)
            } else if let Some(secs) = item.time_secs {
                if !secs.is_finite() || secs < 0.0 {
                    return Err(RippleRefusal::Invalid(format!("{slot}: invalid timestamp")));
                }
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let computed = (secs * f64::from(shot::FPS)).round() as u32;
                computed.min(max_idx)
            } else {
                0
            };
            let time_secs = (f64::from(frame) / f64::from(shot::FPS) * 100.0).round() / 100.0;
            let dir_owned = dir.to_owned();
            let file_stem = format!("ripple_anchor_{}", idx + 1);
            let file = tokio::task::spawn_blocking(move || -> Result<String, String> {
                let kind = picture::inspect(&bytes)?;
                let small = picture::jpeg(&bytes, picture::THUMB_EDGE)?;
                let file = format!("{file_stem}.{}", kind.ext);
                std::fs::write(dir_owned.join(&file), &bytes).map_err(|e| e.to_string())?;
                std::fs::write(dir_owned.join(job::thumb(&file)), &small)
                    .map_err(|e| e.to_string())?;
                Ok(file)
            })
            .await
            .map_err(|e| RippleRefusal::Picture {
                slot: slot.clone(),
                message: e.to_string(),
            })?
            .map_err(|message| RippleRefusal::Picture { slot, message })?;
            kept.push(job::RippleAnchor {
                frame,
                time_secs,
                file,
                name: origin.name,
            });
        }
        kept.sort_by_key(|a| a.frame);
        Ok(kept)
    }

    /// Whether the LLM is writing the prompt of job `id`.
    fn writes(&self, id: &str) -> bool {
        self.writing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(|writing| writing.id == id)
    }

    /// Makes the directory of a new job and answers with the job's id.
    fn room(&self) -> std::io::Result<(String, PathBuf)> {
        std::fs::create_dir_all(&self.jobs_dir)?;
        let stamp = stamp();
        let mut noise = noise();
        loop {
            let id = job::id(&stamp, noise);
            let dir = self.jobs_dir.join(&id);
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok((id, dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    noise = noise.wrapping_add(1);
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// Puts a new job at the end of the queue, and after the jobs that are under its label.
    fn admit(&self, job: &mut Job) -> Result<(), Refusal> {
        let mut book = self.lock();
        if book.shelf.get(&job.label).is_none() {
            let _ = std::fs::remove_dir_all(self.dir(job));
            return Err(Refusal::NoSuchLabel);
        }
        job.place = order::entering(&book.jobs, &job.label);
        if let Err(e) = self.record(job) {
            let _ = std::fs::remove_dir_all(self.dir(job));
            return Err(Refusal::Storage(e.to_string()));
        }
        book.jobs.push(job.clone());
        Ok(())
    }

    /// Stops the takes of a job that are not finished. One that waits ends at once; one
    /// under way ends when the worker lets go. That it is to be stopped is written down first:
    /// a server that stops before the worker has let go stops the take when it starts again.
    pub fn cancel(&self, id: &str) -> Option<Job> {
        self.stop_takes(id, None).ok()
    }

    /// Stops take `n` of a job, as [`Desk::cancel`] stops all of them.
    pub fn cancel_take(&self, id: &str, n: u32) -> Result<Job, Missing> {
        self.stop_takes(id, Some(n))
    }

    fn stop_takes(&self, id: &str, only: Option<u32>) -> Result<Job, Missing> {
        let running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        if only.is_some_and(|n| job.take(n).is_none()) {
            return Err(Missing::NoSuchTake);
        }
        let mut stopping = Vec::new();
        for take in &mut job.takes {
            if only.is_some_and(|n| n != take.n) || take.phase.finished() {
                continue;
            }
            if take.waits() {
                take.enter(Phase::Cancelled, now());
            } else {
                take.owed.stopping = true;
                stopping.push(take.n);
            }
        }
        self.save(job);
        // no take waits for the prompt the LLM writes any more: told while the book is held,
        // so that a take added in the meantime finds the writing either going on or over
        if !job.takes.iter().any(Take::waits)
            && let Some(writing) = self
                .writing
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_ref()
                .filter(|writing| writing.id == id)
        {
            writing.stop.notify_one();
        }
        let job = job.clone();
        drop(book);
        for active in running
            .iter()
            .filter(|active| active.id == id && stopping.contains(&active.take))
        {
            active.cancel.notify_one();
        }
        drop(running);
        // what the job's takes left in ComfyUI waited for the last of them
        if job.pictures_left && !job.unfinished() {
            self.owe(&job);
        }
        Ok(job)
    }

    /// Deletes a job, with its pictures and what its takes made. A take that waits goes at
    /// once; one under way is stopped, and the job goes once it has ended. Answers with the job
    /// until then, and with `None` once it is gone. When `clean_comfyui` is enabled, what the
    /// job still owes ComfyUI is kept apart first, and cleaned by the worker between jobs.
    pub fn delete(&self, id: &str) -> Result<Option<Job>, Missing> {
        self.forget(id, Which::All).map(|(job, _)| job)
    }

    /// Deletes take `n` of a job, with what it made. The job's pictures and its other takes
    /// stay; with its last take, the job goes. A take under way is stopped, and goes once it
    /// has ended: answers with the job until then, and with `None` once the take is gone.
    pub fn delete_take(&self, id: &str, n: u32) -> Result<Option<Job>, Missing> {
        let (job, stopping) = self.forget(id, Which::Take(n))?;
        Ok(job.filter(|_| !stopping.is_empty()))
    }

    /// Makes take `n`, which was made, the job's video for good: it is chosen, and every other
    /// take is deleted, as [`Desk::delete_take`] deletes one. Answers with the job.
    pub fn settle_on(&self, id: &str, n: u32) -> Result<Job, Missing> {
        let (job, _) = self.forget(id, Which::AllBut(n))?;
        // take `n` stays, and the job with it
        job.ok_or(Missing::NoSuchJob)
    }

    /// Lets `which` takes of job `id` go ([`Job::forget`]), and removes what those that went
    /// made. The takes under way are stopped, and go once they end. Answers with the job, or
    /// `None` when it went with its takes, and with the numbers of the takes under way.
    fn forget(&self, id: &str, which: Which) -> Result<(Option<Job>, Vec<u32>), Missing> {
        let running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut book = self.lock();
        let at = book
            .jobs
            .iter()
            .position(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        let before = book.jobs[at].clone();
        let forgotten = book.jobs[at].forget(which)?;
        let gone = self.put_down(&mut book, at, before, forgotten.gone)?;
        // no take waits for the prompt the LLM writes any more: told while the book is held,
        // so that a take added in the meantime finds the writing either going on or over
        if (gone.whole || !gone.job.takes.iter().any(Take::waits))
            && let Some(writing) = self
                .writing
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_ref()
                .filter(|writing| writing.id == id)
        {
            writing.stop.notify_one();
        }
        drop(book);
        let stopping = forgotten.stopping;
        for active in running
            .iter()
            .filter(|active| active.id == id && stopping.contains(&active.take))
        {
            active.cancel.notify_one();
        }
        drop(running);
        let job = (!gone.whole).then(|| gone.job.clone());
        // what the job's takes left in ComfyUI waited for the last of them
        if let Some(job) = &job
            && job.pictures_left
            && !job.unfinished()
        {
            self.owe(job);
        }
        self.clear_out(&gone);
        Ok((job, stopping))
    }

    /// Writes down that `takes` went out of the job at `at`, which was `before`: first any
    /// ComfyUI cleanup owed when `clean_comfyui` is enabled, then the job (or its deletion).
    fn put_down(
        &self,
        book: &mut Book,
        at: usize,
        before: Job,
        takes: Vec<Take>,
    ) -> Result<Gone, Missing> {
        let jobs = &mut book.jobs;
        let job = &mut jobs[at];
        let id = job.id.clone();
        let whole = job.takes.is_empty();
        let owed = match takes.first() {
            Some(first) if !whole => format!("{id}-t{}", first.n),
            _ => id.clone(),
        };
        if self.config.clean_comfyui {
            let went: Vec<&Take> = takes.iter().collect();
            let dir = self.dir(job);
            let uploads = || {
                if whole {
                    upload_names(&dir, job)
                } else {
                    let clips = job.chain_clips();
                    let mut names = Vec::new();
                    for take in &takes {
                        for midway in &take.midway {
                            if let Ok(bytes) = std::fs::read(dir.join(midway)) {
                                names.push(picture::upload_name(&bytes, picture::ext(midway)));
                            }
                        }
                        if take.uses_upscale() {
                            names.push(upscale::upload_name(&id, take.n));
                        }
                        if clips > 1 && !take.is_post_pass() {
                            for k in 1..clips {
                                names.push(shot::chain_latent_upload_name(&id, take.n, k));
                            }
                        }
                    }
                    names
                }
            };
            let owing = Owing::of(job, &went, uploads);
            if let Err(missing) = self.keep_owing(&owed, &owing) {
                *job = before;
                return Err(missing);
            }
        }
        let undone = |job: &mut Job, e: std::io::Error| {
            *job = before;
            self.drop_owing(&owed);
            Missing::Storage(e.to_string())
        };
        if whole {
            match std::fs::remove_file(self.dir(job).join("job.json")) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(undone(job, e)),
                _ => {}
            }
            self.stop_exports(|order| order.joins(&id).is_some());
            let job = jobs.remove(at);
            return Ok(Gone { job, takes, whole });
        }
        if let Err(e) = self.record(job) {
            return Err(undone(job, e));
        }
        let using = job.using().map(|take| take.n);
        self.stop_exports(|order| order.joins(&id).is_some_and(|joined| Some(joined) != using));
        Ok(Gone {
            job: job.clone(),
            takes,
            whole,
        })
    }

    /// Removes what takes that went left inside the job's directory.
    fn clear_out(&self, gone: &Gone) {
        let dir = self.dir(&gone.job);
        if gone.whole {
            let _ = std::fs::remove_dir_all(&dir);
        } else {
            for made in gone.takes.iter().flat_map(made_files) {
                if job::is_kept_output(made) {
                    let _ = std::fs::remove_file(dir.join(made));
                }
            }
            for take in &gone.takes {
                self.remove_chain_files(&gone.job, take.n);
            }
        }
    }

    /// Keeps what a deleted job or take owes ComfyUI cleanup until ComfyUI answers.
    fn keep_owing(&self, name: &str, owing: &Owing) -> Result<(), Missing> {
        if owing.is_empty() {
            return Ok(());
        }
        let file = self.owed_dir.join(format!("{name}.json"));
        let kept = std::fs::create_dir_all(&self.owed_dir)
            .and_then(|()| serde_json::to_vec(owing).map_err(std::io::Error::from))
            .and_then(|bytes| keep_file(&file, &bytes));
        kept.map_err(|e| Missing::Storage(e.to_string()))?;
        self.owing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(file);
        self.wake_workers();
        Ok(())
    }

    /// Forgets what was kept under `name` by [`Desk::keep_owing`].
    fn drop_owing(&self, name: &str) {
        let file = self.owed_dir.join(format!("{name}.json"));
        self.owing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|owing| *owing != file);
        let _ = std::fs::remove_file(file);
    }

    /// Cleans up ComfyUI history and uploaded inputs owed by deleted jobs when `clean_comfyui` is
    /// enabled.
    async fn pay_owing(&self) {
        let files = std::mem::take(
            &mut *self
                .owing
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        for file in files {
            let kept = std::fs::read(&file).ok();
            let Some(owing) = kept.and_then(|kept| serde_json::from_slice::<Owing>(&kept).ok())
            else {
                let _ = std::fs::remove_file(&file);
                continue;
            };
            let mut paid = true;
            for prompt in &owing.prompts {
                paid &= self.take_out(prompt).await;
            }
            for name in &owing.uploads {
                let placeholder = if name.starts_with("vd-speech-") {
                    crate::voice::silent_wav()
                } else {
                    picture::blank()
                };
                paid &= self.comfy.upload(name, placeholder).await.is_ok();
            }
            if paid {
                let _ = std::fs::remove_file(&file);
            } else {
                warn!("what a deleted job owes ComfyUI stays owed: it did not answer");
                self.owing
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(file);
            }
        }
    }

    /// Chooses the take that is a job's video, or, with `None`, none: the job then uses the
    /// first take that was made. An export that joins another take of the job is broken off.
    pub fn choose(&self, id: &str, n: Option<u32>) -> Result<Job, Missing> {
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        let before = job.chosen;
        job.choose(n)?;
        if let Err(e) = self.record(job) {
            job.chosen = before;
            return Err(Missing::Storage(e.to_string()));
        }
        let using = job.using().map(|take| take.n);
        self.stop_exports(|order| order.joins(id).is_some_and(|joined| Some(joined) != using));
        Ok(job.clone())
    }

    /// Marks or unmarks a job as a milestone asset of its label. For a video job, exports of
    /// its label are stopped when the milestone flag changes, as the joined video list may
    /// change.
    pub fn set_milestone(&self, id: &str, milestone: bool) -> Result<Job, Missing> {
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        let before_milestone = job.milestone;
        let before_archived = job.archived;
        let label = job.label.clone();
        let is_video = job.kind == Kind::Video;
        job.milestone = milestone;
        if milestone {
            job.archived = false;
        }
        if let Err(e) = self.record(job) {
            job.milestone = before_milestone;
            job.archived = before_archived;
            return Err(Missing::Storage(e.to_string()));
        }
        if is_video && (before_milestone != milestone || before_archived != job.archived) {
            self.stop_exports(|order| order.label == label);
        }
        Ok(job.clone())
    }

    /// Manually moves a non-milestone job to or from the label's archive (`保管庫`).
    pub fn set_archived(&self, id: &str, archived: bool) -> Result<Job, Missing> {
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        if archived && job.milestone {
            return Err(Missing::MilestoneArchived);
        }
        let before = job.archived;
        let label = job.label.clone();
        let is_video = job.kind == Kind::Video;
        job.archived = archived;
        if let Err(e) = self.record(job) {
            job.archived = before;
            return Err(Missing::Storage(e.to_string()));
        }
        if is_video && before != archived {
            self.stop_exports(|order| order.label == label);
        }
        Ok(job.clone())
    }

    /// Sets or clears which Storyboard keyframe pair (`[start_id, end_id]`) a video job bridges.
    pub fn set_between(&self, id: &str, between: Option<[String; 2]>) -> Result<Job, Missing> {
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        if job.kind != Kind::Video {
            return Err(Missing::NotVideo);
        }
        let before = job.between.clone();
        let label = job.label.clone();
        job.between = between;
        if let Err(e) = self.record(job) {
            job.between = before;
            return Err(Missing::Storage(e.to_string()));
        }
        if before != job.between {
            self.stop_exports(|order| order.label == label);
        }
        Ok(job.clone())
    }

    /// Imports an existing picture (upload or local asset) directly as a finished keyframe still
    /// (confirmed Storyboard asset when `milestone: true`, or workbench candidate when `false`)
    /// without invoking ComfyUI or the LLM.
    pub async fn import_keyframe(&self, import: KeyframeImport) -> Result<Job, Refusal> {
        let label = import.label.unwrap_or_else(label::default_id);
        if self.lock().shelf.get(&label).is_none() {
            return Err(Refusal::NoSuchLabel);
        }
        let (bytes, origin) = self
            .bytes(import.source)
            .map_err(|unread| unread.refusal("picture".to_owned()))?;
        let storage = |e: std::io::Error| Refusal::Storage(e.to_string());
        let (id, dir) = self.room().map_err(storage)?;
        let saved = tokio::task::spawn_blocking({
            let dir = dir.clone();
            move || -> Result<(u32, u32), String> {
                let (png, width, height) = picture::png(&bytes)?;
                std::fs::write(dir.join(job::KEPT_STILL), png).map_err(|e| e.to_string())?;
                Ok((width, height))
            }
        })
        .await
        .map_err(|e| Refusal::Picture {
            slot: "picture".to_owned(),
            message: e.to_string(),
        })
        .and_then(|res| {
            res.map_err(|message| Refusal::Picture {
                slot: "picture".to_owned(),
                message,
            })
        });
        let (width, height) = match saved {
            Ok(size) => size,
            Err(refusal) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(refusal);
            }
        };
        let label_text = import
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                origin.name.as_deref().map(|n| {
                    let base = n.rsplit('/').next().unwrap_or(n);
                    base.rsplit_once('.').map_or(base, |(s, _)| s).to_owned()
                })
            })
            .unwrap_or_else(|| "キーフレーム".to_owned());
        let mut job = imported_keyframe_job(
            id,
            label,
            label_text,
            Shape::of(width, height),
            import.milestone,
            import.source_frame,
        );
        self.admit(&mut job)?;
        Ok(job)
    }

    fn validate_refine_upscale(
        &self,
        upscale: Option<RefineUpscale>,
        upscale_preset: Option<&str>,
    ) -> Result<Option<String>, Missing> {
        let Some(target) = upscale else {
            return Ok(None);
        };
        let Some(cfg) = self.config.upscale.as_ref() else {
            return Err(Missing::UpscaleNotOffered);
        };
        if let RefineUpscale::Megapixels(target_mp) = target
            && (!target_mp.is_finite() || !VIDEO_MEGAPIXELS.contains(&target_mp))
        {
            return Err(Missing::MegapixelsOutOfRange);
        }
        if upscale_preset.is_some() {
            cfg.validate_preset(upscale_preset, false)
                .map_err(|_| Missing::NoSuchUpscalePreset)
        } else {
            Ok(None)
        }
    }

    /// Adds a refined take from finished video take `n`: keeps the same seed, video model and
    /// megapixels, and uses `steps` (or the model's full default steps when `None`). When
    /// `upscale` is given, runs a one-shot pipeline ending in `SeedVR2` (2x `Factor` with
    /// `upscale.unet`, or `Megapixels` target with `draft_unet` if set), skipping Stage 1 when
    /// take `n` is already at the target step count.
    pub fn refine(
        &self,
        id: &str,
        n: u32,
        steps: Option<u32>,
        upscale: Option<RefineUpscale>,
        upscale_preset: Option<&str>,
    ) -> Result<Job, Missing> {
        if let Some(s) = steps
            && !(1..=MAX_SAMPLE_STEPS).contains(&s)
        {
            return Err(Missing::SampleStepsOutOfRange(MAX_SAMPLE_STEPS));
        }
        let explicit_preset = self.validate_refine_upscale(upscale, upscale_preset)?;
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        if job.kind != Kind::Video {
            return Err(Missing::NotVideo);
        }
        let resolved_preset = match (upscale, explicit_preset) {
            (Some(_), Some(name)) => Some(name),
            (Some(target), None) => {
                let rough = job.is_rough_video() || matches!(target, RefineUpscale::Megapixels(_));
                self.config
                    .upscale
                    .as_ref()
                    .and_then(|cfg| cfg.default_preset(rough))
                    .map(str::to_owned)
            }
            (None, _) => None,
        };
        let source = job.take(n).ok_or(Missing::NoSuchTake)?;
        if source.phase != Phase::Done || source.video.is_none() {
            return Err(Missing::NotMade);
        }
        if source.uses_upscale() {
            return Err(Missing::NotRefinable);
        }
        let seed = source.seed;
        let megapixels = source.megapixels;
        let ref_image_size = source.ref_image_size;
        let source_steps = source.sample_steps;
        let source_model = source.model.clone();
        let model_name = job.made_with(source).0.map(|choice| choice.name.as_str());
        let (resolved, _) = self
            .chosen(Kind::Video, model_name)
            .map_err(|_| Missing::NoSuchModel)?;
        let default_steps = resolved
            .as_ref()
            .map_or(self.models().1.steps, |choice| choice.steps);
        let target_steps = steps.filter(|&s| s != default_steps);
        let direct_upscale = target_steps == source_steps;
        if direct_upscale && upscale.is_none() {
            return Err(Missing::NotRefinable);
        }
        let before = job.clone();
        let model = if direct_upscale {
            source_model
        } else {
            resolved
        };
        let added = job.add_takes(
            vec![(model, None)],
            Some(seed),
            fresh_seed,
            now_micros(),
            now(),
        );
        if let Some(&new_n) = added.first()
            && let Some(take) = job.take_mut(new_n)
        {
            take.sample_steps = if direct_upscale {
                source_steps
            } else {
                target_steps
            };
            take.megapixels = megapixels;
            take.ref_image_size = ref_image_size;
            take.refined_from = (!direct_upscale).then_some(n);
            take.upscaled_from = direct_upscale.then_some(n);
            take.upscale = !direct_upscale && matches!(upscale, Some(RefineUpscale::Factor));
            take.upscale_megapixels = match upscale {
                Some(RefineUpscale::Megapixels(target_mp)) => Some(target_mp),
                Some(RefineUpscale::Factor) | None => None,
            };
            take.upscale_preset = resolved_preset;
        }
        if let Err(e) = self.record(job) {
            *job = before;
            return Err(Missing::Storage(e.to_string()));
        }
        let updated = job.clone();
        drop(book);
        self.words.notify_one();
        self.wake_workers();
        Ok(updated)
    }

    /// Adds an upscaled take from finished video or still take `n`.
    pub fn upscale(&self, id: &str, n: u32, upscale_preset: Option<&str>) -> Result<Job, Missing> {
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        let (resolved_preset, model, image_model, sample_steps, megapixels, ref_image_size, seed) =
            match job.kind {
                Kind::Video => {
                    let Some(cfg) = self.config.upscale.as_ref() else {
                        return Err(Missing::UpscaleNotOffered);
                    };
                    let explicit_preset = if upscale_preset.is_some() {
                        cfg.validate_preset(upscale_preset, false)
                            .map_err(|_| Missing::NoSuchUpscalePreset)?
                    } else {
                        None
                    };
                    let resolved_preset = explicit_preset
                        .or_else(|| cfg.default_preset(job.is_rough_video()).map(str::to_owned));
                    let source = job.take(n).ok_or(Missing::NoSuchTake)?;
                    if source.phase != Phase::Done || source.video.is_none() {
                        return Err(Missing::NotMade);
                    }
                    if source.uses_upscale() || source.is_cutout() {
                        return Err(Missing::NotRefinable);
                    }
                    (
                        resolved_preset,
                        source.model.clone(),
                        None,
                        source.sample_steps,
                        source.megapixels,
                        source.ref_image_size,
                        source.seed,
                    )
                }
                Kind::Still => {
                    if self
                        .config
                        .image
                        .as_ref()
                        .and_then(|img| img.upscale.as_ref())
                        .is_none()
                    {
                        return Err(Missing::StillsMoved);
                    }
                    let source = job.take(n).ok_or(Missing::NoSuchTake)?;
                    if source.phase != Phase::Done || source.video.is_none() {
                        return Err(Missing::NotMade);
                    }
                    if source.uses_upscale() || source.is_cutout() {
                        return Err(Missing::NotRefinable);
                    }
                    (
                        None,
                        None,
                        source.image_model.clone(),
                        None,
                        None,
                        RefImageSize::Match,
                        source.seed,
                    )
                }
            };
        let before = job.clone();
        let added = job.add_takes(
            vec![(model, image_model)],
            Some(seed),
            fresh_seed,
            now_micros(),
            now(),
        );
        if let Some(&new_n) = added.first()
            && let Some(take) = job.take_mut(new_n)
        {
            take.sample_steps = sample_steps;
            take.megapixels = megapixels;
            take.ref_image_size = ref_image_size;
            take.upscaled_from = Some(n);
            take.upscale_preset = resolved_preset;
        }
        if let Err(e) = self.record(job) {
            *job = before;
            return Err(Missing::Storage(e.to_string()));
        }
        let updated = job.clone();
        drop(book);
        self.wake_workers();
        Ok(updated)
    }

    /// Adds a background-removed cutout take from finished still take `n` (`PramaLLC/BEN3`).
    pub fn remove_background(&self, id: &str, n: u32) -> Result<Job, Missing> {
        if self
            .config
            .image
            .as_ref()
            .and_then(|img| img.background_removal.as_ref())
            .is_none()
        {
            return Err(Missing::StillsMoved);
        }
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        if job.kind != Kind::Still {
            return Err(Missing::NotStill);
        }
        let source = job.take(n).ok_or(Missing::NoSuchTake)?;
        if source.phase != Phase::Done || source.video.is_none() {
            return Err(Missing::NotMade);
        }
        if source.is_cutout() {
            return Err(Missing::NotRefinable);
        }
        let image_model = source.image_model.clone();
        let seed = source.seed;
        let before = job.clone();
        let added = job.add_takes(
            vec![(None, image_model)],
            Some(seed),
            fresh_seed,
            now_micros(),
            now(),
        );
        if let Some(&new_n) = added.first()
            && let Some(take) = job.take_mut(new_n)
        {
            take.cutout_from = Some(n);
        }
        if let Err(e) = self.record(job) {
            *job = before;
            return Err(Missing::Storage(e.to_string()));
        }
        let updated = job.clone();
        drop(book);
        self.wake_workers();
        Ok(updated)
    }

    /// Wakes every take worker lane (generation and, when enabled, parallel upscale).
    pub(super) fn wake_workers(&self) {
        self.wake.notify_one();
        self.wake_upscale.notify_one();
    }

    fn running_empty(&self) -> bool {
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_empty()
    }

    /// Takes the next take for `lane`: one a stopped server left under way, which goes on from
    /// where it was, or, unless the queue is held, the next one from the queue whose job has its
    /// prompt.
    fn claim(&self, lane: job::Lane) -> Option<(Job, Take, Arc<Notify>, bool)> {
        let held = self.held();
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let skip: Vec<(String, u32)> = running.iter().map(|r| (r.id.clone(), r.take)).collect();
        let mut book = self.lock();
        let (id, n) = job::next_in(&book.jobs, held, lane, &skip)
            .map(|(job, take)| (job.id.clone(), take.n))?;
        let cancel = Arc::new(Notify::new());
        running.push(Running {
            id: id.clone(),
            take: n,
            cancel: cancel.clone(),
        });
        // held until the take is taken: a stop in between finds it taken, not queued
        let job = book.jobs.iter_mut().find(|job| job.id == id)?;
        let take = job.take_mut(n)?;
        let resumed = take.under_way();
        if !resumed {
            take.enter(Phase::Waiting, now());
        }
        let take = take.clone();
        self.save(job);
        let job = job.clone();
        drop(book);
        drop(running);
        Some((job, take, cancel, resumed))
    }

    /// What a take a stopped server left under way had put into ComfyUI, as far as its record
    /// tells: once it is generating, its job's pictures may be uploaded, and once it names a
    /// prompt, that may be queued.
    fn ran_before(&self, job: &Job, take: &Take) -> Ran {
        if take.phase != Phase::Generating && take.prompt_id.is_none() {
            return Ran::default();
        }
        Ran {
            began: true,
            uploads: self.uploads_of(job),
            prompt: take.prompt_id.clone(),
        }
    }

    /// The names a job's pictures (and any uploaded source videos or portable motion-context
    /// latents) are uploaded to ComfyUI under.
    fn uploads_of(&self, job: &Job) -> Vec<String> {
        upload_names(&self.dir(job), job)
    }

    /// The workers: one has the LLM write the prompts of the jobs, one at a time, as soon as
    /// they are ordered; the other(s) run the takes in priority order while the queue is not held.
    pub async fn run(self: Arc<Self>) {
        tokio::spawn(self.clone().word());
        if self.config.parallel_upscale {
            tokio::spawn(self.clone().run_lane(job::Lane::Upscale));
            self.run_lane(job::Lane::Generate).await;
        } else {
            self.run_lane(job::Lane::Any).await;
        }
    }

    async fn run_lane(self: Arc<Self>, lane: job::Lane) {
        let primary = lane != job::Lane::Upscale;
        let wake = if lane == job::Lane::Upscale {
            &self.wake_upscale
        } else {
            &self.wake
        };
        loop {
            if primary && !self.under_way() && self.running_empty() {
                self.clear_traces().await;
            }
            let Some((job, take, cancel, resumed)) = self.claim(lane) else {
                let hold_ends = self.until_a_hold_ends();
                tokio::select! {
                    () = wake.notified() => {}
                    () = tokio::time::sleep(hold_ends.unwrap_or_default()), if hold_ends.is_some() => {}
                }
                continue;
            };
            let n = take.n;
            if resumed {
                info!(job = %job.id, take = n, phase = ?take.phase, ?lane, "goes on from where it was");
            } else {
                info!(job = %job.id, take = n, ?lane, "started");
            }
            let ran = Mutex::new(self.ran_before(&job, &take));
            // a take that was to be stopped when the server stopped ends here
            let outcome = if take.owed.stopping {
                None
            } else {
                tokio::select! {
                    result = self.make(&job, &take, &ran) => Some(result),
                    () = cancel.notified() => None,
                }
            };
            let ran = ran
                .into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match outcome {
                Some(Ok(made)) => {
                    info!(job = %job.id, take = n, made = made.file, "done");
                    self.finish(&job.id, n, made, ran.began);
                }
                Some(Err(failure)) => {
                    if self.config.clean_comfyui {
                        warn!(job = %job.id, take = n, at = ?failure.at, "failed");
                    } else {
                        warn!(job = %job.id, take = n, at = ?failure.at, "failed: {}", failure.message);
                    }
                    self.end(&job.id, n, ran.began, |take| {
                        take.fail(failure.at, failure.message, now());
                    });
                }
                None => {
                    if let Some(prompt) = &ran.prompt {
                        self.comfy.stop(prompt).await;
                    }
                    info!(job = %job.id, take = n, "cancelled");
                    self.end(&job.id, n, ran.began, |take| {
                        take.enter(Phase::Cancelled, now());
                    });
                }
            }
            self.running
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .retain(|r| !(r.id == job.id && r.take == n));
            self.stir();
            self.take_back(&job.id).await;
        }
    }

    /// The worker that has the LLM write the prompts, one at a time: of the jobs whose takes
    /// wait for one, the job whose take was asked for first. It does not wait for the takes
    /// that are made meanwhile, and they do not wait for it.
    async fn word(self: Arc<Self>) {
        loop {
            let Some((job, words, seed, stop, resumed)) = self.claim_words() else {
                self.words.notified().await;
                continue;
            };
            if resumed {
                info!(job = %job.id, phase = ?Phase::Writing, "goes on from where it was");
            } else {
                info!(job = %job.id, ?words, "the prompt is being written");
            }
            let started = Instant::now();
            let written = tokio::select! {
                written = self.worded(&job, words, seed) => Some(written),
                () = stop.notified() => None,
            };
            self.worded_out(&job.id, words, written, started.elapsed().as_secs_f64());
        }
    }

    /// Takes the next job whose prompt the LLM is to write, and what of it ([`Job::wanted`]):
    /// its takes that wait for that show that it is being written. Answers with the job, what
    /// is written, the seed of the take that asked first, what breaks the writing off, and
    /// whether a stopped server was writing it.
    fn claim_words(&self) -> Option<(Job, Words, u64, Arc<Notify>, bool)> {
        let mut book = self.lock();
        let id = job::to_word(&book.jobs)?.id.clone();
        let job = book.jobs.iter_mut().find(|job| job.id == id)?;
        let words = job.wanted()?;
        // the takes that wait for what is written now: all of them for the job's own prompts
        let waiting: Vec<u32> = job
            .takes
            .iter()
            .filter(|take| take.waits() && !job.ready_for(take))
            .filter(|take| words == Words::Own || job.told_in(take).map(Words::In) == Some(words))
            .map(|take| take.n)
            .collect();
        let resumed = job
            .takes
            .iter()
            .any(|take| take.phase == Phase::Writing && waiting.contains(&take.n));
        let mut seed = None;
        for take in job
            .takes
            .iter_mut()
            .filter(|take| waiting.contains(&take.n))
        {
            seed.get_or_insert(take.seed);
            take.enter(Phase::Writing, now());
        }
        self.save(job);
        let stop = Arc::new(Notify::new());
        *self
            .writing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Writing {
            id,
            stop: stop.clone(),
        });
        Some((job.clone(), words, seed.unwrap_or_default(), stop, resumed))
    }

    /// Puts down what came of writing a job's prompt: the prompt, which the takes that waited
    /// are made from in their turn; or why the LLM did not write it, which they fail with;
    /// or, with `None`, that no take waited for it any more.
    fn worded_out(
        &self,
        id: &str,
        words: Words,
        written: Option<Result<WordedOutput, String>>,
        seconds: f64,
    ) {
        let mut book = self.lock();
        let Book { jobs, .. } = &mut *book;
        if let Some(job) = jobs.iter_mut().find(|job| job.id == id) {
            // the takes that waited for what was written: all of them for the job's own prompts
            let waited: Vec<u32> = job
                .takes
                .iter()
                .filter(|take| take.waits() && !job.ready_for(take))
                .filter(|take| {
                    words == Words::Own || job.told_in(take).map(Words::In) == Some(words)
                })
                .map(|take| take.n)
                .collect();
            match written {
                Some(Ok((worded, chosen_seconds))) => {
                    if let Some(chosen) = chosen_seconds {
                        job.seconds = chosen;
                    }
                    info!(job = %id, seconds, ?words, chosen_seconds, "the prompt is written");
                    if let Words::In(tags) = words {
                        job.others.retain(|other| other.tags != tags);
                        job.others.push(job::Worded {
                            tags,
                            prompts: worded,
                        });
                    } else if job.kind == Kind::Video && worded.len() > 1 {
                        job.prompt = worded.first().cloned();
                        job.clip_prompts = worded;
                    } else {
                        let mut worded = worded.into_iter();
                        let prompt = worded.next().unwrap_or_default();
                        job.prompt = Some(prompt);
                        // the prompts of the steps after the first, in the same breath
                        for (step, prompt) in job.steps.iter_mut().zip(worded) {
                            step.prompt = Some(prompt);
                        }
                    }
                    // the takes it was written for; those of another form wait for their own
                    let ready: Vec<u32> = job
                        .takes
                        .iter()
                        .filter(|take| waited.contains(&take.n) && job.ready_for(take))
                        .map(|take| take.n)
                        .collect();
                    for take in job.takes.iter_mut().filter(|take| take.waits()) {
                        if ready.contains(&take.n) {
                            take.took.writing = Some(seconds);
                        }
                        take.enter(Phase::Queued, now());
                    }
                }
                Some(Err(message)) => {
                    if self.config.clean_comfyui {
                        warn!(job = %id, at = ?Stage::Llm, "failed");
                    } else {
                        warn!(job = %id, at = ?Stage::Llm, "failed: {message}");
                    }
                    for take in job.takes.iter_mut().filter(|take| waited.contains(&take.n)) {
                        take.fail(Stage::Llm, message.clone(), now());
                    }
                }
                None => info!(job = %id, "the prompt is no longer waited for"),
            }
            self.save(job);
        }
        // in the same breath: a take added from now on finds the prompt, or asks anew
        *self
            .writing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        drop(book);
        self.wake_workers();
    }

    /// Whether take `n` of a job is written down as generating.
    fn generating(&self, id: &str, n: u32) -> bool {
        self.job(id)
            .and_then(|job| job.take(n).map(|take| take.phase == Phase::Generating))
            .unwrap_or(false)
    }

    /// Whether a take is under way: one a stopped server left so, before the worker takes it.
    fn under_way(&self) -> bool {
        let book = self.lock();
        book.jobs
            .iter()
            .any(|job| job.takes.iter().any(Take::under_way))
    }

    /// Puts take `n` in its end with `change`. When `clean_comfyui` is enabled, marks the take's
    /// ComfyUI prompt history and the job's uploaded pictures for cleanup.
    fn end(&self, id: &str, n: u32, began: bool, change: impl FnOnce(&mut Take)) {
        let mut book = self.lock();
        let Some(at) = book.jobs.iter().position(|job| job.id == id) else {
            return;
        };
        let owes = began && self.config.clean_comfyui;
        let job = &mut book.jobs[at];
        let dir = self.dir(job);
        let steps = !job.steps.is_empty();
        let chained = job.chain_clips() > 1;
        let Some(take) = job.take_mut(n) else {
            return;
        };
        change(take);
        take.owed.leftovers = owes;
        let unmade = (steps || chained || take.two_stage_upscale())
            && matches!(take.phase, Phase::Failed | Phase::Cancelled);
        if unmade {
            for midway in take.midway.drain(..) {
                if job::is_kept_output(&midway) {
                    let _ = std::fs::remove_file(dir.join(midway));
                }
            }
        }
        let discard = take.owed.discard;
        if owes {
            job.pictures_left = true;
        }
        if unmade && chained {
            self.remove_chain_files(job, n);
        }
        if !discard {
            self.save(job);
            return;
        }
        let ended = job.clone();
        let gone = job
            .forget(Which::Take(n))
            .map_err(Missing::from)
            .and_then(|forgotten| self.put_down(&mut book, at, ended, forgotten.gone));
        match gone {
            Ok(gone) => {
                drop(book);
                info!(job = %id, take = n, "deleted");
                self.clear_out(&gone);
            }
            Err(e) => {
                warn!(job = %id, take = n, "a take that ended stays, though it was deleted: {e:?}");
                self.save(&book.jobs[at]);
            }
        }
    }

    /// The take is made: records its kept video/still and midway pictures.
    fn finish(&self, id: &str, n: u32, made: Made, began: bool) {
        self.end(id, n, began, |take| {
            take.video = Some(made.file);
            take.midway = made.midway;
            take.enter(Phase::Done, now());
        });
    }

    /// Takes a finished take's prompt out of ComfyUI's history when `clean_comfyui` is enabled.
    async fn wipe(&self, prompt: Option<&str>) -> bool {
        match prompt {
            Some(prompt) => self.take_out(prompt).await,
            None => true,
        }
    }

    /// Takes prompt `id` out of ComfyUI: what it still runs or queues of it is stopped, and its
    /// entry goes from the history once it has left the queue. Answers whether ComfyUI said the
    /// entry went.
    async fn take_out(&self, id: &str) -> bool {
        self.comfy.stop(id).await;
        // a stopped prompt enters the history when it has left the queue, not before
        self.comfy.left(id).await;
        // while nobody else has used ComfyUI, what comes up from under the desk's own entry
        // ran before it: the desk made room for its own then
        let uncovers = self.on_offer() >= 2 && self.untouched().await;
        let gone = self.comfy.forget(id).await;
        if gone {
            self.gone_from_comfyui(id);
            if uncovers
                && let Ok(work) = self.comfy.work().await
                && let Mark::Seen { newest, .. } = &mut *self.seen()
            {
                *newest = work.newest;
            }
        }
        gone
    }

    /// Whether nobody else has used ComfyUI since the desk last looked, as far as it shows.
    async fn untouched(&self) -> bool {
        let Ok(work) = self.comfy.work().await else {
            return false;
        };
        let mark = self.seen().clone();
        model::since(&mark, &work, |id| self.ours(id)) == Since::Nobody
    }

    /// Overwrites uploaded input files in ComfyUI with a minimal blank placeholder when
    /// `clean_comfyui` is enabled.
    async fn blank(&self, job: &Job) -> bool {
        let mut stay = 0;
        for name in self.uploads_of(job) {
            let placeholder = if name.starts_with("vd-speech-") {
                crate::voice::silent_wav()
            } else {
                picture::blank()
            };
            if self.comfy.upload(&name, placeholder).await.is_err() {
                stay += 1;
            }
        }
        if stay > 0 {
            warn!(job = %job.id, "{stay} pictures stay in ComfyUI's input directory: it did not take the empty one");
        }
        stay == 0
    }

    /// Takes what a job owes out of ComfyUI when `clean_comfyui` is enabled: finished takes'
    /// history entries and, once no take is underway or waiting, uploaded pictures.
    async fn take_back(&self, id: &str) {
        let Some(job) = self.job(id) else {
            return;
        };
        let clean = self.config.clean_comfyui;
        for take in job
            .takes
            .iter()
            .filter(|take| take.owed.leftovers && take.phase.finished())
        {
            if !clean || self.wipe(take.prompt_id.as_deref()).await {
                self.update_take(id, take.n, |take| take.owed.leftovers = false);
            }
        }
        if job.pictures_left && !job.unfinished() {
            let blanked = !clean || self.blank(&job).await;
            if blanked {
                self.update(id, |job| {
                    if !job.unfinished() {
                        job.pictures_left = false;
                    }
                });
            }
        }
    }

    /// Cleans up ComfyUI traces recorded for finished or deleted jobs.
    async fn clear_traces(&self) {
        let traces = std::mem::take(
            &mut *self
                .traces
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        for id in traces {
            self.take_back(&id).await;
        }
        self.pay_owing().await;
    }

    /// Has ComfyUI let go of the model it holds when that is, or may be, another one than
    /// the job's `unet`: ComfyUI does not do so by itself, and two models do not fit into
    /// the memory one of them fills, be they video models, image models or one of each. A
    /// job that swaps waits, and says from when on and for how long. Nothing is done where
    /// one model is on offer: there is none to swap.
    ///
    /// What the desk knows of the model is what it sent, unless others have used ComfyUI
    /// since: prompts of others are waited for while they are queued, and one that ended on
    /// top of the history leaves the model not known ([`model::since`]).
    async fn make_room(&self, job: &Job, take: &Take, unet: &str) -> Result<(), String> {
        if !self.config.manage_models || self.on_offer() < 2 {
            return Ok(());
        }
        loop {
            let (work, others) = self.look(job, take).await;
            let looked = work.is_some();
            let held = if others {
                Held::Unknown
            } else {
                self.held
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone()
            };
            // whatever others make from now on ends up on top of what ComfyUI showed
            let mark = work.map_or(Mark::Blind, |work| Mark::Seen {
                newest: work.newest,
                queued: None,
            });
            let before = model::before(&held, unet);
            if before == Before::AsItIs {
                *self.seen() = mark;
                return Ok(());
            }
            // not known until ComfyUI has let go: the job may be stopped before
            self.holds(Held::Unknown);
            let swaps = before == Before::Swap;
            if swaps {
                self.update_take(&job.id, take.n, |take| {
                    take.enter(Phase::Waiting, now());
                    take.took.swapping = Some(0.0);
                });
            }
            let started = Instant::now();
            self.comfy.free(swaps).await?;
            let seconds = started.elapsed().as_secs_f64();
            info!(job = %job.id, take = take.n, seconds, "ComfyUI let go of the model it held");
            if swaps {
                self.update_take(&job.id, take.n, |take| take.took.swapping = Some(seconds));
            }
            self.holds(Held::Nothing);
            *self.seen() = mark;
            // others may have queued prompts while ComfyUI let go: it is looked at again
            if !looked {
                return Ok(());
            }
        }
    }

    /// Looks at the work ComfyUI shows before a take is queued, and waits while prompts of
    /// others are queued there: ComfyUI would make each of them with its own model before the
    /// take, after it let go of the one it holds, and load the take's model beside the last
    /// of them. Answers with what ComfyUI showed, `None` when it did not show it, and whether
    /// others may have used ComfyUI since the desk last looked.
    async fn look(&self, job: &Job, take: &Take) -> (Option<Work>, bool) {
        let mut waited = false;
        let (work, others) = loop {
            let work = match self.comfy.work().await {
                Ok(work) => work,
                Err(e) => {
                    warn!(job = %job.id, take = take.n, "{e}: what ComfyUI holds is not known");
                    break (None, true);
                }
            };
            let mark = self.seen().clone();
            match model::since(&mark, &work, |id| self.ours(id)) {
                Since::Queued => {
                    // they run with their models: also for the next take, should this one stop
                    *self.seen() = Mark::Blind;
                    if !waited {
                        info!(job = %job.id, take = take.n, "waits for prompts of others in ComfyUI's queue");
                        // also a take that ComfyUI lost, which is made again
                        self.update_take(&job.id, take.n, |take| {
                            take.enter(Phase::Waiting, now());
                            take.waiting_for = vec![COMFYUI.to_owned()];
                        });
                    }
                    waited = true;
                    crate::pace::wait(POLL).await;
                }
                since => break (Some(work), since == Since::Others),
            }
        };
        // also what a take that waited when the server stopped still says
        if waited || take.waiting_for.iter().any(|name| name == COMFYUI) {
            self.update_take(&job.id, take.n, |take| {
                take.waiting_for.retain(|name| name != COMFYUI);
            });
        }
        // what was waited for has run, and may have been taken out of the history since
        (work, others || waited)
    }

    /// Sends a request to the LLM and answers with its reply, if it comes `within` that time.
    async fn chat(
        &self,
        body: &(impl Serialize + ?Sized),
        within: Duration,
    ) -> Result<Value, String> {
        let llm = &self.config.llm;
        let response = self
            .http
            .post(format!("{}/chat/completions", llm.url))
            .json(body)
            .timeout(within)
            .send()
            .await
            .map_err(|e| format!("the LLM at {} did not answer: {e}", llm.url))?;
        if !response.status().is_success() {
            let status = response.status();
            let text: String = response
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(300)
                .collect();
            return Err(format!("the LLM answered HTTP {status}: {text}"));
        }
        response.json().await.map_err(|e| e.to_string())
    }

    /// The pictures of a job, as the LLM looks at them: `pictures` of `job`, with what each is
    /// to the LLM.
    async fn sights(
        &self,
        job: &Job,
        pictures: Vec<(rewrite::Role, &Picture)>,
    ) -> Result<Vec<rewrite::Sight>, String> {
        let mut sights = Vec::new();
        for (role, kept) in pictures {
            let bytes = self
                .read(&job.id, &kept.file)
                .map_err(|e| format!("{}: {e}", kept.file))?;
            let small =
                tokio::task::spawn_blocking(move || picture::jpeg(&bytes, picture::SIGHT_EDGE))
                    .await
                    .map_err(|e| e.to_string())??;
            sights.push(rewrite::Sight {
                role,
                data_url: picture::data_url(&small),
            });
        }
        Ok(sights)
    }

    /// Asks the LLM for the parts of the prompt. An answer that leaves words of the instruction
    /// out is not taken: the LLM is asked again and told which. When it runs out of tries, no
    /// answer is used and the error names what is still missing ([`rewrite::unfinished`]).
    /// `ask` is the first request; the ones after it differ in their seed and in what they
    /// name as missing.
    async fn write(&self, ask: &rewrite::Ask<'_>) -> Result<rewrite::Written, String> {
        self.write_up_to(ask, rewrite::TRIES)
            .await
            .map_err(CarriedError::into_message)
    }

    async fn write_up_to(
        &self,
        ask: &rewrite::Ask<'_>,
        max_tries: u64,
    ) -> Result<rewrite::Written, CarriedError> {
        let model = self.config.llm.model.as_deref();
        self.carried_up_to(
            max_tries,
            |attempt, missed| {
                let again = rewrite::Ask {
                    seed: ask.seed.wrapping_add(attempt),
                    missed,
                    ..ask.clone()
                };
                rewrite::body(model, &again)
            },
            rewrite::read,
            |written| written.left_out(ask.setting, ask.instruction),
        )
        .await
    }

    /// Translates a video request into a [`rewrite::Written`]. Short requests run in a single
    /// call (falling back to bisection only when a multi-clause prompt still misses words); long
    /// settings or timelines are split into clip-sized Japanese sections so each section is
    /// translated and retried independently without discarding passing sections.
    async fn write_video(&self, ask: &rewrite::Ask<'_>) -> Result<rewrite::Written, String> {
        if rewrite::fits_single_call(ask) {
            let can_bisect = rewrite::bisect_section(ask.instruction).is_some()
                || rewrite::bisect_section(ask.setting).is_some();
            if !can_bisect {
                return self.write(ask).await;
            }
            return match self.write_up_to(ask, 2).await {
                Ok(written) => Ok(written),
                Err(err) if err.splittable() => self.write_sectioned(ask, true).await,
                Err(err) => Err(err.into_message()),
            };
        }
        self.write_sectioned(ask, false).await
    }

    async fn write_sectioned(
        &self,
        ask: &rewrite::Ask<'_>,
        force_bisect: bool,
    ) -> Result<rewrite::Written, String> {
        let started = Instant::now();
        let mut run = SectionRun::new(ask, if force_bisect { 2 } else { 0 });
        let setting_chunks = planned_chunks(ask.setting, force_bisect);
        let timeline_sections = planned_chunks(ask.instruction, force_bisect);
        let timings = rewrite::section_timings(&timeline_sections, ask.seconds);

        let combine_first = !force_bisect
            && setting_chunks.len() <= 1
            && timeline_sections.len() >= 2
            && ask.setting.trim().chars().count() + timeline_sections[0].chars().count()
                <= rewrite::COMBINED_INITIAL_MAX_CHARS;

        let (mut written, start_idx) = if combine_first {
            let seed = run.take_seeds(2);
            let init_ask = rewrite::Ask {
                setting: ask.setting,
                instruction: &timeline_sections[0],
                seconds: timings[0].seconds,
                allowed_seconds: &[],
                shape: ask.shape,
                background: ask.background,
                sights: &run.first_and_refs,
                seed,
                missed: &[],
                refmod_hints: ask.refmod_hints,
                control_video: ask.control_video,
                ref_video_count: ask.ref_video_count,
                speech_hint: ask.speech_hint,
            };
            match self.write_up_to(&init_ask, 2).await {
                Ok(w) => (w, 1),
                Err(err) if err.splittable() => {
                    self.start_sectioned_base(
                        &setting_chunks,
                        &timeline_sections,
                        &timings,
                        &mut run,
                    )
                    .await?
                }
                Err(err) => return Err(err.into_message()),
            }
        } else {
            self.start_sectioned_base(&setting_chunks, &timeline_sections, &timings, &mut run)
                .await?
        };

        if start_idx < timeline_sections.len() {
            let remaining: Vec<(String, rewrite::SectionTiming)> = timeline_sections[start_idx..]
                .iter()
                .cloned()
                .zip(timings[start_idx..].iter().copied())
                .collect();
            self.write_timeline_sections(
                &mut written,
                remaining,
                start_idx,
                timeline_sections.len(),
                run.last_frame,
                &mut run,
            )
            .await?;
        }
        if !ask.allowed_seconds.is_empty() {
            written.recommended_seconds = Some(rewrite::pick_auto_seconds(
                None,
                &written.steps,
                ask.allowed_seconds,
                ask.seconds,
            ));
        }

        // keep prompt text and instructions out of logs
        info!(
            setting_chunks = setting_chunks.len(),
            timeline_sections = timeline_sections.len(),
            steps = written.steps.len(),
            seconds = started.elapsed().as_secs_f64(),
            "wrote video prompt in sections"
        );
        Ok(written)
    }

    async fn start_sectioned_base(
        &self,
        setting_chunks: &[String],
        timeline_sections: &[String],
        timings: &[rewrite::SectionTiming],
        run: &mut SectionRun<'_>,
    ) -> Result<(rewrite::Written, usize), String> {
        if !setting_chunks.is_empty() {
            let opening = timeline_sections.first().map_or("", String::as_str);
            let base = self
                .write_setting_chunks(setting_chunks, opening, run)
                .await?;
            if timeline_sections.is_empty() {
                let hold = rewrite::Step {
                    does: "The scene holds as described.".into(),
                    how: String::new(),
                    seconds: f64::from(run.ask.seconds),
                };
                return Ok((base.into_written(vec![hold], Vec::new()), 0));
            }
            return Ok((base.into_written(Vec::new(), Vec::new()), 0));
        }
        // Setting is empty: translate the opening timeline slice (bisecting if needed) to establish
        // `pictures`, `scene`, `camera`, `keeps`, and `sounds`, then queue any bisected tail.
        let mut head = timeline_sections[0].clone();
        let mut head_timing = timings[0];
        let mut deferred_tail: Vec<(String, rewrite::SectionTiming)> = Vec::new();
        let mut depth = 0_usize;
        let mut written = loop {
            let can_split =
                depth < rewrite::MAX_SUBSPLIT_DEPTH && rewrite::bisect_section(&head).is_some();
            let max_tries = if can_split { 2 } else { rewrite::TRIES };
            let is_only = timeline_sections.len() == 1 && deferred_tail.is_empty();
            let sights: Vec<rewrite::Sight> = if is_only {
                run.ask.sights.to_vec()
            } else {
                run.first_and_refs.clone()
            };
            let init_ask = rewrite::Ask {
                setting: "",
                instruction: &head,
                seconds: head_timing.seconds,
                allowed_seconds: &[],
                shape: run.ask.shape,
                background: run.ask.background,
                sights: &sights,
                seed: run.take_seeds(max_tries),
                missed: &[],
                refmod_hints: run.ask.refmod_hints,
                control_video: run.ask.control_video,
                ref_video_count: run.ask.ref_video_count,
                speech_hint: run.ask.speech_hint,
            };
            match self.write_up_to(&init_ask, max_tries).await {
                Ok(w) => break w,
                Err(err) if err.splittable() && can_split => {
                    let (left, right) = rewrite::bisect_section(&head).expect("checked");
                    let (t_left, t_right) = rewrite::split_timing(head_timing, &left, &right);
                    head = left;
                    head_timing = t_left;
                    deferred_tail.insert(0, (right, t_right));
                    depth += 1;
                }
                Err(err) => return Err(err.into_message()),
            }
        };
        if !deferred_tail.is_empty() {
            let total = timeline_sections.len() + deferred_tail.len();
            let tail_last = (timeline_sections.len() == 1)
                .then_some(run.last_frame)
                .flatten();
            self.write_timeline_sections(&mut written, deferred_tail, 1, total, tail_last, run)
                .await?;
        }
        Ok((written, 1))
    }

    async fn write_setting_chunks(
        &self,
        chunks: &[String],
        opening: &str,
        run: &mut SectionRun<'_>,
    ) -> Result<rewrite::SettingPart, String> {
        let model = self.config.llm.model.as_deref();
        let mut queue: VecDeque<(String, usize)> = chunks.iter().cloned().map(|c| (c, 0)).collect();
        let mut base: Option<rewrite::SettingPart> = None;
        while let Some((chunk, depth)) = queue.pop_front() {
            let can_split =
                depth < rewrite::MAX_SUBSPLIT_DEPTH && rewrite::bisect_section(&chunk).is_some();
            let max_tries = if can_split { 2 } else { rewrite::TRIES };
            let seed = run.take_seeds(max_tries);
            let is_first = base.is_none();
            let result = self
                .carried_up_to(
                    max_tries,
                    |attempt, missed| {
                        let req = rewrite::SettingAsk {
                            setting: &chunk,
                            opening: if is_first { opening } else { "" },
                            seconds: run.ask.seconds,
                            auto_seconds: !run.ask.allowed_seconds.is_empty(),
                            shape: run.ask.shape,
                            background: run.ask.background,
                            sights: if is_first { &run.first_and_refs } else { &[] },
                            prior: base.as_ref(),
                            seed: seed.wrapping_add(attempt),
                            missed,
                            refmod_hints: if is_first { run.ask.refmod_hints } else { &[] },
                        };
                        rewrite::setting_body(model, &req)
                    },
                    rewrite::read_setting,
                    |part| part.left_out(&chunk),
                )
                .await;
            match result {
                Ok(part) => {
                    if let Some(existing) = base.as_mut() {
                        existing.merge(part);
                    } else {
                        base = Some(part);
                    }
                }
                Err(err) if err.splittable() && can_split => {
                    let (left, right) = rewrite::bisect_section(&chunk).expect("checked");
                    queue.push_front((right, depth + 1));
                    queue.push_front((left, depth + 1));
                }
                Err(err) => return Err(err.into_message()),
            }
        }
        Ok(base.unwrap_or_default())
    }

    async fn write_timeline_sections(
        &self,
        written: &mut rewrite::Written,
        sections: Vec<(String, rewrite::SectionTiming)>,
        index_offset: usize,
        total_sections: usize,
        last_frame: Option<&rewrite::Sight>,
        run: &mut SectionRun<'_>,
    ) -> Result<(), String> {
        let model = self.config.llm.model.as_deref();
        let count = sections.len();
        let mut queue: VecDeque<(String, rewrite::SectionTiming, usize, bool, usize)> = sections
            .into_iter()
            .enumerate()
            .map(|(i, (text, timing))| (text, timing, index_offset + i + 1, i + 1 == count, 0))
            .collect();
        while let Some((text, timing, sec_idx, is_final, depth)) = queue.pop_front() {
            let can_split =
                depth < rewrite::MAX_SUBSPLIT_DEPTH && rewrite::bisect_section(&text).is_some();
            let max_tries = if can_split { 2 } else { rewrite::TRIES };
            let seed = run.take_seeds(max_tries);
            let context = rewrite::SectionContext::from_written(written);
            let section_last = is_final.then_some(last_frame).flatten();
            let result = self
                .carried_up_to(
                    max_tries,
                    |attempt, missed| {
                        let req = rewrite::SectionAsk {
                            instruction: &text,
                            section_index: sec_idx,
                            section_total: total_sections.max(sec_idx),
                            section_timing: timing,
                            total_seconds: run.ask.seconds,
                            auto_seconds: !run.ask.allowed_seconds.is_empty(),
                            shape: run.ask.shape,
                            background: run.ask.background,
                            last_frame: section_last,
                            context: &context,
                            seed: seed.wrapping_add(attempt),
                            missed,
                        };
                        rewrite::section_body(model, &req)
                    },
                    rewrite::read_section,
                    |part| part.left_out(&text),
                )
                .await;
            match result {
                Ok(part) => written.append_section(part),
                Err(err) if err.splittable() && can_split => {
                    let (left, right) = rewrite::bisect_section(&text).expect("checked");
                    let (t_left, t_right) = rewrite::split_timing(timing, &left, &right);
                    queue.push_front((right, t_right, sec_idx, is_final, depth + 1));
                    queue.push_front((left, t_left, sec_idx, false, depth + 1));
                }
                Err(err) => return Err(err.into_message()),
            }
        }
        Ok(())
    }

    /// Asks the LLM for the parts of the prompt of a still, as [`Self::write`] does for a
    /// video.
    async fn depict(&self, ask: &depict::Ask<'_>) -> Result<depict::Written, String> {
        let model = self.config.llm.model.as_deref();
        let based = ask.based();
        self.carried(
            |attempt, missed| {
                let again = depict::Ask {
                    seed: ask.seed + attempt,
                    missed,
                    ..ask.clone()
                };
                depict::body(model, &again)
            },
            |reply| depict::read(reply, ask.tags).map(|written| written.pointed(ask.tags, based)),
            |written| written.left_out(ask.instruction),
        )
        .await
    }

    /// Has the LLM write the parts of the prompt of a still ([`Self::depict`]) and, when
    /// pictures come with it, read the prompt they make against the request ([`check`]).
    /// While it differs, the LLM writes its answer again, told where, and the answer is read
    /// again, up to [`check::TRIES`] readings. An answer that still differs is not used: the
    /// error names where ([`check::unresolved`]), with why the last answer written again did
    /// not come, when it did not. A first answer that cannot be read is used as it was written;
    /// one written again that cannot be read leaves the differences found before standing.
    /// `job` is the job it is written for, to name in the log.
    async fn depicted(
        &self,
        ask: &depict::Ask<'_>,
        job: Option<&str>,
    ) -> Result<depict::Written, String> {
        let mut written = self.depict(ask).await?;
        if ask.pictures() == 0 {
            return Ok(written);
        }
        let started = Instant::now();
        let pictures = check::Pictures::of(ask);
        let Some(mut found) = self.checked(ask, &written, pictures, job).await else {
            return Ok(written);
        };
        let first = found.len();
        let mut rewrites = 0;
        // why the last answer written again did not come
        let mut not_written = None;
        while !found.is_empty() && rewrites + 1 < check::TRIES {
            rewrites += 1;
            let prompt = depict::tagged(&written.prompt(), pictures.count(), ask.tags);
            let told = check::told(&prompt, &found, pictures);
            // past the seeds the tries of the answer before used
            let again = depict::Ask {
                seed: ask.seed + rewrites * rewrite::TRIES,
                told: Some(&told),
                ..ask.clone()
            };
            let other = match self.depict(&again).await {
                Ok(other) => other,
                Err(e) => {
                    not_written = Some(e);
                    break;
                }
            };
            // nothing tells the differences were put right: they stand
            let Some(then) = self.checked(ask, &other, pictures, job).await else {
                break;
            };
            (written, found) = (other, then);
        }
        // keep prompt text, instructions, and check differences out of logs
        info!(
            job = job.map(tracing::field::display),
            found = first,
            rewrites,
            left = found.len(),
            seconds = started.elapsed().as_secs_f64(),
            "the prompt is checked"
        );
        if found.is_empty() {
            return Ok(written);
        }
        let why = check::unresolved(&found, pictures);
        Err(match not_written {
            Some(e) => format!("{why}\n{e}"),
            None => why,
        })
    }

    /// Has the LLM read the prompt `written` makes against the request of `ask`, and answers
    /// with where it differs; `None` when it could not be read.
    async fn checked(
        &self,
        ask: &depict::Ask<'_>,
        written: &depict::Written,
        pictures: check::Pictures,
        job: Option<&str>,
    ) -> Option<Vec<check::Difference>> {
        let laid = written.laid();
        let text = check::text(pictures, ask.instruction, &laid);
        let body = check::body(self.config.llm.model.as_deref(), &text, ask.seed);
        let read = match self.chat(&body, CHECKING).await {
            Ok(reply) => check::read(&reply, &laid, pictures),
            Err(e) => Err(e),
        };
        // why is not told: the reply may quote the prompt
        read.inspect_err(|_| {
            warn!(
                job = job.map(tracing::field::display),
                "the prompt could not be checked"
            );
        })
        .ok()
    }

    /// Has the LLM carry an instruction over, and asks again while its answer leaves words
    /// out. `body` makes the request of an attempt, told what the last answer left out;
    /// `read` reads a reply, and `left_out` finds what an answer left out. An answer that
    /// leaves words out is never used: when the tries run out, the error names what the last
    /// answer read left out ([`rewrite::unfinished`]), or, with none read, why not. An LLM
    /// that does not answer ends the tries with its error.
    async fn carried<W>(
        &self,
        body: impl Fn(u64, &[String]) -> depict::Body,
        read: impl Fn(&Value) -> Result<W, String>,
        left_out: impl Fn(&W) -> Vec<String>,
    ) -> Result<W, String> {
        self.carried_up_to(rewrite::TRIES, body, read, left_out)
            .await
            .map_err(CarriedError::into_message)
    }

    async fn carried_up_to<W>(
        &self,
        max_tries: u64,
        body: impl Fn(u64, &[String]) -> depict::Body,
        read: impl Fn(&Value) -> Result<W, String>,
        left_out: impl Fn(&W) -> Vec<String>,
    ) -> Result<W, CarriedError> {
        let mut last = String::new();
        let mut missed = Vec::new();
        let mut min_tokens = 0_u32;
        for attempt in 0..max_tries {
            let mut req = body(attempt, &missed);
            if min_tokens > req.max_tokens() {
                req = req.with_max_tokens(min_tokens);
            }
            let sent_tokens = req.max_tokens();
            let reply = self
                .chat(&req, WRITING)
                .await
                .map_err(CarriedError::Other)?;
            match read(&reply) {
                Ok(written) => {
                    missed = left_out(&written);
                    if missed.is_empty() {
                        return Ok(written);
                    }
                }
                Err(e) => {
                    if e.contains("finish_reason: length") {
                        min_tokens = sent_tokens.saturating_mul(2).min(16384);
                    }
                    last = e;
                }
            }
        }
        Err(if !missed.is_empty() {
            CarriedError::Missed(missed)
        } else if last.contains("finish_reason: length") {
            CarriedError::Length(last)
        } else {
            CarriedError::Other(last)
        })
    }

    /// Has the LLM write the prompt of a job, and answers with it and with what the user
    /// reads to check it: for a still of steps, those of each step, in their order. `seed` is
    /// the seed of the take that asked for it.
    #[allow(clippy::too_many_lines)]
    async fn worded(&self, job: &Job, words: Words, seed: u64) -> Result<WordedOutput, String> {
        let seed = seed % 0xffff_ffff;
        match job.kind {
            Kind::Video => {
                let pictures = job.pictures.all();
                let pictures = pictures.into_iter().map(|(slot, kept)| (role(slot), kept));
                let sights = self.sights(job, pictures.collect()).await?;
                let refmod_hints = self.refmod_hints(&job.refmods).await;
                let has_control = job.control_video.is_some();
                let llm_auto_seconds = job.auto_seconds && !has_control && job.speech.is_none();
                let allowed: &[u32] = if llm_auto_seconds {
                    &self.config.video.seconds
                } else {
                    &[]
                };
                let speech_hint = job.speech.as_ref().map(|sp| {
                    rewrite::format_speech_hint(
                        sp.character.as_deref(),
                        sp.text.as_deref(),
                        sp.start_secs,
                        sp.duration_secs,
                    )
                });
                let ask = rewrite::Ask {
                    setting: &job.setting,
                    instruction: &job.instruction,
                    seconds: job.seconds,
                    allowed_seconds: allowed,
                    shape: job.shape,
                    background: job.background,
                    sights: &sights,
                    seed,
                    missed: &[],
                    refmod_hints: &refmod_hints,
                    control_video: has_control,
                    ref_video_count: job.ref_videos.len(),
                    speech_hint: speech_hint.as_deref(),
                };
                let written = self.write_video(&ask).await?;
                let effective_seconds = if llm_auto_seconds {
                    rewrite::pick_auto_seconds(
                        written.recommended_seconds,
                        &written.steps,
                        &self.config.video.seconds,
                        job.seconds,
                    )
                } else {
                    job.seconds
                };
                let chosen = llm_auto_seconds.then_some(effective_seconds);
                let refs = job.pictures.refs.len();
                let ref_video_audio_sources: Vec<usize> = job
                    .ref_videos
                    .iter()
                    .take(shot::MAX_REF_VIDEOS)
                    .enumerate()
                    .filter_map(|(i, rv)| (rv.use_audio && rv.has_audio).then_some(i + 1))
                    .collect();
                let spec = rewrite::PromptSpec {
                    has_first: job.pictures.first.is_some(),
                    has_last: job.pictures.last.is_some(),
                    ref_images: refs,
                    ref_videos: job.ref_videos.len().min(shot::MAX_REF_VIDEOS),
                    ref_video_audio_sources,
                };
                let target_frames = job
                    .control_target_frames()
                    .or_else(|| job.speech_target_frames());
                let clips = if let Some(frames) = target_frames {
                    shot::chain_clips_for_frames(
                        frames,
                        job.pictures.last.is_some(),
                        job.clip_prompts.len(),
                    )
                } else {
                    shot::chain_clips(
                        effective_seconds,
                        job.pictures.last.is_some(),
                        job.clip_prompts.len(),
                    )
                };
                if clips > 1 {
                    let split = written.chain_prompts_for(clips, effective_seconds, &spec);
                    let prompts = split
                        .into_iter()
                        .map(|clip| {
                            let tagged = rewrite::with_tags(&clip, refs, &written.shows);
                            job.background.apply_video(&tagged)
                        })
                        .collect();
                    Ok((prompts, chosen))
                } else {
                    let duration_secs = target_frames.map_or_else(
                        || f64::from(effective_seconds),
                        |frames| f64::from(frames) / 24.0,
                    );
                    let tagged = rewrite::with_tags(
                        &written.prompt_for(duration_secs, &spec),
                        refs,
                        &written.shows,
                    );
                    let prompt = job.background.apply_video(&tagged);
                    Ok((vec![prompt], chosen))
                }
            }
            Kind::Still => {
                let count = 1 + job.steps.len();
                let first = (job.instruction.as_str(), &job.pictures.refs);
                let after = job
                    .steps
                    .iter()
                    .map(|step| (step.instruction.as_str(), &step.refs));
                let tags = match words {
                    Words::Own => self.tags(job.kind, job.image_model.as_ref()),
                    Words::In(tags) => tags,
                };
                let mut worded = Vec::with_capacity(count);
                for (k, (instruction, refs)) in std::iter::once(first).chain(after).enumerate() {
                    let written = self
                        .depicted_step(job, k, instruction, refs, seed, tags)
                        .await;
                    // which step did not come out, where there are several
                    worded.push(written.map_err(|e| {
                        if count > 1 {
                            format!("step {} of {count}: {e}", k + 1)
                        } else {
                            e
                        }
                    })?);
                }
                Ok((worded, None))
            }
        }
    }

    /// Has the LLM write the prompt of step `k` (from 0) of a still, from its `instruction` and
    /// reference pictures `refs`, and answers with it and with what the user reads to check
    /// it. Written once for all the takes of models whose tags are of the form `tags`, by the
    /// rules of that form.
    ///
    /// A step after the first changes the picture the one before it made, which is not there
    /// yet: the LLM is told there is a picture to change and is shown the step's reference
    /// pictures alone. Shown the job's picture to change in its place, it wrote what stays as
    /// that picture has it, and undid the steps before ("the red ball" after the ball was made
    /// blue, or a cat).
    async fn depicted_step(
        &self,
        job: &Job,
        k: usize,
        instruction: &str,
        refs: &[Picture],
        seed: u64,
        tags: Tags,
    ) -> Result<String, String> {
        let base = job.pictures.base.as_ref().filter(|_| k == 0);
        let unseen = k > 0;
        // the reference pictures are counted from the picture to change, shown or not
        let mut roles = depict::roles(base.is_some() || unseen, refs.len());
        if unseen {
            roles.remove(0);
        }
        let pictures = base.into_iter().chain(refs);
        let sights = self
            .sights(job, roles.into_iter().zip(pictures).collect())
            .await?;
        let ask = depict::Ask {
            instruction,
            shape: (k == 0 && job.pictures.base.is_none()).then_some(job.shape),
            background: if k == 0 {
                job.background
            } else {
                crate::job::Background::Scene
            },
            sights: &sights,
            seed,
            missed: &[],
            tags,
            told: None,
            unseen,
        };
        let written = self.depicted(&ask, Some(&job.id)).await?;
        let prompt = depict::with_tags(&written.prompt(), ask.pictures(), &written.shows, tags);
        let prompt = if k == 0 {
            job.background.apply_still(&prompt, base.is_some())
        } else {
            prompt
        };
        Ok(prompt)
    }

    /// The image model a still is made with: `chosen`, the one of its take or its job; a
    /// record without one is made with the one offered first.
    fn image_model(&self, chosen: Option<&ImageChoice>) -> Option<ImageChoice> {
        let first = || self.image_models().map(|(_, first)| first.clone());
        chosen.cloned().or_else(first)
    }

    /// The form of the tags the model of a job of `kind` reads its pictures under: for a still
    /// `chosen`, the image model of a take or of its job ([`Self::image_model`]).
    fn tags(&self, kind: Kind, chosen: Option<&ImageChoice>) -> Tags {
        match kind {
            Kind::Video => Tags::Picture,
            Kind::Still => self
                .image_model(chosen)
                .map_or(Tags::Picture, |choice| choice.family.tags()),
        }
    }

    /// Uploads a job's pictures to ComfyUI and answers with the names to load them by.
    async fn hand_over(&self, job: &Job, ran: &Mutex<Ran>) -> Result<Vec<String>, String> {
        let ran = || {
            ran.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        ran().began = true;
        let mut names = Vec::new();
        for (_, kept) in job.every_picture() {
            let bytes = self
                .read(&job.id, &kept.file)
                .map_err(|e| format!("{}: {e}", kept.file))?;
            let name = picture::upload_name(&bytes, picture::ext(&kept.file));
            if !ran().uploads.contains(&name) {
                ran().uploads.push(name.clone());
            }
            names.push(self.comfy.upload(&name, bytes).await?);
        }
        Ok(names)
    }

    /// Uploads a local video `path` to ComfyUI for upscaling take `take_n`.
    async fn hand_over_video_file(
        &self,
        job: &Job,
        take_n: u32,
        path: &Path,
        ran: &Mutex<Ran>,
    ) -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = upscale::upload_name(&job.id, take_n);
        {
            let mut guard = ran
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.began = true;
            if !guard.uploads.contains(&name) {
                guard.uploads.push(name.clone());
            }
        }
        self.comfy.upload(&name, bytes).await
    }

    /// Uploads the locally saved portable motion-context latent of clip `clip_index` (from 1)
    /// to ComfyUI's `input/` directory so clip `clip_index + 1` can load it via `folder="input"`.
    async fn hand_over_latent(
        &self,
        job: &Job,
        take_n: u32,
        clip_index: usize,
        ran: &Mutex<Ran>,
    ) -> Result<String, String> {
        let kept = job::kept_chain_latent(take_n, clip_index);
        let path = self.dir(job).join(&kept);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = shot::chain_latent_upload_name(&job.id, take_n, clip_index);
        {
            let mut guard = ran
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.began = true;
            if !guard.uploads.contains(&name) {
                guard.uploads.push(name.clone());
            }
        }
        self.comfy.upload(&name, bytes).await
    }

    /// Makes one take, a video or a still, and answers with its file, relative to ComfyUI's
    /// output directory. A take a stopped server left under way goes on from where its record
    /// says it was: one that was queued is followed.
    ///
    /// A still whose steps are made with more than one model is made in parts, one graph for
    /// each run of steps of one model ([`Job::parts`]), one after the other: each changes the
    /// picture the part before it made, and ComfyUI lets go of one model before it loads the
    /// next. The take asks for the GPU once. A part that is made leaves its pictures on the way
    /// with the take, and its entry goes from ComfyUI's history, so a server that stops goes on
    /// with the next part.
    #[allow(clippy::too_many_lines)] // one part after the other
    async fn make(&self, job: &Job, take: &Take, ran: &Mutex<Ran>) -> Result<Made, Failure> {
        let pure_upscale = take.upscaled_from.is_some();
        let pure_cutout = take.cutout_from.is_some();
        let post_pass = pure_upscale || pure_cutout;
        let two_stage = take.two_stage_upscale();
        let chain_clips = if post_pass { 1 } else { job.chain_clips() };
        let is_chain = job.kind == Kind::Video && chain_clips > 1;
        let (video, _) = job.made_with(take);
        let models = job.step_models(Some(take));
        let prompts: Vec<String> = if post_pass {
            Vec::new()
        } else {
            let prompts = job.prompts_for(take);
            if prompts.is_empty() {
                return Err(failure(Stage::Llm)("the job has no prompt".into()));
            }
            // An image model sees a picture only under a tag of its own form. A take is sent the
            // prompts written in its form, or the job's in the form of its: those say the same once
            // their tags are where the LLM was told the same in either form. The job keeps its
            // prompts in the form of its own model, each step in that of the model it has.
            let (kept, prompts): (Vec<String>, Vec<String>) = match job.kind {
                Kind::Video => (
                    prompts.iter().map(|p| (*p).to_owned()).collect(),
                    prompts.iter().map(|p| (*p).to_owned()).collect(),
                ),
                Kind::Still => {
                    let form = |prompt: &str, model: Option<&&ImageChoice>| {
                        self.tags(job.kind, model.copied()).rewritten(prompt)
                    };
                    let own = job.step_models(None);
                    (
                        (job.prompts().iter().enumerate())
                            .map(|(k, p)| form(p, own.get(k).and_then(Option::as_ref)))
                            .collect(),
                        (prompts.iter().enumerate())
                            .map(|(k, p)| form(p, models.get(k).and_then(Option::as_ref)))
                            .collect(),
                    )
                }
            };
            if job.kind == Kind::Still || job.clip_prompts.is_empty() {
                self.update(&job.id, |job| {
                    let mut kept = kept.into_iter();
                    job.prompt = kept.next();
                    for (step, prompt) in job.steps.iter_mut().zip(kept) {
                        step.prompt = Some(prompt);
                    }
                });
            }
            prompts
        };

        let comfyui = failure(Stage::Comfyui);
        if is_chain && !self.ffmpeg {
            return Err(comfyui(
                "ffmpeg and ffprobe are required to join chained long videos".into(),
            ));
        }
        let parts = job.parts(take);
        let count = if post_pass {
            1
        } else if is_chain {
            chain_clips + usize::from(two_stage)
        } else if two_stage {
            2
        } else {
            prompts.len()
        };
        // what the parts made before the server stopped
        let mut midway = take.midway.clone();
        // a take names a prompt from the moment it may have been queued: one a stopped server
        // left so, generating or asking for the GPU again, is followed
        let mut queued = take.prompt_id.clone();
        let mut started: Option<Instant> = None;
        let bgm_path_buf = job.bgm.as_ref().map(|b| self.dir(job).join(&b.file));
        let bgm_spec = job.bgm.as_ref().and_then(|b| {
            let p = bgm_path_buf.as_deref()?;
            p.is_file().then_some(crate::join::BgmSpec {
                path: p,
                start_secs: b.start_secs,
            })
        });
        let speech_path_buf = job.speech.as_ref().map(|s| self.dir(job).join(&s.file));
        let speech_mux = job.speech.as_ref().and_then(|s| {
            let p = speech_path_buf.as_deref()?;
            (bgm_spec.is_none() && self.ffmpeg && p.is_file()).then_some(crate::join::SpeechMux {
                path: p,
                start_secs: s.start_secs,
                duration_secs: s.duration_secs,
            })
        });
        let target_frames = job.control_target_frames();
        for (i, part) in parts.iter().enumerate() {
            if part.to <= midway.len() {
                continue;
            }
            let stage_upscale = pure_upscale || (two_stage && i + 1 == parts.len());
            if two_stage && i + 1 == parts.len() {
                self.update_take(&job.id, take.n, |t| t.upscaling = true);
            }
            let chain = (is_chain && !stage_upscale).then_some((part.from, chain_clips));
            let handed = if stage_upscale && is_chain {
                let joined_name = job::kept_chain_joined(take.n);
                let joined_path = self.dir(job).join(&joined_name);
                if !joined_path.is_file() {
                    let clip_paths: Vec<PathBuf> = midway
                        .iter()
                        .take(chain_clips)
                        .map(|file| self.dir(job).join(file))
                        .collect();
                    export::concat_chain_with(&clip_paths, target_frames, bgm_spec, &joined_path)
                        .await
                        .map_err(&comfyui)?;
                    if let Some(sp) = speech_mux {
                        export::mux_speech(&joined_path, sp, &joined_path)
                            .await
                            .map_err(&comfyui)?;
                    }
                }
                Some(joined_name)
            } else {
                (part.from.checked_sub(2)).and_then(|k| midway.get(k).cloned())
            };
            let with = if pure_cutout {
                let bg = self
                    .config
                    .image
                    .as_ref()
                    .and_then(|img| img.background_removal.as_ref())
                    .ok_or_else(|| comfyui("still background removal is not set".into()))?;
                With::StillBackgroundRemoval(bg.clone())
            } else if stage_upscale {
                match job.kind {
                    Kind::Video => {
                        let upscale = self
                            .config
                            .upscale
                            .as_ref()
                            .ok_or_else(|| comfyui("video upscaling is not set".into()))?;
                        With::Upscale(
                            upscale
                                .resolve(take.upscale_preset.as_deref(), take.upscale_megapixels),
                        )
                    }
                    Kind::Still => {
                        let upscale = self
                            .config
                            .image
                            .as_ref()
                            .and_then(|img| img.upscale.as_ref())
                            .ok_or_else(|| comfyui("still upscaling is not set".into()))?;
                        With::StillUpscale(upscale.clone())
                    }
                }
            } else if job.ripple.is_some() {
                let ripple_cfg = self
                    .config
                    .video
                    .ripple
                    .as_ref()
                    .ok_or_else(|| comfyui("video ripple is not set in settings".into()))?;
                let fallback = video.cloned().unwrap_or_else(|| self.models().1.clone());
                With::Ripple(ripple_cfg.clone(), fallback)
            } else {
                match job.kind {
                    Kind::Video => {
                        With::Video(video.cloned().unwrap_or_else(|| self.models().1.clone()))
                    }
                    Kind::Still => {
                        let model = models.get(part.from - 1).copied().flatten();
                        let choice = self.image_model(model);
                        With::Still(
                            choice.ok_or_else(|| comfyui("no image model is on offer".into()))?,
                        )
                    }
                }
            };
            let piece = Piece {
                part: *part,
                of: count,
                handed,
                chain,
                with,
            };
            let with = &piece.with;
            let id = if let Some(id) = queued.take() {
                // ComfyUI went on with it while the server was stopped
                let since = Duration::from_secs(now().saturating_sub(take.phase_since_unix));
                started = Some(
                    Instant::now()
                        .checked_sub(since)
                        .unwrap_or_else(Instant::now),
                );
                id
            } else {
                self.make_room(job, take, with.unet())
                    .await
                    .map_err(&comfyui)?;
                started.get_or_insert_with(Instant::now);
                self.update_take(&job.id, take.n, |take| take.enter(Phase::Generating, now()));
                let id = job::prompt_id(&job::stem(&job.id, take.n), now_nanos());
                self.queue(job, take, &prompts, &id, ran, &piece)
                    .await
                    .map_err(|failure| in_steps(failure, *part, parts.len()))?
            };
            let made = self
                .followed(job, take, &prompts, &id, ran, &piece)
                .await
                .map_err(|failure| in_steps(failure, *part, parts.len()))?;
            if let Some((clip_idx, total)) = piece.chain {
                let kept_clip = job::kept_chain_clip(take.n, clip_idx);
                self.take_chain_file(job, &made.file, &kept_clip)
                    .await
                    .map_err(&comfyui)?;
                if clip_idx < total {
                    let latent = made.latent.as_deref().ok_or_else(|| {
                        comfyui(format!(
                            "clip {clip_idx} of {total}: ComfyUI finished without saving its motion-context latent"
                        ))
                    })?;
                    let kept_latent = job::kept_chain_latent(take.n, clip_idx);
                    self.take_chain_file(job, latent, &kept_latent)
                        .await
                        .map_err(&comfyui)?;
                }
                self.take_out(&id).await;
                midway.push(kept_clip);
                if i + 1 == parts.len() {
                    let clip_paths: Vec<PathBuf> =
                        midway.iter().map(|file| self.dir(job).join(file)).collect();
                    let final_name = job::kept(Kind::Video, take.n);
                    let final_path = self.dir(job).join(&final_name);
                    export::concat_chain_with(&clip_paths, target_frames, bgm_spec, &final_path)
                        .await
                        .map_err(&comfyui)?;
                    if let Some(sp) = speech_mux {
                        export::mux_speech(&final_path, sp, &final_path)
                            .await
                            .map_err(&comfyui)?;
                    }
                    self.remove_chain_files(job, take.n);
                    midway.clear();
                    let started = started.unwrap_or_else(Instant::now);
                    self.update_take(&job.id, take.n, |take| {
                        take.took.generating = Some(started.elapsed().as_secs_f64());
                    });
                    return Ok(Made {
                        file: final_name,
                        midway,
                        latent: None,
                    });
                }
                let on = midway.clone();
                self.update_take(&job.id, take.n, |take| {
                    take.midway = on;
                    take.prompt_id = None;
                    take.sends = 0;
                });
                info!(
                    job = %job.id,
                    take = take.n,
                    clip = clip_idx,
                    total,
                    "chained clip finished"
                );
                continue;
            }
            let made = self
                .ensure_made_local(job, take.n, made, midway.len(), i + 1 == parts.len())
                .await
                .map_err(&comfyui)?;
            if !stage_upscale && let Some(spec) = job.ripple.as_ref() {
                let anchor_frames: Vec<u32> = spec.anchors.iter().map(|a| a.frame).collect();
                let plan = crate::ripple::plan_window(spec.total_frames, &anchor_frames)
                    .map_err(&comfyui)?;
                if plan.needs_splice && self.ffmpeg {
                    let source_path = self.dir(job).join(&spec.video_file);
                    let local_path = self.dir(job).join(&made.file);
                    export::splice_ripple_window(
                        &source_path,
                        &local_path,
                        plan.start_frame,
                        plan.length,
                        spec.total_frames,
                        &local_path,
                    )
                    .await
                    .map_err(&comfyui)?;
                }
            } else if !stage_upscale
                && job.kind == Kind::Video
                && (target_frames.is_some() || bgm_spec.is_some() || speech_mux.is_some())
            {
                let local_path = self.dir(job).join(&made.file);
                if target_frames.is_some() || bgm_spec.is_some() {
                    export::concat_chain_with(
                        std::slice::from_ref(&local_path),
                        target_frames,
                        bgm_spec,
                        &local_path,
                    )
                    .await
                    .map_err(&comfyui)?;
                }
                if let Some(sp) = speech_mux {
                    export::mux_speech(&local_path, sp, &local_path)
                        .await
                        .map_err(&comfyui)?;
                }
            }
            midway.extend(made.midway);
            if i + 1 == parts.len() {
                // Reclaim intermediate Stage 1 / chained clip files after two-stage SeedVR2 finishes.
                if two_stage {
                    for temp in midway.drain(..) {
                        if let Some(path) = self.lies(job, &temp) {
                            let _ = std::fs::remove_file(path);
                        }
                    }
                    if is_chain {
                        self.remove_chain_files(job, take.n);
                    }
                }
                let started = started.unwrap_or_else(Instant::now);
                self.update_take(&job.id, take.n, |take| {
                    take.took.generating = Some(started.elapsed().as_secs_f64());
                });
                return Ok(Made {
                    file: made.file,
                    midway,
                    latent: None,
                });
            }
            self.take_out(&id).await;
            midway.push(made.file);
            let on = midway.clone();
            self.update_take(&job.id, take.n, |take| {
                take.midway = on;
                take.prompt_id = None;
                take.sends = 0;
            });
            info!(job = %job.id, take = take.n, steps = part.to, "the steps of one model are made");
        }
        Err(comfyui("the take has no step left to make".into()))
    }

    /// Downloads a ComfyUI output file (`relative`) for a chained video clip or latent via
    /// `GET /view` into the job directory under `kept_name`.
    async fn take_chain_file(
        &self,
        job: &Job,
        relative: &str,
        kept_name: &str,
    ) -> Result<(), String> {
        let dest = self.dir(job).join(kept_name);
        let bytes = self.comfy.fetch_view(relative).await?;
        keep_file(&dest, &bytes).map_err(|e| format!("{}: {e}", dest.display()))
    }

    /// Downloads all ComfyUI output files reported for a part via standard `GET /view` into the
    /// job directory.
    async fn ensure_made_local(
        &self,
        job: &Job,
        take_n: u32,
        mut made: Made,
        midway_offset: usize,
        is_final: bool,
    ) -> Result<Made, String> {
        let mut fetched_midway = Vec::with_capacity(made.midway.len());
        for (idx, file) in made.midway.into_iter().enumerate() {
            let kept = job::kept_midway(take_n, midway_offset + idx + 1);
            fetched_midway.push(self.ensure_local_file(job, file, kept).await?);
        }
        made.midway = fetched_midway;
        let kept_main = if is_final {
            job::kept(job.kind, take_n)
        } else if job.kind == Kind::Video {
            job::kept_chain_clip(take_n, midway_offset + 1)
        } else {
            job::kept_midway(take_n, midway_offset + made.midway.len() + 1)
        };
        made.file = self.ensure_local_file(job, made.file, kept_main).await?;
        Ok(made)
    }

    async fn ensure_local_file(
        &self,
        job: &Job,
        relative: String,
        kept_name: String,
    ) -> Result<String, String> {
        if job::is_kept_output(&relative) {
            return Ok(relative);
        }
        let bytes = self.comfy.fetch_view(&relative).await?;
        let dest = self.dir(job).join(&kept_name);
        keep_file(&dest, &bytes).map_err(|e| format!("{}: {e}", dest.display()))?;
        Ok(kept_name)
    }

    /// Uploads a locally kept file from `job`'s directory (e.g. a midway still from a previous
    /// model part) to ComfyUI's `input/` directory via `/upload/image`.
    async fn hand_over_kept_image(
        &self,
        job: &Job,
        file: &str,
        ran: &Mutex<Ran>,
    ) -> Result<String, String> {
        let path = self.dir(job).join(file);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = picture::upload_name(&bytes, picture::ext(file));
        {
            let mut guard = ran
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.began = true;
            if !guard.uploads.contains(&name) {
                guard.uploads.push(name.clone());
            }
        }
        self.comfy.upload(&name, bytes).await
    }

    /// Builds the ComfyUI upscale graph for a resolved upscaler preset, probing the source video
    /// when `ffmpeg` is available so `SeedVR2` segments and target dimensions stay exact.
    async fn upscale_graph(
        &self,
        job: &Job,
        take: &Take,
        piece: &Piece,
        upscale: &ResolvedUpscale,
        ran: &Mutex<Ran>,
    ) -> Result<Value, Failure> {
        let comfyui = failure(Stage::Comfyui);
        let path = if let Some(handed) = &piece.handed {
            self.lies(job, handed)
                .ok_or_else(|| comfyui("stage 1 video file is missing".into()))?
        } else {
            let src_n = take
                .upscaled_from
                .ok_or_else(|| comfyui("upscale take has no source".into()))?;
            self.made(&job.id, Some(src_n), Kind::Video)
                .ok_or_else(|| comfyui(format!("source take {src_n} has no video")))?
        };
        let probed = if self.ffmpeg {
            export::probe(&path).await.ok()
        } else {
            None
        };
        let declared_mp = take.megapixels.unwrap_or(self.config.video.megapixels);
        let actual_mp = probed.as_ref().map_or(declared_mp, join::Facts::megapixels);
        let total_frames = probed
            .as_ref()
            .map_or_else(|| shot::frames(job.seconds), join::Facts::frame_count);
        let video = self
            .hand_over_video_file(job, take.n, &path, ran)
            .await
            .map_err(&comfyui)?;
        let stem = job::stem(&job.id, take.n);
        let prefix = job::prefix(&stem);
        let multiplier = take
            .upscale_megapixels
            .map_or(upscale.multiplier(), |target| {
                upscale::multiplier_for(declared_mp, target)
            });
        let target_mp = take
            .upscale_megapixels
            .unwrap_or(actual_mp * multiplier * multiplier);
        let (src_w, src_h) = probed.as_ref().map_or_else(
            || upscale::fallback_size(job.shape, declared_mp),
            |facts| (facts.frames.width, facts.frames.height),
        );
        Ok(upscale::graph_for_resolved(
            upscale,
            &video,
            multiplier,
            upscale::VideoSpec {
                width: src_w,
                height: src_h,
                total_frames,
                target_mp,
            },
            take.seed,
            &prefix,
        ))
    }

    async fn ripple_graph(
        &self,
        job: &Job,
        take: &Take,
        ripple_cfg: &crate::config::Ripple,
        fallback: &Choice,
        ran: &Mutex<Ran>,
    ) -> Result<Value, Failure> {
        let comfyui = failure(Stage::Comfyui);
        let spec = job
            .ripple
            .as_ref()
            .ok_or_else(|| comfyui("job has no ripple specification".into()))?;
        let anchor_frames: Vec<u32> = spec.anchors.iter().map(|a| a.frame).collect();
        let plan =
            crate::ripple::plan_window(spec.total_frames, &anchor_frames).map_err(&comfyui)?;
        let source_path = self.dir(job).join(&spec.video_file);
        if !source_path.is_file() {
            return Err(comfyui(format!(
                "ripple source video missing: {}",
                source_path.display()
            )));
        }
        let video_bytes = if plan.needs_splice {
            let tmp = self.dir(job).join(format!(".ripple_win_t{}.mp4", take.n));
            export::slice_control_video(&source_path, plan.start_frame, plan.length, &tmp)
                .await
                .map_err(&comfyui)?;
            let bytes = std::fs::read(&tmp).map_err(|e| comfyui(format!("{}: {e}", tmp.display())));
            let _ = std::fs::remove_file(&tmp);
            bytes?
        } else {
            std::fs::read(&source_path)
                .map_err(|e| comfyui(format!("{}: {e}", source_path.display())))?
        };
        let upload_name = crate::ripple::video_upload_name(&job.id, take.n);
        {
            let mut guard = ran
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.began = true;
            if !guard.uploads.contains(&upload_name) {
                guard.uploads.push(upload_name.clone());
            }
        }
        let uploaded_video = self
            .comfy
            .upload(&upload_name, video_bytes)
            .await
            .map_err(&comfyui)?;

        let mut uploaded_anchors: Vec<(u32, String)> = Vec::with_capacity(spec.anchors.len());
        for (anchor, &rel_frame) in spec.anchors.iter().zip(&plan.relative_anchors) {
            let remote = self
                .hand_over_kept_image(job, &anchor.file, ran)
                .await
                .map_err(&comfyui)?;
            uploaded_anchors.push((rel_frame, remote));
        }
        let graph_anchors: Vec<crate::ripple::GraphAnchor<'_>> = uploaded_anchors
            .iter()
            .map(|(frame_idx, image)| crate::ripple::GraphAnchor {
                frame_idx: *frame_idx,
                image: image.as_str(),
            })
            .collect();
        let stem = job::stem(&job.id, take.n);
        let prefix = job::prefix(&stem);
        Ok(crate::ripple::graph(&crate::ripple::GraphParams {
            ripple: ripple_cfg,
            fallback_model: fallback,
            text_encoder: &self.config.model.text_encoder,
            video_vae: &self.config.model.video_vae,
            source_video: &uploaded_video,
            anchors: &graph_anchors,
            width: spec.width,
            height: spec.height,
            length_frames: plan.length,
            seed: take.seed,
            prefix: &prefix,
        }))
    }

    async fn still_upscale_graph(
        &self,
        job: &Job,
        take: &Take,
        upscale: &StillUpscale,
        ran: &Mutex<Ran>,
    ) -> Result<Value, Failure> {
        let comfyui = failure(Stage::Comfyui);
        let src_n = take
            .upscaled_from
            .ok_or_else(|| comfyui("still upscale take has no source".into()))?;
        let path = self
            .made(&job.id, Some(src_n), Kind::Still)
            .ok_or_else(|| comfyui(format!("source take {src_n} has no still")))?;
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| comfyui(format!("source take {src_n} has unusable filename")))?;
        let uploaded = self
            .hand_over_kept_image(job, file_name, ran)
            .await
            .map_err(&comfyui)?;
        let stem = job::stem(&job.id, take.n);
        let prefix = job::prefix(&stem);
        Ok(still::upscale_graph(upscale, &uploaded, &prefix))
    }

    async fn still_background_removal_graph(
        &self,
        job: &Job,
        take: &Take,
        bg: &StillBackgroundRemoval,
        ran: &Mutex<Ran>,
    ) -> Result<Value, Failure> {
        let comfyui = failure(Stage::Comfyui);
        let src_n = take
            .cutout_from
            .ok_or_else(|| comfyui("still background removal take has no source".into()))?;
        let path = self
            .made(&job.id, Some(src_n), Kind::Still)
            .ok_or_else(|| comfyui(format!("source take {src_n} has no still")))?;
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| comfyui(format!("source take {src_n} has unusable filename")))?;
        let uploaded = self
            .hand_over_kept_image(job, file_name, ran)
            .await
            .map_err(&comfyui)?;
        let stem = job::stem(&job.id, take.n);
        let prefix = job::prefix(&stem);
        Ok(still::background_removal_graph(bg, &uploaded, &prefix))
    }

    /// Slices clip `clip_idx` of `job`'s `ControlNet` motion video and uploads it to ComfyUI's
    /// `input/` directory for `LoadVideo` + `MiniMaxH3FunControlNetApply`.
    async fn hand_over_control_slice(
        &self,
        job: &Job,
        take_n: u32,
        clip_idx: usize,
        total: usize,
        ran: &Mutex<Ran>,
    ) -> Result<(String, u32), String> {
        let ctrl = job
            .control_video
            .as_ref()
            .ok_or("job has no control video")?;
        let target_frames = job.control_target_frames().unwrap_or(ctrl.frames);
        let (start_frame, frame_count) = shot::control_clip_window(clip_idx, total, target_frames);
        let src = self.dir(job).join(&ctrl.file);
        if !src.is_file() {
            return Err(format!("control video file missing: {}", src.display()));
        }
        let slice_path = self
            .dir(job)
            .join(format!(".ctrl_slice_t{take_n}_c{clip_idx}.mp4"));
        export::slice_control_video(&src, start_frame, frame_count, &slice_path).await?;
        let bytes =
            std::fs::read(&slice_path).map_err(|e| format!("{}: {e}", slice_path.display()));
        let _ = std::fs::remove_file(&slice_path);
        let bytes = bytes?;
        let name = shot::control_slice_upload_name(&job.id, take_n, clip_idx);
        {
            let mut guard = ran
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.began = true;
            if !guard.uploads.contains(&name) {
                guard.uploads.push(name.clone());
            }
        }
        let uploaded = self.comfy.upload(&name, bytes).await?;
        Ok((uploaded, frame_count))
    }

    /// Uploads a job's locked lip-sync speech audio (or its per-clip slice for chained videos) to
    /// ComfyUI's `input/` directory for `LoadAudio` + `LTXVConcatAVLatent`. Returns `Ok(None)` when
    /// a chained clip's time window does not overlap the speech audio.
    async fn hand_over_speech(
        &self,
        job: &Job,
        take_n: u32,
        chain: Option<(usize, usize)>,
        ran: &Mutex<Ran>,
    ) -> Result<Option<(String, f64)>, String> {
        let Some(speech) = job.speech.as_ref() else {
            return Ok(None);
        };
        let src = self.dir(job).join(&speech.file);
        if !src.is_file() {
            return Err(format!("speech audio file missing: {}", src.display()));
        }
        let (name, bytes, start_secs) = if let Some((clip_idx, _total)) = chain {
            let clip_start = f64::from(
                u32::try_from(clip_idx.saturating_sub(1))
                    .unwrap_or(0)
                    .saturating_mul(shot::CHAIN_STEP_FRAMES),
            ) / f64::from(shot::FPS);
            let clip_dur = f64::from(shot::CHAIN_CLIP_FRAMES) / f64::from(shot::FPS);
            let Some((trim_start, trim_dur, pad_lead)) = crate::voice::speech_clip_window(
                clip_start,
                clip_dur,
                speech.start_secs,
                speech.duration_secs,
            ) else {
                return Ok(None);
            };
            if !self.ffmpeg {
                return Err("ffmpeg is required to slice speech audio for chained videos".into());
            }
            let slice_path = self
                .dir(job)
                .join(format!(".speech_slice_t{take_n}_c{clip_idx}.wav"));
            export::slice_speech_audio(&src, trim_start, trim_dur, pad_lead, &slice_path).await?;
            let bytes =
                std::fs::read(&slice_path).map_err(|e| format!("{}: {e}", slice_path.display()));
            let _ = std::fs::remove_file(&slice_path);
            let name = shot::speech_upload_name(&job.id, take_n, Some(clip_idx), "wav");
            (name, bytes?, 0.0)
        } else {
            let bytes = std::fs::read(&src).map_err(|e| format!("{}: {e}", src.display()))?;
            let ext = speech.file.rsplit_once('.').map_or("wav", |(_, ext)| ext);
            let name = shot::speech_upload_name(&job.id, take_n, None, ext);
            (name, bytes, speech.start_secs)
        };
        {
            let mut guard = ran
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.began = true;
            if !guard.uploads.contains(&name) {
                guard.uploads.push(name.clone());
            }
        }
        let uploaded = self.comfy.upload(&name, bytes).await?;
        Ok(Some((uploaded, start_secs)))
    }

    async fn generation_graph(
        &self,
        job: &Job,
        take: &Take,
        prompts: &[String],
        ran: &Mutex<Ran>,
        piece: &Piece,
    ) -> Result<Value, Failure> {
        let comfyui = failure(Stage::Comfyui);
        let names = self.hand_over(job, ran).await.map_err(&comfyui)?;
        let prev_latent = match piece.chain {
            Some((clip_idx, _)) if clip_idx > 1 => Some(
                self.hand_over_latent(job, take.n, clip_idx - 1, ran)
                    .await
                    .map_err(&comfyui)?,
            ),
            _ => None,
        };
        let handed_image = match (&piece.with, piece.handed.as_deref()) {
            (With::Still(_), Some(file)) => Some(
                self.hand_over_kept_image(job, file, ran)
                    .await
                    .map_err(&comfyui)?,
            ),
            _ => None,
        };
        let control_slice = if matches!(&piece.with, With::Video(_)) && job.control_video.is_some()
        {
            let (clip_idx, total) = piece.chain.unwrap_or((1, 1));
            Some(
                self.hand_over_control_slice(job, take.n, clip_idx, total, ran)
                    .await
                    .map_err(&comfyui)?,
            )
        } else {
            None
        };
        let speech_upload = if matches!(&piece.with, With::Video(_)) && job.speech.is_some() {
            self.hand_over_speech(job, take.n, piece.chain, ran)
                .await
                .map_err(&comfyui)?
        } else {
            None
        };
        let ref_video_uploads =
            if matches!(&piece.with, With::Video(_)) && !job.ref_videos.is_empty() {
                self.hand_over_ref_videos(job, take.n, ran)
                    .await
                    .map_err(&comfyui)?
            } else {
                Vec::new()
            };
        Ok(self.graph(
            job,
            take,
            prompts,
            names,
            prev_latent.as_deref(),
            handed_image.as_deref(),
            control_slice
                .as_ref()
                .map(|(name, frames)| (name.as_str(), *frames)),
            speech_upload
                .as_ref()
                .map(|(name, start)| (name.as_str(), *start)),
            &ref_video_uploads,
            piece,
        ))
    }

    /// Uploads a job's pictures and queues its graph under prompt `id`, and counts that on the
    /// job. The id is written down before the graph is sent, so a server that stops in
    /// between finds the prompt by it.
    async fn queue(
        &self,
        job: &Job,
        take: &Take,
        prompts: &[String],
        id: &str,
        ran: &Mutex<Ran>,
        piece: &Piece,
    ) -> Result<String, Failure> {
        let comfyui = failure(Stage::Comfyui);
        let with = &piece.with;
        let graph = match with {
            With::Upscale(upscale) => self.upscale_graph(job, take, piece, upscale, ran).await?,
            With::StillUpscale(upscale) => {
                self.still_upscale_graph(job, take, upscale, ran).await?
            }
            With::StillBackgroundRemoval(bg) => {
                self.still_background_removal_graph(job, take, bg, ran)
                    .await?
            }
            With::Ripple(ripple_cfg, fallback) => {
                self.ripple_graph(job, take, ripple_cfg, fallback, ran)
                    .await?
            }
            With::Video(_) | With::Still(_) => {
                self.generation_graph(job, take, prompts, ran, piece)
                    .await?
            }
        };
        // from here on ComfyUI holds this model, or is about to, and the prompt is the desk's
        self.holds(Held::Unet(with.unet().to_owned()));
        self.note_queued(id);
        {
            let mut book = self.lock();
            let kept = book.jobs.iter_mut().find(|kept| kept.id == job.id);
            let kept = kept.ok_or_else(|| comfyui("the job is gone".into()))?;
            let made = kept.take_mut(take.n);
            let made = made.ok_or_else(|| comfyui("the take is gone".into()))?;
            // a record from before the sends were counted names a prompt that was sent once
            made.sends = made.sends.max(u32::from(made.prompt_id.is_some())) + 1;
            made.prompt_id = Some(id.to_owned());
            self.record(kept)
                .map_err(|e| comfyui(format!("the job could not be written down: {e}")))?;
        }
        ran.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .prompt = Some(id.to_owned());
        let queued = match self.comfy.submit(&graph, id).await {
            Ok(queued) => queued,
            Err(Unsent::Unanswered(e)) => {
                warn!(job = %job.id, take = take.n, "{e}: ComfyUI is asked where the take stands");
                id.to_owned()
            }
            Err(Unsent::Refused(why)) => {
                // nothing was queued under the id
                self.update_take(&job.id, take.n, |take| take.prompt_id = None);
                self.gone_from_comfyui(id);
                return Err(comfyui(why));
            }
        };
        if queued != id {
            warn!(job = %job.id, take = take.n, "ComfyUI queued the take under an id of its own: a stop in the moment it is sent is not found again");
            self.note_queued(&queued);
            ran.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .prompt = Some(queued.clone());
            self.update_take(&job.id, take.n, |take| {
                take.prompt_id = Some(queued.clone());
            });
        }
        Ok(queued)
    }

    fn resolve_video_loras(&self, names: &[String]) -> Vec<crate::config::Lora> {
        names
            .iter()
            .filter_map(|name| {
                self.config
                    .video
                    .loras
                    .iter()
                    .find(|lora| lora.name == *name)
                    .map(|lora| crate::config::Lora {
                        file: lora.file.clone(),
                        strength: lora.strength,
                    })
            })
            .collect()
    }

    fn resolve_video_control<'a>(
        &'a self,
        job: &Job,
        control_slice: Option<(&'a str, u32)>,
    ) -> Option<shot::Control<'a>> {
        let (video, _) = control_slice?;
        let patch = self.config.video.controlnet.as_ref()?;
        let strength = job
            .control_video
            .as_ref()
            .map_or(patch.default_strength, |c| c.strength);
        Some(shot::Control {
            model_patch: &patch.model_patch,
            video,
            strength,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn video_graph(
        &self,
        job: &Job,
        take: &Take,
        choice: &Choice,
        prompts: &[String],
        first: Option<&str>,
        last: Option<&str>,
        refs: &[String],
        prev_latent: Option<&str>,
        control_slice: Option<(&str, u32)>,
        speech_upload: Option<(&str, f64)>,
        ref_videos: &[shot::RefVideoInput],
        piece: &Piece,
        stem: &str,
    ) -> Value {
        let mut effective = choice.clone();
        if let Some(steps) = take.sample_steps {
            effective.steps = steps;
        }
        let megapixels = take.megapixels.unwrap_or(self.config.video.megapixels);
        let loras = self.resolve_video_loras(&job.loras);
        let control = self.resolve_video_control(job, control_slice);
        let speech =
            speech_upload.map(|(audio, start_secs)| shot::SpeechAudio { audio, start_secs });
        if let Some((clip_idx, total)) = piece.chain {
            let clip_prompt = job.background.apply_video(
                prompts
                    .get(clip_idx - 1)
                    .or_else(|| prompts.first())
                    .map_or("", String::as_str),
            );
            let video_prefix = job::chain_clip_prefix(stem, clip_idx);
            let save_latent_prefix = (clip_idx < total).then(|| job::chain_latent_prefix(stem));
            let keep_tail = clip_idx == total && last.is_some();
            return shot::chain_graph(
                &self.config.model,
                &effective,
                &Shot {
                    prompt: &clip_prompt,
                    seed: shot::chain_seed(take.seed, clip_idx),
                    seconds: job.seconds,
                    length_frames: None,
                    shape: job.shape,
                    megapixels,
                    ref_image_size: take.ref_image_size,
                    first,
                    last,
                    refs,
                    ref_videos,
                    refmods: &job.refmods,
                    loras: &loras,
                    control,
                    speech,
                    prefix: &video_prefix,
                },
                &shot::ChainClip {
                    index: clip_idx,
                    total,
                    prev_latent,
                    save_latent_prefix: save_latent_prefix.as_deref(),
                    keep_tail,
                },
            );
        }
        let prompt = job
            .background
            .apply_video(prompts.first().map_or("", String::as_str));
        let video_prefix = if piece.part.from == piece.of {
            job::prefix(stem)
        } else {
            job::midway_prefix(stem, piece.part.from)
        };
        let length_frames = control_slice
            .map(|(_, frames)| frames)
            .or_else(|| job.speech_target_frames());
        shot::graph(
            &self.config.model,
            &effective,
            &Shot {
                prompt: &prompt,
                seed: take.seed,
                seconds: job.seconds,
                length_frames,
                shape: job.shape,
                megapixels,
                ref_image_size: take.ref_image_size,
                first,
                last,
                refs,
                ref_videos,
                refmods: &job.refmods,
                loras: &loras,
                control,
                speech,
                prefix: &video_prefix,
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn graph(
        &self,
        job: &Job,
        take: &Take,
        prompts: &[String],
        names: Vec<String>,
        prev_latent: Option<&str>,
        handed_image: Option<&str>,
        control_slice: Option<(&str, u32)>,
        speech_upload: Option<(&str, f64)>,
        ref_videos: &[shot::RefVideoInput],
        piece: &Piece,
    ) -> Value {
        let mut names = names.into_iter();
        let first = job.pictures.first.as_ref().and_then(|_| names.next());
        let last = job.pictures.last.as_ref().and_then(|_| names.next());
        let base = job.pictures.base.as_ref().and_then(|_| names.next());
        let refs: Vec<String> = names.by_ref().take(job.pictures.refs.len()).collect();
        let steps: Vec<Vec<String>> = job
            .steps
            .iter()
            .map(|step| names.by_ref().take(step.refs.len()).collect())
            .collect();
        let stem = job::stem(&job.id, take.n);
        let prompt = prompts.first().map_or("", String::as_str);
        let Part { from, to } = piece.part;
        match &piece.with {
            With::Video(choice) => self.video_graph(
                job,
                take,
                choice,
                prompts,
                first.as_deref(),
                last.as_deref(),
                &refs,
                prev_latent,
                control_slice,
                speech_upload,
                ref_videos,
                piece,
                &stem,
            ),
            With::Still(choice) => {
                let count = 1 + steps.len();
                let prefixes: Vec<String> = (1..=count)
                    .map(|k| {
                        if k == count {
                            job::prefix(&stem)
                        } else {
                            job::midway_prefix(&stem, k)
                        }
                    })
                    .collect();
                let prefix = &prefixes[from - 1];
                let then: Vec<Then> = (from + 1..=to)
                    .map(|k| Then {
                        prompt: prompts.get(k - 1).map_or("", String::as_str),
                        refs: &steps[k - 2],
                        prefix: &prefixes[k - 1],
                    })
                    .collect();
                let (prompt, base, refs) = if from == 1 {
                    (prompt, base.as_deref(), &refs)
                } else {
                    let prompt = prompts.get(from - 1).map_or("", String::as_str);
                    (prompt, handed_image, &steps[from - 2])
                };
                still::graph(
                    choice,
                    &Still {
                        prompt,
                        seed: still::step_seed(take.seed, from),
                        shape: job.shape,
                        base,
                        refs,
                        prefix,
                        then: &then,
                    },
                )
            }
            With::Upscale(_)
            | With::StillUpscale(_)
            | With::StillBackgroundRemoval(_)
            | With::Ripple(_, _) => {
                unreachable!(
                    "upscale, background removal, and ripple graphs are built in Desk::queue"
                )
            }
        }
    }

    /// Follows prompt `id` via ComfyUI's `/history` and `/queue` until finished, failed, or
    /// re-queued once when ComfyUI restarts and forgets the prompt.
    async fn followed(
        &self,
        job: &Job,
        take: &Take,
        prompts: &[String],
        id: &str,
        ran: &Mutex<Ran>,
        piece: &Piece,
    ) -> Result<Made, Failure> {
        let comfyui = failure(Stage::Comfyui);
        let mut id = id.to_owned();
        let mut misses = 0;
        let mut unknown = 0;
        let n = take.n;
        let stem = job::stem(&job.id, n);
        let mut shown = self.generating(&job.id, n);
        loop {
            match self.comfy.look(&id).await {
                Err(e) => {
                    misses += 1;
                    if misses >= MISSES {
                        return Err(comfyui(format!("ComfyUI stopped answering: {e}")));
                    }
                }
                Ok(told) => {
                    misses = 0;
                    if !shown {
                        self.update_take(&job.id, n, |take| take.enter(Phase::Generating, now()));
                        shown = true;
                    }
                    let (told, midway, latent) = apart(told, &stem, piece);
                    let lost = told == Progress::Unknown;
                    unknown = if lost { unknown + 1 } else { 0 };
                    let resent = self
                        .job(&job.id)
                        .and_then(|job| job.take(n).map(|take| take.sends > 1))
                        .unwrap_or(false);
                    match follow::next(&told, unknown, None, resent) {
                        Next::Take(file) => {
                            return Ok(Made {
                                file,
                                midway,
                                latent,
                            });
                        }
                        Next::Fail(message) => return Err(comfyui(message)),
                        Next::Wait => {}
                        Next::Resend => {
                            warn!(job = %job.id, take = n, "ComfyUI has lost the take: it is queued again");
                            id = self.send_again(job, take, prompts, &id, ran, piece).await?;
                            unknown = 0;
                        }
                    }
                }
            }
            crate::pace::wait(POLL).await;
        }
    }

    async fn send_again(
        &self,
        job: &Job,
        take: &Take,
        prompts: &[String],
        id: &str,
        ran: &Mutex<Ran>,
        piece: &Piece,
    ) -> Result<String, Failure> {
        self.make_room(job, take, piece.with.unet())
            .await
            .map_err(failure(Stage::Comfyui))?;
        self.update_take(&job.id, take.n, |take| {
            take.enter(Phase::Generating, now());
        });
        self.queue(job, take, prompts, id, ran, piece).await
    }
}

/// What a take made: the file of its video or still, relative to ComfyUI's output directory
/// as ComfyUI names it, the pictures the steps of a still made on the way, and (for an
/// intermediate clip of a chained video) the portable motion-context latent ComfyUI saved.
struct Made {
    file: String,
    midway: Vec<String>,
    latent: Option<String>,
}

/// One graph of a take: the steps of its part, of how many the take has, the picture its first
/// step changes, where the part before it saved that in ComfyUI's output directory, optional
/// chained-video clip position `(clip_index, total_clips)`, and the model it is made with.
struct Piece {
    part: Part,
    of: usize,
    handed: Option<String>,
    chain: Option<(usize, usize)>,
    with: With,
}

/// The step that saved `file` for the take whose [`job::stem`] is `stem`, of the `count` steps
/// of the take: a picture on the way names its step; the still, the last.
fn step_of(stem: &str, file: &str, count: usize) -> usize {
    job::midway_step(stem, file).unwrap_or(count)
}

/// Of the files a part of a take saved (`files`), what it made: the picture of its last step;
/// and the pictures its steps before the last saved on the way, in their order.
fn part_made(
    files: Vec<String>,
    stem: &str,
    part: Part,
    count: usize,
) -> (Vec<String>, Vec<String>) {
    let (made, mut midway): (Vec<String>, Vec<String>) = files
        .into_iter()
        .filter(|file| (part.from..=part.to).contains(&step_of(stem, file, count)))
        .partition(|file| step_of(stem, file, count) == part.to);
    midway.sort_by_key(|file| step_of(stem, file, count));
    (made, midway)
}

/// What ComfyUI says of the prompt of a part of the take whose [`job::stem`] is `stem`: what
/// it made, the pictures its steps saved on the way to it, and any portable motion-context
/// latent saved for a chained clip.
fn apart(told: Progress, stem: &str, piece: &Piece) -> (Progress, Vec<String>, Option<String>) {
    let Progress::Done(files) = told else {
        return (told, Vec::new(), None);
    };
    let (latents, rest): (Vec<String>, Vec<String>) = files
        .into_iter()
        .partition(|file| job::is_chain_latent(file));
    let (made, midway) = part_made(rest, stem, piece.part, piece.of);
    (Progress::Done(made), midway, latents.into_iter().next())
}

/// A failure of the part `part` of a take of `parts`: where there are several, it says which
/// steps it made.
fn in_steps(failure: Failure, part: Part, parts: usize) -> Failure {
    if parts < 2 {
        return failure;
    }
    let steps = if part.from == part.to {
        format!("step {}", part.from)
    } else {
        format!("steps {} to {}", part.from, part.to)
    };
    Failure {
        message: format!("{steps}: {}", failure.message),
        ..failure
    }
}

/// Builds the `Job` record for a directly imported keyframe or candidate still.
fn imported_keyframe_job(
    id: String,
    label: String,
    instruction: String,
    shape: Shape,
    milestone: bool,
    source: Option<job::FrameSource>,
) -> Job {
    let micros = now_micros();
    let unix = now();
    let take = Take {
        n: 1,
        asked_micros: micros,
        seed: 0,
        phase: Phase::Done,
        phase_since_unix: unix,
        waiting_for: Vec::new(),
        failure: None,
        video: Some(job::KEPT_STILL.to_owned()),
        took: job::Took::default(),
        prompt_id: None,
        sends: 0,
        owed: job::Owed::default(),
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
    };
    Job {
        id,
        created_unix: unix,
        created_micros: micros,
        instruction,
        setting: String::new(),
        raw: true,
        seconds: 0,
        auto_seconds: false,
        shape,
        background: crate::job::Background::Scene,
        pictures: Pictures::default(),
        wording: Wording::Given,
        prompt: None,
        clip_prompts: Vec::new(),
        label,
        place: 0,
        model: None,
        kind: Kind::Still,
        image_model: None,
        steps: Vec::new(),
        takes: vec![take],
        chosen: Some(1),
        last_take: 1,
        pictures_left: false,
        others: Vec::new(),
        templates: Vec::new(),
        milestone,
        archived: false,
        cut: false,
        between: None,
        source,
        refmods: Vec::new(),
        loras: Vec::new(),
        control_video: None,
        ref_videos: Vec::new(),
        bgm: None,
        speech: None,
        ripple: None,
    }
}

/// One anchor frame input for [`Desk::order_ripple`].
#[derive(Debug, Clone)]
pub struct RippleAnchorOrder {
    pub source: Source,
    /// Explicit 0-based frame index at 24 fps (takes precedence over `time_secs` when set).
    pub frame: Option<u32>,
    /// Timestamp in seconds (converted to 24 fps frame index when `frame` is omitted).
    pub time_secs: Option<f64>,
}

/// Why an `H3 Ripple` retake order was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RippleRefusal {
    NotOffered,
    NoSuchJob,
    NoSuchTake,
    NotVideo,
    NotDone,
    Invalid(String),
    Picture { slot: String, message: String },
    PictureGone { slot: String, message: String },
    Storage(String),
}

/// The model a job is made with.
enum With {
    Video(Choice),
    Still(ImageChoice),
    Upscale(ResolvedUpscale),
    StillUpscale(StillUpscale),
    StillBackgroundRemoval(StillBackgroundRemoval),
    Ripple(crate::config::Ripple, Choice),
}

impl With {
    /// The file of the model itself: what ComfyUI holds once the job is queued.
    fn unet(&self) -> &str {
        match self {
            Self::Video(choice) => &choice.unet,
            Self::Still(choice) => &choice.unet,
            Self::Upscale(upscale) => upscale.model_file(),
            Self::StillUpscale(upscale) => &upscale.model,
            Self::StillBackgroundRemoval(bg) => &bg.model,
            Self::Ripple(ripple, fallback) => crate::ripple::effective_unet(ripple, fallback),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_is_worded_by_its_prompt_when_it_brings_one() {
        let worded = |instruction: &str, raw: bool, prompt: Option<&str>| {
            Worded::of("", instruction, raw, prompt)
                .ok()
                .map(|w| (w.instruction, w.raw, w.prompt))
        };
        assert_eq!(
            worded(" 猫が振り向く\n", false, None),
            Some(("猫が振り向く".into(), false, None)),
            "the LLM writes the prompt"
        );
        assert_eq!(
            worded("A cat turns.", true, None),
            Some(("A cat turns.".into(), true, None)),
            "the words are the prompt"
        );
        assert_eq!(
            worded("猫が振り向く", false, Some("\nA cat turns its head. \n")),
            Some((
                "猫が振り向く".into(),
                false,
                Some("A cat turns its head.".into())
            )),
            "the prompt as it is, and the words kept as the user's"
        );
        assert_eq!(
            worded("猫が振り向く", true, Some("A cat turns its head.")),
            Some((
                "猫が振り向く".into(),
                false,
                Some("A cat turns its head.".into())
            )),
            "with a prompt, the words are not it"
        );
        assert_eq!(
            worded("  ", false, Some("A cat turns its head.")),
            Some(("A cat turns its head.".into(), true, None)),
            "a prompt without words is words used as they are"
        );
        assert_eq!(
            worded("猫が振り向く", false, Some("  ")),
            Some(("猫が振り向く".into(), false, None)),
            "an empty prompt is none"
        );
        assert_eq!(worded("", false, None), None);
        assert_eq!(
            worded(" ", true, Some("\n")),
            None,
            "nothing to make a video of"
        );
    }

    #[test]
    fn a_setting_is_words_for_the_llm_beside_the_timeline_or_alone() {
        let set = |setting: &str, instruction: &str, raw: bool, prompt: Option<&str>| {
            Worded::of(setting, instruction, raw, prompt).map(|w| (w.setting, w.instruction))
        };
        assert_eq!(
            set(" 夕方の海辺。\n", "猫が振り向く", false, None),
            Ok(("夕方の海辺。".into(), "猫が振り向く".into()))
        );
        assert_eq!(
            set("夕方の海辺。", " ", false, None),
            Ok(("夕方の海辺。".into(), String::new())),
            "a setting alone is a video of it"
        );
        assert_eq!(
            set(" ", "", false, None),
            Err(Refusal::InstructionEmpty),
            "nothing to make a video of"
        );
        for (raw, prompt) in [(true, None), (false, Some("A cat."))] {
            assert_eq!(
                set("夕方の海辺。", "猫", raw, prompt),
                Err(Refusal::SettingNotTaken),
                "a prompt used as it is takes no setting: raw {raw}, prompt {prompt:?}"
            );
        }
        assert_eq!(
            set("夕方の海辺。", "", false, Some("A cat.")),
            Err(Refusal::SettingNotTaken)
        );
    }

    #[test]
    fn clip_prompts_bypass_llm_validate_entries_and_keep_title() {
        let clips = vec![" Clip 1 ".to_owned(), "Clip 2\n".to_owned()];
        let worded = Worded::of_with_clips("", "長いダンス", false, None, &clips).expect("valid");
        assert_eq!(worded.instruction, "長いダンス");
        assert_eq!(worded.prompt.as_deref(), Some("Clip 1"));
        assert_eq!(worded.clip_prompts, vec!["Clip 1", "Clip 2"]);
        assert!(!worded.raw);

        // Without an instruction title, clip 1 becomes the displayed title.
        let untitled = Worded::of_with_clips("", "  ", false, None, &clips).expect("valid");
        assert_eq!(untitled.instruction, "Clip 1");
        assert_eq!(untitled.clip_prompts, vec!["Clip 1", "Clip 2"]);

        // A single clip_prompt behaves like a single direct prompt.
        let one =
            Worded::of_with_clips("", "タイトル", false, None, &["Only".into()]).expect("one");
        assert_eq!(one.prompt.as_deref(), Some("Only"));
        assert!(one.clip_prompts.is_empty());

        // Conflicts, settings, empties, and excess clip counts are refused.
        assert_eq!(
            Worded::of_with_clips("", "タイトル", false, Some("single"), &clips),
            Err(Refusal::ClipPromptsConflict)
        );
        assert_eq!(
            Worded::of_with_clips("背景", "タイトル", false, None, &clips),
            Err(Refusal::SettingNotTaken)
        );
        assert_eq!(
            Worded::of_with_clips("", "", false, None, &["Clip 1".into(), "  ".into()]),
            Err(Refusal::ClipPromptEmpty(2))
        );
        let too_many = vec!["x".to_owned(); shot::MAX_CHAIN_CLIPS + 1];
        assert_eq!(
            Worded::of_with_clips("", "", false, None, &too_many),
            Err(Refusal::TooManyClips(shot::MAX_CHAIN_CLIPS))
        );
    }

    #[test]
    fn a_picture_can_come_from_an_earlier_job_or_from_a_local_asset() {
        assert_eq!(
            Source::parse("job:20261124-153012-2abc/first.png"),
            Some(Source::Job {
                id: "20261124-153012-2abc".into(),
                file: "first.png".into()
            })
        );
        assert_eq!(
            Source::parse("asset:0123456789abcdef"),
            Some(Source::Asset {
                id: "0123456789abcdef".into(),
            })
        );
    }

    #[test]
    fn the_still_of_an_earlier_job_is_a_source() {
        assert_eq!(
            Source::parse("still:20261124-153012-2abc"),
            Some(Source::Still {
                id: "20261124-153012-2abc".into(),
                take: None,
            }),
            "the still of the take it uses"
        );
        assert_eq!(
            Source::parse("still:20261124-153012-2abc/12"),
            Some(Source::Still {
                id: "20261124-153012-2abc".into(),
                take: Some(12),
            }),
            "the still of one of its takes"
        );
        for bad in [
            "still:",
            "still:a/b",
            "still:../x",
            "still:a.png",
            "still:a/0",
            "still:a/01",
            "still:a/",
            "still:a/1/2",
            "still:/1",
        ] {
            assert_eq!(Source::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn sources_that_would_leave_their_place_are_refused() {
        for bad in [
            "",
            "first.png",
            "job:",
            "job:a",
            "job:a/",
            "job:../x/first.png",
            "job:a/b/first.png",
            "asset:",
            "asset:short",
            "asset:0123456789ABCDEF",
            "asset:../0123456789abc",
            "depot:comfyui/a.png",
            "http://example.com/a.png",
        ] {
            assert_eq!(Source::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_picture_that_is_not_had_is_gone_or_no_picture() {
        let slot = || "ref1".to_owned();
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(
            Unread::of_file(&missing),
            Unread::Gone(missing.to_string()),
            "deleted since it was looked for"
        );
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(
            matches!(
                Unread::of_file(&denied).refusal(slot()),
                Refusal::Picture { .. }
            ),
            "there, and not read"
        );
        assert_eq!(
            Unread::Unusable("not a picture".into()).refusal("base".into()),
            Refusal::Picture {
                slot: "base".into(),
                message: "not a picture".into()
            }
        );
    }

    #[test]
    fn a_take_is_named_by_its_number_as_it_is_written() {
        assert_eq!(take_number("1"), Some(1));
        assert_eq!(take_number("42"), Some(42));
        for bad in ["0", "01", "", "-1", "+1", "1.0", " 1", "4294967296", "x"] {
            assert_eq!(take_number(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn seeds_stay_within_what_the_page_can_show() {
        for _ in 0..100 {
            assert!(fresh_seed() < 1 << 53, "below 2^53");
        }
    }
}
