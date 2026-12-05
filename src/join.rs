//! Joining the videos of a label into one: which videos, in which order, and what `ffmpeg` is
//! asked to do with them.
//!
//! [`sequence`] is the one place that decides which videos are joined and in which order;
//! the order itself is the label's, kept by [`order`].
//! [`plan`] is the one place that decides how: [`copy_args`] when they all have one form,
//! [`fit_args`] when they differ. Either way each video follows the one before it at once.
//! Nothing here touches a file or starts a process.
use crate::{
    job::{Job, Kind, Take},
    order,
};
use serde_json::Value;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

/// The picture track of a video, as `ffprobe` tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frames {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub pix_fmt: String,
    /// Frames per second, as a fraction such as `24/1`.
    pub rate: String,
    pub time_base: String,
    /// A hash of what the decoder is set up with. Two tracks can be copied one after the
    /// other only when it is the same.
    pub setup: String,
}

/// The sound track of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    pub codec: String,
    pub sample_rate: u32,
    /// The channel layout, such as `mono` or `stereo`.
    pub layout: String,
    pub setup: String,
}

/// What `ffprobe` tells of one video.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub frames: Frames,
    pub sound: Option<Sound>,
    pub seconds: f64,
    /// Exact frame count reported by `ffprobe` (`nb_frames`), when present in the container.
    pub frame_count: Option<u32>,
    /// The kinds of all its tracks, in their order: `video`, `audio`, and whatever else.
    pub tracks: Vec<String>,
}

impl Facts {
    /// Total picture frames in the video, preferring `nb_frames` and falling back to
    /// `seconds * r_frame_rate`.
    #[must_use]
    pub fn frame_count(&self) -> u32 {
        if let Some(count) = self.frame_count {
            return count;
        }
        let fps = self
            .frames
            .rate
            .split_once('/')
            .and_then(|(num, den)| {
                let num: f64 = num.parse().ok()?;
                let den: f64 = den.parse().ok()?;
                (num > 0.0 && den > 0.0).then_some(num / den)
            })
            .unwrap_or(24.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let estimated = (self.seconds * fps).round().max(1.0) as u32;
        estimated
    }

    /// Area of one frame, in megapixels (`width * height / 1_000_000`).
    #[must_use]
    pub fn megapixels(&self) -> f64 {
        (f64::from(self.frames.width) * f64::from(self.frames.height)) / 1_000_000.0
    }
}

/// What `ffprobe` is asked for one video; the file's name follows.
pub const PROBE: [&str; 8] = [
    "-v",
    "error",
    "-show_data_hash",
    "md5",
    "-show_entries",
    "stream=codec_type,codec_name,width,height,nb_frames,pix_fmt,r_frame_rate,time_base,sample_rate,channels,channel_layout,extradata_hash:format=duration",
    "-of",
    "json",
];

/// The videos of `label` that are joined, in the order they are joined: of each video job,
/// the take in use ([`Job::using`]). When Storyboard cuts (video jobs bridging adjacent
/// keyframe stills via [`Job::between`]) or confirmed milestone videos exist under `label`,
/// only those Storyboard cuts are joined — bridging cuts first in keyframe order, followed by
/// any standalone milestone videos in label order. Otherwise all finished videos under `label`
/// are joined in label order ([`order::arranged`]).
#[must_use]
pub fn sequence<'a>(jobs: &'a [Job], label: &str) -> Vec<(&'a Job, &'a Take)> {
    let arranged = order::arranged(jobs, label);
    let keyframes: Vec<&str> = arranged
        .iter()
        .filter(|job| job.kind == Kind::Still && job.milestone)
        .map(|job| job.id.as_str())
        .collect();
    let videos: Vec<(&'a Job, &'a Take)> = arranged
        .into_iter()
        .filter(|job| job.kind == Kind::Video && !job.archived)
        .filter_map(|job| Some((job, job.using()?)))
        .collect();

    let mut storyboard: Vec<(&'a Job, &'a Take)> = Vec::new();
    let mut picked = std::collections::HashSet::new();
    for pair in keyframes.windows(2) {
        let matching: Vec<(&'a Job, &'a Take)> = videos
            .iter()
            .copied()
            .filter(|(job, _)| {
                job.between
                    .as_ref()
                    .is_some_and(|[a, b]| a == pair[0] && b == pair[1])
            })
            .collect();
        // Prefer a confirmed (milestone) cut for this pair, otherwise the newest finished cut.
        let chosen = matching
            .iter()
            .rev()
            .find(|(job, _)| job.milestone)
            .or_else(|| matching.last())
            .copied();
        if let Some((job, take)) = chosen
            && picked.insert(job.id.as_str())
        {
            storyboard.push((job, take));
        }
    }
    for (job, take) in &videos {
        if job.milestone && picked.insert(job.id.as_str()) {
            storyboard.push((*job, *take));
        }
    }
    if storyboard.is_empty() {
        videos
    } else {
        storyboard
    }
}

/// Reads the answer of `ffprobe` to [`PROBE`].
pub fn facts(probe: &Value) -> Result<Facts, String> {
    let streams = probe["streams"].as_array().map_or(&[][..], Vec::as_slice);
    let of = |kind: &str| streams.iter().find(|stream| stream["codec_type"] == kind);
    let text = |stream: &Value, key: &str| stream[key].as_str().unwrap_or_default().to_owned();
    let size = |stream: &Value, key: &str| {
        stream[key]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
    };
    let video = of("video").ok_or("it has no picture track")?;
    let (Some(width), Some(height)) = (size(video, "width"), size(video, "height")) else {
        return Err("its picture track tells no size".into());
    };
    let frames = Frames {
        codec: text(video, "codec_name"),
        width,
        height,
        pix_fmt: text(video, "pix_fmt"),
        rate: text(video, "r_frame_rate"),
        time_base: text(video, "time_base"),
        setup: text(video, "extradata_hash"),
    };
    if !is_rate(&frames.rate) {
        return Err(format!(
            "its frame rate {:?} is not understood",
            frames.rate
        ));
    }
    let sound = of("audio").map(|audio| {
        let channels = audio["channels"].as_u64().unwrap_or(0);
        Sound {
            codec: text(audio, "codec_name"),
            sample_rate: audio["sample_rate"]
                .as_str()
                .and_then(|rate| rate.parse().ok())
                .unwrap_or(0),
            layout: match audio["channel_layout"].as_str() {
                Some(layout) if is_word(layout) => layout.to_owned(),
                _ if channels == 1 => "mono".to_owned(),
                _ => "stereo".to_owned(),
            },
            setup: text(audio, "extradata_hash"),
        }
    });
    if sound.as_ref().is_some_and(|sound| sound.sample_rate == 0) {
        return Err("its sound track tells no sample rate".into());
    }
    let seconds = probe["format"]["duration"]
        .as_str()
        .and_then(|seconds| seconds.parse::<f64>().ok())
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .ok_or("it tells no length")?;
    let frame_count = video["nb_frames"]
        .as_str()
        .and_then(|n| n.parse::<u32>().ok())
        .or_else(|| {
            video["nb_frames"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
        })
        .filter(|n| *n > 0);
    Ok(Facts {
        frames,
        sound,
        seconds,
        frame_count,
        tracks: streams
            .iter()
            .map(|stream| text(stream, "codec_type"))
            .collect(),
    })
}

/// Whether `text` is a frame rate as `ffprobe` writes it: two numbers, neither of them zero.
fn is_rate(text: &str) -> bool {
    text.split_once('/').is_some_and(|(frames, seconds)| {
        [frames, seconds]
            .iter()
            .all(|n| n.parse::<u32>().is_ok_and(|n| n > 0))
    })
}

/// Whether `text` can stand in a filter graph as it is.
fn is_word(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'(' | b')'))
}

/// The form the joined video has when its parts are fitted into one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rate: String,
    /// The sample rate and the channel layout; `None` when no part has sound.
    pub sound: Option<(u32, String)>,
}

/// How videos become one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// They all have one form: their tracks are copied one after the other, as they are.
    Copy,
    /// They differ: each one is fitted into the frame and all of it is encoded anew.
    Fit(Frame),
}

/// Decides how `clips` are joined: copied as they are when they all have one form, fitted
/// and encoded anew otherwise. The frame is the first video's; the sound is that of the
/// first video that has any.
#[must_use]
pub fn plan(clips: &[Facts]) -> Plan {
    let Some(first) = clips.first() else {
        return Plan::Copy;
    };
    // the copy takes the tracks by their place: a picture track, then at most a sound track
    let plain = matches!(
        first
            .tracks
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice(),
        ["video"] | ["video", "audio"]
    );
    let copies = plain
        && first.frames.codec == "h264"
        && first
            .sound
            .as_ref()
            .is_none_or(|sound| sound.codec == "aac")
        && clips.iter().all(|clip| {
            clip.frames == first.frames && clip.sound == first.sound && clip.tracks == first.tracks
        });
    if copies {
        return Plan::Copy;
    }
    Plan::Fit(fit_frame(clips).expect("non-empty clips"))
}

/// The common output frame format derived from the first clip's video dimensions/rate and the
/// first available audio stream's sample rate and channel layout.
#[must_use]
pub fn fit_frame(clips: &[Facts]) -> Option<Frame> {
    let first = clips.first()?;
    // the encoder takes even sizes only
    let even = |n: u32| (n - n % 2).max(2);
    Some(Frame {
        width: even(first.frames.width),
        height: even(first.frames.height),
        rate: first.frames.rate.clone(),
        sound: clips
            .iter()
            .find_map(|clip| clip.sound.as_ref())
            .map(|sound| (sound.sample_rate, sound.layout.clone())),
    })
}

/// The list `ffmpeg`'s concat reader takes: the files, in order.
#[must_use]
pub fn list(files: &[PathBuf]) -> String {
    let mut list = String::from("ffconcat version 1.0\n");
    for file in files {
        let name = file.to_string_lossy().replace('\'', "'\\''");
        list.push_str("file '");
        list.push_str(&name);
        list.push_str("'\n");
    }
    list
}

fn words(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// What `ffmpeg` is told to join the files named in `list` (see [`list`]) into `out` without
/// encoding them again.
#[must_use]
pub fn copy_args(list: &Path, out: &Path) -> Vec<OsString> {
    let mut args = words(&[
        "-nostdin", "-v", "error", "-y", "-f", "concat", "-safe", "0", "-i",
    ]);
    args.push(list.into());
    args.extend(words(&[
        "-c",
        "copy",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
    ]));
    args.push(out.into());
    args
}

/// The filter graph that fits every clip into `frame` and puts them one after the other.
/// The picture is scaled to fit and the rest of the frame is filled with black; the sound is
/// brought to one form, and a clip without sound gets silence of its own length.
///
/// A clip of another frame rate is brought to the frame's with each picture in the frame it
/// begins in, and the last one kept to the end: the frame of a later picture takes the place
/// of an earlier one's, so the clip ends on its own last picture whatever the two rates.
#[must_use]
pub fn graph(clips: &[Facts], frame: &Frame) -> String {
    let Frame {
        width,
        height,
        rate,
        sound,
    } = frame;
    let mut chains = Vec::new();
    let mut joined = Vec::new();
    for (n, facts) in clips.iter().enumerate() {
        chains.push(format!(
            "[{n}:v:0]scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={rate}:round=down:eof_action=pass,format=yuv420p[v{n}]"
        ));
        joined.push(format!("[v{n}]"));
        let Some((sample_rate, layout)) = sound else {
            continue;
        };
        chains.push(if facts.sound.is_some() {
            format!(
                "[{n}:a:0]aresample={sample_rate},aformat=sample_fmts=fltp:channel_layouts={layout}[a{n}]"
            )
        } else {
            let seconds = facts.seconds;
            format!("anullsrc=r={sample_rate}:cl={layout},atrim=duration={seconds:.6}[a{n}]")
        });
        joined.push(format!("[a{n}]"));
    }
    let (tracks, out) = if sound.is_some() {
        (1, "[v][a]")
    } else {
        (0, "[v]")
    };
    chains.push(format!(
        "{}concat=n={}:v=1:a={tracks}{out}",
        joined.concat(),
        clips.len()
    ));
    chains.join(";")
}

/// What `ffmpeg` is told to fit `clips` into `frame` and join them into `out`.
#[must_use]
pub fn fit_args(clips: &[(PathBuf, Facts)], frame: &Frame, out: &Path) -> Vec<OsString> {
    let mut args = words(&["-nostdin", "-v", "error", "-y"]);
    for (file, _) in clips {
        args.push("-i".into());
        args.push(file.into());
    }
    let clips: Vec<Facts> = clips.iter().map(|(_, facts)| facts.clone()).collect();
    args.push("-filter_complex".into());
    args.push(graph(&clips, frame).into());
    args.extend(words(&[
        "-map", "[v]", "-c:v", "libx264", "-preset", "medium", "-crf", "18",
    ]));
    if frame.sound.is_some() {
        args.extend(words(&["-map", "[a]", "-c:a", "aac", "-b:a", "192k"]));
    }
    args.extend(words(&["-movflags", "+faststart", "-f", "mp4"]));
    args.push(out.into());
    args
}

/// What `ffprobe` is asked for one audio file; the file's name follows.
pub const AUDIO_PROBE: [&str; 6] = [
    "-v",
    "error",
    "-show_entries",
    "stream=codec_type,duration:format=duration",
    "-of",
    "json",
];

/// Parses the duration in seconds of an audio file from `ffprobe` (`AUDIO_PROBE`).
pub fn audio_duration(probe: &Value) -> Result<f64, String> {
    let streams = probe["streams"].as_array().map_or(&[][..], Vec::as_slice);
    let audio = streams
        .iter()
        .find(|s| s["codec_type"] == "audio")
        .ok_or("it has no audio track")?;
    let parse_dur = |v: &Value| {
        v.as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|d| d.is_finite() && *d > 0.0)
    };
    parse_dur(&probe["format"]["duration"])
        .or_else(|| parse_dur(&audio["duration"]))
        .ok_or_else(|| "it tells no audio duration".into())
}

/// Optional locked lip-sync speech track spliced cleanly onto a finished video take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeechMux<'a> {
    pub path: &'a Path,
    pub start_secs: f64,
    pub duration_secs: f64,
}

/// What `ffmpeg` is told to slice a speech audio window `[src_start .. src_start + duration)`
/// into a 32 kHz stereo PCM WAV with optional `pad_lead` seconds of leading silence.
#[must_use]
pub fn speech_slice_args(
    src: &Path,
    src_start: f64,
    duration: f64,
    pad_lead: f64,
    out: &Path,
) -> Vec<OsString> {
    let mut args = words(&["-nostdin", "-v", "error", "-y"]);
    if src_start > 1e-4 {
        args.push("-ss".into());
        args.push(format!("{src_start:.6}").into());
    }
    args.push("-i".into());
    args.push(src.into());
    let mut filter = format!(
        "aresample=32000,aformat=sample_fmts=s16:channel_layouts=stereo,atrim=duration={duration:.6},asetpts=PTS-STARTPTS"
    );
    if pad_lead > 1e-3 {
        use std::fmt::Write as _;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let delay_ms = (pad_lead * 1000.0).round() as u64;
        let _ = write!(filter, ",adelay={delay_ms}|{delay_ms}");
    }
    args.push("-af".into());
    args.push(filter.into());
    args.extend(words(&["-c:a", "pcm_s16le", "-f", "wav"]));
    args.push(out.into());
    args
}

/// What `ffmpeg` is told to replace the locked `[start_secs .. start_secs + duration_secs)` window
/// of `video`'s audio track with the lossless original `speech` WAV while copying the video stream
/// unchanged and keeping any H3-generated ambience outside the speech window.
#[must_use]
pub fn speech_mux_args(
    video: &Path,
    video_secs: f64,
    has_video_audio: bool,
    speech: SpeechMux<'_>,
    out: &Path,
) -> Vec<OsString> {
    let mut args = words(&["-nostdin", "-v", "error", "-y", "-i"]);
    args.push(video.into());
    args.push("-i".into());
    args.push(speech.path.into());

    let start = speech.start_secs.max(0.0);
    let end = (start + speech.duration_secs).min(video_secs);
    let active_dur = (end - start).max(0.001);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let delay_ms = (start * 1000.0).round() as u64;
    let full_cover = !has_video_audio || (start <= 1e-3 && end >= video_secs - 0.05);

    let fc = if full_cover {
        if delay_ms > 0 {
            format!(
                "[1:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,adelay={delay_ms}|{delay_ms},apad,atrim=duration={video_secs:.6},asetpts=PTS-STARTPTS[a]"
            )
        } else {
            format!(
                "[1:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,apad,atrim=duration={video_secs:.6},asetpts=PTS-STARTPTS[a]"
            )
        }
    } else {
        let fade = 0.015_f64.min(active_dur / 4.0);
        let fade_out = (active_dur - fade).max(0.0);
        let sp_delay = if delay_ms > 0 {
            format!(",adelay={delay_ms}|{delay_ms}")
        } else {
            String::new()
        };
        format!(
            "[0:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,volume=0:enable='between(t,{start:.6},{end:.6})',atrim=duration={video_secs:.6},asetpts=PTS-STARTPTS[bg];\
             [1:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,atrim=duration={active_dur:.6},asetpts=PTS-STARTPTS,afade=t=in:st=0:d={fade:.4},afade=t=out:st={fade_out:.4}:d={fade:.4}{sp_delay},apad,atrim=duration={video_secs:.6},asetpts=PTS-STARTPTS[sp];\
             [bg][sp]amix=inputs=2:duration=first:normalize=0,alimiter=limit=0.98[a]"
        )
    };

    args.push("-filter_complex".into());
    args.push(fc.into());
    args.extend(words(&[
        "-map",
        "0:v:0",
        "-c:v",
        "copy",
        "-map",
        "[a]",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
    ]));
    args.push(out.into());
    args
}

/// Optional BGM audio track muxed onto a finished video take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BgmSpec<'a> {
    pub path: &'a Path,
    pub start_secs: f64,
}

/// What `ffmpeg` is told to slice `[start_frame .. start_frame + frame_count)` at 24 fps from
/// a `ControlNet` motion video `src` into `out`, cloning the tail frame if the lookahead window
/// extends past the end of `src`.
#[must_use]
pub fn control_slice_args(
    src: &Path,
    start_frame: u32,
    frame_count: u32,
    out: &Path,
) -> Vec<OsString> {
    let end_frame = start_frame.saturating_add(frame_count);
    let mut args = words(&["-nostdin", "-v", "error", "-y", "-i"]);
    args.push(src.into());
    let vf = format!(
        "fps={},tpad=stop_mode=clone:stop_duration=12,trim=start_frame={start_frame}:end_frame={end_frame},setpts=PTS-STARTPTS",
        crate::shot::FPS
    );
    args.push("-vf".into());
    args.push(vf.into());
    args.extend(words(&[
        "-an",
        "-c:v",
        "libx264",
        "-preset",
        "fast",
        "-crf",
        "16",
        "-pix_fmt",
        "yuv420p",
        "-r",
        "24",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
    ]));
    args.push(out.into());
    args
}

/// What `ffmpeg` is told to normalize an uploaded or downloaded video clip into 24 fps H.264 MP4
/// (capped at `max_frames` frames, keeping or stripping audio according to `keep_audio`) for
/// `MiniMaxH3ReferenceToVideo` and the motion catalog.
#[must_use]
pub fn normalize_ref_video_args(
    src: &Path,
    max_frames: u32,
    keep_audio: bool,
    out: &Path,
) -> Vec<OsString> {
    let mut args = words(&["-nostdin", "-v", "error", "-y", "-i"]);
    args.push(src.into());
    let vf = format!("fps={},scale=trunc(iw/2)*2:trunc(ih/2)*2", crate::shot::FPS);
    args.push("-vf".into());
    args.push(vf.into());
    args.push("-frames:v".into());
    args.push(max_frames.to_string().into());
    args.extend(words(&[
        "-c:v", "libx264", "-preset", "fast", "-crf", "18", "-pix_fmt", "yuv420p", "-r", "24",
    ]));
    if keep_audio {
        let max_secs = f64::from(max_frames) / f64::from(crate::shot::FPS);
        args.extend(words(&["-c:a", "aac", "-b:a", "128k", "-t"]));
        args.push(format!("{max_secs:.3}").into());
    } else {
        args.push("-an".into());
    }
    args.extend(words(&["-movflags", "+faststart", "-f", "mp4"]));
    args.push(out.into());
    args
}

/// What `ffmpeg` is told to extract a JPEG thumbnail from the first frame of a video.
#[must_use]
pub fn video_thumb_args(src: &Path, out: &Path) -> Vec<OsString> {
    let mut args = words(&["-nostdin", "-v", "error", "-y", "-i"]);
    args.push(src.into());
    args.extend(words(&[
        "-frames:v",
        "1",
        "-vf",
        "scale=min(480\\,iw):-2",
        "-q:v",
        "4",
        "-f",
        "image2",
    ]));
    args.push(out.into());
    args
}

/// What `ffmpeg` is told to splice a rippled window (`rippled`, frames `[start_frame .. start_frame + length)`)
/// back into `source` (`total_frames` at 24 fps), keeping the full original audio track when `has_audio`.
#[must_use]
pub fn ripple_splice_args(
    source: &Path,
    rippled: &Path,
    start_frame: u32,
    length: u32,
    total_frames: u32,
    has_audio: bool,
    out: &Path,
) -> Vec<OsString> {
    let end_frame = start_frame.saturating_add(length).min(total_frames);
    let mut args = words(&["-nostdin", "-v", "error", "-y", "-i"]);
    args.push(source.into());
    args.push("-i".into());
    args.push(rippled.into());

    let mut filter_parts: Vec<String> = Vec::new();
    let mut concat_inputs: Vec<&str> = Vec::new();
    if start_frame > 0 {
        filter_parts.push(format!(
            "[0:v]fps=24,trim=start_frame=0:end_frame={start_frame},setpts=PTS-STARTPTS[vpre]"
        ));
        concat_inputs.push("[vpre]");
    }
    filter_parts.push(format!(
        "[1:v]fps=24,trim=start_frame=0:end_frame={length},setpts=PTS-STARTPTS[vmid]"
    ));
    concat_inputs.push("[vmid]");
    if end_frame < total_frames {
        filter_parts.push(format!(
            "[0:v]fps=24,trim=start_frame={end_frame},setpts=PTS-STARTPTS[vpost]"
        ));
        concat_inputs.push("[vpost]");
    }
    if concat_inputs.len() > 1 {
        filter_parts.push(format!(
            "{}concat=n={}:v=1:a=0[vout]",
            concat_inputs.join(""),
            concat_inputs.len()
        ));
    } else {
        filter_parts.push("[vmid]copy[vout]".into());
    }

    args.push("-filter_complex".into());
    args.push(filter_parts.join(";").into());
    args.extend(words(&["-map", "[vout]"]));
    if has_audio {
        args.extend(words(&["-map", "0:a:0?", "-c:a", "aac", "-b:a", "192k"]));
    } else {
        args.push("-an".into());
    }
    args.extend(words(&[
        "-c:v",
        "libx264",
        "-preset",
        "fast",
        "-crf",
        "18",
        "-pix_fmt",
        "yuv420p",
        "-r",
        "24",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
    ]));
    args.push(out.into());
    args
}

/// What `ffmpeg` is told to concatenate `clips` (1 or more), optionally trim the video to exact
/// `target_frames`, and optionally replace the soundtrack with `bgm` cleanly trimmed/padded to
/// the exact video length.
#[must_use]
pub fn chain_finalize_args(
    clips: &[(PathBuf, Facts)],
    frame: &Frame,
    target_frames: Option<u32>,
    bgm: Option<BgmSpec<'_>>,
    out: &Path,
) -> Vec<OsString> {
    if target_frames.is_none() && bgm.is_none() {
        return fit_args(clips, frame, out);
    }
    let mut args = words(&["-nostdin", "-v", "error", "-y"]);
    for (file, _) in clips {
        args.push("-i".into());
        args.push(file.into());
    }
    if let Some(bgm) = bgm {
        if bgm.start_secs > 0.0 {
            args.push("-ss".into());
            args.push(format!("{:.6}", bgm.start_secs).into());
        }
        args.push("-i".into());
        args.push(bgm.path.into());
    }

    let facts_list: Vec<Facts> = clips.iter().map(|(_, facts)| facts.clone()).collect();
    let total_secs = target_frames.map_or_else(
        || facts_list.iter().map(|f| f.seconds).sum::<f64>().max(0.04),
        |frames| f64::from(frames) / f64::from(crate::shot::FPS),
    );

    let Frame {
        width,
        height,
        rate,
        sound,
    } = frame;
    let mut chains = Vec::new();
    let mut joined = Vec::new();
    let keep_clip_audio = bgm.is_none() && sound.is_some();
    for (n, facts) in facts_list.iter().enumerate() {
        chains.push(format!(
            "[{n}:v:0]scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={rate}:round=down:eof_action=pass,format=yuv420p[v{n}]"
        ));
        joined.push(format!("[v{n}]"));
        if keep_clip_audio && let Some((sample_rate, layout)) = sound {
            chains.push(if facts.sound.is_some() {
                format!(
                    "[{n}:a:0]aresample={sample_rate},aformat=sample_fmts=fltp:channel_layouts={layout}[a{n}]"
                )
            } else {
                let seconds = facts.seconds;
                format!("anullsrc=r={sample_rate}:cl={layout},atrim=duration={seconds:.6}[a{n}]")
            });
            joined.push(format!("[a{n}]"));
        }
    }

    let (v_raw, a_raw) = if clips.len() == 1 {
        ("[v0]", keep_clip_audio.then_some("[a0]"))
    } else if keep_clip_audio {
        chains.push(format!(
            "{}concat=n={}:v=1:a=1[v_cat][a_cat]",
            joined.concat(),
            clips.len()
        ));
        ("[v_cat]", Some("[a_cat]"))
    } else {
        chains.push(format!(
            "{}concat=n={}:v=1:a=0[v_cat]",
            joined.concat(),
            clips.len()
        ));
        ("[v_cat]", None)
    };

    let v_out = if let Some(frames) = target_frames {
        chains.push(format!(
            "{v_raw}trim=end_frame={frames},setpts=PTS-STARTPTS[v]"
        ));
        "[v]"
    } else {
        v_raw
    };

    let a_out = if bgm.is_some() {
        let bgm_idx = clips.len();
        chains.push(format!(
            "[{bgm_idx}:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,apad,atrim=duration={total_secs:.6},asetpts=PTS-STARTPTS[a]"
        ));
        Some("[a]")
    } else if let (Some(a_in), Some(_)) = (a_raw, target_frames) {
        chains.push(format!(
            "{a_in}atrim=duration={total_secs:.6},asetpts=PTS-STARTPTS[a]"
        ));
        Some("[a]")
    } else {
        a_raw
    };

    args.push("-filter_complex".into());
    args.push(chains.join(";").into());
    args.extend(words(&[
        "-map", v_out, "-c:v", "libx264", "-preset", "medium", "-crf", "18",
    ]));
    if let Some(a_map) = a_out {
        args.extend(words(&["-map", a_map, "-c:a", "aac", "-b:a", "192k"]));
    }
    args.extend(words(&["-movflags", "+faststart", "-f", "mp4"]));
    args.push(out.into());
    args
}

/// The end of what `ffmpeg` wrote about a failure: its last lines, at most `most` characters.
#[must_use]
pub fn complaint(stderr: &[u8], most: usize) -> String {
    let text = String::from_utf8_lossy(stderr);
    let text = text.trim();
    let from = text.chars().count().saturating_sub(most);
    text.chars().skip(from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::{Phase, sample, with_takes};
    use serde_json::json;

    fn made(id: &str, created_unix: u64, label: &str) -> Job {
        let mut job = sample(id, Phase::Done);
        job.created_unix = created_unix;
        job.label = label.into();
        job.takes[0].video = Some(format!("video/desk/{id}_00001_.mp4"));
        job
    }

    fn ids(joined: &[(&Job, &Take)]) -> Vec<String> {
        joined.iter().map(|(job, _)| job.id.clone()).collect()
    }

    #[test]
    fn a_job_with_several_takes_is_joined_once_with_the_take_in_use() {
        let mut three = with_takes("three", 10, &[Phase::Done, Phase::Done, Phase::Done]);
        three.label = "study".into();
        let mut none = with_takes("none", 11, &[Phase::Failed, Phase::Generating]);
        none.label = "study".into();
        let jobs = [three, none, made("one", 12, "study")];
        let joined = sequence(&jobs, "study");
        let takes: Vec<(String, u32)> = joined
            .iter()
            .map(|(job, take)| (job.id.clone(), take.n))
            .collect();
        assert_eq!(takes, [("three".into(), 1), ("one".into(), 1)]);
        let mut jobs = jobs;
        jobs[0].choose(Some(3)).expect("made");
        let joined = sequence(&jobs, "study");
        assert_eq!(
            (joined[0].0.id.as_str(), joined[0].1.n),
            ("three", 3),
            "the chosen one"
        );
    }

    #[test]
    fn a_still_is_no_part_of_the_joined_video() {
        let mut still = made("still", 12, "study");
        still.kind = Kind::Still;
        still.takes[0].video = Some("video/desk/still_00001_.png".into());
        let jobs = [
            made("first", 10, "study"),
            still,
            made("second", 20, "study"),
        ];
        assert_eq!(ids(&sequence(&jobs, "study")), ["first", "second"]);
    }

    #[test]
    fn the_finished_videos_of_a_label_are_joined_in_the_order_they_were_ordered() {
        let mut waiting = made("waiting", 5, "study");
        waiting.takes[0].phase = Phase::Generating;
        waiting.takes[0].video = None;
        let mut failed = made("failed", 6, "study");
        failed.takes[0].phase = Phase::Failed;
        failed.takes[0].video = None;
        let mut stopped = made("stopped", 7, "study");
        stopped.takes[0].phase = Phase::Cancelled;
        let mut lost = made("lost", 8, "study");
        lost.takes[0].video = None;
        // oldest first, as the desk keeps them; two were ordered in one second
        let jobs = [
            waiting,
            failed,
            stopped,
            lost,
            made("first", 10, "study"),
            made("elsewhere", 15, "other"),
            made("second-z", 20, "study"),
            made("second-a", 20, "study"),
            made("third", 30, "study"),
        ];
        assert_eq!(
            ids(&sequence(&jobs, "study")),
            ["first", "second-z", "second-a", "third"],
            "only what is done and has a video, in the order the jobs are kept in"
        );
        assert_eq!(ids(&sequence(&jobs, "other")), ["elsewhere"]);
        assert!(
            sequence(&jobs, "nobody").is_empty(),
            "a label without videos"
        );
    }

    #[test]
    fn the_videos_are_joined_in_the_order_the_label_was_put_in() {
        let placed = |id: &str, created_unix: u64, place: u64| {
            let mut job = made(id, created_unix, "study");
            job.place = place;
            job
        };
        let mut failed = placed("failed", 25, 1);
        failed.takes[0].phase = Phase::Failed;
        failed.takes[0].video = None;
        let jobs = [
            placed("made-first", 10, 3),
            placed("made-second", 20, 2),
            failed,
            placed("made-last", 30, 4),
        ];
        assert_eq!(
            ids(&sequence(&jobs, "study")),
            ["made-second", "made-first", "made-last"],
            "by their places, without the job that has no video"
        );
    }

    fn probed(width: u32, height: u32, sound: Option<(&str, u32)>) -> Value {
        let mut streams = vec![json!({
            "codec_type": "video", "codec_name": "h264", "width": width, "height": height,
            "pix_fmt": "yuv420p", "r_frame_rate": "24/1", "time_base": "1/12288",
            "extradata_hash": format!("MD5:{width}x{height}"),
        })];
        if let Some((layout, channels)) = sound {
            streams.push(json!({
                "codec_type": "audio", "codec_name": "aac", "sample_rate": "44100",
                "channels": channels, "channel_layout": layout, "extradata_hash": "MD5:aac",
            }));
        }
        json!({"streams": streams, "format": {"duration": "1.500000"}})
    }

    fn clip(width: u32, height: u32, sound: Option<(&str, u32)>) -> Facts {
        facts(&probed(width, height, sound)).expect("facts")
    }

    #[test]
    fn the_answer_of_ffprobe_is_read() {
        let with_sound = clip(864, 480, Some(("stereo", 2)));
        assert_eq!(
            (with_sound.frames.width, with_sound.frames.height),
            (864, 480)
        );
        assert_eq!(with_sound.frames.rate, "24/1");
        assert!((with_sound.seconds - 1.5).abs() < 1e-9, "the length");
        let sound = with_sound.sound.as_ref().expect("a sound track");
        assert_eq!(
            (sound.sample_rate, sound.layout.as_str()),
            (44100, "stereo")
        );
        assert_eq!(clip(864, 480, None).sound, None, "a video without sound");
        // Without nb_frames in ffprobe JSON, frame_count falls back to round(seconds * fps)
        assert_eq!(with_sound.frame_count(), 36);
        assert!((with_sound.megapixels() - 0.414_72).abs() < 1e-6);

        let mut explicit = probed(864, 480, None);
        explicit["streams"][0]["nb_frames"] = json!("192");
        let parsed = facts(&explicit).expect("facts with nb_frames");
        assert_eq!(parsed.frame_count(), 192);
    }

    #[test]
    fn a_sound_track_without_a_layout_is_laid_out_by_its_channels() {
        for (channels, layout) in [(1, "mono"), (2, "stereo")] {
            let mut probe = probed(160, 96, Some(("stereo", channels)));
            probe["streams"][1]
                .as_object_mut()
                .expect("a stream")
                .remove("channel_layout");
            let sound = facts(&probe).expect("facts").sound.expect("sound");
            assert_eq!(sound.layout, layout, "{channels} channels");
        }
    }

    #[test]
    fn a_file_that_is_no_video_is_refused_with_the_reason() {
        let mut no_picture = probed(160, 96, Some(("mono", 1)));
        no_picture["streams"]
            .as_array_mut()
            .expect("streams")
            .remove(0);
        let mut no_length = probed(160, 96, None);
        no_length["format"] = json!({});
        let mut no_rate = probed(160, 96, None);
        no_rate["streams"][0]["r_frame_rate"] = json!("0/0");
        let mut no_size = probed(160, 96, None);
        no_size["streams"][0]["width"] = json!(0);
        for (probe, word) in [
            (json!({}), "picture"),
            (no_picture, "picture"),
            (no_length, "length"),
            (no_rate, "frame rate"),
            (no_size, "size"),
        ] {
            let refused = facts(&probe).expect_err(word);
            assert!(refused.contains(word), "{refused}");
        }
    }

    #[test]
    fn videos_of_one_form_are_copied() {
        let same = vec![clip(864, 480, Some(("mono", 1))); 3];
        assert_eq!(plan(&same), Plan::Copy);
        assert_eq!(
            plan(&[clip(864, 480, None), clip(864, 480, None)]),
            Plan::Copy
        );
        assert_eq!(plan(&[clip(864, 480, None)]), Plan::Copy, "one alone");
    }

    #[test]
    fn videos_that_differ_are_fitted_into_the_frame_of_the_first() {
        let wide = clip(864, 480, None);
        let tall = clip(480, 864, Some(("stereo", 2)));
        let Plan::Fit(frame) = plan(&[wide.clone(), tall.clone()]) else {
            panic!("another shape is fitted");
        };
        assert_eq!((frame.width, frame.height), (864, 480), "the first's");
        assert_eq!(frame.rate, "24/1");
        assert_eq!(
            frame.sound,
            Some((44100, "stereo".to_owned())),
            "the sound of the first video that has any"
        );
        let Plan::Fit(mute) = plan(&[tall.clone(), wide.clone()]) else {
            panic!("a video without sound among ones with sound is fitted");
        };
        assert_eq!((mute.width, mute.height), (480, 864));
        let Plan::Fit(silent) = plan(&[wide.clone(), clip(480, 864, None)]) else {
            panic!("another shape is fitted");
        };
        assert_eq!(silent.sound, None, "no video has sound");
        let with = clip(864, 480, Some(("mono", 1)));
        assert!(
            matches!(plan(&[wide, with]), Plan::Fit(_)),
            "the same shape, with and without sound"
        );
    }

    #[test]
    fn videos_that_differ_in_anything_a_copy_carries_over_are_encoded_anew() {
        type Change = fn(&mut Facts);
        let first = clip(864, 480, Some(("mono", 1)));
        let differing: [(&str, Change); 7] = [
            ("the encoder's setup", |clip| {
                clip.frames.setup = "MD5:other".into();
            }),
            ("the pixel format", |clip| {
                clip.frames.pix_fmt = "yuv444p".into();
            }),
            ("the frame rate", |clip| {
                clip.frames.rate = "30/1".into();
            }),
            ("the time base", |clip| {
                clip.frames.time_base = "1/90000".into();
            }),
            ("the sound's codec", |clip| {
                clip.sound.as_mut().expect("sound").codec = "opus".into();
            }),
            ("the sound's setup", |clip| {
                clip.sound.as_mut().expect("sound").setup = "MD5:other".into();
            }),
            ("the order of the tracks", |clip| clip.tracks.reverse()),
        ];
        for (what, change) in differing {
            let mut other = first.clone();
            change(&mut other);
            assert!(
                matches!(plan(&[first.clone(), other]), Plan::Fit(_)),
                "{what} differs"
            );
        }
    }

    #[test]
    fn a_video_with_more_than_a_picture_and_a_sound_track_is_encoded_anew() {
        let mut probe = probed(864, 480, Some(("mono", 1)));
        probe["streams"]
            .as_array_mut()
            .expect("streams")
            .push(json!({"codec_type": "data", "codec_name": "bin_data"}));
        let extra = facts(&probe).expect("facts");
        assert_eq!(extra.tracks, ["video", "audio", "data"]);
        assert!(matches!(plan(&[extra.clone(), extra]), Plan::Fit(_)));
    }

    #[test]
    fn what_cannot_be_copied_into_an_mp4_is_encoded_anew() {
        let mut other = clip(864, 480, None);
        other.frames.codec = "vp9".into();
        assert!(matches!(plan(&[other.clone(), other]), Plan::Fit(_)));
        let mut sung = clip(864, 480, Some(("stereo", 2)));
        sung.sound.as_mut().expect("sound").codec = "opus".into();
        assert!(
            matches!(plan(&[sung.clone(), sung]), Plan::Fit(_)),
            "the same sound in every video, but not AAC"
        );
        let mut odd = clip(865, 481, None);
        odd.frames.codec = "vp9".into();
        let Plan::Fit(frame) = plan(&[odd]) else {
            panic!("fitted");
        };
        assert_eq!((frame.width, frame.height), (864, 480), "even sizes");
    }

    #[test]
    fn a_complaint_is_the_end_of_what_ffmpeg_wrote() {
        assert_eq!(
            complaint(b"  one\ntwo: no such file\n", 100),
            "one\ntwo: no such file"
        );
        assert_eq!(complaint("前置き\n動画が無い".as_bytes(), 5), "動画が無い");
        assert_eq!(complaint(b"", 5), "");
    }

    #[test]
    fn milestone_videos_take_precedence_over_unmarked_drafts_in_the_same_label() {
        let mut draft = made("draft", 10, "study");
        let mut cut1 = made("cut1", 20, "study");
        cut1.milestone = true;
        let mut keyframe = made("keyframe", 25, "study");
        keyframe.kind = Kind::Still;
        keyframe.milestone = true;
        let mut cut2 = made("cut2", 30, "study");
        cut2.milestone = true;

        // When milestone videos exist, only milestone videos are joined.
        let jobs = [draft.clone(), cut1, keyframe.clone(), cut2];
        assert_eq!(ids(&sequence(&jobs, "study")), ["cut1", "cut2"]);

        // A milestone still alone does not hide non-milestone videos.
        draft.milestone = false;
        let other = made("other", 40, "study");
        assert_eq!(
            ids(&sequence(&[draft, keyframe, other], "study")),
            ["draft", "other"]
        );
    }

    #[test]
    fn storyboard_between_cuts_follow_keyframe_order_and_ignore_unmarked_drafts() {
        let mut kf1 = made("kf1", 10, "film");
        kf1.kind = Kind::Still;
        kf1.milestone = true;
        let mut kf2 = made("kf2", 20, "film");
        kf2.kind = Kind::Still;
        kf2.milestone = true;
        let mut kf3 = made("kf3", 30, "film");
        kf3.kind = Kind::Still;
        kf3.milestone = true;

        let gacha = made("gacha", 5, "film");
        // Cut 2->3 was created BEFORE Cut 1->2, yet join order follows KF1->KF2 then KF2->KF3!
        let mut cut23 = made("cut23", 15, "film");
        cut23.between = Some(["kf2".into(), "kf3".into()]);
        let mut cut12_draft = made("cut12_draft", 25, "film");
        cut12_draft.between = Some(["kf1".into(), "kf2".into()]);
        let mut cut12_final = made("cut12_final", 35, "film");
        cut12_final.between = Some(["kf1".into(), "kf2".into()]);
        cut12_final.milestone = true;
        let mut extra = made("extra", 40, "film");
        extra.milestone = true;

        let jobs = [kf1, kf2, kf3, gacha, cut23, cut12_draft, cut12_final, extra];
        assert_eq!(
            ids(&sequence(&jobs, "film")),
            ["cut12_final", "cut23", "extra"]
        );
    }

    #[test]
    fn archived_videos_are_excluded_from_joined_sequence() {
        let mut kept = made("kept", 10, "study");
        kept.archived = false;
        let mut archived = made("archived", 20, "study");
        archived.archived = true;
        assert_eq!(ids(&sequence(&[kept, archived], "study")), ["kept"]);
    }

    #[test]
    fn control_slice_args_pads_tail_and_extracts_exact_frame_range() {
        let args = control_slice_args(
            Path::new("/tmp/ctrl.mp4"),
            102,
            141,
            Path::new("/tmp/s2.mp4"),
        );
        let joined: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let vf_idx = joined.iter().position(|a| a == "-vf").expect("-vf");
        assert!(joined[vf_idx + 1].contains("fps=24"));
        assert!(joined[vf_idx + 1].contains("tpad=stop_mode=clone"));
        assert!(joined[vf_idx + 1].contains("trim=start_frame=102:end_frame=243"));
        assert!(joined.contains(&"-an".to_owned()));
        assert_eq!(joined.last().map(String::as_str), Some("/tmp/s2.mp4"));
    }

    #[test]
    fn chain_finalize_args_trims_to_target_frames_and_muxes_bgm_with_offset() {
        let clip_facts = Facts {
            frames: Frames {
                codec: "h264".into(),
                width: 864,
                height: 480,
                pix_fmt: "yuv420p".into(),
                rate: "24/1".into(),
                time_base: "1/12288".into(),
                setup: "a".into(),
            },
            sound: Some(Sound {
                codec: "aac".into(),
                sample_rate: 32000,
                layout: "stereo".into(),
                setup: "b".into(),
            }),
            seconds: 5.166,
            frame_count: Some(124),
            tracks: vec!["video".into(), "audio".into()],
        };
        let clips = vec![
            (PathBuf::from("/tmp/c1.mp4"), clip_facts.clone()),
            (PathBuf::from("/tmp/c2.mp4"), clip_facts.clone()),
        ];
        let frame = fit_frame(&[clip_facts]).expect("frame");
        let args = chain_finalize_args(
            &clips,
            &frame,
            Some(984),
            Some(BgmSpec {
                path: Path::new("/tmp/bgm.m4a"),
                start_secs: 0.47,
            }),
            Path::new("/tmp/out.mp4"),
        );
        let text: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            text.windows(2)
                .any(|w| w[0] == "-ss" && w[1].starts_with("0.47"))
        );
        let fc_idx = text
            .iter()
            .position(|a| a == "-filter_complex")
            .expect("fc");
        let fc = &text[fc_idx + 1];
        assert!(fc.contains("concat=n=2:v=1:a=0[v_cat]"));
        assert!(fc.contains("trim=end_frame=984"));
        assert!(fc.contains("[2:a:0]aresample=48000"));
        assert!(fc.contains("apad,atrim=duration=41.000000"));
    }

    #[test]
    fn ripple_splice_args_replaces_middle_window_and_keeps_source_audio() {
        let args = ripple_splice_args(
            Path::new("/tmp/source.mp4"),
            Path::new("/tmp/rippled.mp4"),
            60,
            124,
            300,
            true,
            Path::new("/tmp/out.mp4"),
        );
        let text: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let fc_idx = text
            .iter()
            .position(|a| a == "-filter_complex")
            .expect("fc");
        let fc = &text[fc_idx + 1];
        assert!(fc.contains("trim=start_frame=0:end_frame=60"));
        assert!(fc.contains("trim=start_frame=0:end_frame=124"));
        assert!(fc.contains("trim=start_frame=184"));
        assert!(fc.contains("[vpre][vmid][vpost]concat=n=3:v=1:a=0[vout]"));
        assert!(text.windows(2).any(|w| w[0] == "-map" && w[1] == "0:a:0?"));
    }

    #[test]
    fn speech_audio_probe_slice_and_mux_args() {
        let probe = serde_json::json!({
            "streams": [{"codec_type": "audio", "duration": "3.720000"}],
            "format": {"duration": "3.720000"}
        });
        assert!((audio_duration(&probe).unwrap() - 3.72).abs() < 1e-6);
        assert!(audio_duration(&serde_json::json!({"streams": []})).is_err());

        let slice = speech_slice_args(
            Path::new("/tmp/speech.wav"),
            1.25,
            3.5,
            0.5,
            Path::new("/tmp/slice.wav"),
        );
        let slice_txt: Vec<String> = slice
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            slice_txt
                .windows(2)
                .any(|w| w[0] == "-ss" && w[1] == "1.250000")
        );
        assert!(
            slice_txt
                .iter()
                .any(|s| s.contains("atrim=duration=3.500000"))
        );
        assert!(slice_txt.iter().any(|s| s.contains("adelay=500|500")));

        // Full coverage: direct audio track replacement with -c:v copy
        let full = speech_mux_args(
            Path::new("/tmp/vid.mp4"),
            3.75,
            true,
            SpeechMux {
                path: Path::new("/tmp/speech.wav"),
                start_secs: 0.0,
                duration_secs: 3.72,
            },
            Path::new("/tmp/out.mp4"),
        );
        let full_txt: Vec<String> = full
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            full_txt
                .windows(2)
                .any(|w| w[0] == "-c:v" && w[1] == "copy")
        );
        assert!(
            full_txt
                .iter()
                .any(|s| s.contains("[1:a:0]aresample=48000"))
        );
        assert!(!full_txt.iter().any(|s| s.contains("amix")));

        // Partial coverage: mutes [0:a] only inside [0.5, 2.5) and mixes original speech WAV
        let partial = speech_mux_args(
            Path::new("/tmp/vid.mp4"),
            5.17,
            true,
            SpeechMux {
                path: Path::new("/tmp/speech.wav"),
                start_secs: 0.5,
                duration_secs: 2.0,
            },
            Path::new("/tmp/out.mp4"),
        );
        let partial_txt: Vec<String> = partial
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let fc_idx = partial_txt
            .iter()
            .position(|a| a == "-filter_complex")
            .expect("fc");
        let fc = &partial_txt[fc_idx + 1];
        assert!(fc.contains("between(t,0.500000,2.500000)"));
        assert!(fc.contains("adelay=500|500"));
        assert!(fc.contains("amix=inputs=2"));
    }
}
