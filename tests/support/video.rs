//! What the tests see in a video: its pictures, one by one. Needs `ffmpeg` on `PATH`.
use std::{path::Path, process::Command};

/// A picture that stands still is the same picture, but for what the encoder does to it:
/// such pictures were 0.09 apart at most when this was written.
pub const STILL: f64 = 0.3;
/// Pictures of a video that moves, a quarter of a second from each other, are further apart
/// than this (2.8 and more), and so are the pictures of two videos (10 and more).
pub const MOVED: f64 = 1.0;
/// A quarter of a second of the test videos, in pictures.
pub const QUARTER: usize = 6;

/// Every picture of a video `width` wide and `height` high, as its red, green and blue
/// values: the pictures the file holds, none repeated or left out to keep a rate.
pub fn pictures(file: &Path, width: u32, height: u32) -> Vec<Vec<u8>> {
    let ran = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(file)
        .args(["-fps_mode", "passthrough", "-f", "rawvideo"])
        .args(["-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    assert!(ran.status.success(), "the pictures of {}", file.display());
    let size = (width * height * 3) as usize;
    ran.stdout.chunks_exact(size).map(<[u8]>::to_vec).collect()
}

/// How far two pictures are apart: the mean difference of their values, of 255.
pub fn apart(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    #[allow(clippy::cast_precision_loss)]
    let mean = sum as f64 / a.len() as f64;
    mean
}
