use crate::avif_dec;
use crate::color;
use crate::processor::{
    detect_source_format, CopyrightMetadata, DetectedFormat, ExifTagEntry, ImageMetadataInfo,
};
use exif::{In, Reader as ExifReader, Tag};
use quick_xml::events::Event;
use quick_xml::reader::Reader;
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
    let Ok(text) = std::str::from_utf8(bytes) else {
        return (800, 600);
    };
    let mut reader = Reader::from_str(text);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let raw_name = e.name();
                let tag = std::str::from_utf8(raw_name.as_ref()).unwrap_or("");
                let local = tag.rsplit_once(':').map(|(_, n)| n).unwrap_or(tag);
                if local.eq_ignore_ascii_case("svg") {
                    let mut attr_w = None;
                    let mut attr_h = None;
                    let mut vb_dims = None;

                    for attr in e.attributes().flatten() {
                        let Ok(k) = std::str::from_utf8(attr.key.as_ref()) else {
                            continue;
                        };
                        let Ok(v) = attr.unescape_value() else {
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
                        return (w, h);
                    }
                    if let Some((w, h)) = vb_dims {
                        return (w, h);
                    }
                    break;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    (800, 600)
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
