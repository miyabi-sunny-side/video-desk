//! Joining the finished videos of a label into one MP4 for direct browser download.
//!
//! [`join::sequence`] chooses which videos and in which order, and [`join::plan`] builds the
//! `ffmpeg` invocation. Finished exports are kept under `<state_dir>/exports/{label}.mp4` until
//! dismissed, replaced by a new export, invalidated by label/video edits, or cleaned up on restart.
use super::{Desk, now, stamp};
use crate::join::{self, Facts, Plan};
use serde::Serialize;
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

/// Directory under `state_dir` where joined MP4 files are written for download.
pub(super) const DIR: &str = "exports";
/// How long `ffprobe` may take to look at one video.
const PROBING: Duration = Duration::from_secs(30);
/// How long `ffmpeg` may take to join the videos of a label.
const JOINING: Duration = Duration::from_mins(30);
/// The most characters of a reason that are kept.
const REASON: usize = 400;

/// Where an export stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// `ffmpeg` is joining the videos.
    Joining,
    Done,
    Failed,
}

/// Where an export stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum At {
    /// Reading the videos or joining them.
    Join,
    /// The label, or a video that was joined, was changed in the meantime.
    Changed,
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
    /// Download path once `phase == Step::Done` (`/api/labels/{id}/export/video`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download: Option<String>,
    /// Suggested download filename once `phase == Step::Done`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    pub failure: Option<Stopped>,
}

/// Why an export did not begin, or its result was not put away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unstarted {
    NoSuchLabel,
    /// `ffmpeg` and `ffprobe` were not found when the desk started.
    NoFfmpeg,
    /// No video under the label is finished.
    NoVideos,
    /// The label's videos are being joined already.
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
    /// The videos that are joined, in order, as the jobs were when the export began.
    parts: Vec<Part>,
    /// The moment the file is named after: when the export began.
    stamp: String,
    started_unix: u64,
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
    /// Final MP4 served by `GET /api/labels/{id}/export/video`.
    video: PathBuf,
    /// Temporary MP4 path written while `ffmpeg` runs.
    part_video: PathBuf,
    /// Concat list file read by `ffmpeg` when copying streams.
    list: PathBuf,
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

/// Builds a safe, portable MP4 download filename from a label name and timestamp.
#[must_use]
pub fn download_filename(label_name: &str, stamp: &str) -> String {
    let cleaned: String = label_name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    let stem = if trimmed.is_empty() {
        "video-desk"
    } else {
        trimmed
    };
    format!("{stem}-{stamp}.mp4")
}

/// Ensures consecutive exports of the same label within one second get distinct stamps.
#[must_use]
pub fn stamp_after(current: &str, previous: Option<&str>) -> String {
    let Some(prev) = previous else {
        return current.to_owned();
    };
    if prev == current {
        return format!("{current}-2");
    }
    if let Some(suffix) = prev.strip_prefix(current).and_then(|s| s.strip_prefix('-'))
        && let Ok(n) = suffix.parse::<u32>()
    {
        return format!("{current}-{}", n + 1);
    }
    current.to_owned()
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

/// Removes files left in `exports/` by a previous run.
pub(super) fn clear(state: &Path) {
    let dir = state.join(DIR);
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(entry.path());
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

/// Probes the duration in seconds of an audio file using `ffprobe`.
pub(crate) async fn probe_audio_duration(file: &Path) -> Result<f64, String> {
    let mut args: Vec<OsString> = join::AUDIO_PROBE.iter().map(OsString::from).collect();
    args.push(file.into());
    let told = run_tool("ffprobe", args, PROBING).await?;
    join::audio_duration(&serde_json::from_slice(&told).map_err(|e| e.to_string())?)
}

/// Slices a speech track segment into a 32 kHz stereo PCM WAV for one chained clip.
pub(crate) async fn slice_speech_audio(
    src: &Path,
    src_start: f64,
    duration: f64,
    pad_lead: f64,
    out: &Path,
) -> Result<(), String> {
    let mut tmp_name = out.file_name().unwrap_or_default().to_owned();
    tmp_name.push(".part");
    let tmp = out.with_file_name(tmp_name);
    let args = join::speech_slice_args(src, src_start, duration, pad_lead, &tmp);
    let ran = run_tool("ffmpeg", args, Duration::from_mins(2)).await;
    if let Err(e) = ran {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", out.display())
    })
}

/// Replaces the locked speech window of `video` with the lossless original speech audio while
/// copying the video stream without re-encoding.
pub(crate) async fn mux_speech(
    video: &Path,
    speech: join::SpeechMux<'_>,
    out: &Path,
) -> Result<(), String> {
    let facts = probe(video)
        .await
        .map_err(|e| format!("{}: {e}", video.display()))?;
    let mut tmp_name = out.file_name().unwrap_or_default().to_owned();
    tmp_name.push(".part");
    let tmp = out.with_file_name(tmp_name);
    let args = join::speech_mux_args(video, facts.seconds, facts.sound.is_some(), speech, &tmp);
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

/// Concatenates 1 or more clips into `out`, optionally trimming the video track to exact
/// `target_frames` and/or muxing `bgm` cleanly in one single `ffmpeg` pass.
pub(crate) async fn concat_chain_with(
    clips: &[PathBuf],
    target_frames: Option<u32>,
    bgm: Option<join::BgmSpec<'_>>,
    out: &Path,
) -> Result<(), String> {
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
    let args = join::chain_finalize_args(&probed, &frame, target_frames, bgm, &tmp);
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

/// Slices `[start_frame .. start_frame + frame_count)` at 24 fps from a `ControlNet` motion video
/// into `out`, cloning the final frame if the lookahead window extends past the source end.
pub(crate) async fn slice_control_video(
    src: &Path,
    start_frame: u32,
    frame_count: u32,
    out: &Path,
) -> Result<(), String> {
    let mut tmp_name = out.file_name().unwrap_or_default().to_owned();
    tmp_name.push(".part");
    let tmp = out.with_file_name(tmp_name);
    let args = join::control_slice_args(src, start_frame, frame_count, &tmp);
    let ran = run_tool("ffmpeg", args, Duration::from_mins(2)).await;
    if let Err(e) = ran {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", out.display())
    })
}

/// Normalizes `src` to a 24 fps H.264 MP4 capped at `max_frames` frames, preserving its audio
/// track when `keep_audio` is true.
pub(crate) async fn normalize_ref_video(
    src: &Path,
    max_frames: u32,
    keep_audio: bool,
    out: &Path,
) -> Result<(), String> {
    let mut tmp_name = out.file_name().unwrap_or_default().to_owned();
    tmp_name.push(".part");
    let tmp = out.with_file_name(tmp_name);
    let args = join::normalize_ref_video_args(src, max_frames, keep_audio, &tmp);
    let ran = run_tool("ffmpeg", args, Duration::from_mins(2)).await;
    if let Err(e) = ran {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", out.display())
    })
}

/// Generates a first-frame JPEG thumbnail for a video file.
pub(crate) async fn make_video_thumb(src: &Path, out: &Path) -> Result<(), String> {
    let mut tmp_name = out.file_name().unwrap_or_default().to_owned();
    tmp_name.push(".part");
    let tmp = out.with_file_name(tmp_name);
    let args = join::video_thumb_args(src, &tmp);
    let ran = run_tool("ffmpeg", args, PROBING).await;
    if let Err(e) = ran {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", out.display())
    })
}

/// Splices a rippled window clip (`rippled`, frames `[start_frame .. start_frame + length)`) back
/// into the full original video `source`, keeping the full original soundtrack.
pub(crate) async fn splice_ripple_window(
    source: &Path,
    rippled: &Path,
    start_frame: u32,
    length: u32,
    total_frames: u32,
    out: &Path,
) -> Result<(), String> {
    let has_audio = probe(source).await.ok().is_some_and(|f| f.sound.is_some());
    let mut tmp_name = out.file_name().unwrap_or_default().to_owned();
    tmp_name.push(".part");
    let tmp = out.with_file_name(tmp_name);
    let args = join::ripple_splice_args(
        source,
        rippled,
        start_frame,
        length,
        total_frames,
        has_audio,
        &tmp,
    );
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

const MAX_REMOTE_MEDIA_BYTES: usize = 256 * 1024 * 1024;
const REMOTE_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";

/// Downloads an HTTP(S) media file (e.g. a depot `ControlNet` MP4) with size limit.
pub(crate) async fn fetch_remote_bytes(
    http: &reqwest::Client,
    url: &str,
) -> Result<(Vec<u8>, Option<String>), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        || trimmed.chars().any(char::is_control)
    {
        return Err(format!("invalid URL: {trimmed:?}"));
    }
    let resp = http
        .get(trimmed)
        .header(reqwest::header::USER_AGENT, REMOTE_UA)
        .timeout(Duration::from_mins(2))
        .send()
        .await
        .map_err(|e| format!("failed to fetch {trimmed}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GET {trimmed} returned {}", resp.status()));
    }
    if let Some(len) = resp.content_length()
        && usize::try_from(len).unwrap_or(usize::MAX) > MAX_REMOTE_MEDIA_BYTES
    {
        return Err("remote media exceeds 256 MB limit".into());
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("failed to read {trimmed}: {e}"))?;
    if bytes.is_empty() {
        return Err("remote media is empty".into());
    }
    if bytes.len() > MAX_REMOTE_MEDIA_BYTES {
        return Err("remote media exceeds 256 MB limit".into());
    }
    let name = decode_url_filename(trimmed);
    Ok((bytes.to_vec(), name))
}

/// Percent-decodes the trailing filename segment of an HTTP(S) URL for display naming.
pub(crate) fn decode_url_filename(url: &str) -> Option<String> {
    let base = url.split(['?', '#']).next().unwrap_or(url);
    let raw = base.rsplit('/').next().filter(|s| !s.is_empty())?;
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(String::from_utf8(out).unwrap_or_else(|_| raw.to_owned()))
}

/// Validates an HTTP(S) picture URL and upgrades depot viewer/thumbnail URLs
/// (`/view/<source>/<path>`, `/thumbs/<source>/<path>`) to their full-resolution
/// `/files/<source>/<path>` original, returning `(primary, fallback)`.
pub(crate) fn resolve_picture_url(url: &str) -> Result<(String, Option<String>), String> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .ok_or_else(|| format!("invalid image URL: {trimmed:?}"))?;
    if trimmed.chars().any(char::is_control) {
        return Err(format!("invalid image URL: {trimmed:?}"));
    }
    let scheme_len = trimmed.len() - rest.len();
    let Some(slash) = rest.find('/') else {
        return Ok((trimmed.to_owned(), None));
    };
    let origin = &trimmed[..scheme_len + slash];
    let path_and_more = &rest[slash..];
    let path = path_and_more
        .split(['?', '#'])
        .next()
        .unwrap_or(path_and_more);
    for prefix in ["/view/", "/thumbs/"] {
        if let Some(tail) = path.strip_prefix(prefix)
            && let Some((source, file)) = tail.split_once('/')
            && !source.is_empty()
            && !file.is_empty()
        {
            let upgraded = format!("{origin}/files/{tail}");
            return Ok((upgraded, Some(trimmed.to_owned())));
        }
    }
    if let Some(tail) = path.strip_prefix("/files/")
        && !tail.is_empty()
        && path_and_more.contains("download=")
    {
        return Ok((format!("{origin}/files/{tail}"), None));
    }
    Ok((trimmed.to_owned(), None))
}

fn looks_like_direct_audio_url(url: &str) -> bool {
    let base = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    [".m4a", ".mp3", ".wav", ".ogg", ".flac", ".aac", ".opus"]
        .iter()
        .any(|ext| base.ends_with(ext))
}

/// Fetches a BGM track from an HTTP(S) URL: downloads direct audio files over HTTP, or extracts
/// audio via `yt-dlp` (falling back to `uvx yt-dlp`) for YouTube/web media URLs.
pub(crate) async fn fetch_bgm_url(
    http: &reqwest::Client,
    url: &str,
    dest_dir: &Path,
) -> Result<(String, Option<String>), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        || trimmed.chars().any(char::is_control)
    {
        return Err(format!("invalid BGM URL: {trimmed:?}"));
    }
    if looks_like_direct_audio_url(trimmed) {
        let (bytes, name) = fetch_remote_bytes(http, trimmed).await?;
        let ext = name
            .as_deref()
            .and_then(|n| n.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()))
            .filter(|e| {
                matches!(
                    e.as_str(),
                    "m4a" | "mp3" | "wav" | "ogg" | "flac" | "aac" | "opus"
                )
            })
            .unwrap_or_else(|| "m4a".to_owned());
        let file = format!("bgm.{ext}");
        let dest = dest_dir.join(&file);
        super::keep_file(&dest, &bytes).map_err(|e| format!("{}: {e}", dest.display()))?;
        return Ok((file, name));
    }

    let out_tmpl = dest_dir.join("bgm_dl.%(ext)s");
    let final_path = dest_dir.join("bgm.m4a");
    let dl_path = dest_dir.join("bgm_dl.m4a");
    let _ = std::fs::remove_file(&dl_path);

    let has_ytdlp = std::process::Command::new("yt-dlp")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let (program, mut args): (&str, Vec<OsString>) = if has_ytdlp {
        ("yt-dlp", Vec::new())
    } else {
        ("uvx", vec![OsString::from("yt-dlp")])
    };
    args.extend([
        OsString::from("--js-runtimes"),
        OsString::from("node"),
        OsString::from("--remote-components"),
        OsString::from("ejs:github"),
        OsString::from("--no-playlist"),
        OsString::from("-f"),
        OsString::from("bestaudio/best"),
        OsString::from("-x"),
        OsString::from("--audio-format"),
        OsString::from("m4a"),
        OsString::from("--audio-quality"),
        OsString::from("0"),
        OsString::from("-o"),
        out_tmpl.into_os_string(),
        OsString::from("--"),
        OsString::from(trimmed),
    ]);
    run_tool(program, args, Duration::from_mins(2))
        .await
        .map_err(|e| format!("BGM download failed: {e}"))?;
    if !dl_path.is_file() {
        return Err("BGM download did not produce bgm_dl.m4a".into());
    }
    std::fs::rename(&dl_path, &final_path).map_err(|e| format!("{}: {e}", final_path.display()))?;
    Ok(("bgm.m4a".to_owned(), Some(trimmed.to_owned())))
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

    /// Path and suggested download filename of a finished label export MP4.
    #[must_use]
    pub fn export_video(&self, label: &str) -> Option<(PathBuf, String)> {
        self.lock().shelf.get(label)?;
        let exports = self.exports();
        let export = exports.last.get(label)?;
        if export.phase != Step::Done {
            return None;
        }
        let filename = export.filename.clone()?;
        let path = self.exports_dir.join(format!("{label}.mp4"));
        path.is_file().then_some((path, filename))
    }

    /// Puts away the result and file of a label's last export.
    pub fn forget_export(&self, label: &str) -> Result<(), Unstarted> {
        self.lock().shelf.get(label).ok_or(Unstarted::NoSuchLabel)?;
        let mut exports = self.exports();
        if exports.running.contains_key(label) {
            return Err(Unstarted::Running);
        }
        exports.last.remove(label);
        let _ = std::fs::remove_file(self.exports_dir.join(format!("{label}.mp4")));
        Ok(())
    }

    /// Breaks off the exports under way that `touched` holds for, because their label or one
    /// of their videos is being changed.
    pub(super) fn stop_exports(&self, touched: impl Fn(&Order) -> bool) {
        for run in self.exports().running.values() {
            if touched(&run.order) {
                for file in [&run.part_video, &run.video, &run.list] {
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
        let _ = std::fs::remove_file(self.exports_dir.join(format!("{label}.mp4")));
    }

    /// Begins to join the finished videos of a label into one MP4 for download.
    /// Answers at once; [`Desk::exported`] tells how it goes on.
    pub fn export(self: &Arc<Self>, label: &str) -> Result<Export, Unstarted> {
        let book = self.lock();
        let kept = book.shelf.get(label).ok_or(Unstarted::NoSuchLabel)?;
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
            parts,
            stamp: stamp_after(&stamp(), last.as_deref()),
            started_unix: now(),
        };
        let export = self.begin(self.run_of(order));
        drop(book);
        export.ok_or(Unstarted::Running)
    }

    fn run_of(&self, order: Order) -> Arc<Run> {
        let label = &order.label;
        Arc::new(Run {
            video: self.exports_dir.join(format!("{label}.mp4")),
            part_video: self.exports_dir.join(format!("{label}.mp4.part")),
            list: self.exports_dir.join(format!("{label}.txt")),
            stop: Notify::new(),
            order,
        })
    }

    fn begin(self: &Arc<Self>, run: Arc<Run>) -> Option<Export> {
        let label = run.order.label.clone();
        let export = Export {
            phase: Step::Joining,
            videos: run.order.parts.len(),
            started_unix: run.order.started_unix,
            download: None,
            filename: None,
            failure: None,
        };
        {
            let mut exports = self.exports();
            if exports.running.contains_key(&label) {
                return None;
            }
            let _ = std::fs::remove_file(&run.video);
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

    async fn carry_out(&self, run: &Run) {
        let order = &run.order;
        let outcome = tokio::select! {
            biased;
            () = run.stop.notified() => Err(stopped(At::Changed)(
                "the label or one of its videos was changed while they were joined".into(),
            )),
            outcome = self.write_out(run) => outcome,
        };
        let _ = tokio::fs::remove_file(&run.list).await;
        let _ = tokio::fs::remove_file(&run.part_video).await;
        if outcome.is_err() {
            let _ = tokio::fs::remove_file(&run.video).await;
        }
        match &outcome {
            Ok((download, filename)) => {
                info!(label = %order.label, %download, %filename, "export ready for download");
            }
            Err(stopped) => {
                warn!(label = %order.label, at = ?stopped.at, "export failed");
            }
        }
        let mut exports = self.exports();
        exports.running.remove(&order.label);
        if let Some(export) = exports.last.get_mut(&order.label) {
            match outcome {
                Ok((download, filename)) => {
                    export.phase = Step::Done;
                    export.download = Some(download);
                    export.filename = Some(filename);
                }
                Err(stopped) => {
                    export.phase = Step::Failed;
                    export.failure = Some(stopped);
                }
            }
        }
    }

    /// Joins the videos into `run.video` and answers with `(download_url, filename)`.
    async fn write_out(&self, run: &Run) -> Result<(String, String), Stopped> {
        let Run {
            order,
            video,
            part_video,
            list,
            ..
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
                    join::copy_args(list, part_video)
                }
                Plan::Fit(frame) => join::fit_args(&clips, &frame, part_video),
            };
            let joined = run_tool("ffmpeg", args, JOINING).await;
            let _ = tokio::fs::remove_file(list).await;
            joined.map_err(&join)?;
        }

        if !self.unchanged(order) {
            return Err(stopped(At::Changed)(
                "the label or one of its videos was changed while they were joined".into(),
            ));
        }
        tokio::fs::rename(part_video, video)
            .await
            .map_err(|e| join(e.to_string()))?;
        let download = format!("/api/labels/{}/export/video", order.label);
        let filename = download_filename(&order.name, &order.stamp);
        Ok((download, filename))
    }

    fn unchanged(&self, order: &Order) -> bool {
        let book = self.lock();
        book.shelf
            .get(&order.label)
            .is_some_and(|label| label.name == order.name)
            && order.parts.iter().all(|part| {
                book.jobs.iter().any(|job| {
                    job.id == part.job
                        && job.label == order.label
                        && job.using().is_some_and(|take| take.n == part.take)
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_filename_sanitizes_label_names() {
        assert_eq!(
            download_filename("モカダンス", "20261130-050000"),
            "モカダンス-20261130-050000.mp4"
        );
        assert_eq!(
            download_filename("a/b:c*?", "20261130-050000"),
            "a_b_c__-20261130-050000.mp4"
        );
        assert_eq!(
            download_filename("...", "20261130-050000"),
            "video-desk-20261130-050000.mp4"
        );
    }

    #[test]
    fn stamp_after_deduplicates_within_same_second() {
        assert_eq!(stamp_after("20261130-050000", None), "20261130-050000");
        assert_eq!(
            stamp_after("20261130-050000", Some("20261130-050000")),
            "20261130-050000-2"
        );
        assert_eq!(
            stamp_after("20261130-050000", Some("20261130-050000-2")),
            "20261130-050000-3"
        );
        assert_eq!(
            stamp_after("20261130-050001", Some("20261130-050000-3")),
            "20261130-050001"
        );
    }

    #[test]
    fn resolve_picture_url_upgrades_depot_view_and_thumb_urls_to_files() {
        assert_eq!(
            resolve_picture_url("http://agent-hub:5015/view/comfyui/moca.png").unwrap(),
            (
                "http://agent-hub:5015/files/comfyui/moca.png".into(),
                Some("http://agent-hub:5015/view/comfyui/moca.png".into()),
            )
        );
        assert_eq!(
            resolve_picture_url("http://agent-hub:5015/thumbs/comfyui/sub/a%201.png?v=123-456")
                .unwrap(),
            (
                "http://agent-hub:5015/files/comfyui/sub/a%201.png".into(),
                Some("http://agent-hub:5015/thumbs/comfyui/sub/a%201.png?v=123-456".into()),
            )
        );
        assert_eq!(
            resolve_picture_url("http://agent-hub:5015/files/comfyui/moca.png?download=1").unwrap(),
            ("http://agent-hub:5015/files/comfyui/moca.png".into(), None)
        );
        assert_eq!(
            resolve_picture_url("https://example.com/pic.webp?w=800").unwrap(),
            ("https://example.com/pic.webp?w=800".into(), None)
        );
        assert!(resolve_picture_url("file:///etc/passwd").is_err());
        assert!(resolve_picture_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn decode_url_filename_decodes_utf8_percent_escapes() {
        assert_eq!(
            decode_url_filename(
                "http://agent-hub:5015/files/comfyui/%E3%83%A2%E3%82%AB%201.png?download=1"
            ),
            Some("モカ 1.png".into())
        );
        assert_eq!(
            decode_url_filename("https://example.com/plain.jpg"),
            Some("plain.jpg".into())
        );
    }
}
