//! What `ffmpeg` makes of the arguments `join` writes. Needs `ffmpeg` and `ffprobe` on `PATH`.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use video::{MOVED, QUARTER, STILL, apart};
use video_desk::join::{self, Clip, Facts, Plan};

#[path = "support/video.rs"]
mod video;

const SAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/sample.mp4");

fn ffmpeg(args: &[std::ffi::OsString]) {
    let ran = Command::new("ffmpeg").args(args).output().unwrap();
    assert!(
        ran.status.success(),
        "ffmpeg: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

/// Makes a video of one colour: `sound` is the layout of its sound track.
fn made(dir: &Path, name: &str, picture: &str, seconds: f64, sound: Option<&str>) -> PathBuf {
    let file = dir.join(name);
    let mut args: Vec<String> = ["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"]
        .map(String::from)
        .to_vec();
    args.push(format!("color={picture}:duration={seconds}"));
    if let Some(layout) = sound {
        args.extend(["-f", "lavfi", "-i"].map(String::from));
        args.push(format!(
            "sine=frequency=440:sample_rate=48000:duration={seconds}"
        ));
        args.extend(["-ac", if layout == "mono" { "1" } else { "2" }].map(String::from));
        args.extend(["-c:a", "aac"].map(String::from));
    }
    args.extend(["-pix_fmt", "yuv420p", "-c:v", "libx264"].map(String::from));
    let mut args: Vec<std::ffi::OsString> = args.into_iter().map(Into::into).collect();
    args.push(file.clone().into());
    ffmpeg(&args);
    file
}

fn probed(file: &Path) -> Facts {
    let ran = Command::new("ffprobe")
        .args(join::PROBE)
        .arg(file)
        .output()
        .unwrap();
    assert!(ran.status.success(), "ffprobe {}", file.display());
    join::facts(&serde_json::from_slice(&ran.stdout).unwrap()).unwrap()
}

/// The videos as they are joined: `pauses` tells, for each, whether the joined video pauses
/// after it.
fn clips(files: &[PathBuf], pauses: &[bool]) -> Vec<(PathBuf, Clip)> {
    let clip = |(file, pause): (&PathBuf, &bool)| {
        let facts = probed(file);
        (
            file.clone(),
            Clip {
                facts,
                pause: *pause,
            },
        )
    };
    files.iter().zip(pauses).map(clip).collect()
}

fn parts(clips: &[(PathBuf, Clip)]) -> Vec<Clip> {
    clips.iter().map(|(_, clip)| clip.clone()).collect()
}

/// Every picture of a video.
fn pictures(file: &Path) -> Vec<Vec<u8>> {
    let facts = probed(file);
    video::pictures(file, facts.frames.width, facts.frames.height)
}

/// The loudest sample of a video's sound from `from` to `to` seconds, of 32767.
fn loudest(file: &Path, from: f64, to: f64) -> u16 {
    let ran = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(file)
        .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "-"])
        .output()
        .unwrap();
    assert!(ran.status.success(), "the sound of {}", file.display());
    let samples: Vec<i16> = ran
        .stdout
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let at = |seconds: f64| ((seconds * 8000.0) as usize).min(samples.len());
    let heard = samples[at(from)..at(to)].iter();
    heard.map(|sample| sample.unsigned_abs()).max().unwrap_or(0)
}

/// The colour of one point of the picture at `at` seconds.
fn colour(file: &Path, at: f64, x: usize, y: usize) -> [u8; 3] {
    let facts = probed(file);
    let ran = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-ss", &at.to_string(), "-i"])
        .arg(file)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    let at = (y * facts.frames.width as usize + x) * 3;
    [ran.stdout[at], ran.stdout[at + 1], ran.stdout[at + 2]]
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.2
}

#[test]
fn videos_of_one_form_are_joined_without_encoding_them_again() {
    let dir = tempfile::tempdir().unwrap();
    // a name the list has to quote
    let odd = dir.path().join("it's a 'copy'.mp4");
    std::fs::copy(SAMPLE, &odd).unwrap();
    let files = vec![PathBuf::from(SAMPLE), odd, PathBuf::from(SAMPLE)];
    let clips: Vec<Facts> = files.iter().map(|file| probed(file)).collect();
    let plain = self::clips(&files, &[false; 3]);
    assert_eq!(join::plan(&parts(&plain)), Plan::Copy);

    let (list, out) = (dir.path().join("list.txt"), dir.path().join("out.mp4"));
    std::fs::write(&list, join::list(&files)).unwrap();
    ffmpeg(&join::copy_args(&list, &out));

    let joined = probed(&out);
    let sum: f64 = clips.iter().map(|clip| clip.seconds).sum();
    assert!(
        close(joined.seconds, sum),
        "{} of {sum} seconds",
        joined.seconds
    );
    assert_eq!(
        joined.frames.setup, clips[0].frames.setup,
        "the pictures are the ones that went in"
    );
    assert!(joined.sound.is_some(), "the sound came along");
}

#[test]
fn videos_of_other_shapes_are_fitted_into_the_first_and_joined() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        PathBuf::from(SAMPLE),
        made(
            dir.path(),
            "tall.mp4",
            "c=red:size=96x160:rate=24",
            1.0,
            None,
        ),
        made(
            dir.path(),
            "wide.mp4",
            "c=blue:size=320x180:rate=30",
            1.5,
            Some("stereo"),
        ),
    ];
    let clips = clips(&files, &[false; 3]);
    let Plan::Fit(frame) = join::plan(&parts(&clips)) else {
        panic!("three shapes are fitted");
    };
    let out = dir.path().join("out.mp4");
    ffmpeg(&join::fit_args(&clips, &frame, &out));

    let joined = probed(&out);
    assert!(
        close(joined.seconds, 3.5),
        "{} of 3.5 seconds",
        joined.seconds
    );
    assert_eq!(
        (
            joined.frames.width,
            joined.frames.height,
            joined.frames.rate.as_str()
        ),
        (160, 96, "24/1"),
        "the frame of the first video"
    );
    let sound = joined
        .sound
        .expect("sound, with silence for the video that has none");
    assert_eq!(
        (sound.sample_rate, sound.layout.as_str()),
        (44100, "mono"),
        "the sound of the first video"
    );
    // the tall video stands in the middle of the frame, with black on both sides
    let [r, g, b] = colour(&out, 1.5, 80, 48);
    assert!(
        r > 200 && g < 60 && b < 60,
        "the middle is red: {r} {g} {b}"
    );
    for x in [5, 154] {
        let [r, g, b] = colour(&out, 1.5, x, 48);
        assert!(r < 40 && g < 40 && b < 40, "x={x} is black: {r} {g} {b}");
    }
    // the last one fills the frame: 320x180 and 160x96 are nearly the same shape
    let [r, g, b] = colour(&out, 3.0, 5, 48);
    assert!(b > 200 && r < 60 && g < 60, "blue to the edge: {r} {g} {b}");
}

#[test]
fn videos_without_any_sound_are_joined_without_a_sound_track() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        made(
            dir.path(),
            "a.mp4",
            "c=green:size=160x96:rate=24",
            1.0,
            None,
        ),
        made(dir.path(), "b.mp4", "c=red:size=96x160:rate=24", 0.5, None),
    ];
    let clips = clips(&files, &[false; 2]);
    let Plan::Fit(frame) = join::plan(&parts(&clips)) else {
        panic!("two shapes are fitted");
    };
    let out = dir.path().join("out.mp4");
    ffmpeg(&join::fit_args(&clips, &frame, &out));
    let joined = probed(&out);
    assert!(
        close(joined.seconds, 1.5),
        "{} of 1.5 seconds",
        joined.seconds
    );
    assert_eq!(joined.sound, None);
}

/// Makes a video that moves, of test pictures: `sound` is the layout of its sound track.
fn moving(dir: &Path, name: &str, picture: &str, seconds: f64, sound: Option<&str>) -> PathBuf {
    let file = dir.join(name);
    let mut args: Vec<String> = ["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"]
        .map(String::from)
        .to_vec();
    args.push(format!("{picture}:duration={seconds}"));
    if let Some(layout) = sound {
        args.extend(["-f", "lavfi", "-i"].map(String::from));
        args.push(format!(
            "sine=frequency=440:sample_rate=48000:duration={seconds}"
        ));
        args.extend(["-ac", if layout == "mono" { "1" } else { "2" }].map(String::from));
        args.extend(["-c:a", "aac"].map(String::from));
    }
    args.extend(["-pix_fmt", "yuv420p", "-c:v", "libx264"].map(String::from));
    let mut args: Vec<std::ffi::OsString> = args.into_iter().map(Into::into).collect();
    args.push(file.clone().into());
    ffmpeg(&args);
    file
}

#[test]
fn the_last_picture_stands_still_for_a_second_where_the_joined_video_pauses() {
    let dir = tempfile::tempdir().unwrap();
    // three shapes: the joined video pauses after the first and the last, not after the second
    let files = [
        PathBuf::from(SAMPLE),
        moving(
            dir.path(),
            "tall.mp4",
            "testsrc2=size=96x160:rate=24",
            1.0,
            None,
        ),
        moving(
            dir.path(),
            "wide.mp4",
            "testsrc=size=320x180:rate=30",
            1.5,
            Some("stereo"),
        ),
    ];
    let clips = clips(&files, &[true, false, true]);
    let Plan::Fit(frame) = join::plan(&parts(&clips)) else {
        panic!("three shapes are fitted");
    };
    let out = dir.path().join("out.mp4");
    ffmpeg(&join::fit_args(&clips, &frame, &out));

    let joined = probed(&out);
    assert!(
        close(joined.seconds, 5.5),
        "1 + 1 + 1.5 seconds and two pauses of a second: {}",
        joined.seconds
    );
    assert_eq!(
        (joined.frames.width, joined.frames.height),
        (160, 96),
        "the frame of the first video"
    );

    // 24 pictures a second: the first video, its pause, the second, the third, its pause
    let shown = pictures(&out);
    assert_eq!(shown.len(), 132, "5.5 seconds of pictures");
    let (first, second, third) = (0..24, 48..72, 72..108);
    for moves in [first.clone(), second.clone(), third.clone()] {
        let (before, last) = (&shown[moves.end - 1 - QUARTER], &shown[moves.end - 1]);
        assert!(
            apart(before, last) > MOVED,
            "the video moves to its end at {}: {}",
            moves.end,
            apart(before, last)
        );
    }
    for pause in [first.end..second.start, third.end..132] {
        let last = &shown[pause.start - 1];
        for at in [pause.start, pause.start + 11, pause.end - 1] {
            assert!(
                apart(last, &shown[at]) < STILL,
                "picture {at} is the last one of the video before it: {}",
                apart(last, &shown[at])
            );
        }
    }
    assert!(
        apart(&shown[second.start - 1], &shown[second.start]) > MOVED,
        "after the pause the next video begins"
    );
    assert!(
        apart(&shown[second.end - 1], &shown[third.start]) > MOVED,
        "where the joined video does not pause, the next video begins at once"
    );

    // the sound: the first video's, silence while it pauses and through the second video,
    // which has none, the third video's, silence again
    assert!(loudest(&out, 0.2, 0.8) > 1000, "the first video is heard");
    assert!(
        loudest(&out, 1.2, 2.8) < 50,
        "silence in the pause, and in the video without sound: {}",
        loudest(&out, 1.2, 2.8)
    );
    assert!(loudest(&out, 3.2, 4.3) > 1000, "the third video is heard");
    assert!(
        loudest(&out, 4.7, 5.4) < 50,
        "silence in the last pause: {}",
        loudest(&out, 4.7, 5.4)
    );
}

#[test]
fn videos_of_one_form_pause_only_where_they_are_asked_to() {
    let dir = tempfile::tempdir().unwrap();
    let files = vec![PathBuf::from(SAMPLE); 3];
    let clips = clips(&files, &[false, true, false]);
    let Plan::Fit(frame) = join::plan(&parts(&clips)) else {
        panic!("a pause is made of new pictures");
    };
    let out = dir.path().join("out.mp4");
    ffmpeg(&join::fit_args(&clips, &frame, &out));

    let joined = probed(&out);
    assert!(
        close(joined.seconds, 4.0),
        "three seconds and one pause: {}",
        joined.seconds
    );
    let shown = pictures(&out);
    assert_eq!(shown.len(), 96);
    assert!(
        apart(&shown[23], &shown[24]) > MOVED,
        "no pause after the first: the second begins at once"
    );
    for at in [48, 60, 71] {
        assert!(
            apart(&shown[47], &shown[at]) < STILL,
            "picture {at} is the last one of the second video: {}",
            apart(&shown[47], &shown[at])
        );
    }
    assert!(apart(&shown[71], &shown[72]) > MOVED, "then the third");
    assert!(
        apart(&shown[95 - QUARTER], &shown[95]) > MOVED,
        "the third moves to the end of the joined video"
    );
    assert!(loudest(&out, 1.2, 1.8) > 1000, "the second video is heard");
    assert!(
        loudest(&out, 2.2, 2.8) < 50,
        "silence in the pause: {}",
        loudest(&out, 2.2, 2.8)
    );
    assert!(loudest(&out, 3.2, 3.8) > 1000, "the third video is heard");
}

/// When the picture track and the sound track of a video end, in seconds from its start.
fn tracks(file: &Path) -> (f64, f64) {
    let end = |track: &str| -> f64 {
        let ran = Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", track, "-show_entries"])
            .args(["stream=start_time,duration", "-of", "csv=p=0"])
            .arg(file)
            .output()
            .unwrap();
        let told = String::from_utf8_lossy(&ran.stdout);
        let numbers = told.trim().split(',');
        numbers.map(|n| n.parse::<f64>().unwrap()).sum()
    };
    (end("v:0"), end("a:0"))
}

#[test]
fn the_sound_of_a_video_that_pauses_lasts_as_long_as_its_picture() {
    let dir = tempfile::tempdir().unwrap();
    // a video whose sound ends half a second before its picture
    let short = dir.path().join("short.mp4");
    let mut args: Vec<std::ffi::OsString> = [
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x96:rate=24:duration=1.5",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=44100:duration=1",
        "-ac",
        "1",
        "-c:a",
        "aac",
        "-pix_fmt",
        "yuv420p",
        "-c:v",
        "libx264",
    ]
    .map(Into::into)
    .to_vec();
    args.push(short.clone().into());
    ffmpeg(&args);
    // paused after, and the last of the joined video: nothing follows that would fill it up
    for files in [
        vec![short.clone()],
        vec![PathBuf::from(SAMPLE), short.clone()],
    ] {
        let pauses = vec![true; files.len()];
        let clips = clips(&files, &pauses);
        let Plan::Fit(frame) = join::plan(&parts(&clips)) else {
            panic!("a pause is made of new pictures");
        };
        let out = dir.path().join("out.mp4");
        ffmpeg(&join::fit_args(&clips, &frame, &out));
        let (picture, sound) = tracks(&out);
        #[allow(clippy::cast_precision_loss)]
        let whole = 2.5 + 2.0 * (files.len() - 1) as f64;
        assert!(close(picture, whole), "{picture} of {whole} seconds");
        assert!(
            (picture - sound).abs() < 0.1,
            "the sound track ends with the picture track: {sound} of {picture}"
        );
        assert!(
            loudest(&out, whole - 1.4, whole - 0.1) < 50,
            "silent from where its sound ends to the end of the pause"
        );
    }
}

#[test]
fn a_video_whose_sound_begins_late_is_paused_after_for_a_second_all_the_same() {
    let dir = tempfile::tempdir().unwrap();
    // a second of pictures; its sound begins almost half a second in and ends before them
    let late = dir.path().join("late.mp4");
    let mut args: Vec<std::ffi::OsString> = [
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x96:rate=24:duration=1",
        "-itsoffset",
        "0.477",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=44100:duration=0.4",
        "-ac",
        "1",
        "-c:a",
        "aac",
        "-pix_fmt",
        "yuv420p",
        "-c:v",
        "libx264",
    ]
    .map(Into::into)
    .to_vec();
    args.push(late.clone().into());
    ffmpeg(&args);
    let files = vec![late, PathBuf::from(SAMPLE)];
    let clips = clips(&files, &[true, true]);
    assert!(close(clips[0].1.facts.seconds, 1.0), "a second long");
    let Plan::Fit(frame) = join::plan(&parts(&clips)) else {
        panic!("a pause is made of new pictures");
    };
    let out = dir.path().join("out.mp4");
    ffmpeg(&join::fit_args(&clips, &frame, &out));

    let (picture, sound) = tracks(&out);
    assert!(
        (picture - 4.0).abs() < 0.05,
        "two seconds of videos and two of pauses: {picture}"
    );
    assert!((picture - sound).abs() < 0.1, "{sound} of {picture}");
    let shown = pictures(&out);
    assert_eq!(shown.len(), 96);
    assert!(
        apart(&shown[23], &shown[47]) < STILL,
        "the first video stands still for its second"
    );
    assert!(
        apart(&shown[47], &shown[48]) > MOVED,
        "and the second video begins when that second is over"
    );
}
