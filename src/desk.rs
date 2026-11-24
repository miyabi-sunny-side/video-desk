//! The desk: the jobs, their files, and the one worker that makes the videos in turn.
use crate::{
    comfy::{Comfy, Progress},
    config::Config,
    gpu::{Asked, Switch},
    job::{self, Failure, Job, Phase, Picture, Pictures, Slot, Stage},
    picture, rewrite,
    shot::{self, Shape, Shot},
};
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
/// How often the GPU is asked for again while someone else is busy on it.
const ASK_AGAIN: Duration = Duration::from_secs(3);
/// How many polls in a row ComfyUI may leave unanswered before the job is given up.
const MISSES: u32 = 20;
/// How long the LLM may take to write a prompt.
const WRITING: Duration = Duration::from_mins(3);

/// Where a picture comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Upload(Vec<u8>),
    /// A picture of an earlier job.
    Job {
        id: String,
        file: String,
    },
    /// A picture in depot-server.
    Depot {
        source: String,
        path: String,
    },
}

impl Source {
    /// Reads `job:<id>/<file>` and `depot:<source>/<path>`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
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

/// What the page asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub instruction: String,
    pub raw: bool,
    pub seconds: u32,
    pub shape: Shape,
    pub seed: Option<u64>,
    pub first: Option<Source>,
    pub last: Option<Source>,
    pub refs: Vec<Source>,
}

/// Why an order was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    InstructionEmpty,
    SecondsNotOffered(u32),
    TooManyRefs(usize),
    /// The picture for `slot` could not be used.
    Picture {
        slot: String,
        message: String,
    },
    Storage(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    NoSuchJob,
    /// The job is still under way.
    Unfinished,
}

struct Running {
    id: String,
    cancel: Arc<Notify>,
}

pub struct Desk {
    pub config: Config,
    jobs_dir: PathBuf,
    /// Oldest first.
    jobs: Mutex<Vec<Job>>,
    wake: Notify,
    running: Mutex<Option<Running>>,
    http: reqwest::Client,
    comfy: Comfy,
    switch: Option<Switch>,
    /// The GPU was not ours before a job asked for it, so it is given back when the queue is empty.
    borrowed: AtomicBool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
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

impl Desk {
    /// Reads the jobs kept under `state`. What a stopped server left under way is marked as failed.
    pub fn open(config: Config, state: &Path) -> std::io::Result<Arc<Self>> {
        let jobs_dir = state.join("jobs");
        std::fs::create_dir_all(&jobs_dir)?;
        let mut jobs = Vec::new();
        for entry in std::fs::read_dir(&jobs_dir)? {
            let file = entry?.path().join("job.json");
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            match serde_json::from_str::<Job>(&text) {
                Ok(job) => jobs.push(job),
                Err(e) => warn!(file = %file.display(), "unreadable job: {e}"),
            }
        }
        jobs.sort_by(|a, b| (a.created_unix, &a.id).cmp(&(b.created_unix, &b.id)));
        let http = reqwest::Client::new();
        let desk = Self {
            comfy: Comfy::new(http.clone(), &config.comfyui),
            switch: config.gpu.clone().map(|gpu| Switch::new(http.clone(), gpu)),
            config,
            jobs_dir,
            jobs: Mutex::new(jobs),
            wake: Notify::new(),
            running: Mutex::new(None),
            http,
            borrowed: AtomicBool::new(false),
        };
        let unfinished: Vec<String> = desk
            .lock()
            .iter()
            .filter(|job| !job.phase.finished())
            .map(|job| job.id.clone())
            .collect();
        for id in unfinished {
            desk.update(&id, |job| job::interrupt(job, now()));
        }
        Ok(Arc::new(desk))
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Job>> {
        self.jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Every job, newest first.
    #[must_use]
    pub fn jobs(&self) -> Vec<Job> {
        let mut jobs = self.lock().clone();
        jobs.reverse();
        jobs
    }

    #[must_use]
    pub fn job(&self, id: &str) -> Option<Job> {
        self.lock().iter().find(|job| job.id == id).cloned()
    }

    fn save(&self, job: &Job) {
        let dir = self.jobs_dir.join(&job.id);
        let write = || -> std::io::Result<()> {
            let text = serde_json::to_string_pretty(job)?;
            std::fs::write(dir.join("job.json.tmp"), text)?;
            std::fs::rename(dir.join("job.json.tmp"), dir.join("job.json"))
        };
        if let Err(e) = write() {
            warn!(job = %job.id, "could not keep the job: {e}");
        }
    }

    fn update(&self, id: &str, change: impl FnOnce(&mut Job)) -> Option<Job> {
        let mut jobs = self.lock();
        let job = jobs.iter_mut().find(|job| job.id == id)?;
        change(job);
        self.save(job);
        Some(job.clone())
    }

    /// The file of one of a job's pictures, or of its small copy.
    #[must_use]
    pub fn picture(&self, id: &str, file: &str) -> Option<PathBuf> {
        let job = self.job(id)?;
        job.pictures
            .has(file)
            .then(|| self.jobs_dir.join(id).join(file))
    }

    /// The file of a job's video.
    #[must_use]
    pub fn video(&self, id: &str) -> Option<PathBuf> {
        let video = self.job(id)?.video?;
        job::owns(&video).then(|| self.config.output_dir.join(video))
    }

    async fn bytes(&self, source: Source) -> Result<Vec<u8>, String> {
        match source {
            Source::Upload(bytes) => Ok(bytes),
            Source::Job { id, file } => {
                let known = self
                    .job(&id)
                    .is_some_and(|job| job.pictures.all().iter().any(|(_, p)| p.file == file));
                if !known {
                    return Err("that picture is gone".into());
                }
                tokio::fs::read(self.jobs_dir.join(id).join(file))
                    .await
                    .map_err(|e| e.to_string())
            }
            Source::Depot { source, path } => {
                let depot = self.config.depot.as_ref().ok_or("no depot is set")?;
                let mut url = reqwest::Url::parse(depot).map_err(|e| e.to_string())?;
                url.path_segments_mut()
                    .map_err(|()| "the depot URL cannot hold a path")?
                    .push("files")
                    .push(&source)
                    .extend(path.split('/'));
                let response = self
                    .http
                    .get(url)
                    .timeout(Duration::from_mins(1))
                    .send()
                    .await
                    .map_err(|e| format!("the depot did not answer: {e}"))?;
                if !response.status().is_success() {
                    return Err(format!("the depot answered HTTP {}", response.status()));
                }
                Ok(response.bytes().await.map_err(|e| e.to_string())?.to_vec())
            }
        }
    }

    async fn keep(&self, dir: &Path, slot: Slot, source: Source) -> Result<Picture, Refusal> {
        let refuse = |message: String| Refusal::Picture {
            slot: slot.name(),
            message,
        };
        let bytes = self.bytes(source).await.map_err(refuse)?;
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
            })
        })
        .await
        .map_err(|e| refuse(e.to_string()))?
        .map_err(refuse)
    }

    /// Takes an order: keeps its pictures and puts the job at the end of the queue.
    pub async fn order(&self, order: Order) -> Result<Job, Refusal> {
        let instruction = order.instruction.trim().to_owned();
        if instruction.is_empty() {
            return Err(Refusal::InstructionEmpty);
        }
        if !self.config.video.seconds.contains(&order.seconds) {
            return Err(Refusal::SecondsNotOffered(order.seconds));
        }
        if order.refs.len() > self.config.video.max_refs {
            return Err(Refusal::TooManyRefs(self.config.video.max_refs));
        }
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let storage = |e: std::io::Error| Refusal::Storage(e.to_string());
        let mut noise = std::process::id() ^ u32::try_from(fresh_seed() & 0xffff_ffff).unwrap_or(0);
        let (id, dir) = loop {
            let id = job::id(&stamp, noise);
            let dir = self.jobs_dir.join(&id);
            match std::fs::create_dir(&dir) {
                Ok(()) => break (id, dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    noise = noise.wrapping_add(1);
                }
                Err(e) => return Err(storage(e)),
            }
        };
        let kept = async {
            let mut pictures = Pictures::default();
            if let Some(source) = order.first {
                pictures.first = Some(self.keep(&dir, Slot::First, source).await?);
            }
            if let Some(source) = order.last {
                pictures.last = Some(self.keep(&dir, Slot::Last, source).await?);
            }
            for (n, source) in order.refs.into_iter().enumerate() {
                pictures
                    .refs
                    .push(self.keep(&dir, Slot::Reference(n + 1), source).await?);
            }
            Ok::<_, Refusal>(pictures)
        }
        .await;
        let pictures = match kept {
            Ok(pictures) => pictures,
            Err(refusal) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(refusal);
            }
        };
        let job = Job {
            id,
            created_unix: now(),
            instruction,
            raw: order.raw,
            seconds: order.seconds,
            shape: order.shape,
            seed: order.seed.unwrap_or_else(fresh_seed),
            pictures,
            phase: Phase::Queued,
            phase_since_unix: now(),
            waiting_for: Vec::new(),
            failure: None,
            prompt: None,
            gist: None,
            video: None,
            took: job::Took::default(),
        };
        self.save(&job);
        self.lock().push(job.clone());
        self.wake.notify_one();
        Ok(job)
    }

    /// Stops a job. One that waits in the queue ends at once; the one under way ends when the worker lets go.
    pub fn cancel(&self, id: &str) -> Option<Job> {
        let running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(running) = running.as_ref().filter(|running| running.id == id) {
            running.cancel.notify_one();
            return self.job(id);
        }
        self.update(id, |job| {
            if job.phase == Phase::Queued {
                job.enter(Phase::Cancelled, now());
            }
        })
    }

    /// Forgets a finished job, with its pictures and its video.
    pub fn delete(&self, id: &str) -> Result<(), Missing> {
        let job = {
            let mut jobs = self.lock();
            let at = jobs
                .iter()
                .position(|job| job.id == id)
                .ok_or(Missing::NoSuchJob)?;
            if !jobs[at].phase.finished() {
                return Err(Missing::Unfinished);
            }
            jobs.remove(at)
        };
        let _ = std::fs::remove_dir_all(self.jobs_dir.join(&job.id));
        if let Some(video) = job.video.filter(|video| job::owns(video)) {
            let _ = std::fs::remove_file(self.config.output_dir.join(video));
        }
        Ok(())
    }

    /// Takes the next job from the queue.
    fn claim(&self) -> Option<(Job, Arc<Notify>)> {
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let id = job::next(&self.lock())?.id.clone();
        let cancel = Arc::new(Notify::new());
        *running = Some(Running {
            id: id.clone(),
            cancel: cancel.clone(),
        });
        drop(running);
        let job = self.update(&id, |job| {
            job.enter(
                if job.raw {
                    Phase::Waiting
                } else {
                    Phase::Writing
                },
                now(),
            );
        })?;
        Some((job, cancel))
    }

    /// The worker: makes the queued videos one at a time, for as long as the server runs.
    pub async fn run(self: Arc<Self>) {
        loop {
            let Some((job, cancel)) = self.claim() else {
                self.settle().await;
                self.wake.notified().await;
                continue;
            };
            info!(job = %job.id, "started");
            let queued = Mutex::new(None::<String>);
            let outcome = tokio::select! {
                result = self.make(&job, &queued) => Some(result),
                () = cancel.notified() => None,
            };
            match outcome {
                Some(Ok(video)) => {
                    info!(job = %job.id, video, "done");
                    self.update(&job.id, |job| {
                        job.video = Some(video);
                        job.enter(Phase::Done, now());
                    });
                }
                Some(Err(failure)) => {
                    warn!(job = %job.id, at = ?failure.at, "failed: {}", failure.message);
                    self.update(&job.id, |job| {
                        job.fail(failure.at, failure.message, now());
                    });
                }
                None => {
                    let queued = queued
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take();
                    if let Some(prompt) = queued {
                        self.comfy.stop(&prompt).await;
                    }
                    info!(job = %job.id, "cancelled");
                    self.update(&job.id, |job| job.enter(Phase::Cancelled, now()));
                }
            }
            *self
                .running
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        }
    }

    /// With nothing left to make, gives back a GPU that was borrowed.
    async fn settle(&self) {
        if !self.borrowed.swap(false, Ordering::SeqCst) {
            return;
        }
        if let Some(switch) = &self.switch {
            match switch.give_back().await {
                Ok(()) => info!("gave the GPU back"),
                // Someone else queued work on it in the meantime; it is theirs to give back.
                Err(e) => warn!("the GPU was not given back: {e}"),
            }
        }
    }

    /// Asks the LLM for the parts of the prompt. An answer that leaves words of the instruction
    /// out is not taken at once: the LLM is asked again and told which. When it runs out of
    /// tries, the answer that left out the least is used, and the job says what is missing.
    async fn write(&self, job: &Job, dir: &Path) -> Result<rewrite::Written, String> {
        let mut sights = Vec::new();
        for (slot, kept) in job.pictures.all() {
            let bytes = tokio::fs::read(dir.join(&kept.file))
                .await
                .map_err(|e| format!("{}: {e}", kept.file))?;
            let small =
                tokio::task::spawn_blocking(move || picture::jpeg(&bytes, picture::SIGHT_EDGE))
                    .await
                    .map_err(|e| e.to_string())??;
            sights.push(rewrite::Sight {
                role: match slot {
                    Slot::First => rewrite::Role::First,
                    Slot::Last => rewrite::Role::Last,
                    Slot::Reference(n) => rewrite::Role::Reference(n),
                },
                data_url: picture::data_url(&small),
            });
        }
        let llm = &self.config.llm;
        let mut last = String::new();
        let mut best: Option<(usize, rewrite::Written)> = None;
        let mut missed = Vec::new();
        for attempt in 0..rewrite::TRIES {
            let body = rewrite::body(
                llm.model.as_deref(),
                &rewrite::Ask {
                    instruction: &job.instruction,
                    seconds: job.seconds,
                    shape: job.shape,
                    sights: &sights,
                    seed: (job.seed % 0xffff_ffff) + attempt,
                    missed: &missed,
                },
            );
            let response = self
                .http
                .post(format!("{}/chat/completions", llm.url))
                .json(&body)
                .timeout(WRITING)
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
            let reply: Value = response.json().await.map_err(|e| e.to_string())?;
            match rewrite::read(&reply) {
                Ok(written) => {
                    missed = written.left_out(&job.instruction);
                    let size: usize = missed.iter().map(String::len).sum();
                    if size == 0 {
                        return Ok(written);
                    }
                    if best.as_ref().is_none_or(|(least, _)| size < *least) {
                        best = Some((size, written));
                    }
                }
                Err(e) => last = e,
            }
        }
        best.map(|(_, written)| written).ok_or(last)
    }

    /// Makes one video and answers with its file, relative to ComfyUI's output directory.
    async fn make(&self, job: &Job, queued: &Mutex<Option<String>>) -> Result<String, Failure> {
        let dir = self.jobs_dir.join(&job.id);
        let prompt = if job.raw {
            job.instruction.clone()
        } else {
            let started = Instant::now();
            let written = self.write(job, &dir).await.map_err(failure(Stage::Llm))?;
            let prompt = rewrite::with_tags(
                &written.prompt(job.seconds),
                job.pictures.refs.len(),
                &written.shows,
            );
            let gist = written.gist(&job.instruction);
            self.update(&job.id, |job| {
                job.gist = Some(gist).filter(|gist| !gist.is_empty());
                job.took.writing = Some(started.elapsed().as_secs_f64());
            });
            prompt
        };
        self.update(&job.id, |job| job.prompt = Some(prompt.clone()));

        if let Some(switch) = &self.switch {
            let started = Instant::now();
            self.update(&job.id, |job| job.enter(Phase::Waiting, now()));
            if !switch.ours().await.map_err(failure(Stage::Gpu))? {
                self.borrowed.store(true, Ordering::SeqCst);
            }
            loop {
                match switch.take().await.map_err(failure(Stage::Gpu))? {
                    Asked::Granted => break,
                    Asked::Busy(names) => {
                        self.update(&job.id, |job| job.waiting_for = names);
                        tokio::time::sleep(ASK_AGAIN).await;
                    }
                }
            }
            self.update(&job.id, |job| {
                job.took.waiting = Some(started.elapsed().as_secs_f64());
            });
        }

        let started = Instant::now();
        self.update(&job.id, |job| job.enter(Phase::Generating, now()));
        let comfyui = failure(Stage::Comfyui);
        let mut names = Vec::new();
        for (_, kept) in job.pictures.all() {
            let bytes = tokio::fs::read(dir.join(&kept.file))
                .await
                .map_err(|e| comfyui(format!("{}: {e}", kept.file)))?;
            let ext = kept.file.rsplit_once('.').map_or("png", |(_, ext)| ext);
            let name = picture::upload_name(&bytes, ext);
            names.push(self.comfy.upload(&name, bytes).await.map_err(&comfyui)?);
        }
        let mut names = names.into_iter();
        let first = job.pictures.first.as_ref().and_then(|_| names.next());
        let last = job.pictures.last.as_ref().and_then(|_| names.next());
        let refs: Vec<String> = names.collect();
        let prefix = job::prefix(&job.id);
        let graph = shot::graph(
            &self.config.model,
            &Shot {
                prompt: &prompt,
                seed: job.seed,
                seconds: job.seconds,
                shape: job.shape,
                megapixels: self.config.video.megapixels,
                first: first.as_deref(),
                last: last.as_deref(),
                refs: &refs,
                prefix: &prefix,
            },
        );
        let id = self.comfy.submit(&graph).await.map_err(&comfyui)?;
        *queued
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(id.clone());
        let mut misses = 0;
        let files = loop {
            tokio::time::sleep(POLL).await;
            match self.comfy.progress(&id).await {
                Ok(Progress::Working) => misses = 0,
                Ok(Progress::Done(files)) => break files,
                Ok(Progress::Failed(message)) => return Err(comfyui(message)),
                Err(e) => {
                    misses += 1;
                    if misses >= MISSES {
                        return Err(comfyui(format!("ComfyUI stopped answering: {e}")));
                    }
                }
            }
        };
        let video = files
            .into_iter()
            .find(|file| job::owns(file))
            .ok_or_else(|| comfyui("ComfyUI finished without saving a video".into()))?;
        self.update(&job.id, |job| {
            job.took.generating = Some(started.elapsed().as_secs_f64());
        });
        Ok(video)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn seeds_stay_within_what_the_page_can_show() {
        for _ in 0..100 {
            assert!(fresh_seed() < 1 << 53, "below 2^53");
        }
    }
}
