//! Pictures the user hands in: what they are, a small copy for the page and one for the LLM.
use base64::Engine;
use image::{ImageFormat, ImageReader, imageops::FilterType};
use sha2::{Digest, Sha256};
use std::{fmt::Write as _, io::Cursor};

/// The longest edge of the copy the page shows.
pub const THUMB_EDGE: u32 = 360;
/// The longest edge of the copy the LLM looks at; larger ones only take longer to read.
pub const SIGHT_EDGE: u32 = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// The extension the file is kept under.
    pub ext: &'static str,
    pub width: u32,
    pub height: u32,
}

/// What `bytes` are, or why they cannot be used as a picture.
pub fn inspect(bytes: &[u8]) -> Result<Kind, String> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let ext = match reader.format() {
        Some(ImageFormat::Png) => "png",
        Some(ImageFormat::Jpeg) => "jpg",
        Some(ImageFormat::WebP) => "webp",
        _ => return Err("not a PNG, JPEG or WebP picture".into()),
    };
    let (width, height) = reader.into_dimensions().map_err(|e| e.to_string())?;
    Ok(Kind { ext, width, height })
}

/// The size that fits within `edge` on its longer side. Small pictures are not enlarged.
#[must_use]
pub fn fit_within(width: u32, height: u32, edge: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= edge {
        return (width, height);
    }
    let scale = |side: u32| {
        let scaled = u64::from(side) * u64::from(edge) / u64::from(longest);
        u32::try_from(scaled).unwrap_or(edge).max(1)
    };
    (scale(width), scale(height))
}

/// A JPEG copy of the picture that fits within `edge`.
pub fn jpeg(bytes: &[u8], edge: u32) -> Result<Vec<u8>, String> {
    let picture = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (width, height) = fit_within(picture.width(), picture.height(), edge);
    let small = if (width, height) == (picture.width(), picture.height()) {
        picture
    } else {
        picture.resize_exact(width, height, FilterType::Triangle)
    };
    let mut out = Vec::new();
    // JPEG has no transparency; to_rgb8 drops it
    image::DynamicImage::ImageRgb8(small.to_rgb8())
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// A JPEG as a `data:` URL, the form the LLM's API takes pictures in.
#[must_use]
pub fn data_url(jpeg: &[u8]) -> String {
    format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    )
}

/// The name a picture is uploaded to ComfyUI under. The same picture gets the same name, so a
/// reference sheet used for many videos is kept once.
#[must_use]
pub fn upload_name(bytes: &[u8], ext: &str) -> String {
    let mut name = String::from("video-desk-");
    for byte in Sha256::digest(bytes).iter().take(8) {
        let _ = write!(name, "{byte:02x}");
    }
    format!("{name}.{ext}")
}

/// The extension a kept picture has; uploads carry it on.
#[must_use]
pub fn ext(file: &str) -> &str {
    file.rsplit_once('.').map_or("png", |(_, ext)| ext)
}

/// A picture that shows nothing: one transparent pixel, as a PNG. It is written over a
/// picture that has to go from a place where files cannot be removed.
#[must_use]
pub fn blank() -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::new(1, 1)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .expect("one pixel is a PNG");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upload_carries_the_extension_of_the_kept_picture() {
        assert_eq!(ext("first.png"), "png");
        assert_eq!(ext("ref2.webp"), "webp");
        assert_eq!(ext("last.thumb.jpg"), "jpg");
        assert_eq!(ext("first"), "png", "the kind most pictures are");
    }

    #[test]
    fn the_empty_picture_is_one_pixel_that_shows_nothing() {
        let blank = blank();
        assert_eq!(
            inspect(&blank),
            Ok(Kind {
                ext: "png",
                width: 1,
                height: 1
            })
        );
        let pixel = image::load_from_memory(&blank)
            .expect("a picture")
            .to_rgba8();
        assert_eq!(pixel.get_pixel(0, 0).0, [0, 0, 0, 0]);
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::from_pixel(width, height, image::Rgba([200, 30, 30, 128]))
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .expect("encode");
        out
    }

    #[test]
    fn a_picture_is_known_by_its_content() {
        assert_eq!(
            inspect(&png(40, 20)),
            Ok(Kind {
                ext: "png",
                width: 40,
                height: 20
            })
        );
        let jpg = jpeg(&png(40, 20), 100).expect("jpeg");
        assert_eq!(
            inspect(&jpg),
            Ok(Kind {
                ext: "jpg",
                width: 40,
                height: 20
            })
        );
    }

    #[test]
    fn anything_else_is_refused() {
        for bytes in [
            &b""[..],
            b"hello",
            b"GIF89a\x01\x00\x01\x00",
            &png(4, 4)[..20],
        ] {
            assert!(inspect(bytes).is_err(), "accepted {bytes:?}");
        }
    }

    #[test]
    fn the_longer_side_is_brought_within_the_edge() {
        assert_eq!(fit_within(2720, 1536, 1024), (1024, 578));
        assert_eq!(fit_within(1536, 2720, 1024), (578, 1024));
        assert_eq!(fit_within(800, 600, 1024), (800, 600), "not enlarged");
        assert_eq!(fit_within(5000, 1, 100), (100, 1), "never zero");
    }

    #[test]
    fn the_copy_is_a_smaller_jpeg() {
        let copy = jpeg(&png(400, 200), 100).expect("jpeg");
        assert_eq!(
            inspect(&copy),
            Ok(Kind {
                ext: "jpg",
                width: 100,
                height: 50
            })
        );
        assert!(data_url(&copy).starts_with("data:image/jpeg;base64,/9j/"));
    }

    #[test]
    fn the_same_picture_is_uploaded_under_the_same_name() {
        let (a, b) = (png(4, 4), png(5, 4));
        assert_eq!(upload_name(&a, "png"), upload_name(&a, "png"));
        assert_ne!(upload_name(&a, "png"), upload_name(&b, "png"));
        let name = upload_name(&a, "png");
        let (stem, ext) = name.rsplit_once('.').expect("an extension");
        assert_eq!(ext, "png");
        assert!(
            stem.starts_with("video-desk-") && stem.len() == 27,
            "{name}"
        );
    }
}
