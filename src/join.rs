//! Joining the videos of a label into one: which videos, in which order, and what `ffmpeg` is
//! asked to do with them.
//!
//! [`sequence`] is the one place that decides which videos are joined and in which order;
//! the order itself is the label's, kept by [`order`].
//! [`plan`] is the one place that decides how: [`copy_args`] when they all have one form,
//! [`fit_args`] when they differ, or when the joined video pauses after one of them
//! ([`Clip::pause`]). Nothing here touches a file or starts a process.
use crate::{
    job::{Job, Kind, Phase},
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
    /// The kinds of all its tracks, in their order: `video`, `audio`, and whatever else.
    pub tracks: Vec<String>,
}

/// How long the last picture of a video stands still where the joined video pauses, in
/// seconds.
pub const PAUSE: f64 = 1.0;

/// One of the videos that are joined.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub facts: Facts,
    /// The joined video pauses after it: its last picture stands still for [`PAUSE`]
    /// seconds, without sound, before the next video begins or the joined one ends.
    pub pause: bool,
}

/// What `ffprobe` is asked for one video; the file's name follows.
pub const PROBE: [&str; 8] = [
    "-v",
    "error",
    "-show_data_hash",
    "md5",
    "-show_entries",
    "stream=codec_type,codec_name,width,height,pix_fmt,r_frame_rate,time_base,sample_rate,channels,channel_layout,extradata_hash:format=duration",
    "-of",
    "json",
];

/// The videos of `label` that are joined, in the order they are joined: the finished ones,
/// in the order of the label ([`order::arranged`]), which is the order the page lists them
/// in. `jobs` is oldest first, as the desk keeps them. A job that failed, was stopped or is
/// still under way has no part in it.
#[must_use]
pub fn sequence<'a>(jobs: &'a [Job], label: &str) -> Vec<&'a Job> {
    order::arranged(jobs, label)
        .into_iter()
        .filter(|job| job.kind == Kind::Video && job.phase == Phase::Done && job.video.is_some())
        .collect()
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
    Ok(Facts {
        frames,
        sound,
        seconds,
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

/// Decides how `clips` are joined: copied as they are when they all have one form and the
/// joined video pauses after none of them, fitted and encoded anew otherwise. The frame is
/// the first video's; the sound is that of the first video that has any.
#[must_use]
pub fn plan(clips: &[Clip]) -> Plan {
    let Some(first) = clips.first().map(|clip| &clip.facts) else {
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
        // a pause is made of pictures no video holds: nothing is copied then
        && clips.iter().all(|clip| !clip.pause)
        && clips.iter().map(|clip| &clip.facts).all(|clip| {
            clip.frames == first.frames && clip.sound == first.sound && clip.tracks == first.tracks
        });
    if copies {
        return Plan::Copy;
    }
    // the encoder takes even sizes only
    let even = |n: u32| (n - n % 2).max(2);
    Plan::Fit(Frame {
        width: even(first.frames.width),
        height: even(first.frames.height),
        rate: first.frames.rate.clone(),
        sound: clips
            .iter()
            .find_map(|clip| clip.facts.sound.as_ref())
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
/// brought to one form, and a clip without sound gets silence of its own length. Where the
/// joined video pauses after a clip, the clip's last picture is repeated for [`PAUSE`]
/// seconds, and its sound is followed by silence to the end of the pause.
#[must_use]
pub fn graph(clips: &[Clip], frame: &Frame) -> String {
    let Frame {
        width,
        height,
        rate,
        sound,
    } = frame;
    let mut chains = Vec::new();
    let mut joined = Vec::new();
    for (n, Clip { facts, pause }) in clips.iter().enumerate() {
        // after `fps`: the pictures that are added come at the rate of the joined video
        let still = if *pause {
            format!(",tpad=stop_mode=clone:stop_duration={PAUSE}")
        } else {
            String::new()
        };
        chains.push(format!(
            "[{n}:v:0]scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={rate},format=yuv420p{still}[v{n}]"
        ));
        joined.push(format!("[v{n}]"));
        let Some((sample_rate, layout)) = sound else {
            continue;
        };
        // the sound of a clip that pauses lasts to the end of the pause, like its picture:
        // whatever sound there is, then silence up to that moment of the clip. It is cut by
        // the time and not by the length of the sound, which may begin after the pictures.
        let whole = facts.seconds + PAUSE;
        chains.push(match (facts.sound.is_some(), *pause) {
            (true, true) => format!(
                "[{n}:a:0]aresample={sample_rate},aformat=sample_fmts=fltp:channel_layouts={layout},apad,atrim=end={whole:.6}[a{n}]"
            ),
            (true, false) => format!(
                "[{n}:a:0]aresample={sample_rate},aformat=sample_fmts=fltp:channel_layouts={layout}[a{n}]"
            ),
            (false, pause) => {
                let seconds = if pause { whole } else { facts.seconds };
                format!("anullsrc=r={sample_rate}:cl={layout},atrim=duration={seconds:.6}[a{n}]")
            }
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
pub fn fit_args(clips: &[(PathBuf, Clip)], frame: &Frame, out: &Path) -> Vec<OsString> {
    let mut args = words(&["-nostdin", "-v", "error", "-y"]);
    for (file, _) in clips {
        args.push("-i".into());
        args.push(file.into());
    }
    let clips: Vec<Clip> = clips.iter().map(|(_, clip)| clip.clone()).collect();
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
    use crate::job::sample;
    use serde_json::json;

    fn made(id: &str, created_unix: u64, label: &str) -> Job {
        let mut job = sample(id, Phase::Done);
        job.created_unix = created_unix;
        job.label = label.into();
        job.video = Some(format!("video/desk/{id}_00001_.mp4"));
        job
    }

    fn ids(jobs: &[&Job]) -> Vec<String> {
        jobs.iter().map(|job| job.id.clone()).collect()
    }

    #[test]
    fn a_still_is_no_part_of_the_joined_video() {
        let mut still = made("still", 12, "study");
        still.kind = Kind::Still;
        still.video = Some("video/desk/still_00001_.png".into());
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
        waiting.phase = Phase::Generating;
        waiting.video = None;
        let mut failed = made("failed", 6, "study");
        failed.phase = Phase::Failed;
        failed.video = None;
        let mut stopped = made("stopped", 7, "study");
        stopped.phase = Phase::Cancelled;
        let mut lost = made("lost", 8, "study");
        lost.video = None;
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
        failed.phase = Phase::Failed;
        failed.video = None;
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

    /// Videos the joined video does not pause after.
    fn plain(clips: &[Facts]) -> Vec<Clip> {
        let plain = |facts: &Facts| Clip {
            facts: facts.clone(),
            pause: false,
        };
        clips.iter().map(plain).collect()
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
        let sound = with_sound.sound.expect("a sound track");
        assert_eq!(
            (sound.sample_rate, sound.layout.as_str()),
            (44100, "stereo")
        );
        assert_eq!(clip(864, 480, None).sound, None, "a video without sound");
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
        assert_eq!(plan(&plain(&same)), Plan::Copy);
        assert_eq!(
            plan(&plain(&[clip(864, 480, None), clip(864, 480, None)])),
            Plan::Copy
        );
        assert_eq!(
            plan(&plain(&[clip(864, 480, None)])),
            Plan::Copy,
            "one alone"
        );
    }

    #[test]
    fn videos_the_joined_one_pauses_after_are_encoded_anew() {
        let same = vec![clip(864, 480, Some(("mono", 1))); 3];
        for pausing in 0..same.len() {
            let mut clips = plain(&same);
            clips[pausing].pause = true;
            let Plan::Fit(frame) = plan(&clips) else {
                panic!("a pause after video {pausing} is made of new pictures");
            };
            assert_eq!(
                (frame.width, frame.height, frame.rate.as_str()),
                (864, 480, "24/1"),
                "in the form the videos have"
            );
            assert_eq!(frame.sound, Some((44100, "mono".to_owned())));
        }
        let mut alone = plain(&[clip(864, 480, None)]);
        alone[0].pause = true;
        assert!(
            matches!(plan(&alone), Plan::Fit(_)),
            "one video alone, with a pause at its end"
        );
    }

    #[test]
    fn videos_that_differ_are_fitted_into_the_frame_of_the_first() {
        let wide = clip(864, 480, None);
        let tall = clip(480, 864, Some(("stereo", 2)));
        let Plan::Fit(frame) = plan(&plain(&[wide.clone(), tall.clone()])) else {
            panic!("another shape is fitted");
        };
        assert_eq!((frame.width, frame.height), (864, 480), "the first's");
        assert_eq!(frame.rate, "24/1");
        assert_eq!(
            frame.sound,
            Some((44100, "stereo".to_owned())),
            "the sound of the first video that has any"
        );
        let Plan::Fit(mute) = plan(&plain(&[tall.clone(), wide.clone()])) else {
            panic!("a video without sound among ones with sound is fitted");
        };
        assert_eq!((mute.width, mute.height), (480, 864));
        let Plan::Fit(silent) = plan(&plain(&[wide.clone(), clip(480, 864, None)])) else {
            panic!("another shape is fitted");
        };
        assert_eq!(silent.sound, None, "no video has sound");
        let with = clip(864, 480, Some(("mono", 1)));
        assert!(
            matches!(plan(&plain(&[wide, with])), Plan::Fit(_)),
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
                matches!(plan(&plain(&[first.clone(), other])), Plan::Fit(_)),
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
        assert!(matches!(
            plan(&plain(&[extra.clone(), extra])),
            Plan::Fit(_)
        ));
    }

    #[test]
    fn what_cannot_be_copied_into_an_mp4_is_encoded_anew() {
        let mut other = clip(864, 480, None);
        other.frames.codec = "vp9".into();
        assert!(matches!(
            plan(&plain(&[other.clone(), other])),
            Plan::Fit(_)
        ));
        let mut sung = clip(864, 480, Some(("stereo", 2)));
        sung.sound.as_mut().expect("sound").codec = "opus".into();
        assert!(
            matches!(plan(&plain(&[sung.clone(), sung])), Plan::Fit(_)),
            "the same sound in every video, but not AAC"
        );
        let mut odd = clip(865, 481, None);
        odd.frames.codec = "vp9".into();
        let Plan::Fit(frame) = plan(&plain(&[odd])) else {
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
}
