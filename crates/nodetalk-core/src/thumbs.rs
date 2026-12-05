//! Image thumbnails for file offers (T-909, docs/PROTOCOL.md §14.6):
//! JPEG, at most 320 px on the long side and 32 KiB.

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use std::io::Cursor;
use std::path::Path;

/// Longest side of a thumbnail.
pub const MAX_SIDE: u32 = 320;
/// Largest encoded thumbnail.
pub const MAX_BYTES: usize = 32 * 1024;
/// Larger files are not decoded for a thumbnail (memory, time).
const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;
/// Larger pictures are not decoded at all (decompression bombs).
const MAX_PIXELS: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumb {
    pub jpeg: Vec<u8>,
    /// Size of the original picture.
    pub width: u32,
    pub height: u32,
}

const IMAGE_EXT: [&str; 7] = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "jfif"];

/// Whether a file name looks like a picture we can thumbnail.
pub fn is_image_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXT.contains(&e.to_ascii_lowercase().as_str()))
}

fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_alloc = Some(MAX_PIXELS * 4);
    l
}

/// A thumbnail of the picture at `path`, or `None` if it is not one we
/// can read (or too big to bother).
pub fn make(path: &Path) -> Option<Thumb> {
    if !is_image_name(&path.to_string_lossy()) {
        return None;
    }
    if std::fs::metadata(path).ok()?.len() > MAX_SOURCE_BYTES {
        return None;
    }
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().ok()?;
    // Phones store the sensor's pixels and the turn in EXIF: show it upright.
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    let (width, height) = (img.width(), img.height());
    let small = if width.max(height) > MAX_SIDE {
        img.resize(MAX_SIDE, MAX_SIDE, FilterType::Triangle)
    } else {
        img
    };
    let rgb = DynamicImage::ImageRgb8(small.to_rgb8());
    for quality in [80u8, 65, 50, 35, 20] {
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, quality)
            .encode_image(&rgb)
            .ok()?;
        if out.len() <= MAX_BYTES {
            return Some(Thumb {
                jpeg: out,
                width,
                height,
            });
        }
    }
    None
}

/// Checks a received thumbnail: small, decodable, within the size limit.
/// Returns its own dimensions.
pub fn check(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return None;
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Jpeg | image::ImageFormat::WebP)
    ) {
        return None;
    }
    reader.limits(limits());
    let img = reader.decode().ok()?;
    (img.width().max(img.height()) <= MAX_SIDE && img.width() > 0 && img.height() > 0)
        .then_some((img.width(), img.height()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbImage};

    fn write(dir: &Path, name: &str, w: u32, h: u32, fmt: ImageFormat) -> std::path::PathBuf {
        // Noisy content so the JPEG does not compress to nothing.
        let img = RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([
                (x * 7 % 256) as u8,
                (y * 13 % 256) as u8,
                ((x ^ y) % 256) as u8,
            ])
        });
        let path = dir.join(name);
        img.save_with_format(&path, fmt).unwrap();
        path
    }

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nt-thumbs-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn big_pictures_shrink_to_320_and_32_kib() {
        let dir = tmp("big");
        let t = make(&write(&dir, "photo.png", 1600, 900, ImageFormat::Png)).unwrap();
        assert_eq!(
            (t.width, t.height),
            (1600, 900),
            "original size is reported"
        );
        assert!(t.jpeg.len() <= MAX_BYTES);
        let (w, h) = check(&t.jpeg).unwrap();
        assert_eq!((w, h), (320, 180));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn small_pictures_keep_their_size_and_non_images_are_skipped() {
        let dir = tmp("small");
        let t = make(&write(&dir, "icon.jpg", 40, 30, ImageFormat::Jpeg)).unwrap();
        assert_eq!(check(&t.jpeg), Some((40, 30)));
        let text = dir.join("notes.png");
        std::fs::write(&text, b"not a png").unwrap();
        assert_eq!(make(&text), None);
        let doc = dir.join("report.pdf");
        std::fs::write(&doc, b"%PDF").unwrap();
        assert_eq!(make(&doc), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn phone_photos_are_turned_upright() {
        use image::ImageEncoder;
        // A phone keeps the sensor's landscape pixels and says "turn 90°
        // clockwise" in EXIF (Orientation = 6).
        let exif = [
            b'I', b'I', 42, 0, 8, 0, 0, 0, // TIFF header, IFD at 8
            1, 0, // one entry
            0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, // Orientation = 6
            0, 0, 0, 0, // no next IFD
        ];
        let dir = tmp("exif");
        let path = dir.join("photo.jpg");
        let img = RgbImage::from_fn(600, 200, |x, _| image::Rgb([(x % 256) as u8, 0, 0]));
        let mut out = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut out, 80);
        enc.set_exif_metadata(exif.to_vec()).unwrap();
        enc.write_image(img.as_raw(), 600, 200, image::ExtendedColorType::Rgb8)
            .unwrap();
        std::fs::write(&path, out).unwrap();

        let t = make(&path).unwrap();
        assert_eq!((t.width, t.height), (200, 600), "size as seen");
        assert_eq!(check(&t.jpeg), Some((107, 320)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn received_thumbnails_are_checked() {
        assert_eq!(check(b""), None);
        assert_eq!(check(&vec![0xff; MAX_BYTES + 1]), None);
        assert_eq!(check(b"garbage"), None);
        // A PNG is not an accepted thumbnail format.
        let mut png = Vec::new();
        RgbImage::new(4, 4)
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        assert_eq!(check(&png), None);
        // Too large in pixels.
        let mut big = Vec::new();
        RgbImage::new(400, 10)
            .write_to(&mut Cursor::new(&mut big), ImageFormat::Jpeg)
            .unwrap();
        assert_eq!(check(&big), None);
        assert!(is_image_name("A.JPEG") && !is_image_name("a.txt"));
    }
}
