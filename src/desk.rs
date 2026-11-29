//! The desk: the jobs, the labels they are under, their files, and the one worker that makes
//! the videos and the stills in turn.
//!
//! The jobs of an R18 label lie apart from the others, under [`ZONE`], with what they made: a
//! tool that reads files can leave that directory alone without opening it.
mod export;
mod holding;
mod leasing;
mod refs;
mod templates;
mod zoning;

pub use export::{At, Export, Step, Stopped, Unstarted};
pub use holding::Unheld;
pub use refs::Unlisted;
pub use templates::{Taking, Told};
pub use zoning::DepotMark;

use leasing::Asking;

use crate::{
    check,
    comfy::{Comfy, Progress, Unsent, Work},
    config::{Choice, Config, ImageChoice, ResolvedUpscale, STILL_PICTURES, STILL_STEPS},
    depict, depot,
    follow::{self, Moving, Next, Shown, Stall},
    gpu::{Leasing, Switch},
    job::{
        self, Failure, Job, Kind, Part, Phase, Picture, Pictures, Place, Slot, Stage,
        Step as Stepped, Take, Which, Wording, Words,
    },
    join,
    label::{self, Label, Shelf},
    model::{self, Before, Held, Mark, Since},
    order, picture, rewrite,
    shot::{self, Shape, Shot},
    still::{self, Still, Then},
    tags::Tags,
    upscale,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Notify;
use tracing::{info, warn};

/// How often ComfyUI is asked where a video stands.
const POLL: Duration = Duration::from_secs(1);
/// Who a take waits for while prompts of others are in ComfyUI's queue.
const COMFYUI: &str = "ComfyUI";
/// How many polls in a row ComfyUI may leave unanswered before the job is given up.
const MISSES: u32 = 20;
/// How long the LLM may take to write a prompt.
const WRITING: Duration = Duration::from_mins(3);
/// How long the LLM may take to read a prompt against the request ([`check`]): a prompt it
/// does not read in time is used as it was written.
const CHECKING: Duration = Duration::from_mins(1);
/// The directory, under the state directory, that holds the jobs of the R18 labels.
pub const ZONE: &str = "r18";
/// The file, under the state directory, the labels are kept in.
const LABELS: &str = "labels.json";
/// The file, under the state directory, that is there while the desk has a GPU to give back.
const BORROWED: &str = "gpu.json";
/// The directory, under [`ZONE`], that holds what deleted jobs of R18 labels still owe ComfyUI.
const OWED: &str = "owed";
/// The directory, under the state directory, that holds the takes of other labels that went
/// while what ComfyUI saved for them is still to be removed from its output directory.
const LEFT: &str = "left";
/// How long a worker waits before it asks again what failed once, and the most it waits.
const FIRST_RETRY: Duration = Duration::from_secs(2);
const LAST_RETRY: Duration = Duration::from_mins(1);

/// How long a worker waits before it asks again, after `failures` tries in a row that failed:
/// twice as long after each, up to a minute.
fn retry_after(failures: u32) -> Duration {
    let doubled = 2_u32.saturating_pow(failures.saturating_sub(1));
    FIRST_RETRY.saturating_mul(doubled).min(LAST_RETRY)
}

/// What a job, or a take, of an R18 label that was deleted before it was taken back out of
/// ComfyUI still owes it. Kept in the zone, under [`OWED`], until that is done.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Owing {
    /// The prompts to take out of ComfyUI's queue and history.
    prompts: Vec<String>,
    /// The [`job::stem`]s of the takes whose saved files are to be removed.
    stems: Vec<String>,
    /// The names the job's pictures were uploaded under, to be written over.
    uploads: Vec<String>,
}

impl Owing {
    /// What a job of an R18 label owes ComfyUI: its takes that are still to be taken back,
    /// and its pictures while they are. `uploads` are the names of its pictures.
    fn of(job: &Job, takes: &[&Take], uploads: impl FnOnce() -> Vec<String>) -> Self {
        let owing = takes.iter().filter(|take| take.owed.leftovers);
        let (prompts, stems) = owing
            .map(|take| (take.prompt_id.clone(), job::stem(&job.id, take.n)))
            .unzip::<_, _, Vec<_>, Vec<_>>();
        Self {
            prompts: prompts.into_iter().flatten().collect(),
            stems,
            uploads: if job.pictures_left {
                uploads()
            } else {
                Vec::new()
            },
        }
    }

    fn is_empty(&self) -> bool {
        self.prompts.is_empty() && self.stems.is_empty() && self.uploads.is_empty()
    }
}

/// The names the pictures of `job` (and any uploaded source videos or portable motion-context
/// latents) are uploaded to ComfyUI under, read from the job's directory `dir`.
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
        if take.uses_upscale() {
            names.push(upscale::upload_name(&job.id, take.n));
        }
        if clips > 1 && !take.is_pure_upscale() {
            for k in 1..clips {
                names.push(shot::chain_latent_upload_name(&job.id, take.n, k));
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

/// What is kept of a GPU the desk borrowed, until it is given back.
#[derive(Debug, Serialize, Deserialize)]
struct Borrowed {
    /// The tenant that had the GPU before the desk asked for it, `None` for nobody.
    from: Option<String>,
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
    /// A file handed in with the order, the name it was handed in as, and the item of the
    /// depot it came from (`<source>/<path>`) where the order names one.
    Upload {
        bytes: Vec<u8>,
        name: Option<String>,
        depot: Option<String>,
    },
    /// A picture of an earlier job.
    Job { id: String, file: String },
    /// A picture in depot-server.
    Depot { source: String, path: String },
    /// The still an earlier job made: that of its take `take`, or of the take it uses.
    Still { id: String, take: Option<u32> },
}

impl Source {
    /// Reads `job:<id>/<file>`, `still:<id>`, `still:<id>/<take>` and
    /// `depot:<source>/<path>`.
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
        let (source, path) = text.strip_prefix("depot:")?.split_once('/')?;
        let clean = |part: &str| !part.is_empty() && part != "." && part != "..";
        (clean(source) && path.split('/').all(clean)).then(|| Self::Depot {
            source: source.to_owned(),
            path: path.to_owned(),
        })
    }
}

/// Whether the picture of `source` would leave the zone if an order under a label that is R18
/// (`r18`), or is not, used it: it is a picture of the zone, and the order's label is
/// ordinary. Of the zone are the pictures of a job that is under an R18 label now, as
/// `in_zone` tells by the job's id, and the depot's items in the desk's zone: named as the
/// picture, as the item a file came from, or as the item a job's picture came from, as
/// `came_from` tells by the job's id and the picture's file, also once the job has left the
/// zone; and so are the depot's items under one of its R18 labels, wherever they lie, as
/// `labelled` tells by the item. Pictures go on being used within the zone, among the others,
/// and from the others into the zone.
fn leaves_zone(
    source: &Source,
    r18: bool,
    in_zone: impl Fn(&str) -> bool,
    came_from: impl Fn(&str, &str) -> Option<String>,
    labelled: impl Fn(&str) -> bool,
) -> bool {
    if r18 {
        return false;
    }
    match source {
        // the job first: of a job in the zone, nothing more is looked at
        Source::Job { id, .. } if in_zone(id) => true,
        Source::Still { id, .. } => in_zone(id),
        _ => depot_item(source, came_from).is_some_and(|item| {
            let (source, path) = item.split_once('/').unwrap_or_default();
            depot::in_zone(source, path) || labelled(&item)
        }),
    }
}

/// The item of the depot a picture of `source` is, or came from, as `<source>/<path>`: named
/// as the picture, as the item a file came from, or as the item a job's picture came from, as
/// `came_from` tells by the job's id and the picture's file.
fn depot_item(source: &Source, came_from: impl Fn(&str, &str) -> Option<String>) -> Option<String> {
    match source {
        Source::Job { id, file } => came_from(id, file),
        Source::Still { .. } => None,
        Source::Depot { source, path } => Some(format!("{source}/{path}")),
        Source::Upload { depot, .. } => depot.clone(),
    }
}

/// Where a picture of an order came from: the name of the file it was handed in as, and the
/// item of the depot it was chosen from, as `<source>/<path>`.
struct Origin {
    name: Option<String>,
    depot: Option<String>,
}

/// Why the picture of a source was not had.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Unread {
    /// It is not there any more: the job, its picture or its still was deleted, or the depot
    /// does not have it.
    Gone(String),
    /// The depot was not reached, or answered with another failure.
    Unreached(String),
    /// It is there, and could not be read as a picture.
    Unusable(String),
    /// It is of the zone, and the order is not ([`leaves_zone`]). Nothing else is looked at:
    /// from outside the zone, an answer does not tell whether a picture of it is there.
    Zoned,
}

impl Unread {
    /// What the depot's answer `status` to the request for a file says of it.
    fn of_depot(status: reqwest::StatusCode) -> Self {
        let said = format!("the depot answered HTTP {status}");
        if status == reqwest::StatusCode::NOT_FOUND {
            Self::Gone(said)
        } else {
            Self::Unreached(said)
        }
    }

    /// What a file of a job that could not be read says of its picture.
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
            Self::Unreached(message) => Refusal::DepotUnavailable { slot, message },
            Self::Unusable(message) => Refusal::Picture { slot, message },
            Self::Zoned => Refusal::LabelZoned { slot },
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
    /// The picture for `slot` is not there any more: the job, the still or the depot's item
    /// it names is gone.
    PictureGone {
        slot: String,
        message: String,
    },
    /// The depot did not give the picture for `slot`: it was not reached, or failed.
    DepotUnavailable {
        slot: String,
        message: String,
    },
    /// The picture for `slot` is of the zone, and the order's label is ordinary.
    LabelZoned {
        slot: String,
    },
    NoSuchLabel,
    /// No model of that name is on offer for what is ordered.
    NoSuchModel,
    /// The settings name no image model: the desk makes videos only.
    StillsNotOffered,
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
    /// An order of templates that cannot be made.
    Templates(Templated),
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
    Storage(String),
}

/// Why an order of templates was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Templated {
    /// It came with more than its picture, its label and how many takes.
    Alone,
    /// A number of takes came without templates.
    TakesAlone,
    /// It has no picture to change.
    BaseMissing,
    /// A template it names is not one of its label's.
    NoSuchTemplate,
    /// The model of the template of this name is not on offer.
    NotOffered(String),
    /// It asks for so many takes: from 1 to this many.
    Takes(u32),
}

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
    /// A take is to be made with another model than the steps of a still of templates have.
    ModelsOfTemplates,
    /// An operation or option for videos alone was asked on a still.
    NotVideo,
    /// A take cannot be refined or upscaled (for example, it is already an upscale).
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
    /// How many rounds of the selected model(s) to queue at once (`1..=MAX_ROUNDS`; default 1).
    pub count: u32,
}

/// What is left to remove of takes that went, once the book is let go: their job, as it is
/// now, and whether it went with them.
struct Gone {
    job: Job,
    takes: Vec<Take>,
    whole: bool,
    /// Where they are written down until their files are gone ([`LEFT`]).
    left: PathBuf,
}

/// Why a label was not changed, or a job not put under another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unchanged {
    NoSuchJob,
    Label(label::Refusal),
    Template(crate::template::Refusal),
    /// A flow of templates that is not kept.
    Flow(crate::template::Untaken),
    /// The settings offer no image model by that name.
    NoSuchModel,
    /// A picture added to a template could not be used, as that of an order is not.
    Picture(Refusal),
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
    /// Where the jobs of the R18 labels lie.
    zone_dir: PathBuf,
    labels_file: PathBuf,
    book: Mutex<Book>,
    /// The jobs of R18 labels whose finished takes the worker takes out of ComfyUI between
    /// two takes.
    traces: Mutex<Vec<String>>,
    /// Where what deleted jobs of R18 labels owe ComfyUI is kept, and the files the worker
    /// is to see to between two takes.
    owed_dir: PathBuf,
    /// Where the takes of other labels that went are written down until their files are gone
    /// from ComfyUI's output directory ([`LEFT`]).
    left_dir: PathBuf,
    owing: Mutex<Vec<PathBuf>>,
    /// Wakes the worker that makes the takes (generation / single lane).
    wake: Notify,
    /// Wakes the dedicated upscale worker when `parallel_upscale` is enabled.
    wake_upscale: Notify,
    running: Mutex<Vec<Running>>,
    /// Wakes the worker that has the LLM write the prompts.
    words: Notify,
    writing: Mutex<Option<Writing>>,
    /// Wakes the worker that leaves the reference pictures of new jobs in the depot.
    filings: Notify,
    /// Wakes the worker that makes the depot's labels R18 after the labels that were made R18,
    /// and why the depot did not do so the last time it was asked, by the label's id.
    zonings: Notify,
    zoning_failures: Mutex<zoning::Failures>,
    http: reqwest::Client,
    comfy: Comfy,
    switch: Option<Switch>,
    /// The GPU was not ours before a job asked for it, so it is given back when the queue is
    /// empty. Kept in [`BORROWED`] as well: a desk that starts again gives it back too.
    borrowed: AtomicBool,
    borrowed_file: PathBuf,
    /// The lease the take under way holds on the GPU ([`leasing`]).
    lease: Mutex<Leasing>,
    /// Wakes the worker that renews the lease: one was taken.
    leases: Notify,
    /// Held while the lease is renewed, and while the take is said to be done: a lease is
    /// never renewed after that.
    lease_line: tokio::sync::Mutex<()>,
    /// The video model ComfyUI holds, as far as the desk knows.
    held: Mutex<Held>,
    /// What the desk saw of ComfyUI's work before it queued its last prompt: what others have
    /// made since shows against it.
    seen: Mutex<Mark>,
    /// Where the videos of a label are joined before they are sent to the depot, and where
    /// those of an R18 label are.
    exports_dir: PathBuf,
    zone_exports_dir: PathBuf,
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
    /// Told when a take ends and when the GPU is given back: what waits for the desk to be
    /// idle looks again.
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

/// Copies `from` to `to` and removes `from`: a move that also crosses filesystems.
fn copy_over(from: &Path, to: &Path) -> std::io::Result<()> {
    let unfinished = to.with_extension("part");
    std::fs::copy(from, &unfinished)?;
    std::fs::rename(&unfinished, to)?;
    std::fs::remove_file(from)
}

/// The stems ([`job::stem`]) of the takes of `left` (a job's id and a take's number) that a
/// deletion took out of their job, as `has` tells by the job's id and the take's number: a
/// deletion that stopped before the record was written down left the take, and its files.
fn left_behind(left: &[(String, u32)], has: impl Fn(&str, u32) -> bool) -> Vec<String> {
    let went = left.iter().filter(|(id, n)| !has(id, *n));
    went.map(|(id, n)| job::stem(id, *n)).collect()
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

/// Moves a file.
fn carry(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to).or_else(|_| copy_over(from, to))
}

/// The files in `dir` that say what deleted jobs owe ComfyUI.
fn owed(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let files = entries.map(|entry| entry.path());
    files
        .filter(|file| file.extension().is_some_and(|ext| ext == "json"))
        .collect()
}

/// The jobs kept in `dir`. One that cannot be read is left out, and said.
fn kept(dir: &Path, zoned: bool) -> std::io::Result<Vec<Job>> {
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
            Ok(mut job) => {
                job.zoned = zoned;
                jobs.push(job);
            }
            Err(e) => warn!(file = %file.display(), "unreadable job: {e}"),
        }
    }
    Ok(jobs)
}

impl Desk {
    /// Reads the jobs kept under `state`. What a stopped server left under way goes on when
    /// the worker runs ([`Desk::run`]).
    pub fn open(config: Config, state: &Path) -> std::io::Result<Arc<Self>> {
        let jobs_dir = state.join("jobs");
        let zone_dir = state.join(ZONE).join("jobs");
        let labels_file = state.join(LABELS);
        let borrowed_file = state.join(BORROWED);
        let holds_file = state.join(holding::HOLDS);
        std::fs::create_dir_all(&jobs_dir)?;
        let holds = holding::kept(&holds_file)?;
        export::clear(state);
        let ffmpeg = export::tools();
        if !ffmpeg && config.depot.is_some() {
            info!("ffmpeg or ffprobe was not found: videos are not joined for the depot");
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
        let mut jobs = kept(&jobs_dir, false)?;
        jobs.extend(kept(&zone_dir, true)?);
        jobs.sort_by(|a, b| {
            (a.created_unix, a.created_micros, &a.id).cmp(&(
                b.created_unix,
                b.created_micros,
                &b.id,
            ))
        });
        let http = reqwest::Client::new();
        let desk = Self {
            comfy: Comfy::new(http.clone(), &config.comfyui),
            switch: config.gpu.clone().map(|gpu| Switch::new(http.clone(), gpu)),
            config,
            state_dir: state.to_owned(),
            jobs_dir,
            zone_dir,
            labels_file,
            book: Mutex::new(Book { jobs, shelf }),
            traces: Mutex::new(Vec::new()),
            owing: Mutex::new(owed(&state.join(ZONE).join(OWED))),
            owed_dir: state.join(ZONE).join(OWED),
            left_dir: state.join(LEFT),
            wake: Notify::new(),
            wake_upscale: Notify::new(),
            running: Mutex::new(Vec::new()),
            words: Notify::new(),
            writing: Mutex::new(None),
            filings: Notify::new(),
            zonings: Notify::new(),
            zoning_failures: Mutex::new(zoning::Failures::new()),
            http,
            borrowed: AtomicBool::new(borrowed_file.is_file()),
            borrowed_file,
            lease: Mutex::new(Leasing::default()),
            leases: Notify::new(),
            lease_line: tokio::sync::Mutex::new(()),
            held: Mutex::new(Held::Unknown),
            seen: Mutex::new(Mark::Blind),
            exports_dir: state.join(export::DIR),
            zone_exports_dir: state.join(ZONE).join(export::DIR),
            exports: Mutex::new(export::Ledger::default()),
            joining: tokio::sync::Mutex::new(()),
            ffmpeg,
            queue_holds: Mutex::new(holds),
            holds_file,
            stirs: tokio::sync::watch::Sender::new(()),
        };
        desk.tidy()?;
        desk.let_go_of_ended();
        desk.sweep_left();
        Ok(Arc::new(desk))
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

    /// Puts in order what a stopped server left: a job under a label that is gone gets one,
    /// every job's files lie where its label says, and what finished takes of R18 labels left
    /// in ComfyUI is to be taken back. Takes under way are left as they are: they go on.
    fn tidy(&self) -> std::io::Result<()> {
        let mut book = self.lock();
        let Book { jobs, shelf } = &mut *book;
        let known = shelf.clone();
        // by the name before and the name now: how many jobs' own models, and takes', had it
        let mut renamed = std::collections::BTreeMap::<(String, String), (usize, usize)>::new();
        for job in jobs.iter_mut() {
            let mut changed = false;
            // a model the settings call by another name now is called so in the records
            for model in job.rename(&self.config.model, self.config.image.as_ref()) {
                let (jobs, takes) = renamed.entry((model.before, model.now)).or_default();
                *if model.take { takes } else { jobs } += 1;
                changed = true;
            }
            if job.zoned && !shelf.r18(&job.label) {
                // In the R18 place under a label that is gone or is not R18: a move was kept
                // and its label was not. The job stays in the zone; taking it out is the
                // user's to do.
                warn!(job = %job.id, "in the R18 place without an R18 label: kept in the zone");
                job.label = shelf.recover(&job.label);
                changed = true;
            } else if shelf.get(&job.label).is_none() {
                job.label = label::default_id();
                changed = true;
            }
            // A take a stopped server left showing that the LLM wrote for it, after its
            // prompts were written down, waits for its turn: shown so, not written down.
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
            let r18 = shelf.r18(&job.label);
            // the server stopped while it took back what the job left in ComfyUI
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
            if (r18 || job.zoned)
                && let Err(e) = self.lodge(job, r18)
            {
                warn!(job = %job.id, "the job's files are not where its label says: {e}");
            }
        }
        for ((before, now), (jobs, takes)) in renamed {
            info!(%before, %now, jobs, takes, "a model is called by its new name in the records");
        }
        if *shelf != known {
            self.keep_shelf(shelf)?;
        }
        self.tidy_templates(shelf);
        Ok(())
    }

    /// Notes that a job of an R18 label is to be taken out of ComfyUI. The worker does it
    /// between two jobs: a picture written over while ComfyUI makes another video with it
    /// would spoil that video.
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

    /// The jobs outside the R18 labels, newest first: the list that names no label.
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
    /// written into the jobs' own records, so those of an R18 label stay in the zone.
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
            + images.map_or(0, |image| image.choices.len())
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

    pub fn add_label(&self, name: &str, r18: bool) -> Result<Label, Unchanged> {
        let mut book = self.lock();
        let id = book.shelf.fresh_id(&stamp(), noise());
        let label = book.shelf.add(id, name, r18)?;
        if let Err(e) = self.keep_shelf(&book.shelf) {
            let _ = book.shelf.remove(&label.id, 0);
            return Err(Unchanged::Storage(e.to_string()));
        }
        Ok(label)
    }

    /// Gives a label another name, or makes it R18 or not. The files of its jobs, and its
    /// templates, follow.
    pub fn change_label(
        &self,
        id: &str,
        name: Option<&str>,
        r18: Option<bool>,
    ) -> Result<Label, Unchanged> {
        let mut book = self.lock();
        let Book { jobs, shelf } = &mut *book;
        let before = shelf.clone();
        let label = shelf.change(id, name, r18, self.config.depot.is_some())?;
        if before.get(id) != Some(&label) {
            // before a file is moved: what an export has joined may belong in a zone now
            self.stop_exports(|order| order.label == id);
        }
        let was = before.r18(id);
        let follow = |jobs: &mut Vec<Job>, r18: bool| {
            jobs.iter_mut()
                .filter(|job| job.label == id)
                .try_for_each(|job| self.lodge(job, r18))
                .and_then(|()| self.lodge_templates(id, r18))
        };
        // Whatever stops the server in between, a start finds the jobs in the zone: into the
        // zone the label goes first and the files follow, out of it the files go first.
        let moved = if label.r18 == was {
            self.keep_shelf(shelf)
        } else if label.r18 {
            self.keep_shelf(shelf).and_then(|()| follow(jobs, true))
        } else {
            follow(jobs, false).and_then(|()| self.keep_shelf(shelf))
        };
        if let Err(e) = moved {
            *shelf = before;
            let _ = self.keep_shelf(shelf);
            let _ = follow(jobs, was);
            return Err(Unchanged::Storage(e.to_string()));
        }
        if label.r18 && !was {
            for job in jobs.iter_mut().filter(|job| job.label == id) {
                self.owe_if_made(job);
            }
        }
        // what the label owes the depot, or no longer owes it, is seen to
        self.rezone();
        Ok(label)
    }

    /// A job whose takes were made before it came under an R18 label has left their prompts,
    /// and its pictures, in ComfyUI: they are taken out as well. Each take owes that until it
    /// is done, and the job its pictures, also across a restart. A take under way comes to
    /// owe it when it ends.
    fn owe_if_made(&self, job: &mut Job) {
        let mut owes = false;
        for take in &mut job.takes {
            if take.prompt_id.is_some() {
                owes = true;
                if take.phase.finished() {
                    take.owed.leftovers = true;
                }
            }
        }
        if owes {
            job.pictures_left = true;
            self.save(job);
            self.owe(job);
        }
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
        self.drop_templates(id);
        Ok(())
    }

    /// Puts a job under another label, after the jobs that are under it. Its files follow.
    pub fn relabel(&self, id: &str, label: &str) -> Result<Job, Unchanged> {
        let mut book = self.lock();
        let Book { jobs, shelf } = &mut *book;
        let r18 = shelf.get(label).ok_or(label::Refusal::NoSuchLabel)?.r18;
        let last = order::entering(jobs, label);
        let job = jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Unchanged::NoSuchJob)?;
        let (from, was, place) = (job.label.clone(), shelf.r18(&job.label), job.place);
        if from != label {
            // before a file is moved: an export that has joined this video is void
            self.stop_exports(|order| order.joins(id).is_some());
            // it goes after the jobs that are under the label, as a new job does
            job.place = last;
        }
        // As in `change_label`: into the zone the label goes first, out of it the files.
        let moved = if r18 {
            label.clone_into(&mut job.label);
            self.record(job).and_then(|()| self.lodge(job, true))
        } else {
            self.lodge(job, false).and_then(|()| {
                label.clone_into(&mut job.label);
                self.record(job)
            })
        };
        if let Err(e) = moved {
            job.label = from;
            job.place = place;
            let _ = self.lodge(job, was);
            self.save(job);
            return Err(Unchanged::Storage(e.to_string()));
        }
        if r18 && !was {
            self.owe_if_made(job);
        }
        Ok(job.clone())
    }

    /// Where a job's files are.
    fn dir(&self, job: &Job) -> PathBuf {
        let home = if job.zoned {
            &self.zone_dir
        } else {
            &self.jobs_dir
        };
        home.join(&job.id)
    }

    /// Removes what ComfyUI saved for these takes, by their [`job::stem`]s, and the desk did
    /// not take in (including portable motion-context latents).
    fn sweep(&self, stems: &[String]) {
        if stems.is_empty() {
            return;
        }
        for dir in job::SAVED_IN
            .into_iter()
            .chain(std::iter::once(job::CHAIN_LATENTS_DIR))
        {
            let saved = self.config.output_dir.join(dir);
            for entry in std::fs::read_dir(&saved).into_iter().flatten().flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if stems.iter().any(|stem| job::saved_for(stem, &name)) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    /// Removes what ComfyUI saved for the take whose [`job::stem`] is `stem` from its step
    /// `from` (from 1) on: what the parts before that made stays.
    fn sweep_from(&self, stem: &str, from: usize) {
        for dir in job::SAVED_IN {
            let saved = self.config.output_dir.join(dir);
            for entry in std::fs::read_dir(&saved).into_iter().flatten().flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let before =
                    job::midway_step(stem, &format!("{dir}/{name}")).is_some_and(|k| k < from);
                if job::saved_for(stem, &name) && !before {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        let latents = self.config.output_dir.join(job::CHAIN_LATENTS_DIR);
        for entry in std::fs::read_dir(&latents).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let clip_no = name
                .strip_prefix(stem)
                .and_then(|s| s.strip_prefix('_'))
                .and_then(|s| s.strip_suffix(".safetensors"))
                .and_then(|s| s.parse::<usize>().ok());
            if job::saved_for(stem, &name) && clip_no.is_none_or(|k| k >= from) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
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

    /// Puts a job's files where a label that is R18, or is not, has them: in the R18 place
    /// together with what its takes made, so that nothing of the job is left in ComfyUI's
    /// output directory, or back among the other jobs. What was taken in stays with its job.
    fn lodge(&self, job: &mut Job, r18: bool) -> std::io::Result<()> {
        if r18 {
            let dir = self.dir(job);
            let kind = job.kind;
            let mut moved = false;
            // what ComfyUI saved is taken in under the name it has with the job
            let take_in = |made: &mut String, name: String, moved: &mut bool| {
                if job::place(made) != Some(Place::Output) {
                    return Ok(());
                }
                let from = self.config.output_dir.join(&*made);
                let kept = dir.join(&name);
                match carry(&from, &kept) {
                    Ok(()) => {
                        *made = name;
                        *moved = true;
                        Ok(())
                    }
                    // it was taken in before, and the server stopped before the job said so
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound && kept.is_file() => {
                        *made = name;
                        *moved = true;
                        Ok(())
                    }
                    // nothing to take in: someone removed it
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(e) => Err(e),
                }
            };
            let mut failed = None;
            'takes: for take in &mut job.takes {
                let n = take.n;
                if let Some(video) = &mut take.video
                    && let Err(e) = take_in(video, job::kept(kind, n), &mut moved)
                {
                    failed = Some(e);
                    break;
                }
                // what the parts of a take under way made stays where the next part finds it
                if !take.phase.finished() {
                    continue;
                }
                for (k, made) in take.midway.iter_mut().enumerate() {
                    if let Err(e) = take_in(made, job::kept_midway(n, k + 1), &mut moved) {
                        failed = Some(e);
                        break 'takes;
                    }
                }
            }
            if moved {
                self.save(job);
            }
            if let Some(e) = failed {
                return Err(e);
            }
            // what ComfyUI saves for a take under way is the video the take is about to take in
            let ended: Vec<String> = job
                .takes
                .iter()
                .filter(|take| take.phase.finished())
                .map(|take| job::stem(&job.id, take.n))
                .collect();
            if !ended.is_empty() {
                self.sweep(&ended);
            }
        }
        if job.zoned != r18 {
            let from = self.dir(job);
            job.zoned = r18;
            let to = self.dir(job);
            let moved = to
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::rename(&from, &to));
            if let Err(e) = moved {
                job.zoned = !r18;
                return Err(e);
            }
        }
        Ok(())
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

    /// Where a file a take made lies: one it names, as [`Take::video`] or among
    /// [`Take::midway`].
    fn lies(&self, job: &Job, made: &str) -> Option<PathBuf> {
        Some(match job::place(made)? {
            Place::Output => self.config.output_dir.join(made),
            Place::Kept => self.dir(job).join(made),
        })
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

    /// The picture a source gives to an order under a label that is R18 (`r18`), or is not,
    /// and where it came from: the name of its file, and the item of the depot it was chosen
    /// from. A picture of an earlier job came from where that one did. One that would leave
    /// the zone is not looked for.
    async fn bytes(&self, source: Source, r18: bool) -> Result<(Vec<u8>, Origin), Unread> {
        let came_from = |id: &str, file: &str| {
            let job = self.job(id)?;
            let all = job.every_picture();
            let (_, picture) = all.iter().find(|(_, p)| p.file == file)?;
            picture.depot.clone()
        };
        // an item of the depot outside the desk's zone may be in the depot's: asked first
        let labelled = match depot_item(&source, came_from) {
            Some(item)
                if !r18
                    && !leaves_zone(&source, r18, |id| self.in_zone(id), came_from, |_| false) =>
            {
                self.under_r18_label(&item).await?.then_some(item)
            }
            _ => None,
        };
        let labelled = |item: &str| labelled.as_deref() == Some(item);
        if leaves_zone(&source, r18, |id| self.in_zone(id), came_from, labelled) {
            return Err(Unread::Zoned);
        }
        let gone = |what: &str| Unread::Gone(format!("that {what} is gone"));
        match source {
            Source::Upload { bytes, name, depot } => Ok((bytes, Origin { name, depot })),
            Source::Job { id, file } => {
                let known = self.job(&id).and_then(|job| {
                    let all = job.every_picture();
                    let (_, picture) = all.iter().find(|(_, p)| p.file == file)?;
                    Some(Origin {
                        name: picture.name.clone(),
                        depot: picture.depot.clone(),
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
                // named as it is saved from the page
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
                        depot: None,
                    },
                ))
            }
            Source::Depot { source, path } => {
                let origin = Origin {
                    name: path.rsplit('/').next().map(str::to_owned),
                    depot: Some(format!("{source}/{path}")),
                };
                let unreached = |message: &str| Unread::Unreached(message.to_owned());
                let depot = self
                    .config
                    .depot
                    .as_ref()
                    .ok_or_else(|| unreached("no depot is set"))?;
                let mut url = reqwest::Url::parse(depot).map_err(|e| unreached(&e.to_string()))?;
                url.path_segments_mut()
                    .map_err(|()| unreached("the depot URL cannot hold a path"))?
                    .push("files")
                    .push(&source)
                    .extend(path.split('/'));
                let response = self
                    .http
                    .get(url)
                    .timeout(Duration::from_mins(1))
                    .send()
                    .await
                    .map_err(|e| unreached(&format!("the depot did not answer: {e}")))?;
                if !response.status().is_success() {
                    return Err(Unread::of_depot(response.status()));
                }
                let bytes = response
                    .bytes()
                    .await
                    .map_err(|e| unreached(&format!("the depot did not answer: {e}")))?
                    .to_vec();
                Ok((bytes, origin))
            }
        }
    }

    /// Whether the depot's item `item` (`<source>/<path>`) carries one of the depot's R18
    /// labels. An item the depot does not have does not: what the order asks of it says so.
    /// Without a depot, none does.
    async fn under_r18_label(&self, item: &str) -> Result<bool, Unread> {
        let Some(depot) = self.config.depot.as_deref() else {
            return Ok(false);
        };
        let (source, path) = item.split_once('/').unwrap_or_default();
        let unreached = |message: String| Unread::Unreached(message);
        let ask = |url: reqwest::Url| async move {
            let response = self
                .http
                .get(url)
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .map_err(|e| unreached(format!("the depot did not answer: {e}")))?;
            let status = response.status();
            if status == reqwest::StatusCode::NOT_FOUND {
                return Ok(None);
            }
            if !status.is_success() {
                return Err(Unread::of_depot(status));
            }
            let answer: serde_json::Value = response
                .json()
                .await
                .map_err(|e| unreached(format!("the depot did not answer: {e}")))?;
            Ok(Some(answer))
        };
        let Some(answer) = ask(depot::item_url(depot, source, path).map_err(unreached)?).await?
        else {
            return Ok(false);
        };
        let labels = ask(depot::labels_url(depot).map_err(unreached)?).await?;
        let labels = labels.unwrap_or_default();
        Ok(depot::under_r18_label(&answer, &labels))
    }

    /// Keeps the picture of `source` for `slot` of a new job in `dir`, the job's under a label
    /// that is R18 (`r18`), or is not.
    async fn keep(
        &self,
        dir: &Path,
        slot: Slot,
        source: Source,
        r18: bool,
    ) -> Result<Picture, Refusal> {
        let refuse = |message: String| Refusal::Picture {
            slot: slot.name(),
            message,
        };
        let (bytes, origin) = self
            .bytes(source, r18)
            .await
            .map_err(|unread| unread.refusal(slot.name()))?;
        let dir = dir.to_owned();
        tokio::task::spawn_blocking(move || -> Result<Picture, String> {
            let kind = picture::inspect(&bytes)?;
            let small = picture::jpeg(&bytes, picture::THUMB_EDGE)?;
            let file = slot.file(kind.ext);
            std::fs::write(dir.join(&file), &bytes).map_err(|e| e.to_string())?;
            std::fs::write(dir.join(job::thumb(&file)), small).map_err(|e| e.to_string())?;
            Ok(Picture {
                file,
                width: kind.width,
                height: kind.height,
                name: origin.name,
                depot: origin.depot,
            })
        })
        .await
        .map_err(|e| refuse(e.to_string()))?
        .map_err(refuse)
    }

    /// Keeps the reference pictures of the steps of a new still after its first in `dir`, as
    /// [`Self::keep`] keeps the order's own, and answers with the steps.
    async fn keep_steps(
        &self,
        dir: &Path,
        ordered: Vec<OrderStep>,
        zoned: bool,
    ) -> Result<Vec<Stepped>, Refusal> {
        let mut steps = Vec::with_capacity(ordered.len());
        for (k, step) in ordered.into_iter().enumerate() {
            let mut refs = Vec::with_capacity(step.refs.len());
            for (n, source) in step.refs.into_iter().enumerate() {
                let slot = Slot::StepReference(k + 2, n + 1);
                refs.push(self.keep(dir, slot, source, zoned).await?);
            }
            steps.push(Stepped {
                instruction: step.instruction.trim().to_owned(),
                refs,
                prompt: None,
                gist: None,
                model: None,
            });
        }
        Ok(steps)
    }

    /// Whether what is ordered is on offer: a video of the order's length, with as many
    /// reference pictures, or a still with as many pictures. Each takes the pictures of its
    /// own slots only.
    fn offers(&self, order: &Order) -> Result<(), Refusal> {
        match order.kind {
            Kind::Video => {
                if order.base.is_some() {
                    return Err(Refusal::Misplaced("base"));
                }
                let seconds_ok = if order.clip_prompts.len() >= 2 {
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
            }
            Kind::Still => {
                if order.sample_steps.is_some()
                    || order.megapixels.is_some()
                    || order.cut
                    || order.between.is_some()
                    || !order.clip_prompts.is_empty()
                {
                    return Err(Refusal::VideoOptionsNotOffered);
                }
                if self.config.image.is_none() {
                    return Err(Refusal::StillsNotOffered);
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
                let image = image.ok_or(Refusal::StillsNotOffered)?;
                let asked = model::asked(&image.choices, &image.formerly, named);
                (None, Some(asked.ok_or(Refusal::NoSuchModel)?.clone()))
            }
        })
    }

    /// Takes an order: keeps its pictures and puts the job at the end of the queue.
    pub async fn order(&self, order: Order) -> Result<Job, Refusal> {
        // a still is ordered in its steps: a setting would be left out
        if order.kind == Kind::Still && !order.setting.trim().is_empty() {
            Err(Refusal::SettingNotTaken)
        } else if !order.templates.is_empty() {
            self.order_templates(order).await
        } else if order.takes.is_some() {
            Err(Refusal::Templates(Templated::TakesAlone))
        } else {
            self.order_words(order).await
        }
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
        let zoned = self
            .lock()
            .shelf
            .get(&label)
            .ok_or(Refusal::NoSuchLabel)?
            .r18;
        let storage = |e: std::io::Error| Refusal::Storage(e.to_string());
        let (id, dir) = self.room(zoned).map_err(storage)?;
        let kept = async {
            let mut pictures = Pictures::default();
            if let Some(source) = order.first {
                pictures.first = Some(self.keep(&dir, Slot::First, source, zoned).await?);
            }
            if let Some(source) = order.last {
                pictures.last = Some(self.keep(&dir, Slot::Last, source, zoned).await?);
            }
            if let Some(source) = order.base {
                pictures.base = Some(self.keep(&dir, Slot::Base, source, zoned).await?);
            }
            for (n, source) in order.refs.into_iter().enumerate() {
                let slot = Slot::Reference(n + 1);
                pictures
                    .refs
                    .push(self.keep(&dir, slot, source, zoned).await?);
            }
            let steps = self.keep_steps(&dir, order.steps, zoned).await?;
            Ok::<_, Refusal>((pictures, steps))
        }
        .await;
        let (pictures, steps) = match kept {
            Ok(kept) => kept,
            Err(refusal) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(refusal);
            }
        };
        // a still has no length, and the shape of the picture it changes
        let (seconds, shape) = match (order.kind, &pictures.base) {
            (Kind::Video, _) => (order.seconds, order.shape),
            (Kind::Still, None) => (0, order.shape),
            (Kind::Still, Some(base)) => (0, Shape::of(base.width, base.height)),
        };
        let micros = now_micros();
        let mut job = Job {
            id,
            created_unix: now(),
            created_micros: micros,
            instruction: worded.instruction,
            setting: worded.setting,
            raw: worded.raw,
            seconds,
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
            gist: None,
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
            filing: Vec::new(),
            others: Vec::new(),
            templates: Vec::new(),
            milestone: false,
            archived: false,
            cut: order.kind == Kind::Video && (order.cut || order.between.is_some()),
            between: order.between,
            source: None,
            zoned,
        };
        // its reference pictures go to the depot once: its takes have the same pictures
        if self.config.depot.is_some() {
            job.filing = job.refs().map(|kept| kept.file.clone()).collect();
        }
        // the first take is made with the job's models, the others with their own
        let takes = std::iter::once((None, None)).chain(chosen).collect();
        let added = job.add_takes(takes, order.seed, fresh_seed, micros, now());
        if order.kind == Kind::Video {
            self.apply_video_options(&mut job, &added, order.sample_steps, order.megapixels);
        }
        self.admit(&mut job)?;
        self.words.notify_one();
        self.wake_workers();
        self.filings.notify_one();
        Ok(job)
    }

    /// Normalizes and writes video sampling options (`sample_steps`, `megapixels`) onto the
    /// added takes of `job`: values matching each take's defaults are stored as `None`.
    fn apply_video_options(
        &self,
        job: &mut Job,
        added: &[u32],
        sample_steps: Option<u32>,
        megapixels: Option<f64>,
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
        if new.sample_steps.is_some() || new.megapixels.is_some() {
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
        // each step of a still of templates is made with its template's model
        if job.templated() && !new.models.is_empty() {
            return Err(Missing::ModelsOfTemplates);
        }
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
            self.apply_video_options(job, &added, new.sample_steps, new.megapixels);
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
        // what the making before saved in ComfyUI's output directory (or locally for a chained
        // video), before it begins anew: a still's steps on the way, or what a take that stopped
        // or failed left
        self.remove_chain_files(job, n);
        self.sweep(&[job::stem(id, n)]);
        let again = job.clone();
        drop(book);
        self.words.notify_one();
        self.wake_workers();
        Ok(again)
    }

    /// Whether the LLM is writing the prompt of job `id`.
    fn writes(&self, id: &str) -> bool {
        self.writing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(|writing| writing.id == id)
    }

    /// Makes the directory of a new job, among the others or in the R18 place, and answers
    /// with the job's id.
    fn room(&self, zoned: bool) -> std::io::Result<(String, PathBuf)> {
        let home = if zoned {
            &self.zone_dir
        } else {
            &self.jobs_dir
        };
        std::fs::create_dir_all(home)?;
        let stamp = stamp();
        let mut noise = noise();
        loop {
            let id = job::id(&stamp, noise);
            let dir = home.join(&id);
            // an id names one job, whichever of the two places it lies in
            let taken = self.jobs_dir.join(&id).exists() || self.zone_dir.join(&id).exists();
            match (!taken).then(|| std::fs::create_dir(&dir)) {
                Some(Ok(())) => return Ok((id, dir)),
                None => noise = noise.wrapping_add(1),
                Some(Err(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    noise = noise.wrapping_add(1);
                }
                Some(Err(e)) => return Err(e),
            }
        }
    }

    /// Puts a new job at the end of the queue, and after the jobs that are under its label.
    /// The label may have gone, or have become R18 or not, while the pictures were kept: the
    /// job is refused, or its files follow.
    fn admit(&self, job: &mut Job) -> Result<(), Refusal> {
        let mut book = self.lock();
        let known = book.shelf.get(&job.label).map(|label| label.r18);
        job.place = order::entering(&book.jobs, &job.label);
        self.save(job);
        let placed = match known {
            Some(r18) => self
                .lodge(job, r18)
                .map_err(|e| Refusal::Storage(e.to_string())),
            None => Err(Refusal::NoSuchLabel),
        };
        if let Err(refusal) = placed {
            let _ = std::fs::remove_dir_all(self.dir(job));
            return Err(refusal);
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
    /// until then, and with `None` once it is gone. What a job of an R18 label still owes
    /// ComfyUI is kept apart first, and done by the worker as for a job that is there.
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

    /// Writes down that `takes` went out of the job at `at`, which was `before`: first what
    /// they owe ComfyUI under an R18 label, then the job, or when no take of it is left, that
    /// it is gone. An export that joins a take that went, or one the job no longer uses, is
    /// broken off. Nothing changes when this answers with why not.
    fn put_down(
        &self,
        book: &mut Book,
        at: usize,
        before: Job,
        takes: Vec<Take>,
    ) -> Result<Gone, Missing> {
        let Book { jobs, shelf } = book;
        let job = &mut jobs[at];
        let id = job.id.clone();
        let whole = job.takes.is_empty();
        // kept apart under the job's id when it goes, or after the first take that went
        let owed = match takes.first() {
            Some(first) if !whole => format!("{id}-t{}", first.n),
            _ => id.clone(),
        };
        let zoned = shelf.r18(&job.label);
        // what ComfyUI saved for them goes after the record: written down first, so that a
        // start finds it when the server stops in between
        let left = self.left_dir.join(format!("{owed}.json"));
        if !zoned {
            let went: Vec<(&str, u32)> = takes.iter().map(|take| (id.as_str(), take.n)).collect();
            let kept = std::fs::create_dir_all(&self.left_dir)
                .and_then(|()| serde_json::to_vec(&went).map_err(std::io::Error::from))
                .and_then(|bytes| keep_file(&left, &bytes));
            if let Err(e) = kept {
                *job = before;
                return Err(Missing::Storage(e.to_string()));
            }
        }
        if zoned {
            let went: Vec<&Take> = takes.iter().collect();
            let dir = self.dir(job);
            // the job keeps what it owes for its pictures while it stays
            let uploads = || {
                if whole {
                    upload_names(&dir, job)
                } else {
                    let clips = job.chain_clips();
                    let mut names = Vec::new();
                    for take in &takes {
                        if take.uses_upscale() {
                            names.push(upscale::upload_name(&id, take.n));
                        }
                        if clips > 1 && !take.is_pure_upscale() {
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
            // the takes are there again: nothing of them is to be taken back
            self.drop_owing(&owed);
            let _ = std::fs::remove_file(&left);
            Missing::Storage(e.to_string())
        };
        if whole {
            // once its record is gone, the job is not read again, whatever else stays
            match std::fs::remove_file(self.dir(job).join("job.json")) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(undone(job, e)),
                _ => {}
            }
            self.stop_exports(|order| order.joins(&id).is_some());
            let job = jobs.remove(at);
            return Ok(Gone {
                job,
                takes,
                whole,
                left,
            });
        }
        // written down before their files go: a stop in between leaves a file, not a take
        // without one
        if let Err(e) = self.record(job) {
            return Err(undone(job, e));
        }
        let using = job.using().map(|take| take.n);
        self.stop_exports(|order| order.joins(&id).is_some_and(|joined| Some(joined) != using));
        Ok(Gone {
            job: job.clone(),
            takes,
            whole,
            left,
        })
    }

    /// Removes what takes that went left: the job's directory when the job went with them,
    /// else their files that lay with it; and what they made in ComfyUI's output directory.
    fn clear_out(&self, gone: &Gone) {
        let dir = self.dir(&gone.job);
        if gone.whole {
            let _ = std::fs::remove_dir_all(&dir);
        } else {
            for made in gone.takes.iter().flat_map(made_files) {
                if job::place(made) == Some(Place::Kept) {
                    let _ = std::fs::remove_file(dir.join(made));
                }
            }
        }
        for take in &gone.takes {
            if !gone.whole {
                self.remove_chain_files(&gone.job, take.n);
            }
            self.remove_made(&gone.job, take);
        }
        let _ = std::fs::remove_file(&gone.left);
    }

    /// Removes from ComfyUI's output directory what was saved for the takes of other labels
    /// that a stopped server had let go of, and had not removed yet ([`LEFT`]).
    fn sweep_left(&self) {
        for entry in std::fs::read_dir(&self.left_dir)
            .into_iter()
            .flatten()
            .flatten()
        {
            let file = entry.path();
            let left: Vec<(String, u32)> = std::fs::read(&file)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            let stems = {
                let book = self.lock();
                let has = |id: &str, n: u32| {
                    book.jobs
                        .iter()
                        .any(|job| job.id == id && job.take(n).is_some())
                };
                left_behind(&left, has)
            };
            if !stems.is_empty() {
                self.sweep(&stems);
                info!(
                    takes = stems.len(),
                    "what deleted takes left in ComfyUI's output was removed"
                );
            }
            let _ = std::fs::remove_file(&file);
        }
    }

    /// Removes what a take made from ComfyUI's output directory. Under an R18 label, every file
    /// ComfyUI saved for it goes as well.
    fn remove_made(&self, job: &Job, take: &Take) {
        for made in made_files(take) {
            if job::place(made) == Some(Place::Output) {
                let _ = std::fs::remove_file(self.config.output_dir.join(made));
            }
        }
        if job.zoned {
            self.sweep(&[job::stem(&job.id, take.n)]);
        }
    }

    /// Keeps what a deleted job, or take, of an R18 label owes ComfyUI, under `name` in the
    /// zone, for the worker to see to. Nothing is kept when nothing is owed.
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

    /// Takes back out of ComfyUI what deleted jobs of R18 labels owed it. A debt ComfyUI did
    /// not take stays, on the disk and in the list: it is tried again between the next two
    /// takes, and when the server starts again.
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
            self.sweep(&owing.stems);
            for name in &owing.uploads {
                paid &= self.comfy.upload(name, picture::blank()).await.is_ok();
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

    /// Imports an existing picture (upload or depot item) directly as a finished keyframe still
    /// (confirmed Storyboard asset when `milestone: true`, or workbench candidate when `false`)
    /// without invoking ComfyUI or the LLM.
    pub async fn import_keyframe(&self, import: KeyframeImport) -> Result<Job, Refusal> {
        let label = import.label.unwrap_or_else(label::default_id);
        let zoned = self
            .lock()
            .shelf
            .get(&label)
            .ok_or(Refusal::NoSuchLabel)?
            .r18;
        if !zoned
            && import
                .source_frame
                .as_ref()
                .is_some_and(|frame| self.in_zone(&frame.job_id))
        {
            return Err(Refusal::LabelZoned {
                slot: "source_job".to_owned(),
            });
        }
        let (bytes, origin) = self
            .bytes(import.source, zoned)
            .await
            .map_err(|unread| unread.refusal("picture".to_owned()))?;
        let storage = |e: std::io::Error| Refusal::Storage(e.to_string());
        let (id, dir) = self.room(zoned).map_err(storage)?;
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
            zoned,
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

    /// Adds a 2x upscaled take from finished video take `n`.
    pub fn upscale(&self, id: &str, n: u32, upscale_preset: Option<&str>) -> Result<Job, Missing> {
        let Some(cfg) = self.config.upscale.as_ref() else {
            return Err(Missing::UpscaleNotOffered);
        };
        let explicit_preset = if upscale_preset.is_some() {
            cfg.validate_preset(upscale_preset, false)
                .map_err(|_| Missing::NoSuchUpscalePreset)?
        } else {
            None
        };
        let mut book = self.lock();
        let job = book
            .jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(Missing::NoSuchJob)?;
        if job.kind != Kind::Video {
            return Err(Missing::NotVideo);
        }
        let resolved_preset =
            explicit_preset.or_else(|| cfg.default_preset(job.is_rough_video()).map(str::to_owned));
        let source = job.take(n).ok_or(Missing::NoSuchTake)?;
        if source.phase != Phase::Done || source.video.is_none() {
            return Err(Missing::NotMade);
        }
        if source.uses_upscale() {
            return Err(Missing::NotRefinable);
        }
        let seed = source.seed;
        let model = source.model.clone();
        let sample_steps = source.sample_steps;
        let megapixels = source.megapixels;
        let before = job.clone();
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
            take.sample_steps = sample_steps;
            take.megapixels = megapixels;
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
        let mut names = Vec::new();
        for (_, kept) in job.every_picture() {
            if let Ok(bytes) = self.read(&job.id, &kept.file) {
                names.push(picture::upload_name(&bytes, picture::ext(&kept.file)));
            }
        }
        let clips = job.chain_clips();
        for take in &job.takes {
            if take.uses_upscale() {
                names.push(upscale::upload_name(&job.id, take.n));
            }
            if clips > 1 && !take.is_pure_upscale() {
                for k in 1..clips {
                    names.push(shot::chain_latent_upload_name(&job.id, take.n, k));
                }
            }
        }
        names
    }

    /// The workers: one has the LLM write the prompts of the jobs, one at a time, as soon as
    /// they are ordered; one leaves their reference pictures in the depot; one makes the
    /// depot's labels R18 after the labels that were made R18; one renews the lease on the
    /// GPU while a take holds one; the last makes the takes one at a time, for as long as the
    /// server runs and the queue is not held. Each begins with what a stopped server left
    /// under way: the prompts and the pictures still to send, the depot's labels still to make
    /// R18, the exports, and the take it was making.
    pub async fn run(self: Arc<Self>) {
        tokio::spawn(self.clone().word());
        tokio::spawn(self.clone().file());
        tokio::spawn(self.clone().zone_depot());
        tokio::spawn(self.clone().keep_lease());
        self.resume_exports();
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
        // how often in a row gpu-switch did not take the GPU back
        let mut refusals = 0;
        loop {
            // A take a stopped server left under way may still be in ComfyUI, waiting to load
            // a picture that taking another job out would write over.
            if primary && !self.under_way() && self.running_empty() {
                self.clear_traces().await;
            }
            let Some((job, take, cancel, resumed)) = self.claim(lane) else {
                let mut refused = false;
                if primary && self.running_empty() {
                    self.sweep_zone();
                    // a GPU that was borrowed is kept for a take whose prompt is being written,
                    // unless the queue is held
                    let held = self.held();
                    refused = (held || !self.wording()) && !self.settle(&mut refusals).await;
                }
                let hold_ends = self.until_a_hold_ends();
                tokio::select! {
                    () = wake.notified() => {}
                    () = crate::pace::wait(retry_after(refusals)), if refused => {}
                    () = tokio::time::sleep(hold_ends.unwrap_or_default()), if hold_ends.is_some() => {}
                }
                continue;
            };
            // the GPU is asked back anew when nothing is left to make again
            refusals = 0;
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
                    if self.in_zone(&job.id) {
                        // the reason may quote the job: it is on the job, not in the log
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
            // nothing of the job is under way now, but the takes that wait for their turn
            self.take_back(&job.id).await;
            // what it made is kept, and what it left in ComfyUI taken out
            self.say_done(&job.id, n).await;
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
        written: Option<Result<Vec<(String, String)>, String>>,
        seconds: f64,
    ) {
        let mut book = self.lock();
        let Book { jobs, shelf } = &mut *book;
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
                Some(Ok(worded)) => {
                    info!(job = %id, seconds, ?words, "the prompt is written");
                    let said = |gist: String| Some(gist).filter(|gist| !gist.is_empty());
                    if let Words::In(tags) = words {
                        let (prompts, gists) = worded
                            .into_iter()
                            .map(|(prompt, gist)| (prompt, said(gist)))
                            .unzip();
                        job.others.retain(|other| other.tags != tags);
                        job.others.push(job::Worded {
                            tags,
                            prompts,
                            gists,
                        });
                    } else if job.kind == Kind::Video && worded.len() > 1 {
                        let gist = worded.first().and_then(|(_, gist)| said(gist.clone()));
                        let clip_prompts: Vec<String> =
                            worded.into_iter().map(|(prompt, _)| prompt).collect();
                        job.prompt = clip_prompts.first().cloned();
                        job.clip_prompts = clip_prompts;
                        job.gist = gist;
                    } else {
                        let mut worded = worded.into_iter();
                        let (prompt, gist) = worded.next().unwrap_or_default();
                        job.prompt = Some(prompt);
                        job.gist = said(gist);
                        // the prompts of the steps after the first, in the same breath
                        for (step, (prompt, gist)) in job.steps.iter_mut().zip(worded) {
                            step.prompt = Some(prompt);
                            step.gist = said(gist);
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
                    if shelf.r18(&job.label) {
                        // the reason may quote the job: it is on the job, not in the log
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

    /// Whether a take waits for the prompt of its job: the LLM writes it, or is to.
    fn wording(&self) -> bool {
        let book = self.lock();
        let writing = self
            .writing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some();
        writing || job::to_word(&book.jobs).is_some()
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

    /// Whether the job is under an R18 label now.
    fn in_zone(&self, id: &str) -> bool {
        let book = self.lock();
        book.jobs
            .iter()
            .any(|job| job.id == id && book.shelf.r18(&job.label))
    }

    /// Puts take `n` in its end with `change`. A take under an R18 label that put anything
    /// into ComfyUI (`began`) owes from then on that it is taken back out, and its job that its
    /// pictures are: written down with the end, so that a server that stops before that is
    /// done does it when it starts again.
    ///
    /// A take that was deleted while it was under way goes in the same write, as a take that
    /// has ended goes when it is deleted.
    fn end(&self, id: &str, n: u32, began: bool, change: impl FnOnce(&mut Take)) {
        let mut book = self.lock();
        let Some(at) = book.jobs.iter().position(|job| job.id == id) else {
            return;
        };
        let owes = began && book.shelf.r18(&book.jobs[at].label);
        let job = &mut book.jobs[at];
        let steps = !job.steps.is_empty();
        let chained = job.chain_clips() > 1;
        let Some(take) = job.take_mut(n) else {
            return;
        };
        change(take);
        take.owed.leftovers = owes;
        // what the steps of a still, the clips of a chained video, or stage 1 of a two-stage
        // video upscale that was not made saved on the way goes: it is made anew from step 1
        let unmade = (steps || chained || take.two_stage_upscale())
            && matches!(take.phase, Phase::Failed | Phase::Cancelled);
        if unmade {
            take.midway.clear();
        }
        let swept = unmade.then(|| [job::stem(id, n)]);
        let swept = swept.as_ref().map_or(&[][..], |stem| &stem[..]);
        let discard = take.owed.discard;
        if owes {
            job.pictures_left = true;
        }
        if unmade && chained {
            self.remove_chain_files(job, n);
        }
        if !discard {
            self.save(job);
            self.sweep(swept);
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
                // kept as it ended: a server that starts again lets it go
                warn!(job = %id, take = n, "a take that ended stays, though it was deleted: {e:?}");
                self.save(&book.jobs[at]);
            }
        }
        self.sweep(swept);
    }

    /// The take is made. Under an R18 label what it made is taken out of ComfyUI's output
    /// directory at once.
    fn finish(&self, id: &str, n: u32, made: Made, began: bool) {
        self.end(id, n, began, |take| {
            take.video = Some(made.file);
            take.midway = made.midway;
            take.enter(Phase::Done, now());
        });
        let mut book = self.lock();
        let Book { jobs, shelf } = &mut *book;
        let Some(job) = jobs.iter_mut().find(|job| job.id == id) else {
            return;
        };
        if shelf.r18(&job.label)
            && let Err(e) = self.lodge(job, true)
        {
            warn!(job = %job.id, take = n, "the video stays in ComfyUI's output directory: {e}");
        }
    }

    /// Takes a finished take of a job of an R18 label out of ComfyUI: what ComfyUI still runs
    /// or queues for it is stopped, its entry in the history goes, and so does a file ComfyUI
    /// saved with nobody to take it in. Answers whether ComfyUI was reached.
    async fn wipe(&self, id: &str, n: u32, prompt: Option<&str>) -> bool {
        // the id is written down before the graph is sent: a prompt without one was never sent
        let reached = match prompt {
            Some(prompt) => self.take_out(prompt).await,
            None => true,
        };
        self.sweep(&[job::stem(id, n)]);
        reached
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

    /// Writes the pictures a job of an R18 label uploaded to ComfyUI over with an empty one
    /// (ComfyUI has no way to remove them). Answers whether ComfyUI took every empty picture:
    /// a ComfyUI that does not answer is taken for one that did not.
    async fn blank(&self, job: &Job) -> bool {
        let mut stay = 0;
        for name in self.uploads_of(job) {
            if self.comfy.upload(&name, picture::blank()).await.is_err() {
                stay += 1;
            }
        }
        if stay > 0 {
            warn!(job = %job.id, "{stay} pictures stay in ComfyUI's input directory: it did not take the empty one");
        }
        stay == 0
    }

    /// Takes what a job of an R18 label owes out of ComfyUI: what its finished takes left, and
    /// once none of its takes is under way or waits, its pictures. A job that is no longer
    /// under an R18 label owes nothing any more. What did not reach ComfyUI stays owed: it is
    /// tried again when the server starts again.
    async fn take_back(&self, id: &str) {
        let Some(job) = self.job(id) else {
            return;
        };
        let zoned = self.in_zone(id);
        for take in job
            .takes
            .iter()
            .filter(|take| take.owed.leftovers && take.phase.finished())
        {
            if !zoned || self.wipe(id, take.n, take.prompt_id.as_deref()).await {
                self.update_take(id, take.n, |take| take.owed.leftovers = false);
            }
        }
        // the takes that wait for their turn upload the same pictures again
        if job.pictures_left && !job.unfinished() {
            let blanked = !zoned || self.blank(&job).await;
            if blanked {
                self.update(id, |job| {
                    // a take that was added meanwhile uploads them anew
                    if !job.unfinished() {
                        job.pictures_left = false;
                    }
                });
            }
        }
    }

    /// Takes out of ComfyUI what the jobs of R18 labels that were noted for it owe: the ones
    /// that came under an R18 label after they were made, the ones whose last take was
    /// stopped while it waited, and the ones a stopped server had not taken out yet.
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

    /// Removes the videos ComfyUI saved for finished takes of R18 labels after they had ended:
    /// one it went on making while it could not be reached, for one.
    fn sweep_zone(&self) {
        let book = self.lock();
        let stems: Vec<String> = book
            .jobs
            .iter()
            .filter(|job| book.shelf.r18(&job.label))
            .flat_map(|job| {
                let ended = job.takes.iter().filter(|take| take.phase.finished());
                ended.map(|take| job::stem(&job.id, take.n))
            })
            .collect();
        if !stems.is_empty() {
            self.sweep(&stems);
        }
    }

    /// With nothing left to make, or while the queue is held, gives back a GPU that was
    /// borrowed: also one a stopped server had borrowed. Answers `false` when gpu-switch did
    /// not take it back, which `refusals` counts: the tenant is in the middle of a job, as
    /// while a take that was stopped leaves ComfyUI's queue, or gpu-switch did not answer. The
    /// GPU is then still borrowed, across a restart as well, and ComfyUI goes on as it is.
    async fn settle(&self, refusals: &mut u32) -> bool {
        if !self.borrowed.load(Ordering::SeqCst) {
            return true;
        }
        if let Some(switch) = &self.switch {
            let kept = std::fs::read(&self.borrowed_file).ok();
            let from = kept.and_then(|kept| serde_json::from_slice::<Borrowed>(&kept).ok());
            let from = from.and_then(|borrowed| borrowed.from);
            let kept = match switch.give_back().await {
                Ok(kept) => kept,
                Err(e) => {
                    *refusals = refusals.saturating_add(1);
                    if *refusals == 1 {
                        warn!("the GPU was not given back: {e}; it is asked again");
                    }
                    return false;
                }
            };
            info!(
                from = from.as_deref().unwrap_or("nobody"),
                refused = *refusals,
                kept,
                "gave the GPU back"
            );
            *refusals = 0;
            // Whoever has the GPU next may load any model. gpu-switch that keeps the tenant
            // the owner keeps ComfyUI and its model too: a tenant that has it next is told so
            // when it asks (`changed`), and others that use ComfyUI meanwhile are seen there.
            if !kept {
                self.holds(Held::Unknown);
            }
        }
        self.borrowed.store(false, Ordering::SeqCst);
        if let Err(e) = std::fs::remove_file(&self.borrowed_file)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            warn!("{}: {e}", self.borrowed_file.display());
        }
        self.stir();
        true
    }

    /// Notes that the GPU was borrowed from `from`: it is given back when the queue is empty,
    /// also by a desk that starts again in between.
    fn borrow(&self, from: Option<String>) {
        if self.borrowed.swap(true, Ordering::SeqCst) {
            return;
        }
        let kept = serde_json::to_vec(&Borrowed { from })
            .map_err(std::io::Error::from)
            .and_then(|bytes| keep_file(&self.borrowed_file, &bytes));
        if let Err(e) = kept {
            warn!("that the GPU was borrowed is not kept across a restart: {e}");
        }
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
        let model = self.config.llm.model.as_deref();
        self.carried(
            |attempt, missed| {
                let again = rewrite::Ask {
                    seed: ask.seed + attempt,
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
        // nothing of the prompt, the instruction or the differences: an R18 job comes this way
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
    async fn carried<W, B: Serialize>(
        &self,
        body: impl Fn(u64, &[String]) -> B,
        read: impl Fn(&Value) -> Result<W, String>,
        left_out: impl Fn(&W) -> Vec<String>,
    ) -> Result<W, String> {
        let mut last = String::new();
        let mut missed = Vec::new();
        for attempt in 0..rewrite::TRIES {
            let reply = self.chat(&body(attempt, &missed), WRITING).await?;
            match read(&reply) {
                Ok(written) => {
                    missed = left_out(&written);
                    if missed.is_empty() {
                        return Ok(written);
                    }
                }
                Err(e) => last = e,
            }
        }
        Err(if missed.is_empty() {
            last
        } else {
            rewrite::unfinished(&missed)
        })
    }

    /// Has the LLM write the prompt of a job, and answers with it and with what the user
    /// reads to check it: for a still of steps, those of each step, in their order. `seed` is
    /// the seed of the take that asked for it.
    async fn worded(
        &self,
        job: &Job,
        words: Words,
        seed: u64,
    ) -> Result<Vec<(String, String)>, String> {
        let seed = seed % 0xffff_ffff;
        match job.kind {
            Kind::Video => {
                let pictures = job.pictures.all();
                let pictures = pictures.into_iter().map(|(slot, kept)| (role(slot), kept));
                let sights = self.sights(job, pictures.collect()).await?;
                let ask = rewrite::Ask {
                    setting: &job.setting,
                    instruction: &job.instruction,
                    seconds: job.seconds,
                    shape: job.shape,
                    background: job.background,
                    sights: &sights,
                    seed,
                    missed: &[],
                };
                let written = self.write(&ask).await?;
                let refs = job.pictures.refs.len();
                let clips = job.chain_clips();
                if clips > 1 {
                    let split =
                        written.chain_prompts(clips, job.seconds, job.pictures.last.is_some());
                    let gist = written.said();
                    Ok(split
                        .into_iter()
                        .enumerate()
                        .map(|(i, clip)| {
                            let tagged = rewrite::with_tags(&clip, refs, &written.shows);
                            (
                                job.background.apply_video(&tagged),
                                if i == 0 { gist.clone() } else { String::new() },
                            )
                        })
                        .collect())
                } else {
                    let tagged =
                        rewrite::with_tags(&written.prompt(job.seconds), refs, &written.shows);
                    let prompt = job.background.apply_video(&tagged);
                    Ok(vec![(prompt, written.said())])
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
                Ok(worded)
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
    ) -> Result<(String, String), String> {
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
        Ok((prompt, written.said()))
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
        let two_stage = take.two_stage_upscale();
        let chain_clips = if pure_upscale { 1 } else { job.chain_clips() };
        let is_chain = job.kind == Kind::Video && chain_clips > 1;
        let (video, _) = job.made_with(take);
        let models = job.step_models(Some(take));
        let prompts: Vec<String> = if pure_upscale {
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
        let count = if pure_upscale {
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
                    export::concat_chain(&clip_paths, &joined_path)
                        .await
                        .map_err(&comfyui)?;
                }
                Some(joined_name)
            } else {
                (part.from.checked_sub(2)).and_then(|k| midway.get(k).cloned())
            };
            let with = if stage_upscale {
                let upscale = self
                    .config
                    .upscale
                    .as_ref()
                    .ok_or_else(|| comfyui("video upscaling is not set".into()))?;
                With::Upscale(
                    upscale.resolve(take.upscale_preset.as_deref(), take.upscale_megapixels),
                )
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
            let (id, unasked) = if let Some(id) = queued.take() {
                // ComfyUI went on with it while the server was stopped
                let since = Duration::from_secs(now().saturating_sub(take.phase_since_unix));
                started = Some(
                    Instant::now()
                        .checked_sub(since)
                        .unwrap_or_else(Instant::now),
                );
                // The lease it held is taken again, or found held still, before ComfyUI is
                // followed: gpu-switch may have handed the GPU on meanwhile, and stopped
                // ComfyUI. A gpu-switch older than leases is asked once ComfyUI does not
                // answer, and so is one that does not answer now: ComfyUI is followed
                // meanwhile.
                if let Some(switch) = &self.switch
                    && let Err(e) = self.take_gpu(job, take, switch, Asking::Resumed).await
                {
                    warn!(job = %job.id, take = take.n, "{e}: the GPU is asked for once ComfyUI does not answer");
                }
                (id, !self.leasing().taken)
            } else {
                // the GPU is asked for once a take: the parts after the first have it
                if started.is_none()
                    && let Some(switch) = &self.switch
                {
                    self.take_gpu(job, take, switch, Asking::ToMake)
                        .await
                        .map_err(failure(Stage::Gpu))?;
                }
                self.make_room(job, take, with.unet())
                    .await
                    .map_err(&comfyui)?;
                started.get_or_insert_with(Instant::now);
                self.update_take(&job.id, take.n, |take| take.enter(Phase::Generating, now()));
                let id = job::prompt_id(&job::stem(&job.id, take.n), now_nanos());
                let id = self
                    .queue(job, take, &prompts, &id, ran, &piece)
                    .await
                    .map_err(|failure| in_steps(failure, *part, parts.len()))?;
                (id, false)
            };
            let made = self
                .followed(job, take, &prompts, &id, ran, unasked, &piece)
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
                    export::concat_chain(&clip_paths, &final_path)
                        .await
                        .map_err(&comfyui)?;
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
            // The picture of its last step is the one the next part changes. Its entry goes
            // first: a server that stops before the part is written down finds the pictures
            // in the output directory, as for a prompt ComfyUI forgot.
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

    /// Moves or downloads a ComfyUI output file (`relative`) for a chained video clip or latent
    /// into the job directory under `kept_name`, removing the ComfyUI output copy when local.
    async fn take_chain_file(
        &self,
        job: &Job,
        relative: &str,
        kept_name: &str,
    ) -> Result<(), String> {
        let dest = self.dir(job).join(kept_name);
        let local = self.config.output_dir.join(relative);
        if local.is_file() {
            carry(&local, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
            return Ok(());
        }
        let bytes = self.comfy.fetch_view(relative).await?;
        keep_file(&dest, &bytes).map_err(|e| format!("{}: {e}", dest.display()))
    }

    /// Ensures output files reported by ComfyUI exist locally: when a file is absent from
    /// `output_dir` (for example behind a remote ComfyUI or `comfy-router`), downloads it via
    /// standard `GET /view` into the job directory (`Place::Kept`).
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
        if job::place(&relative) != Some(Place::Output) {
            return Ok(relative);
        }
        if self.config.output_dir.join(&relative).is_file() {
            return Ok(relative);
        }
        let bytes = self.comfy.fetch_view(&relative).await?;
        let dest = self.dir(job).join(&kept_name);
        keep_file(&dest, &bytes).map_err(|e| format!("{}: {e}", dest.display()))?;
        Ok(kept_name)
    }

    /// Builds the ComfyUI upscale graph for a resolved upscaler preset, probing the source video
    /// when `ffmpeg` is available so `SeedVR2` segments and `H3Latent` target dimensions stay exact.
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
        let prefix = job::prefix(&stem, self.in_zone(&job.id));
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

    /// Uploads a job's pictures and queues its graph under prompt `id`, and counts that on the
    /// job. The id is written down before the graph is sent, so a server that stops in
    /// between finds the prompt by it. A graph ComfyUI refused fails the job; one it did not
    /// answer for is followed like any other, for ComfyUI may have queued it. Answers with
    /// the id to follow: `id`, unless ComfyUI queued the graph under one of its own.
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
            With::Video(_) | With::Still(_) => {
                let names = self.hand_over(job, ran).await.map_err(&comfyui)?;
                let prev_latent = match piece.chain {
                    Some((clip_idx, _)) if clip_idx > 1 => Some(
                        self.hand_over_latent(job, take.n, clip_idx - 1, ran)
                            .await
                            .map_err(&comfyui)?,
                    ),
                    _ => None,
                };
                self.graph(job, take, prompts, names, prev_latent.as_deref(), piece)
            }
        };
        // from here on ComfyUI holds this model, or is about to, and the prompt is the desk's
        self.holds(Held::Unet(with.unet().to_owned()));
        self.note_queued(id);
        self.leasing().sent();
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

    /// The graph ComfyUI is asked for a job with: that of a video, or that of a still of
    /// the family of its image model, in each of the steps of `piece`. `prompts` are those of
    /// the steps, and `names` the job's pictures as ComfyUI knows them, in the order of
    /// [`Job::every_picture`]. A part after the first changes the picture the part before it
    /// made, where ComfyUI saved it.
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
        piece: &Piece,
        stem: &str,
        r18: bool,
    ) -> Value {
        let mut effective = choice.clone();
        if let Some(steps) = take.sample_steps {
            effective.steps = steps;
        }
        let megapixels = take.megapixels.unwrap_or(self.config.video.megapixels);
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
                    shape: job.shape,
                    megapixels,
                    first,
                    last,
                    refs,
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
            job::prefix(stem, r18)
        } else {
            job::midway_prefix(stem, piece.part.from, r18)
        };
        shot::graph(
            &self.config.model,
            &effective,
            &Shot {
                prompt: &prompt,
                seed: take.seed,
                seconds: job.seconds,
                shape: job.shape,
                megapixels,
                first,
                last,
                refs,
                prefix: &video_prefix,
            },
        )
    }

    fn graph(
        &self,
        job: &Job,
        take: &Take,
        prompts: &[String],
        names: Vec<String>,
        prev_latent: Option<&str>,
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
        // what is made under an R18 label is saved apart from the first
        let r18 = self.in_zone(&job.id);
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
                piece,
                &stem,
                r18,
            ),
            With::Still(choice) => {
                // every step saves its picture; the last one's is the take's
                let count = 1 + steps.len();
                let prefixes: Vec<String> = (1..=count)
                    .map(|k| {
                        if k == count {
                            job::prefix(&stem, r18)
                        } else {
                            job::midway_prefix(&stem, k, r18)
                        }
                    })
                    .collect();
                let prefix = &prefixes[from - 1];
                // the steps of the part after its first: each changes the picture of the one before
                let then: Vec<Then> = (from + 1..=to)
                    .map(|k| Then {
                        prompt: prompts.get(k - 1).map_or("", String::as_str),
                        refs: &steps[k - 2],
                        prefix: &prefixes[k - 1],
                    })
                    .collect();
                // the first step of a part after the first changes the picture the part before made
                let handed = piece.handed.as_deref().map(still::from_output);
                let (prompt, base, refs) = if from == 1 {
                    (prompt, base, &refs)
                } else {
                    let prompt = prompts.get(from - 1).map_or("", String::as_str);
                    (prompt, handed, &steps[from - 2])
                };
                still::graph(
                    choice,
                    &Still {
                        prompt,
                        // each step from a noise of its own, counted from the first of the take
                        seed: still::step_seed(take.seed, from),
                        shape: job.shape,
                        base: base.as_deref(),
                        refs,
                        prefix,
                        then: &then,
                    },
                )
            }
            With::Upscale(_) => unreachable!("upscale graphs are built in Desk::queue"),
        }
    }

    /// Follows prompt `id` until what it made is taken in, and answers with that file,
    /// relative to ComfyUI's output directory. ComfyUI is looked at every second: its history,
    /// its queue, and while it knows nothing of the prompt, its output directory
    /// ([`follow::next`]). A prompt it lost is queued again, as a new job is: the GPU is asked
    /// for and room is made for the model first. That is done once, and once more each time
    /// the GPU came back from another tenant since the prompt was sent: gpu-switch started
    /// ComfyUI anew then. When ComfyUI does not answer for a job a stopped server left under
    /// way without the GPU being asked for since (`unasked`), the GPU is asked for first as
    /// well: gpu-switch starts ComfyUI when it hands the GPU over. A take that took a lease
    /// asks for the GPU whenever ComfyUI does not answer: it waits in line while gpu-switch
    /// has ComfyUI stopped for another tenant. Each time the GPU is asked for, the take waits
    /// while gpu-switch does not answer.
    ///
    /// A take that holds a lease is not given up while ComfyUI does not answer. Instead, once
    /// ComfyUI has not moved on with it for the stall of the settings ([`follow::Moving`]),
    /// ComfyUI is taken for stuck: it is started anew through gpu-switch and the take is sent
    /// again. So is a take that gpu-switch took the GPU back from because ComfyUI gave no
    /// answer. The second time ComfyUI gets stuck with the take, the take fails.
    #[allow(clippy::too_many_arguments)] // the take, and where it stands
    #[allow(clippy::too_many_lines)] // one loop over what ComfyUI says
    async fn followed(
        &self,
        job: &Job,
        take: &Take,
        prompts: &[String],
        id: &str,
        ran: &Mutex<Ran>,
        unasked: bool,
        piece: &Piece,
    ) -> Result<Made, Failure> {
        let comfyui = failure(Stage::Comfyui);
        let mut id = id.to_owned();
        let mut misses = 0;
        let mut unknown = 0;
        let mut woken = !unasked;
        // how often in a row gpu-switch did not answer while the GPU was asked for again
        let mut unanswered = 0;
        let n = take.n;
        let stem = job::stem(&job.id, n);
        // a take a stopped server left asking for the GPU again, or one that waited for its
        // lease, is generating once ComfyUI answers
        let mut shown = self.generating(&job.id, n);
        let stall = self.stall();
        let mut moving = Moving::new(Instant::now());
        // whether the GPU had come back from another tenant at the last look
        let mut was_anew = self.leasing().anew;
        // how often ComfyUI got stuck with the take, whether it was started anew for it, and
        // when the take was sent last
        let mut stops = 0;
        let mut restarted = false;
        let mut sent_unix = self
            .job(&job.id)
            .and_then(|job| job.take(n).map(|take| take.phase_since_unix))
            .unwrap_or_else(now);
        loop {
            let seen = match self.comfy.look(&id).await {
                Err(e) => {
                    misses += 1;
                    if let Some(switch) = self.switch.as_ref().filter(|_| !woken) {
                        woken = true;
                        self.take_gpu(job, take, switch, Asking::ToMake)
                            .await
                            .map_err(failure(Stage::Gpu))?;
                        if !self.generating(&job.id, n) {
                            self.update_take(&job.id, n, |take| {
                                take.enter(Phase::Generating, now());
                            });
                        }
                        shown = true;
                    } else {
                        // while gpu-switch has ComfyUI stopped for another tenant: the GPU is
                        // waited for, and ComfyUI is started when it comes back; ComfyUI is
                        // not counted as gone while gpu-switch does not answer. A take that
                        // holds a lease waits for it as long as it does not move on.
                        let leased = self.switch.as_ref().filter(|_| self.leasing().taken);
                        if let Some(switch) = leased
                            && self.regain(job, take, switch, &mut unanswered).await
                        {
                            misses = 0;
                        }
                        shown = self.generating(&job.id, n);
                        if leased.is_none() && misses >= MISSES {
                            return Err(comfyui(format!("ComfyUI stopped answering: {e}")));
                        }
                    }
                    Shown::Nothing
                }
                Ok(told) => {
                    misses = 0;
                    woken = true;
                    if !shown {
                        self.update_take(&job.id, n, |take| take.enter(Phase::Generating, now()));
                        shown = true;
                    }
                    // while ComfyUI makes the take, its log tells whether it moves on
                    let seen =
                        if told == Progress::Working && !stall.is_zero() && self.leasing().taken {
                            match self.comfy.log().await {
                                Ok(Some(line)) => Shown::Log(line),
                                Ok(None) => Shown::NoLog,
                                Err(_) => Shown::Nothing,
                            }
                        } else {
                            Shown::NoLog
                        };
                    // what the steps of a still saved on the way is kept apart from the still
                    let (told, midway, latent) = apart(told, &stem, piece);
                    let lost = told == Progress::Unknown;
                    unknown = if lost { unknown + 1 } else { 0 };
                    let saved = if lost {
                        let dir = self.config.output_dir.clone();
                        let of = stem.clone();
                        let (part, count, chain) = (piece.part, piece.of, piece.chain);
                        tokio::task::spawn_blocking(move || saved(&dir, &of, part, count, chain))
                            .await
                            .ok()
                            .flatten()
                    } else {
                        None
                    };
                    let (saved, midway, latent) = match saved {
                        Some(made) => (Some(made.file), made.midway, made.latent),
                        None => (None, midway, latent),
                    };
                    // a prompt lost to a ComfyUI that gpu-switch started anew was sent once
                    let anew = self.leasing().anew;
                    let resent = !anew
                        && self
                            .job(&job.id)
                            .and_then(|job| job.take(n).map(|take| take.sends > 1))
                            .unwrap_or(false);
                    match follow::next(&told, unknown, saved.as_deref(), resent) {
                        Next::Take(file) => {
                            return Ok(Made {
                                file,
                                midway,
                                latent,
                            });
                        }
                        Next::Fail(message) => return Err(comfyui(message)),
                        Next::Wait => seen,
                        Next::Resend => {
                            // gpu-switch started ComfyUI anew because it gave no answer
                            if anew
                                && let Some(switch) = &self.switch
                                && switch.hung_at().await.is_some_and(|at| at >= sent_unix)
                            {
                                stops += 1;
                                let what = "gpu-switch took the GPU back, ComfyUI giving no answer on the take";
                                if stops > 1 {
                                    return Err(comfyui(again(what, restarted)));
                                }
                                restarted = true;
                                warn!(job = %job.id, take = n, "{what}");
                            }
                            warn!(job = %job.id, take = n, "ComfyUI has lost the take: it is queued again");
                            if let Some(switch) = &self.switch {
                                self.take_gpu(job, take, switch, Asking::ToMake)
                                    .await
                                    .map_err(failure(Stage::Gpu))?;
                            }
                            id = self.send_again(job, take, prompts, &id, ran, piece).await?;
                            unknown = 0;
                            sent_unix = now();
                            moving.begin(Instant::now());
                            Shown::NoLog
                        }
                    }
                }
            };
            // ComfyUI was started anew, by gpu-switch: it is counted from then
            let anew = self.leasing().anew;
            if anew && !was_anew {
                moving.begin(Instant::now());
            }
            was_anew = anew;
            if let Some(switch) = self.switch.as_ref().filter(|_| self.leasing().taken)
                && let Some(why) = moving.look(seen, Instant::now(), stall)
            {
                stops += 1;
                let seconds = stall.as_secs();
                let what = match why {
                    Stall::Silent => format!("ComfyUI gave no answer for {seconds} s"),
                    Stall::Unmoved => {
                        format!("ComfyUI did not move on with the take for {seconds} s")
                    }
                };
                if stops > 1 {
                    return Err(comfyui(again(&what, restarted)));
                }
                warn!(job = %job.id, take = n, "{what}: it is started anew, and the take is sent again");
                if self
                    .restart(job, take, switch)
                    .await
                    .map_err(failure(Stage::Gpu))?
                {
                    restarted = true;
                    id = self.send_again(job, take, prompts, &id, ran, piece).await?;
                    unknown = 0;
                    misses = 0;
                    sent_unix = now();
                }
                shown = self.generating(&job.id, n);
                moving.begin(Instant::now());
                was_anew = self.leasing().anew;
            }
            crate::pace::wait(POLL).await;
        }
    }

    /// Sends the graph of a part of a take to ComfyUI once more under prompt `id`, once the
    /// GPU is the tenant's: room is made for its model, what ComfyUI was saving of the part
    /// when it stopped is swept away (what the parts before it made stays), and the take is
    /// generating anew. Answers with the id to follow.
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
        self.sweep_from(&job::stem(&job.id, take.n), piece.part.from);
        self.update_take(&job.id, take.n, |take| {
            take.enter(Phase::Generating, now());
        });
        self.queue(job, take, prompts, id, ran, piece).await
    }

    /// How long ComfyUI may not move on with a take before it is taken for stuck: zero
    /// without gpu-switch, which starts it anew.
    fn stall(&self) -> Duration {
        self.config
            .gpu
            .as_ref()
            .map_or(Duration::ZERO, |gpu| Duration::from_secs(gpu.stall_seconds))
    }
}

/// Why a take fails that ComfyUI got stuck with a second time: `what` happened, after
/// ComfyUI was started anew for the first time, or could not be (`restarted`).
fn again(what: &str, restarted: bool) -> String {
    if restarted {
        format!("{what}, also after it was started anew")
    } else {
        format!("{what}, and gpu-switch did not start it anew")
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

/// What ComfyUI saved and finished for part `part` of the `count` steps of the take whose
/// [`job::stem`] is `id` in its output directory `output`, relative to that directory: the
/// still or the video, or the picture of the part's last step, the pictures its steps made on
/// the way, and (for an intermediate chained clip) its saved motion-context latent if present.
fn saved(
    output: &Path,
    id: &str,
    part: Part,
    count: usize,
    chain: Option<(usize, usize)>,
) -> Option<Made> {
    // the directory and the name of each file
    let mut names: Vec<(&str, String)> = job::SAVED_IN
        .into_iter()
        .flat_map(|dir| {
            std::fs::read_dir(output.join(dir))
                .into_iter()
                .flatten()
                .flatten()
                .map(move |entry| (dir, entry.file_name().to_string_lossy().into_owned()))
        })
        .filter(|(_, name)| job::saved_for(id, name))
        .collect();
    names.sort();
    let whole = |(dir, name): &&(&str, String)| {
        std::fs::read(output.join(dir).join(name)).is_ok_and(|bytes| follow::whole(name, &bytes))
    };
    let files = names
        .iter()
        .filter(whole)
        .map(|(dir, name)| format!("{dir}/{name}"))
        .collect();
    let (made, midway) = part_made(files, id, part, count);
    let file = made.into_iter().next()?;
    let latent = chain.and_then(|(clip_idx, total)| {
        if clip_idx >= total {
            return None;
        }
        let rel = format!("{}/{id}_{clip_idx:05}.safetensors", job::CHAIN_LATENTS_DIR);
        output.join(&rel).is_file().then_some(rel)
    });
    Some(Made {
        file,
        midway,
        latent,
    })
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
    zoned: bool,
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
        refined_from: None,
        upscaled_from: None,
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
        shape,
        background: crate::job::Background::Scene,
        pictures: Pictures::default(),
        wording: Wording::Given,
        prompt: None,
        clip_prompts: Vec::new(),
        gist: None,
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
        filing: Vec::new(),
        others: Vec::new(),
        templates: Vec::new(),
        milestone,
        archived: false,
        cut: false,
        between: None,
        source,
        zoned,
    }
}

/// The model a job is made with.
enum With {
    Video(Choice),
    Still(ImageChoice),
    Upscale(ResolvedUpscale),
}

impl With {
    /// The file of the model itself: what ComfyUI holds once the job is queued.
    fn unet(&self) -> &str {
        match self {
            Self::Video(choice) => &choice.unet,
            Self::Still(choice) => &choice.unet,
            Self::Upscale(upscale) => upscale.model_file(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_stopped_deletion_left_in_the_output_is_that_of_the_takes_that_went() {
        let left = [
            ("20261127-101500-2abc".to_owned(), 2),
            ("20261127-101500-2abc".to_owned(), 3),
            ("20261127-101600-3def".to_owned(), 1),
        ];
        // take 3 was not written down without it: the stop came first
        let has = |id: &str, n: u32| id == "20261127-101500-2abc" && n != 2;
        assert_eq!(
            left_behind(&left, has),
            [
                job::stem("20261127-101500-2abc", 2),
                job::stem("20261127-101600-3def", 1)
            ]
        );
        assert!(left_behind(&[], has).is_empty());
    }

    #[test]
    fn what_failed_is_asked_again_later_and_later_up_to_a_minute() {
        let waits: Vec<u64> = (1..=8).map(|n| retry_after(n).as_secs()).collect();
        assert_eq!(waits, [2, 4, 8, 16, 32, 60, 60, 60]);
        assert_eq!(retry_after(u32::MAX), LAST_RETRY, "no overflow");
        assert_eq!(retry_after(0), FIRST_RETRY);
    }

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
    fn a_picture_can_come_from_an_earlier_job_or_from_the_depot() {
        assert_eq!(
            Source::parse("job:20261124-153012-2abc/first.png"),
            Some(Source::Job {
                id: "20261124-153012-2abc".into(),
                file: "first.png".into()
            })
        );
        assert_eq!(
            Source::parse("depot:comfyui/video/a b.png"),
            Some(Source::Depot {
                source: "comfyui".into(),
                path: "video/a b.png".into()
            })
        );
    }

    #[test]
    fn a_picture_of_the_zone_is_used_under_r18_labels_alone() {
        const ZONED: &str = "20261126-101500-2abc";
        const OPEN: &str = "20261126-101600-3def";
        // a job taken out of the zone, whose reference picture came from the depot's zone
        const LEFT: &str = "20261126-101700-4abc";
        let in_zone = |id: &str| id == ZONED;
        let came_from = |id: &str, file: &str| match (id, file) {
            (LEFT, "ref1.png") => Some("video-desk/r18/refs/猫-ba7816bf.png".to_owned()),
            (OPEN | LEFT, "ref2.png") => Some("threejs/office.png".to_owned()),
            (OPEN, "ref3.png") => Some("threejs/night.png".to_owned()),
            _ => None,
        };
        // an item of the depot outside its directory, under one of the depot's R18 labels
        let labelled = |item: &str| item == "threejs/night.png";
        let leaves =
            |source: &Source, r18: bool| leaves_zone(source, r18, in_zone, came_from, labelled);
        let job = |id: &str, file: &str| Source::Job {
            id: id.into(),
            file: file.into(),
        };
        let upload = |depot: Option<&str>| Source::Upload {
            bytes: Vec::new(),
            name: None,
            depot: depot.map(str::to_owned),
        };
        let zoned = [
            Source::Job {
                id: ZONED.into(),
                file: "ref1.png".into(),
            },
            Source::Still {
                id: ZONED.into(),
                take: None,
            },
            Source::Still {
                id: ZONED.into(),
                take: Some(2),
            },
            Source::Depot {
                source: depot::SOURCE.into(),
                path: "r18/refs/猫-ba7816bf.png".into(),
            },
            upload(Some("video-desk/r18/refs/猫-ba7816bf.png")),
            job(LEFT, "ref1.png"),
            Source::Depot {
                source: "threejs".into(),
                path: "night.png".into(),
            },
            upload(Some("threejs/night.png")),
            job(OPEN, "ref3.png"),
        ];
        let open = [
            job(OPEN, "ref2.png"),
            job(LEFT, "ref2.png"),
            job(LEFT, "first.png"),
            Source::Job {
                id: OPEN.into(),
                file: "ref1.png".into(),
            },
            Source::Still {
                id: OPEN.into(),
                take: Some(1),
            },
            Source::Depot {
                source: depot::SOURCE.into(),
                path: "refs/猫-ba7816bf.png".into(),
            },
            Source::Depot {
                source: "threejs".into(),
                path: "r18/office.png".into(),
            },
            upload(Some("threejs/office.png")),
            upload(None),
        ];
        for source in &zoned {
            assert!(leaves(source, false), "out of the zone: {source:?}");
            assert!(!leaves(source, true), "within it: {source:?}");
        }
        for source in &open {
            assert!(!leaves(source, false), "among the others: {source:?}");
            assert!(!leaves(source, true), "into the zone: {source:?}");
        }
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
            "depot:",
            "depot:comfyui",
            "depot:comfyui/",
            "depot:comfyui/../secret.png",
            "depot:../comfyui/a.png",
            "depot:comfyui//a.png",
            "http://example.com/a.png",
        ] {
            assert_eq!(Source::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_file_is_moved_across_filesystems_by_copying_it() {
        let dir = tempfile::tempdir().expect("a directory");
        let (from, to) = (dir.path().join("saved.mp4"), dir.path().join("video.mp4"));
        std::fs::write(&from, b"a video").expect("written");
        std::fs::write(&to, b"an older one").expect("written");
        copy_over(&from, &to).expect("moved");
        assert_eq!(std::fs::read(&to).expect("there"), b"a video");
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .expect("listed")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(
            left,
            ["video.mp4"],
            "the source and the half-made copy are gone"
        );
        let gone = copy_over(&from, &to).expect_err("nothing to move");
        assert_eq!(gone.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn a_picture_that_is_not_had_is_gone_out_of_reach_or_no_picture() {
        let slot = || "ref1".to_owned();
        assert_eq!(
            Unread::of_depot(reqwest::StatusCode::NOT_FOUND).refusal(slot()),
            Refusal::PictureGone {
                slot: slot(),
                message: "the depot answered HTTP 404 Not Found".into()
            },
            "the depot no longer has it"
        );
        for status in [
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            reqwest::StatusCode::FORBIDDEN,
            reqwest::StatusCode::BAD_GATEWAY,
        ] {
            assert!(
                matches!(
                    Unread::of_depot(status).refusal(slot()),
                    Refusal::DepotUnavailable { slot, .. } if slot == "ref1"
                ),
                "{status}"
            );
        }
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
            Unread::Unreached("the depot did not answer".into()).refusal("first".into()),
            Refusal::DepotUnavailable {
                slot: "first".into(),
                message: "the depot did not answer".into()
            }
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
