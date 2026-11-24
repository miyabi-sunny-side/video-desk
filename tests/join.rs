//! What `ffmpeg` makes of the arguments `join` writes. Needs `ffmpeg` and `ffprobe` on `PATH`.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use video_desk::join::{self, Facts, Plan};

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
    let clips: Vec<(PathBuf, Facts)> = files
        .iter()
        .map(|file| (file.clone(), probed(file)))
        .collect();
    let facts: Vec<Facts> = clips.iter().map(|(_, facts)| facts.clone()).collect();
    let Plan::Fit(frame) = join::plan(&facts) else {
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
    let clips: Vec<(PathBuf, Facts)> = files
        .iter()
        .map(|file| (file.clone(), probed(file)))
        .collect();
    let facts: Vec<Facts> = clips.iter().map(|(_, facts)| facts.clone()).collect();
    let Plan::Fit(frame) = join::plan(&facts) else {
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
