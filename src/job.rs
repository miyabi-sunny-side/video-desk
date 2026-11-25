//! One request for a video and where it stands.
use crate::{config::Choice, label, shot::Shape};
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
}

/// The name of the small copy the page shows for `file`.
#[must_use]
pub fn thumb(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    format!("{stem}.thumb.jpg")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    First,
    Last,
    /// From 1, the number the prompt calls the picture by.
    Reference(usize),
}

impl Slot {
    /// The file a picture in this slot is kept as.
    #[must_use]
    pub fn file(self, ext: &str) -> String {
        match self {
            Self::First => format!("first.{ext}"),
            Self::Last => format!("last.{ext}"),
            Self::Reference(n) => format!("ref{n}.{ext}"),
        }
    }

    /// How the API names the slot.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::First => "first".into(),
            Self::Last => "last".into(),
            Self::Reference(n) => format!("ref{n}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Pictures {
    pub first: Option<Picture>,
    pub last: Option<Picture>,
    pub refs: Vec<Picture>,
}

impl Pictures {
    /// Every picture with its slot, in the order the LLM and the page see them.
    #[must_use]
    pub fn all(&self) -> Vec<(Slot, &Picture)> {
        let mut all = Vec::new();
        if let Some(first) = &self.first {
            all.push((Slot::First, first));
        }
        if let Some(last) = &self.last {
            all.push((Slot::Last, last));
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub created_unix: u64,
    /// When it was ordered, in microseconds: what tells the jobs of one second apart when
    /// they are read again. 0 in the records of older versions.
    #[serde(default)]
    pub created_micros: u64,
    /// What the user wrote.
    pub instruction: String,
    /// The instruction is the prompt as it is; the LLM is not asked.
    pub raw: bool,
    pub seconds: u32,
    pub shape: Shape,
    pub seed: u64,
    pub pictures: Pictures,
    pub phase: Phase,
    pub phase_since_unix: u64,
    /// While waiting: the tenants in the middle of a job on the GPU.
    #[serde(default)]
    pub waiting_for: Vec<String>,
    #[serde(default)]
    pub failure: Option<Failure>,
    /// What the video model was given. A job that came with its prompt has it from the start.
    #[serde(default)]
    pub prompt: Option<String>,
    /// How the job comes by its prompt. `Written` in the records from before an order could
    /// bring one.
    #[serde(default)]
    pub wording: Wording,
    /// The LLM's account of the video, in the user's language.
    #[serde(default)]
    pub gist: Option<String>,
    /// The video: relative to ComfyUI's output directory, or [`KEPT`] when it lies with the job.
    #[serde(default)]
    pub video: Option<String>,
    #[serde(default)]
    pub took: Took,
    /// The label the job is under.
    #[serde(default = "label::default_id")]
    pub label: String,
    /// The id ComfyUI queued the job under.
    #[serde(default)]
    pub prompt_id: Option<String>,
    /// Where the job stands among the jobs under its label ([`crate::order`]): the page
    /// lists them, and an export joins their videos, from the smallest to the largest. 0 in
    /// the records from before the order could be changed.
    #[serde(default)]
    pub place: u64,
    /// The video joined from the label pauses after this job's video: its last picture stands
    /// still for a second ([`crate::join::PAUSE`]). On for a new job, and in the records
    /// from before it could be switched off.
    #[serde(default = "paused")]
    pub pause: bool,
    /// The video model the job is made with, as the settings had it when it was ordered.
    /// `None` in the records from before there was a choice.
    #[serde(default)]
    pub model: Option<Choice>,
    /// The job's files are in the R18 place. Not written down: it is where the job was found.
    #[serde(skip)]
    pub zoned: bool,
}

impl Job {
    /// The prompt of a job the LLM is not asked for: the one it came with, or its own words.
    #[must_use]
    pub fn ready(&self) -> Option<&str> {
        if self.raw {
            Some(&self.instruction)
        } else if self.wording == Wording::Given {
            self.prompt.as_deref()
        } else {
            None
        }
    }

    pub fn enter(&mut self, phase: Phase, now_unix: u64) {
        self.phase = phase;
        self.phase_since_unix = now_unix;
        self.waiting_for.clear();
    }

    pub fn fail(&mut self, at: Stage, message: impl Into<String>, now_unix: u64) {
        self.enter(Phase::Failed, now_unix);
        self.failure = Some(Failure {
            at,
            message: message.into(),
        });
    }
}

/// A job is paused after until that is switched off.
const fn paused() -> bool {
    true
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

/// The job to work on next: the one that has waited longest. `jobs` is oldest first.
#[must_use]
pub fn next(jobs: &[Job]) -> Option<&Job> {
    jobs.iter().find(|job| job.phase == Phase::Queued)
}

/// What a job left unfinished by a stopped server becomes.
pub fn interrupt(job: &mut Job, now_unix: u64) {
    if !job.phase.finished() {
        job.fail(
            Stage::Interrupted,
            "the server stopped while this was under way",
            now_unix,
        );
    }
}

/// Where ComfyUI saves a job's video, without the counter and the extension.
#[must_use]
pub fn prefix(id: &str) -> String {
    format!("video/desk/{id}")
}

/// Whether `video` is a file this desk had ComfyUI save: only those are served and deleted.
#[must_use]
pub fn owns(video: &str) -> bool {
    let inside = video
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..");
    inside && !video.contains('\\') && video.starts_with("video/desk/")
}

/// The name of a video that lies with its job, in the job's directory.
pub const KEPT: &str = "video.mp4";

/// Where a job's video lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// In ComfyUI's output directory, where ComfyUI saved it.
    Output,
    /// In the job's directory.
    Kept,
}

/// Where the video a job names lies. `None` for a name this desk never gives.
#[must_use]
pub fn place(video: &str) -> Option<Place> {
    if video == KEPT {
        Some(Place::Kept)
    } else {
        owns(video).then_some(Place::Output)
    }
}

/// Whether `file`, a name in the directory ComfyUI saves this desk's videos to, was saved for job `id`.
#[must_use]
pub fn saved_for(id: &str, file: &str) -> bool {
    // ids hold no underscore, so the id of one job is never the start of another's file
    is_id(id)
        && file
            .strip_prefix(id)
            .is_some_and(|rest| rest.starts_with('_'))
}

#[cfg(test)]
pub(crate) fn sample(id: &str, phase: Phase) -> Job {
    Job {
        id: id.into(),
        created_unix: 100,
        created_micros: 0,
        instruction: "猫が振り向く".into(),
        raw: false,
        seconds: 5,
        shape: Shape::Wide,
        seed: 7,
        pictures: Pictures::default(),
        phase,
        phase_since_unix: 100,
        waiting_for: Vec::new(),
        failure: None,
        prompt: None,
        wording: Wording::Written,
        gist: None,
        video: None,
        took: Took::default(),
        label: label::DEFAULT.into(),
        prompt_id: None,
        place: 0,
        pause: true,
        model: None,
        zoned: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_that_came_with_its_prompt_needs_no_llm() {
        let written = sample("a", Phase::Queued);
        assert_eq!(written.ready(), None, "the LLM writes it");
        let raw = Job {
            raw: true,
            ..sample("b", Phase::Queued)
        };
        assert_eq!(
            raw.ready(),
            Some("猫が振り向く"),
            "its words are the prompt"
        );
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
            None,
            "a prompt the LLM wrote is not one to begin with"
        );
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
        };
        let pictures = Pictures {
            first: Some(picture("first.png")),
            last: None,
            refs: vec![picture("ref1.jpg"), picture("ref2.png")],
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

    #[test]
    fn the_job_that_waited_longest_is_next() {
        let jobs = [
            sample("a", Phase::Done),
            sample("b", Phase::Queued),
            sample("c", Phase::Queued),
        ];
        assert_eq!(next(&jobs).map(|job| job.id.as_str()), Some("b"));
        assert_eq!(next(&jobs[..1]), None);
    }

    #[test]
    fn a_stopped_server_fails_what_was_under_way_and_leaves_the_rest() {
        let mut generating = sample("a", Phase::Generating);
        generating.waiting_for = vec!["render".into()];
        interrupt(&mut generating, 200);
        assert_eq!(generating.phase, Phase::Failed);
        assert_eq!(generating.phase_since_unix, 200);
        assert_eq!(
            generating.failure.as_ref().map(|f| f.at),
            Some(Stage::Interrupted)
        );
        assert!(generating.waiting_for.is_empty(), "no longer waiting");
        let mut done = sample("b", Phase::Done);
        interrupt(&mut done, 200);
        assert_eq!(done, sample("b", Phase::Done));
    }

    #[test]
    fn only_videos_saved_for_the_desk_are_its_own() {
        assert_eq!(prefix("j1"), "video/desk/j1");
        assert!(owns("video/desk/j1_00001_.mp4"));
        for other in [
            "video/other/a.mp4",
            "video/desk/../../etc/passwd",
            "/video/desk/a.mp4",
            "video/desk//a.mp4",
            "video/desk/a\\b.mp4",
            "",
        ] {
            assert!(!owns(other), "{other:?}");
        }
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
        assert_eq!(job.took, Took::default());
        assert_eq!(job.video, None);
        assert_eq!(job.label, label::DEFAULT, "a job from before the labels");
        assert_eq!(job.prompt_id, None);
        assert_eq!(job.place, 0, "a job from before the order could be changed");
        assert!(job.pause, "a job from before the pauses is paused after");
        assert_eq!(job.model, None, "a job from before there was a choice");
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
        });
        job.took.swapping = Some(2.5);
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(
            kept["model"],
            serde_json::json!({
                "name": "本体 B", "unet": "model-b.safetensors", "steps": 20,
                "sampler": "euler", "scheduler": "beta"
            })
        );
        assert_eq!(kept["took"]["swapping"], 2.5);
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert_eq!(read, job);
    }

    #[test]
    fn a_pause_that_was_switched_off_is_written_down_and_read_again() {
        let mut job = sample("a", Phase::Done);
        assert!(job.pause, "a new job is paused after");
        job.pause = false;
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        assert_eq!(kept["pause"], false, "{kept}");
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert!(!read.pause);
    }

    #[test]
    fn a_video_lies_in_comfyuis_output_or_with_its_job() {
        assert_eq!(place("video/desk/j1_00001_.mp4"), Some(Place::Output));
        assert_eq!(place(KEPT), Some(Place::Kept));
        for other in ["", "video/other/a.mp4", "../video.mp4", "jobs/video.mp4"] {
            assert_eq!(place(other), None, "{other:?}");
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

    #[test]
    fn where_the_files_are_is_not_written_into_the_job() {
        let mut job = sample("a", Phase::Done);
        job.zoned = true;
        let kept = serde_json::to_value(&job).expect("a job is JSON");
        assert!(kept.get("zoned").is_none(), "{kept}");
        assert_eq!(kept["label"], label::DEFAULT);
        let read: Job = serde_json::from_value(kept).expect("readable");
        assert!(!read.zoned, "found again by its place");
    }
}
