//! What `ffmpeg` makes of the arguments `join` writes. Needs `ffmpeg` and `ffprobe` on `PATH`.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use video::{MOVED, QUARTER, apart};
use video_desk::join::{self, Facts, Plan};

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

/// The videos as they are joined: each file, with what `ffprobe` tells of it.
fn clips(files: &[PathBuf]) -> Vec<(PathBuf, Facts)> {
    files
        .iter()
        .map(|file| (file.clone(), probed(file)))
        .collect()
}

fn parts(clips: &[(PathBuf, Facts)]) -> Vec<Facts> {
    clips.iter().map(|(_, facts)| facts.clone()).collect()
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

/// Whether two lengths, in seconds, are no more than a picture apart at 24 pictures a second.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1.0 / 24.0 + 1e-6
}

#[test]
fn videos_of_one_form_are_joined_without_encoding_them_again() {
    let dir = tempfile::tempdir().unwrap();
    // a name the list has to quote
    let odd = dir.path().join("it's a 'copy'.mp4");
    std::fs::copy(SAMPLE, &odd).unwrap();
    let files = vec![PathBuf::from(SAMPLE), odd, PathBuf::from(SAMPLE)];
    let clips: Vec<Facts> = files.iter().map(|file| probed(file)).collect();
    assert_eq!(join::plan(&clips), Plan::Copy);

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
    // 24 pictures a second: each video from its first picture to its last, and the next one
    // at once
    let shown = pictures(&out);
    assert_eq!(shown.len(), 72, "three seconds of pictures");
    for start in [24, 48] {
        assert!(
            apart(&shown[start - 1], &shown[start]) > MOVED,
            "the next video begins at once at {start}"
        );
    }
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
    let clips = clips(&files);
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
    let clips = clips(&files);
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

/// Makes a blue video of `frames` pictures at `rate` a second whose very last picture is
/// `last`.
fn ending(dir: &Path, name: &str, rate: &str, frames: u32, last: &str) -> PathBuf {
    let file = dir.join(name);
    let end = frames - 1;
    let picture = format!(
        "color=c=blue:size=160x96:rate={rate},trim=end_frame={frames},drawbox=c={last}:t=fill:enable=eq(n\\,{end})"
    );
    let args = [
        "-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", &picture,
    ]
    .into_iter()
    .chain(["-pix_fmt", "yuv420p", "-c:v", "libx264"])
    .map(std::ffi::OsString::from)
    .chain([file.clone().into_os_string()])
    .collect::<Vec<_>>();
    ffmpeg(&args);
    file
}

/// The colour a picture shows in its middle, as the nearest of the colours the tests use.
fn named(picture: &[u8], width: usize, height: usize) -> &'static str {
    let at = (height / 2 * width + width / 2) * 3;
    let shown = &picture[at..at + 3];
    let colours = [
        ("blue", [0, 0, 255]),
        ("red", [255, 0, 0]),
        ("lime", [0, 255, 0]),
        ("yellow", [255, 255, 0]),
        ("magenta", [255, 0, 255]),
    ];
    let far = |rgb: [u8; 3]| -> u32 {
        (shown.iter().zip(rgb))
            .map(|(a, b)| u32::from(a.abs_diff(b)).pow(2))
            .sum()
    };
    colours.iter().min_by_key(|(_, rgb)| far(*rgb)).unwrap().0
}

#[test]
fn the_last_picture_of_every_video_is_kept_when_it_is_brought_to_another_frame_rate() {
    let dir = tempfile::tempdir().unwrap();
    // the rates and lengths that left the last picture out when they were brought to 24
    let files = [
        ending(dir.path(), "first.mp4", "24", 24, "red"),
        ending(dir.path(), "thirty.mp4", "30", 33, "lime"),
        ending(dir.path(), "forty-eight.mp4", "48", 50, "yellow"),
        ending(dir.path(), "sixty.mp4", "60", 61, "magenta"),
    ];
    let clips = clips(&files);
    let Plan::Fit(frame) = join::plan(&parts(&clips)) else {
        panic!("other frame rates are fitted");
    };
    let out = dir.path().join("out.mp4");
    ffmpeg(&join::fit_args(&clips, &frame, &out));

    let shown = pictures(&out);
    let mut seen: Vec<&str> = shown.iter().map(|p| named(p, 160, 96)).collect();
    seen.dedup();
    assert_eq!(
        seen,
        [
            "blue", "red", "blue", "lime", "blue", "yellow", "blue", "magenta"
        ],
        "each video to its last picture, and the next one after it"
    );
    // a video brought to 24 a second lasts a whole number of pictures: not shorter than it
    // was, and less than a picture longer
    let sum: f64 = clips.iter().map(|(_, facts)| facts.seconds).sum();
    let joined = probed(&out).seconds;
    #[allow(clippy::cast_precision_loss)]
    let most = sum + files.len() as f64 / 24.0;
    assert!(
        joined > sum - 1e-3 && joined < most,
        "{joined} of {sum} seconds"
    );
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
fn where_one_video_ends_the_next_begins_when_they_are_fitted_into_one_frame() {
    let dir = tempfile::tempdir().unwrap();
    // three shapes, of three lengths; the second has no sound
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
    let clips = clips(&files);
    let Plan::Fit(frame) = join::plan(&parts(&clips)) else {
        panic!("three shapes are fitted");
    };
    let out = dir.path().join("out.mp4");
    ffmpeg(&join::fit_args(&clips, &frame, &out));

    let sum: f64 = clips.iter().map(|(_, facts)| facts.seconds).sum();
    let joined = probed(&out);
    assert!(
        close(joined.seconds, sum),
        "1 + 1 + 1.5 seconds and nothing more: {} of {sum}",
        joined.seconds
    );
    let (picture, sound) = tracks(&out);
    assert!(close(picture, 3.5), "{picture} seconds of pictures");
    assert!(
        sound <= picture + 1.0 / 24.0,
        "no silence goes on after the pictures: {sound} of {picture}"
    );

    // 24 pictures a second: the first video, the second, the third, one after the other
    let shown = pictures(&out);
    assert_eq!(shown.len(), 84, "3.5 seconds of pictures");
    for (start, end) in [(0, 24), (24, 48), (48, 84)] {
        assert!(
            apart(&shown[end - 1 - QUARTER], &shown[end - 1]) > MOVED,
            "the video moves to its end at {end}"
        );
        if start > 0 {
            assert!(
                apart(&shown[start - 1], &shown[start]) > MOVED,
                "the next video begins at once at {start}"
            );
        }
    }
    // the sound: the first video's, silence through the second, which has none, the third's
    assert!(loudest(&out, 0.2, 0.8) > 1000, "the first video is heard");
    assert!(
        loudest(&out, 1.2, 1.8) < 50,
        "silence in the video without sound: {}",
        loudest(&out, 1.2, 1.8)
    );
    assert!(loudest(&out, 2.2, 3.3) > 1000, "the third video is heard");
}
