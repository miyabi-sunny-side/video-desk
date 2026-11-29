//! Writing the videos of a label to depot-server as one video.
//!
//! [`join::sequence`] says which videos and in which order, [`join::plan`] how `ffmpeg`
//! joins them, and [`depot`] how the result is named and sent. This file runs those steps
//! and keeps, for each label, where its last export stands.
//!
//! What comes from an R18 label stays in the zone on the way: the joined file is made under
//! [`ZONE`], and the depot is told to make the label R18 before the file is sent. An export
//! is broken off the moment its label or one of its videos is changed ([`Desk::stop_exports`]):
//! what was joined may belong in a zone from then on. Another take chosen for a job it joins
//! changes its video, and so does the take it joins being deleted.
//!
//! What an export was begun with is kept beside the file it joins into, for as long as it is
//! under way: a desk that stops in the middle begins it anew when it starts again, and sends
//! the file under the same name, so the depot holds it once.
use super::{Desk, ZONE, keep_file, now, stamp};
use crate::{
    depot,
    join::{self, Facts, Plan},
};
use reqwest::header;
use serde::{Deserialize, Deserializer, Serialize, de::IgnoredAny};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, MutexGuard},
    time::Duration,
};
use tokio::sync::Notify;
use tracing::{info, warn};

/// The directory, under the state directory and under [`ZONE`] in it, the joined files are
/// made in, beside what each export was begun with ([`Kept`]). Nothing stays there: the files
/// of an export are removed when it was sent, or could not be.
pub(super) const DIR: &str = "exports";
/// How long `ffprobe` may take to look at one video.
const PROBING: Duration = Duration::from_secs(30);
/// How long `ffmpeg` may take to join the videos of a label.
const JOINING: Duration = Duration::from_mins(30);
/// How long the depot may take to mark a label.
const MARKING: Duration = Duration::from_secs(30);
/// How long the depot may take to take the file.
const SENDING: Duration = Duration::from_mins(30);
/// The most characters of a reason that are kept.
const REASON: usize = 400;

/// Where an export stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// `ffmpeg` is joining the videos.
    Joining,
    /// The depot is being told of the label and sent the file.
    Sending,
    Done,
    Failed,
}

/// Where an export stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum At {
    /// Reading the videos or joining them.
    Join,
    /// The label, or a video that was joined, was changed in the meantime: nothing was sent.
    Changed,
    /// Making the depot's label R18.
    Label,
    /// Sending the file to the depot.
    Upload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stopped {
    pub at: At,
    pub message: String,
}

/// The last export of a label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Export {
    pub phase: Step,
    /// How many videos are joined.
    pub videos: usize,
    pub started_unix: u64,
    /// The page of the item in the depot, once it is there.
    pub page: Option<String>,
    pub failure: Option<Stopped>,
}

/// Why an export did not begin, or its result was not put away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unstarted {
    NoSuchLabel,
    /// The settings name no depot.
    NoDepot,
    /// `ffmpeg` and `ffprobe` were not found when the desk started.
    NoFfmpeg,
    /// No video under the label is finished.
    NoVideos,
    /// The label's videos are being written already.
    Running,
}

/// One of the videos an export joins.
struct Part {
    /// The id of the job.
    job: String,
    /// The number of the take whose video it is.
    take: u32,
    file: PathBuf,
}

/// What an export was begun with.
pub(super) struct Order {
    /// The id of the label.
    pub(super) label: String,
    name: String,
    r18: bool,
    /// The videos that are joined, in order, as the jobs were when the export began.
    parts: Vec<Part>,
    depot: String,
    /// The moment the file is named after: when the export began.
    stamp: String,
    started_unix: u64,
}

/// What an export was begun with, as it is kept while it is under way. An export of an R18
/// label keeps it in the zone: it names the jobs.
#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    label: String,
    name: String,
    r18: bool,
    stamp: String,
    started_unix: u64,
    /// The jobs whose videos are joined, in order: the id of each, and the number of its take
    /// that is joined, as `[id, take]`.
    #[serde(deserialize_with = "jobs_of")]
    parts: Vec<(String, u32)>,
}

/// Reads the jobs of a kept export. The versions before there were takes kept each as its
/// id, and version 0.1.18 as `[id, pause]`, with whether the joined video paused after it:
/// the video was that of the job's one take, and the pause is let go of.
fn jobs_of<'de, D: Deserializer<'de>>(parts: D) -> Result<Vec<(String, u32)>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Part {
        Take(String, u32),
        Job(String),
        Paused(String, IgnoredAny),
    }
    let parts = Vec::<Part>::deserialize(parts)?.into_iter();
    Ok(parts
        .map(|part| match part {
            Part::Take(job, take) => (job, take),
            Part::Job(job) | Part::Paused(job, _) => (job, 1),
        })
        .collect())
}

impl Order {
    /// The take of job `id` whose video is one of those that are joined, if one is.
    pub(super) fn joins(&self, id: &str) -> Option<u32> {
        let part = self.parts.iter().find(|part| part.job == id);
        part.map(|part| part.take)
    }
}

/// An export under way.
struct Run {
    order: Order,
    /// The file the videos are joined into, the list `ffmpeg` reads when it copies them, and
    /// what the export was begun with.
    video: PathBuf,
    list: PathBuf,
    kept: PathBuf,
    /// Told when the label or one of the videos is changed: the export ends there.
    stop: Notify,
}

/// The exports of the desk, by the label's id.
#[derive(Default)]
pub(super) struct Ledger {
    /// Where the last export of each label stands. Not kept across a restart.
    last: HashMap<String, Export>,
    running: HashMap<String, Arc<Run>>,
    /// The moment the last file of each label was named after, by the label's name.
    stamps: HashMap<String, String>,
}

/// Whether `ffmpeg` and `ffprobe` answer on this machine.
pub(super) fn tools() -> bool {
    ["ffmpeg", "ffprobe"].iter().all(|tool| {
        std::process::Command::new(tool)
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    })
}

/// Removes what a stopped server left half-made. What its exports under way were begun with
/// stays, for [`Desk::resume_exports`].
pub(super) fn clear(state: &Path) {
    for dir in [state.join(DIR), state.join(ZONE).join(DIR)] {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

fn stopped(at: At) -> impl Fn(String) -> Stopped {
    move |message| Stopped {
        at,
        message: message.chars().take(REASON).collect(),
    }
}

/// Runs a program to its end and answers with what it wrote, or with its complaint.
async fn run_tool(program: &str, args: Vec<OsString>, limit: Duration) -> Result<Vec<u8>, String> {
    let ran = tokio::process::Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let ran = tokio::time::timeout(limit, ran)
        .await
        .map_err(|_| format!("{program} did not end within {} seconds", limit.as_secs()))?
        .map_err(|e| format!("{program} did not start: {e}"))?;
    if ran.status.success() {
        return Ok(ran.stdout);
    }
    let complaint = join::complaint(&ran.stderr, REASON);
    Err(if complaint.is_empty() {
        format!("{program} ended with {}", ran.status)
    } else {
        complaint
    })
}

pub(crate) async fn probe(file: &Path) -> Result<Facts, String> {
    let mut args: Vec<OsString> = join::PROBE.iter().map(OsString::from).collect();
    args.push(file.into());
    let told = run_tool("ffprobe", args, PROBING).await?;
    join::facts(&serde_json::from_slice(&told).map_err(|e| e.to_string())?)
}

/// Concatenates the trimmed clips of a single chained video take into `out` via `ffmpeg`'s
/// decode-and-concat filtergraph, preserving the clips' sample rate (e.g. 32 kHz) without AAC
/// packet-boundary clicks, then atomically renames the finished MP4 into place.
pub(crate) async fn concat_chain(clips: &[PathBuf], out: &Path) -> Result<(), String> {
    if clips.is_empty() {
        return Err("no clips to join".into());
    }
    let mut probed = Vec::with_capacity(clips.len());
    for file in clips {
        let facts = probe(file)
            .await
            .map_err(|e| format!("{}: {e}", file.display()))?;
        probed.push((file.clone(), facts));
    }
    let all_facts: Vec<Facts> = probed.iter().map(|(_, facts)| facts.clone()).collect();
    let frame = join::fit_frame(&all_facts).ok_or("no clips to join")?;
    let mut tmp_name = out.file_name().unwrap_or_default().to_owned();
    tmp_name.push(".part");
    let tmp = out.with_file_name(tmp_name);
    let args = join::fit_args(&probed, &frame, &tmp);
    let ran = run_tool("ffmpeg", args, JOINING).await;
    if let Err(e) = ran {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", out.display())
    })
}

/// Writes down what an export was begun with, beside the file it joins into.
fn write_down(run: &Run) -> std::io::Result<()> {
    let order = &run.order;
    let kept = Kept {
        label: order.label.clone(),
        name: order.name.clone(),
        r18: order.r18,
        stamp: order.stamp.clone(),
        started_unix: order.started_unix,
        parts: (order.parts.iter())
            .map(|part| (part.job.clone(), part.take))
            .collect(),
    };
    if let Some(home) = run.kept.parent() {
        std::fs::create_dir_all(home)?;
    }
    keep_file(&run.kept, &serde_json::to_vec(&kept)?)
}

/// Why the depot did not answer, with what lay behind it, and without the address: it names
/// a label or a picture.
pub(super) fn unanswered(e: reqwest::Error) -> String {
    let e = e.without_url();
    let mut said = vec![format!("the depot did not answer: {e}")];
    let mut cause = std::error::Error::source(&e);
    while let Some(behind) = cause {
        said.push(behind.to_string());
        cause = behind.source();
    }
    said.join(": ")
}

/// What the depot answered to a request it did not carry out.
pub(super) async fn refused(response: reqwest::Response) -> String {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let said = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|body| body["error"].as_str().map(str::to_owned))
        .unwrap_or(body);
    format!("the depot answered HTTP {status}: {said}")
}

impl Desk {
    pub(super) fn exports(&self) -> MutexGuard<'_, Ledger> {
        self.exports
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Whether videos can be joined here: `ffmpeg` and `ffprobe` were found at the start.
    #[must_use]
    pub fn joins(&self) -> bool {
        self.ffmpeg
    }

    /// The last export of a label; `None` when there is no such label.
    #[must_use]
    pub fn exported(&self, label: &str) -> Option<Option<Export>> {
        self.lock().shelf.get(label)?;
        Some(self.exports().last.get(label).cloned())
    }

    /// Puts away the result of a label's last export.
    pub fn forget_export(&self, label: &str) -> Result<(), Unstarted> {
        self.lock().shelf.get(label).ok_or(Unstarted::NoSuchLabel)?;
        let mut exports = self.exports();
        if exports.running.contains_key(label) {
            return Err(Unstarted::Running);
        }
        exports.last.remove(label);
        Ok(())
    }

    /// Breaks off the exports under way that `touched` holds for, because their label or one
    /// of their videos is being changed. Called before the change moves any file, with the
    /// book locked: what was joined so far is removed here and now, since it may belong in a
    /// zone once the change is made. The export itself ends a moment later, as `changed`.
    pub(super) fn stop_exports(&self, touched: impl Fn(&Order) -> bool) {
        for run in self.exports().running.values() {
            if touched(&run.order) {
                for file in [&run.video, &run.list, &run.kept] {
                    let _ = std::fs::remove_file(file);
                }
                run.stop.notify_one();
            }
        }
    }

    /// Forgets what is known of a label's exports: the label is gone.
    pub(super) fn drop_exports(&self, label: &str) {
        self.stop_exports(|order| order.label == label);
        self.exports().last.remove(label);
    }

    /// Begins to join the finished videos of a label and to write the result to the depot.
    /// Answers at once; [`Desk::exported`] tells how it goes on.
    pub fn export(self: &Arc<Self>, label: &str) -> Result<Export, Unstarted> {
        // the book stays locked until the export is noted: a change to the label or its
        // videos either comes before, and is in what is joined, or after, and breaks it off
        let book = self.lock();
        let kept = book.shelf.get(label).ok_or(Unstarted::NoSuchLabel)?;
        let depot = self.config.depot.clone().ok_or(Unstarted::NoDepot)?;
        if !self.ffmpeg {
            return Err(Unstarted::NoFfmpeg);
        }
        let parts: Vec<Part> = join::sequence(&book.jobs, label)
            .into_iter()
            .filter_map(|(job, take)| {
                Some(Part {
                    job: job.id.clone(),
                    take: take.n,
                    file: self.video_of(job, take)?,
                })
            })
            .collect();
        if parts.is_empty() {
            return Err(Unstarted::NoVideos);
        }
        let last = self.exports().stamps.get(&kept.name).cloned();
        let order = Order {
            label: kept.id.clone(),
            name: kept.name.clone(),
            r18: kept.r18,
            parts,
            depot,
            stamp: depot::stamp_after(&stamp(), last.as_deref()),
            started_unix: now(),
        };
        let export = self.begin(self.run_of(order), true);
        drop(book);
        export.ok_or(Unstarted::Running)
    }

    /// The export of `order`, with its files where its label has them.
    fn run_of(&self, order: Order) -> Arc<Run> {
        let home = if order.r18 {
            &self.zone_exports_dir
        } else {
            &self.exports_dir
        };
        let label = &order.label;
        Arc::new(Run {
            video: home.join(format!("{label}.mp4")),
            list: home.join(format!("{label}.txt")),
            kept: home.join(format!("{label}.json")),
            stop: Notify::new(),
            order,
        })
    }

    /// Notes an export as under way and sets it going; `keep`: writes down what it was begun
    /// with first. `None` while the label is being written already.
    fn begin(self: &Arc<Self>, run: Arc<Run>, keep: bool) -> Option<Export> {
        let label = run.order.label.clone();
        let export = Export {
            phase: Step::Joining,
            videos: run.order.parts.len(),
            started_unix: run.order.started_unix,
            page: None,
            failure: None,
        };
        {
            let mut exports = self.exports();
            if exports.running.contains_key(&label) {
                return None;
            }
            if keep && let Err(e) = write_down(&run) {
                warn!(%label, "the export is not kept across a restart: {e}");
            }
            exports.running.insert(label.clone(), run.clone());
            exports.last.insert(label.clone(), export.clone());
            let order = &run.order;
            exports
                .stamps
                .insert(order.name.clone(), order.stamp.clone());
        }
        info!(%label, videos = export.videos, "export started");
        let desk = self.clone();
        tokio::spawn(async move { desk.carry_out(&run).await });
        Some(export)
    }

    /// Begins anew the exports a stopped server left under way, as they were begun: the same
    /// videos in the same order, sent under the same name. One whose label or videos are no
    /// longer what they were, a job using another take among them, is given up.
    pub(super) fn resume_exports(self: &Arc<Self>) {
        for (home, zoned) in [(&self.exports_dir, false), (&self.zone_exports_dir, true)] {
            for entry in std::fs::read_dir(home).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.extension().is_none_or(|ext| ext != "json") {
                    continue;
                }
                let kept = std::fs::read(&path).ok();
                let kept = kept.and_then(|kept| serde_json::from_slice::<Kept>(&kept).ok());
                // in its own place: an export of an R18 label in the zone, and only that
                let order = kept.filter(|kept| kept.r18 == zoned).and_then(|kept| {
                    let book = self.lock();
                    let parts = kept.parts.iter().map(|(job, n)| {
                        let job = book.jobs.iter().find(|known| known.id == *job)?;
                        let take = job.using().filter(|take| take.n == *n)?;
                        Some(Part {
                            job: job.id.clone(),
                            take: take.n,
                            file: self.video_of(job, take)?,
                        })
                    });
                    Some(Order {
                        parts: parts.collect::<Option<Vec<Part>>>()?,
                        depot: self.config.depot.clone()?,
                        label: kept.label,
                        name: kept.name,
                        r18: kept.r18,
                        stamp: kept.stamp,
                        started_unix: kept.started_unix,
                    })
                });
                let order = order.filter(|order| {
                    self.ffmpeg && !order.parts.is_empty() && self.unchanged(order)
                });
                let Some(order) = order else {
                    warn!(file = %path.display(), "an export a stopped server left is given up");
                    let _ = std::fs::remove_file(&path);
                    continue;
                };
                let run = self.run_of(order);
                if run.kept != path {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                info!(label = %run.order.label, "an export a stopped server left begins anew");
                self.begin(run, false);
            }
        }
    }

    /// Runs an export to its end, or to the moment it is broken off, and notes how it ended.
    /// The joined file is removed either way.
    async fn carry_out(&self, run: &Run) {
        let order = &run.order;
        let outcome = tokio::select! {
            biased;
            () = run.stop.notified() => Err(self.broken_off(order).await),
            outcome = self.write_out(run) => outcome,
        };
        for file in [&run.video, &run.list, &run.kept] {
            let _ = tokio::fs::remove_file(file).await;
        }
        match &outcome {
            Ok(_) => info!(label = %order.label, "written to the depot"),
            // as with the jobs: what went wrong under an R18 label is on the page, not in the log
            Err(stopped) if self.quiet(order, stopped.at) => {
                warn!(label = %order.label, at = ?stopped.at, "export failed");
            }
            Err(stopped) => {
                warn!(label = %order.label, at = ?stopped.at, "export failed: {}", stopped.message);
            }
        }
        let mut exports = self.exports();
        exports.running.remove(&order.label);
        if let Some(export) = exports.last.get_mut(&order.label) {
            match outcome {
                Ok(page) => {
                    export.phase = Step::Done;
                    export.page = page;
                }
                Err(stopped) => {
                    export.phase = Step::Failed;
                    export.failure = Some(stopped);
                }
            }
        }
    }

    /// Whether the log leaves out why an export failed: under a label that is R18, was R18
    /// when the export began, or is gone, and whenever something was changed under way.
    fn quiet(&self, order: &Order, at: At) -> bool {
        order.r18
            || at == At::Changed
            || self
                .lock()
                .shelf
                .get(&order.label)
                .is_none_or(|label| label.r18)
    }

    /// What is told of an export that was broken off. While the file was being sent, the
    /// depot may have had all of it already: when the label is R18 by now, the depot's label
    /// is made R18 as well, so that whatever arrived is in the zone there. If the depot does
    /// not do that, this is what went wrong.
    async fn broken_off(&self, order: &Order) -> Stopped {
        let changed = "the label or one of its videos was changed while they were written out";
        let sending = self
            .exports()
            .last
            .get(&order.label)
            .is_some_and(|export| export.phase == Step::Sending);
        if !sending {
            return stopped(At::Changed)(format!("{changed}: nothing was sent"));
        }
        let zoned = !order.r18 && self.lock().shelf.r18(&order.label);
        if !zoned {
            return stopped(At::Changed)(format!("{changed}: the upload was broken off"));
        }
        match self
            .mark(&order.depot, &depot::label_name(&order.name))
            .await
        {
            Ok(_) => stopped(At::Changed)(format!(
                "{changed}: the upload was broken off, and the depot's label was made R18"
            )),
            Err(e) => stopped(At::Label)(format!(
                "the label was made R18 while its videos were sent. The upload was broken off, \
                 but the depot may have taken the file, and its label could not be made R18: \
                 {e}. Make the label R18 in the depot"
            )),
        }
    }

    /// Joins the videos and sends the result. Answers with the page of the item.
    async fn write_out(&self, run: &Run) -> Result<Option<String>, Stopped> {
        let Run {
            order, video, list, ..
        } = run;
        let join = stopped(At::Join);
        {
            // one label's videos are joined at a time: an encoder takes the whole machine
            let _turn = self.joining.lock().await;
            if let Some(home) = video.parent() {
                tokio::fs::create_dir_all(home)
                    .await
                    .map_err(|e| join(e.to_string()))?;
            }
            let mut clips = Vec::new();
            for Part { job, file, .. } in &order.parts {
                let facts = probe(file)
                    .await
                    .map_err(|e| join(format!("the video of job {job}: {e}")))?;
                clips.push((file.clone(), facts));
            }
            let parts: Vec<Facts> = clips.iter().map(|(_, facts)| facts.clone()).collect();
            let args = match join::plan(&parts) {
                Plan::Copy => {
                    let files: Vec<PathBuf> = clips.iter().map(|(file, _)| file.clone()).collect();
                    tokio::fs::write(list, join::list(&files))
                        .await
                        .map_err(|e| join(e.to_string()))?;
                    join::copy_args(list, video)
                }
                Plan::Fit(frame) => join::fit_args(&clips, &frame, video),
            };
            let joined = run_tool("ffmpeg", args, JOINING).await;
            let _ = tokio::fs::remove_file(list).await;
            joined.map_err(&join)?;
        }

        if let Some(export) = self.exports().last.get_mut(&order.label) {
            export.phase = Step::Sending;
        }
        if !self.unchanged(order) {
            return Err(stopped(At::Changed)(
                "the label or one of its videos was changed while they were written out: nothing was sent"
                    .into(),
            ));
        }
        let name = depot::label_name(&order.name);
        let name = if order.r18 {
            self.mark(&order.depot, &name)
                .await
                .map_err(stopped(At::Label))?
        } else {
            name
        };
        self.send(order, &name, video)
            .await
            .map_err(stopped(At::Upload))
    }

    /// Whether the label is what it was when the export began, and every video that was
    /// joined is still under it, the take its job uses. [`Desk::stop_exports`] breaks an
    /// export off when that changes; this is asked once more before anything is sent.
    fn unchanged(&self, order: &Order) -> bool {
        let book = self.lock();
        book.shelf
            .get(&order.label)
            .is_some_and(|label| label.r18 == order.r18 && label.name == order.name)
            && order.parts.iter().all(|part| {
                book.jobs.iter().any(|job| {
                    job.id == part.job
                        && job.label == order.label
                        && job.using().is_some_and(|take| take.n == part.take)
                })
            })
    }

    /// Makes the depot's label R18 and answers with its name as the depot keeps it.
    pub(super) async fn mark(&self, depot: &str, name: &str) -> Result<String, String> {
        let response = self
            .http
            .put(depot::label_url(depot, name)?)
            .json(&json!({"r18": true}))
            .timeout(MARKING)
            .send()
            .await
            .map_err(unanswered)?;
        if !response.status().is_success() {
            return Err(refused(response).await);
        }
        let label: Value = response.json().await.map_err(|e| e.to_string())?;
        match (label["name"].as_str(), label["r18"].as_bool()) {
            (Some(name), Some(true)) => Ok(name.to_owned()),
            _ => Err("the depot did not make the label R18".into()),
        }
    }

    /// Sends the joined video to the depot, under `label` there.
    async fn send(
        &self,
        order: &Order,
        label: &str,
        video: &Path,
    ) -> Result<Option<String>, String> {
        let path = depot::item_path(&depot::file_name(&order.name, &order.stamp), order.r18);
        let url = depot::upload_url(&order.depot, &path, label, order.r18, None)?;
        let file = tokio::fs::File::open(video)
            .await
            .map_err(|e| e.to_string())?;
        let size = file.metadata().await.map_err(|e| e.to_string())?.len();
        let response = self
            .http
            .put(url)
            .header(header::CONTENT_TYPE, "video/mp4")
            .header(header::CONTENT_LENGTH, size)
            .body(file)
            .timeout(SENDING)
            .send()
            .await
            .map_err(|e| format!("the depot did not answer: {e}"))?;
        if !response.status().is_success() {
            return Err(refused(response).await);
        }
        let placed: Value = response.json().await.map_err(|e| e.to_string())?;
        Ok(placed["page"].as_str().map(str::to_owned))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(parts: &Value) -> Value {
        json!({
            "label": "study", "name": "解説", "r18": false, "stamp": "20261126-101500",
            "started_unix": 1_795_000_000_u64, "parts": parts,
        })
    }

    fn parts(parts: &[(&str, u32)]) -> Vec<(String, u32)> {
        parts
            .iter()
            .map(|(job, take)| ((*job).to_owned(), *take))
            .collect()
    }

    #[test]
    fn what_an_export_was_begun_with_is_written_as_its_jobs_and_their_takes_in_order() {
        let read: Kept =
            serde_json::from_value(kept(&json!([["a", 1], ["b", 3]]))).expect("readable");
        assert_eq!(read.parts, parts(&[("a", 1), ("b", 3)]));
        let written = serde_json::to_value(&read).expect("JSON");
        assert_eq!(written, kept(&json!([["a", 1], ["b", 3]])));
    }

    #[test]
    fn an_export_an_earlier_version_kept_is_read_as_the_first_takes_of_its_jobs() {
        let before = kept(&json!(["a", "b"]));
        let read: Kept = serde_json::from_value(before).expect("readable");
        assert_eq!(read.parts, parts(&[("a", 1), ("b", 1)]));
        let earlier = kept(&json!([["a", true], ["b", false], ["c", true]]));
        let read: Kept = serde_json::from_value(earlier).expect("readable");
        assert_eq!(
            read.parts,
            parts(&[("a", 1), ("b", 1), ("c", 1)]),
            "the pauses are let go of"
        );
        let written = serde_json::to_value(&read).expect("JSON");
        assert_eq!(written["parts"], json!([["a", 1], ["b", 1], ["c", 1]]));
    }
}
