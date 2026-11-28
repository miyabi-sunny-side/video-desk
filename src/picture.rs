//! Pictures the user hands in: what they are, a small copy for the page and one for the LLM.
use base64::Engine;
use image::{ImageDecoder, ImageFormat, ImageReader, imageops::FilterType, metadata::Orientation};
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
    /// The size the picture is seen at: a picture that says it is to be turned by a quarter
    /// has its sides the other way round in its file.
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
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let (width, height) = decoder.dimensions();
    // ComfyUI loads a picture turned the way its EXIF data says: that is its shape
    let quarter = matches!(
        decoder.orientation(),
        Ok(Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH)
    );
    let (width, height) = if quarter {
        (height, width)
    } else {
        (width, height)
    };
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

/// A JPEG copy of the picture that fits within `edge`, turned the way its EXIF data says, as
/// ComfyUI turns it: the copy is upright, and says nothing of how it was turned.
pub fn jpeg(bytes: &[u8], edge: u32) -> Result<Vec<u8>, String> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_decoder()
        .map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    picture.apply_orientation(orientation);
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

/// Decodes a picture, applies EXIF orientation so it stands upright, and re-encodes as PNG,
/// returning `(png_bytes, width, height)`.
pub fn png(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP)
    ) {
        return Err("not a PNG, JPEG or WebP picture".into());
    }
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    picture.apply_orientation(orientation);
    let (width, height) = (picture.width(), picture.height());
    let mut out = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((out, width, height))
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

    /// A JPEG that says, in its EXIF data, how it is to be turned to be seen upright.
    fn turned(width: u32, height: u32, orientation: u8) -> Vec<u8> {
        exif(&png(width, height), orientation)
    }

    /// `picture` as a JPEG that says, in its EXIF data, how it is to be turned.
    fn exif(picture: &[u8], orientation: u8) -> Vec<u8> {
        let plain = jpeg(picture, 4096).expect("jpeg");
        // an APP1 segment with one tag, Orientation, right after the start of the image
        let mut exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        exif.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
        let mut out = plain[..2].to_vec();
        out.extend([0xff, 0xe1]);
        out.extend(u16::try_from(exif.len() + 2).expect("short").to_be_bytes());
        out.extend(exif);
        out.extend(&plain[2..]);
        out
    }

    #[test]
    fn a_picture_has_the_size_it_is_seen_at() {
        // a camera held upright writes the picture lying on its side, and says so
        assert_eq!(
            inspect(&turned(40, 20, 6)).map(|kind| (kind.width, kind.height)),
            Ok((20, 40)),
            "turned by a quarter: the sides change places"
        );
        assert_eq!(
            inspect(&turned(40, 20, 8)).map(|kind| (kind.width, kind.height)),
            Ok((20, 40))
        );
        for upright in [1, 3] {
            assert_eq!(
                inspect(&turned(40, 20, upright)).map(|kind| (kind.width, kind.height)),
                Ok((40, 20)),
                "orientation {upright}"
            );
        }
    }

    /// A PNG whose left half is red and right half blue.
    fn halves(width: u32, height: u32) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                image::Rgb([255, 0, 0])
            } else {
                image::Rgb([0, 0, 255])
            }
        });
        let mut out = Vec::new();
        picture
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .expect("encode");
        out
    }

    #[test]
    fn the_copies_of_a_turned_picture_are_upright() {
        // a camera held upright writes the picture lying on its side, and says so: the copies
        // the page and the LLM see are turned the way it says, as ComfyUI turns it
        for (orientation, top) in [(6, "red"), (8, "blue")] {
            let copy = jpeg(&exif(&halves(40, 20), orientation), 100).expect("jpeg");
            assert_eq!(
                inspect(&copy).map(|kind| (kind.width, kind.height)),
                Ok((20, 40)),
                "orientation {orientation}"
            );
            let seen = image::load_from_memory(&copy).expect("a picture").to_rgb8();
            let [r, _, b] = seen.get_pixel(10, 5).0;
            let shown = if r > b { "red" } else { "blue" };
            assert_eq!(shown, top, "the top of orientation {orientation}");
        }
        let upright = jpeg(&exif(&halves(40, 20), 1), 100).expect("jpeg");
        assert_eq!(
            inspect(&upright).map(|kind| (kind.width, kind.height)),
            Ok((40, 20)),
            "a JPEG that is upright already"
        );
        let mut webp = Vec::new();
        image::load_from_memory(&halves(40, 20))
            .expect("a picture")
            .write_to(&mut Cursor::new(&mut webp), ImageFormat::WebP)
            .expect("encode");
        let copy = jpeg(&webp, 100).expect("jpeg");
        assert_eq!(
            inspect(&copy).map(|kind| (kind.width, kind.height)),
            Ok((40, 20)),
            "a WebP"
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
