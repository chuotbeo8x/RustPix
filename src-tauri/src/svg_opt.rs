use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;
use std::io::Cursor;
use std::path::Path;

/// Checks if a file/payload is an SVG document by extension or leading `<svg` tag.
pub fn is_svg(bytes: &[u8], path: Option<&Path>) -> bool {
    if let Some(p) = path {
        if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("svg") {
                return true;
            }
        }
    }

    let prefix_len = bytes.len().min(1024);
    let Ok(prefix) = std::str::from_utf8(&bytes[..prefix_len]) else {
        return false;
    };
    let lower = prefix.trim_start().to_ascii_lowercase();
    lower.starts_with("<svg") || (lower.starts_with("<?xml") && lower.contains("<svg"))
}

/// Cleans and minifies an SVG document using `quick-xml`:
/// - Strips XML declarations, DOCTYPE, comments, and processing instructions
/// - Strips `<metadata>`, `<desc>` (unless `preserve_copyright` is true), and editor namespaces/elements
/// - Removes redundant editor attributes and collapses whitespace
/// - Rounds excessive floating-point precision in geometry attributes based on `quality`
pub fn optimize_svg(bytes: &[u8], quality: u8, preserve_copyright: bool) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "SVG payload is not valid UTF-8".to_string())?;
    let precision = if quality >= 90 {
        3
    } else if quality >= 60 {
        2
    } else {
        1
    };

    let mut reader = Reader::from_str(text);
    let mut writer = Writer::new(Cursor::new(Vec::new()));

    let mut skip_depth: usize = 0;
    let mut preserve_text_depth: usize = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::Decl(_)) | Ok(Event::DocType(_)) | Ok(Event::Comment(_)) | Ok(Event::PI(_)) => {
                continue;
            }
            Ok(Event::Start(e)) => {
                let tag_bytes = e.name();
                let tag = std::str::from_utf8(tag_bytes.as_ref()).unwrap_or("");
                if skip_depth > 0 || is_junk_element(tag, preserve_copyright) {
                    skip_depth += 1;
                    continue;
                }
                if is_text_preserving_element(tag) {
                    preserve_text_depth += 1;
                }
                let cleaned = clean_start_tag(&e, tag, precision);
                writer
                    .write_event(Event::Start(cleaned))
                    .map_err(|err| format!("SVG write start error: {err}"))?;
            }
            Ok(Event::Empty(e)) => {
                if skip_depth > 0 {
                    continue;
                }
                let tag_bytes = e.name();
                let tag = std::str::from_utf8(tag_bytes.as_ref()).unwrap_or("");
                if is_junk_element(tag, preserve_copyright) {
                    continue;
                }
                let cleaned = clean_start_tag(&e, tag, precision);
                writer
                    .write_event(Event::Empty(cleaned))
                    .map_err(|err| format!("SVG write empty error: {err}"))?;
            }
            Ok(Event::End(e)) => {
                if skip_depth > 0 {
                    skip_depth -= 1;
                    continue;
                }
                let tag_bytes = e.name();
                let tag = std::str::from_utf8(tag_bytes.as_ref()).unwrap_or("");
                if is_text_preserving_element(tag) && preserve_text_depth > 0 {
                    preserve_text_depth -= 1;
                }
                writer
                    .write_event(Event::End(BytesEnd::new(tag)))
                    .map_err(|err| format!("SVG write end error: {err}"))?;
            }
            Ok(Event::Text(e)) => {
                if skip_depth > 0 {
                    continue;
                }
                if preserve_text_depth == 0 {
                    if let Ok(raw) = std::str::from_utf8(e.as_ref()) {
                        if raw.trim().is_empty() {
                            continue;
                        }
                    }
                }
                writer
                    .write_event(Event::Text(e))
                    .map_err(|err| format!("SVG write text error: {err}"))?;
            }
            Ok(Event::CData(e)) => {
                if skip_depth == 0 {
                    writer
                        .write_event(Event::CData(e))
                        .map_err(|err| format!("SVG write cdata error: {err}"))?;
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if skip_depth == 0 {
                    writer
                        .write_event(Event::GeneralRef(e))
                        .map_err(|err| format!("SVG write ref error: {err}"))?;
                }
            }
            Err(err) => {
                return Err(format!("SVG parse error at {}: {err}", reader.error_position()));
            }
        }
    }

    Ok(writer.into_inner().into_inner())
}

fn is_junk_element(tag: &str, preserve_copyright: bool) -> bool {
    let lower = tag.to_ascii_lowercase();
    if preserve_copyright && matches!(lower.as_str(), "metadata" | "desc") {
        return false;
    }
    matches!(lower.as_str(), "metadata" | "desc")
        || lower.starts_with("inkscape:")
        || lower.starts_with("sodipodi:")
        || lower.starts_with("sketch:")
        || lower.starts_with("illustrator:")
        || lower.starts_with("rdf:")
        || lower.starts_with("cc:")
        || lower.starts_with("dc:")
        || lower.starts_with("i:")
}

fn is_text_preserving_element(tag: &str) -> bool {
    let lower = tag.to_ascii_lowercase();
    matches!(lower.as_str(), "text" | "tspan" | "style" | "script")
}

fn is_junk_attribute(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower.starts_with("inkscape:")
        || lower.starts_with("sodipodi:")
        || lower.starts_with("sketch:")
        || lower.starts_with("illustrator:")
        || lower.starts_with("xmlns:inkscape")
        || lower.starts_with("xmlns:sodipodi")
        || lower.starts_with("xmlns:dc")
        || lower.starts_with("xmlns:cc")
        || lower.starts_with("xmlns:rdf")
        || lower.starts_with("xmlns:sketch")
        || lower.starts_with("xmlns:i")
        || matches!(
            lower.as_str(),
            "data-name" | "xml:space" | "enable-background" | "version"
        )
}

fn is_numeric_geometry_attr(key: &str) -> bool {
    matches!(
        key,
        "d" | "points"
            | "viewBox"
            | "x"
            | "y"
            | "x1"
            | "y1"
            | "x2"
            | "y2"
            | "width"
            | "height"
            | "cx"
            | "cy"
            | "r"
            | "rx"
            | "ry"
            | "transform"
    )
}

fn clean_start_tag<'a>(src: &BytesStart<'a>, tag: &'a str, precision: usize) -> BytesStart<'static> {
    let mut elem = BytesStart::new(tag.to_string());

    for attr in src.attributes().flatten() {
        let Ok(key) = std::str::from_utf8(attr.key.as_ref()) else {
            continue;
        };
        if is_junk_attribute(key) {
            continue;
        }
        let val = attr
            .unescape_value()
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).into_owned());

        if (key == "class" || key == "style") && val.trim().is_empty() {
            continue;
        }

        let final_val = if key == "style" {
            minify_inline_style(&val)
        } else if is_numeric_geometry_attr(key) {
            round_svg_numbers(&val, precision)
        } else {
            val
        };

        if key == "style" && final_val.is_empty() {
            continue;
        }

        elem.push_attribute((key, final_val.as_str()));
    }

    elem
}

fn minify_inline_style(style: &str) -> String {
    let parts: Vec<String> = style
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|decl| {
            if let Some((k, v)) = decl.split_once(':') {
                format!("{}:{}", k.trim(), v.trim())
            } else {
                decl.to_string()
            }
        })
        .collect();
    parts.join(";")
}

fn round_svg_numbers(input: &str, precision: usize) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        let starts_num = b.is_ascii_digit()
            || ((b == b'-' || b == b'+')
                && i + 1 < bytes.len()
                && (bytes[i + 1].is_ascii_digit() || bytes[i + 1] == b'.'))
            || (b == b'.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit());

        if !starts_num {
            let ch = input[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }

        let start = i;
        if bytes[i] == b'-' || bytes[i] == b'+' {
            i += 1;
        }
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let mut has_dot = false;
        if i < bytes.len() && bytes[i] == b'.' {
            has_dot = true;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        let mut has_exp = false;
        if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
            has_exp = true;
            i += 1;
            if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                i += 1;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }

        let token = &input[start..i];
        if !has_dot || has_exp {
            out.push_str(token);
            continue;
        }

        if let Ok(num) = token.parse::<f64>() {
            let rounded = format!("{num:.precision$}");
            let trimmed = rounded.trim_end_matches('0').trim_end_matches('.');
            if trimmed == "-0" || trimmed.is_empty() {
                out.push('0');
            } else {
                out.push_str(trimmed);
            }
        } else {
            out.push_str(token);
        }
    }

    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_cleanup_strips_comments_and_rounds_coords() {
        let raw = br#"<?xml version="1.0" encoding="UTF-8"?>
<!-- comment -->
<svg xmlns="http://www.w3.org/2000/svg" inkscape:version="1.2" viewBox="0 0 100.12345 100.98765">
  <metadata>author</metadata>
  <path d="M10.12345 20.56789 L50.000 60.000" style="fill: #fff ; stroke: none ; "/>
</svg>"#;
        let out = optimize_svg(raw, 80, false).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(!s.contains("comment"));
        assert!(!s.contains("metadata"));
        assert!(!s.contains("inkscape:"));
        assert!(s.contains("10.12"));
        assert!(s.contains("fill:#fff;stroke:none"));
    }

    #[test]
    fn svg_preserves_metadata_when_copyright_enabled() {
        let raw = br#"<svg xmlns="http://www.w3.org/2000/svg"><metadata>Copyright 2026 RustPix</metadata><rect width="10" height="10"/></svg>"#;
        let out = optimize_svg(raw, 80, true).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.contains("Copyright 2026 RustPix"));
    }
}
