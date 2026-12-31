use crate::avif_dec;
use crate::color;
use crate::processor::{
    detect_source_format, CopyrightMetadata, DetectedFormat, ExifTagEntry, ImageMetadataInfo,
};
use crate::xml_reader::XmlReader;
use exif::{In, Reader as ExifReader, Tag};
use image::{ImageDecoder, ImageReader};
use quick_xml::escape::unescape;
use quick_xml::events::Event;
use std::fs;
use std::io::Cursor;
use std::path::Path;

/// Reads the primary EXIF Orientation tag (1..=8) from raw image bytes.
pub(crate) fn read_exif_orientation(bytes: &[u8]) -> Option<u32> {
    let mut cursor = Cursor::new(bytes);
    let exif = ExifReader::new().read_from_container(&mut cursor).ok()?;
    let field = exif.get_field(Tag::Orientation, In::PRIMARY)?;
    field.value.get_uint(0)
}

pub(crate) fn read_copyright_metadata(bytes: &[u8]) -> CopyrightMetadata {
    let mut cursor = Cursor::new(bytes);
    let Ok(exif) = ExifReader::new().read_from_container(&mut cursor) else {
        return CopyrightMetadata::default();
    };
    let clean_field = |tag: Tag| -> Option<String> {
        let field = exif.get_field(tag, In::PRIMARY)?;
        let raw = field.display_value().to_string();
        let trimmed = raw.trim().trim_matches('"').trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    };
    CopyrightMetadata {
        artist: clean_field(Tag::Artist),
        copyright: clean_field(Tag::Copyright),
    }
}

fn parse_svg_len_attr(val: &str) -> Option<u32> {
    let cleaned = val.trim();
    let num_end = cleaned
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(cleaned.len());
    let num_str = &cleaned[..num_end];
    if num_str.is_empty() {
        return None;
    }
    let parsed = num_str.parse::<f64>().ok()?;
    if parsed.is_finite() && parsed >= 1.0 {
        Some(parsed.round() as u32)
    } else {
        None
    }
}

/// Extracts nominal `(width, height)` from SVG `viewBox` or `width`/`height` attributes, falling back to `(800, 600)`.
pub fn parse_svg_dimensions(bytes: &[u8]) -> (u32, u32) {
    declared_svg_dimensions(bytes).unwrap_or((800, 600))
}

fn declared_svg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut reader = XmlReader::new(text);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let raw_name = e.name();
                let tag = raw_name.as_ref();
                let local = tag.rsplit_once(':').map(|(_, n)| n).unwrap_or(tag);
                if local.eq_ignore_ascii_case("svg") {
                    let mut attr_w = None;
                    let mut attr_h = None;
                    let mut vb_dims = None;

                    for attr in e.attributes().flatten() {
                        let k = attr.key.as_ref();
                        let Ok(v) = unescape(&attr.value) else {
                            continue;
                        };
                        if k.eq_ignore_ascii_case("width") && !v.trim().ends_with('%') {
                            attr_w = parse_svg_len_attr(&v);
                        } else if k.eq_ignore_ascii_case("height") && !v.trim().ends_with('%') {
                            attr_h = parse_svg_len_attr(&v);
                        } else if k.eq_ignore_ascii_case("viewBox") {
                            let nums: Vec<f64> = v
                                .split(|c: char| c.is_ascii_whitespace() || c == ',')
                                .filter(|s| !s.is_empty())
                                .filter_map(|s| s.parse::<f64>().ok())
                                .collect();
                            if nums.len() == 4
                                && nums[2].is_finite()
                                && nums[3].is_finite()
                                && nums[2] >= 1.0
                                && nums[3] >= 1.0
                            {
                                vb_dims = Some((nums[2].round() as u32, nums[3].round() as u32));
                            }
                        }
                    }

                    if let (Some(w), Some(h)) = (attr_w, attr_h) {
                        return Some((w, h));
                    }
                    return vb_dims;
                }
            }
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
    }
}

/// Upright `(width, height)` of an image file, read without decoding its pixels.
/// `None` when the file cannot be read or does not declare a size.
pub fn read_display_dimensions(path: &Path) -> Option<(u32, u32)> {
    let bytes = fs::read(path).ok()?;
    let (w, h, decoder_orientation) = match detect_source_format(&bytes, Some(path)) {
        DetectedFormat::Svg => return declared_svg_dimensions(&bytes),
        // The size declared by a HEIC file already includes its rotation.
        DetectedFormat::Heic => {
            let meta = heif_oxide::read_metadata(&bytes).ok()?;
            return Some((meta.width, meta.height));
        }
        DetectedFormat::Avif => {
            let (w, h) = avif_dec::probe_avif_dimensions(&bytes).ok()?;
            (w, h, None)
        }
        _ => {
            let mut decoder = ImageReader::new(Cursor::new(&bytes))
                .with_guessed_format()
                .ok()?
                .into_decoder()
                .ok()?;
            let (w, h) = decoder.dimensions();
            (w, h, decoder.orientation().ok())
        }
    };
    let orientation = read_exif_orientation(&bytes)
        .or_else(|| decoder_orientation.map(|o| u32::from(o.to_exif())));
    // EXIF orientations 5 to 8 turn the picture on its side.
    Some(if matches!(orientation, Some(5..=8)) {
        (h, w)
    } else {
        (w, h)
    })
}

/// Inspects metadata and EXIF tags for display in the inspector modal.
pub fn inspect_image_metadata(path: &Path) -> Result<ImageMetadataInfo, String> {
    let bytes = fs::read(path).map_err(|e| format!("Không thể đọc ảnh {}: {e}", path.display()))?;
    let file_size = bytes.len() as u64;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();
    let fmt = detect_source_format(&bytes, Some(path));

    let mut width = 0u32;
    let mut height = 0u32;
    let mut has_alpha = false;
    let mut icc_size = 0usize;

    if fmt == DetectedFormat::Svg {
        let (w, h) = parse_svg_dimensions(&bytes);
        width = w;
        height = h;
        has_alpha = true;
    } else if fmt == DetectedFormat::Avif {
        if let Ok((w, h)) = avif_dec::probe_avif_dimensions(&bytes) {
            width = w;
            height = h;
        }
        if let Ok((img, meta)) = color::decode_with_metadata(&bytes) {
            width = img.width();
            height = img.height();
            has_alpha = img.color().has_alpha();
            icc_size = meta.icc_profile.map_or(0, |b| b.len());
        }
    } else if let Ok((img, meta)) = color::decode_with_metadata(&bytes) {
        width = img.width();
        height = img.height();
        has_alpha = img.color().has_alpha();
        icc_size = meta.icc_profile.map_or(0, |b| b.len());
    }

    let mut orientation = None;
    let mut has_gps = false;
    let mut camera_make = None;
    let mut camera_model = None;
    let mut date_taken = None;
    let mut artist = None;
    let mut copyright = None;
    let mut tags = Vec::new();

    let mut cursor = Cursor::new(&bytes);
    if let Ok(exif) = ExifReader::new().read_from_container(&mut cursor) {
        orientation = exif
            .get_field(Tag::Orientation, In::PRIMARY)
            .and_then(|f| f.value.get_uint(0));
        has_gps = exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_some()
            || exif.get_field(Tag::GPSLongitude, In::PRIMARY).is_some();

        let clean_tag = |tag: Tag| -> Option<String> {
            let f = exif.get_field(tag, In::PRIMARY)?;
            let s = f
                .display_value()
                .to_string()
                .trim()
                .trim_matches('"')
                .trim()
                .to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        };

        camera_make = clean_tag(Tag::Make);
        camera_model = clean_tag(Tag::Model);
        date_taken = clean_tag(Tag::DateTimeOriginal).or_else(|| clean_tag(Tag::DateTime));
        artist = clean_tag(Tag::Artist);
        copyright = clean_tag(Tag::Copyright);

        for field in exif.fields().take(40) {
            let val = field.display_value().with_unit(&exif).to_string();
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                tags.push(ExifTagEntry {
                    tag: field.tag.to_string(),
                    value: trimmed.chars().take(160).collect(),
                });
            }
        }
    }

    Ok(ImageMetadataInfo {
        file_name,
        file_size,
        format: fmt.as_str().to_string(),
        width,
        height,
        has_alpha,
        has_icc: icc_size > 0,
        icc_size,
        orientation,
        has_gps,
        camera_make,
        camera_model,
        date_taken,
        artist,
        copyright,
        tags,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::processor::encoders::{encode_avif, encode_jpeg_mozjpeg};
    use image::{DynamicImage, ImageFormat, RgbImage};

    fn read(dir: &Path, name: &str, bytes: &[u8]) -> Option<(u32, u32)> {
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        read_display_dimensions(&path)
    }

    /// Inserts an EXIF block holding only the Orientation tag after the JPEG start marker.
    fn with_orientation(jpeg: &[u8], orientation: u8) -> Vec<u8> {
        let mut out = jpeg[..2].to_vec();
        out.extend_from_slice(&[0xFF, 0xE1, 0, 34]);
        out.extend_from_slice(b"Exif\0\0MM\0*\0\0\0\x08\0\x01");
        out.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0]);
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    #[test]
    fn display_dimensions_follow_rotation_and_format() {
        let dir = std::env::temp_dir().join(format!("rustpix_dims_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let img = DynamicImage::ImageRgb8(RgbImage::new(64, 36));

        let jpeg = encode_jpeg_mozjpeg(&img, 80, [255, 255, 255], None).unwrap();
        assert_eq!(read(&dir, "a.jpg", &jpeg), Some((64, 36)));
        for (orientation, expected) in [(1, (64, 36)), (3, (64, 36)), (6, (36, 64)), (8, (36, 64))]
        {
            let rotated = with_orientation(&jpeg, orientation);
            assert_eq!(read(&dir, "r.jpg", &rotated), Some(expected));
            // The compressor must agree, or a photo would change group once compressed.
            let done = crate::processor::optimize_bytes_in_memory(
                &rotated,
                None,
                &crate::config::AppConfig::default(),
            )
            .unwrap();
            assert_eq!((done.orig_width, done.orig_height), expected);
        }

        for (name, format) in [
            ("a.png", ImageFormat::Png),
            ("a.webp", ImageFormat::WebP),
            ("a.gif", ImageFormat::Gif),
            ("a.bmp", ImageFormat::Bmp),
            ("a.tiff", ImageFormat::Tiff),
        ] {
            let mut bytes = Cursor::new(Vec::new());
            img.write_to(&mut bytes, format).unwrap();
            assert_eq!(read(&dir, name, bytes.get_ref()), Some((64, 36)), "{name}");
        }
        let avif = encode_avif(&img, 60, false).unwrap();
        assert_eq!(read(&dir, "a.avif", &avif), Some((64, 36)));
        assert_eq!(
            read(&dir, "a.svg", br#"<svg viewBox="0 0 16 9"/>"#),
            Some((16, 9))
        );

        assert_eq!(read(&dir, "nosize.svg", b"<svg/>"), None);
        assert_eq!(read(&dir, "broken.jpg", b"not an image"), None);
        assert_eq!(read_display_dimensions(&dir.join("missing.jpg")), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
