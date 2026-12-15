use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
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

    let prefix_len = bytes.len().min(4096);
    let prefix = String::from_utf8_lossy(&bytes[..prefix_len]);
    let lower = prefix.trim_start().to_ascii_lowercase();
    lower.starts_with("<svg") || (lower.starts_with("<?xml") && lower.contains("<svg"))
}

/// Cleans, sanitizes, and minifies an SVG document using `quick-xml`:
/// - Strips active script/XSS payloads (`<script>`, `<foreignObject>`, `<iframe>`, `<object>`, `<embed>`, `<applet>`, `on*` handlers, `javascript:`/`vbscript:`/`data:text/html` URIs, CSS `expression`/`@import`)
/// - Strips XML declarations, DOCTYPE, comments, and processing instructions
/// - Strips `<metadata>`, `<desc>` (unless `preserve_copyright` is true, in which case `rdf:*`, `dc:*`, `cc:*` are also kept), and editor namespaces/elements
/// - Rounds excessive floating-point precision in geometry attributes cleanly without fusing adjacent coordinates
pub fn optimize_svg(
    bytes: &[u8],
    quality: u8,
    preserve_copyright: bool,
) -> Result<Vec<u8>, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| "SVG payload is not valid UTF-8".to_string())?;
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
    let mut in_style_depth: usize = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::Decl(_))
            | Ok(Event::DocType(_))
            | Ok(Event::Comment(_))
            | Ok(Event::PI(_)) => {
                continue;
            }
            Ok(Event::Start(e)) => {
                let tag_bytes = e.name();
                let tag = std::str::from_utf8(tag_bytes.as_ref()).unwrap_or("");
                if skip_depth > 0 || is_disallowed_element(tag, preserve_copyright) {
                    skip_depth += 1;
                    continue;
                }
                if local_name(tag).eq_ignore_ascii_case("style") {
                    in_style_depth += 1;
                }
                if is_text_preserving_element(tag) {
                    preserve_text_depth += 1;
                }
                let cleaned = clean_start_tag(&e, tag, precision, preserve_copyright);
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
                if is_disallowed_element(tag, preserve_copyright) {
                    continue;
                }
                let cleaned = clean_start_tag(&e, tag, precision, preserve_copyright);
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
                if local_name(tag).eq_ignore_ascii_case("style") && in_style_depth > 0 {
                    in_style_depth -= 1;
                }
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
                if in_style_depth > 0 {
                    let raw = e
                        .unescape()
                        .map(|c| c.into_owned())
                        .unwrap_or_else(|_| String::from_utf8_lossy(e.as_ref()).into_owned());
                    let safe_css = sanitize_stylesheet_text(&raw);
                    writer
                        .write_event(Event::Text(BytesText::new(&safe_css)))
                        .map_err(|err| format!("SVG write style text error: {err}"))?;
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
                if skip_depth > 0 {
                    continue;
                }
                if in_style_depth > 0 {
                    let raw = String::from_utf8_lossy(e.as_ref());
                    let safe_css = sanitize_stylesheet_text(&raw);
                    writer
                        .write_event(Event::Text(BytesText::new(&safe_css)))
                        .map_err(|err| format!("SVG write style cdata error: {err}"))?;
                    continue;
                }
                writer
                    .write_event(Event::CData(e))
                    .map_err(|err| format!("SVG write cdata error: {err}"))?;
            }
            Err(err) => {
                return Err(format!(
                    "SVG parse error at {}: {err}",
                    reader.error_position()
                ));
            }
        }
    }

    Ok(writer.into_inner().into_inner())
}

fn local_name(tag: &str) -> &str {
    tag.rsplit_once(':').map(|(_, name)| name).unwrap_or(tag)
}

fn is_unsafe_element(tag: &str) -> bool {
    matches!(
        local_name(tag).to_ascii_lowercase().as_str(),
        "script"
            | "foreignobject"
            | "iframe"
            | "object"
            | "embed"
            | "applet"
            | "handler"
            | "listener"
    )
}

fn is_disallowed_element(tag: &str, preserve_copyright: bool) -> bool {
    if is_unsafe_element(tag) {
        return true;
    }
    let lower = tag.to_ascii_lowercase();
    if preserve_copyright
        && (matches!(lower.as_str(), "metadata" | "desc")
            || lower.starts_with("rdf:")
            || lower.starts_with("cc:")
            || lower.starts_with("dc:"))
    {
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
    let lower = local_name(tag).to_ascii_lowercase();
    matches!(lower.as_str(), "text" | "tspan" | "style")
}

fn is_junk_attribute(key: &str, preserve_copyright: bool) -> bool {
    let lower = key.to_ascii_lowercase();
    if lower.starts_with("on") && lower.len() > 2 {
        return true;
    }
    if preserve_copyright
        && (lower.starts_with("xmlns:dc")
            || lower.starts_with("xmlns:cc")
            || lower.starts_with("xmlns:rdf")
            || lower.starts_with("rdf:")
            || lower.starts_with("dc:")
            || lower.starts_with("cc:"))
    {
        return false;
    }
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

fn is_uri_attribute(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "href" | "xlink:href" | "src" | "action" | "formaction" | "poster"
    )
}

fn is_unsafe_uri(val: &str) -> bool {
    let compact: String = val
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if compact.starts_with("javascript:") || compact.starts_with("vbscript:") {
        return true;
    }
    if compact.starts_with("data:") {
        return !(compact.starts_with("data:image/png;")
            || compact.starts_with("data:image/jpeg;")
            || compact.starts_with("data:image/jpg;")
            || compact.starts_with("data:image/webp;")
            || compact.starts_with("data:image/gif;")
            || compact.starts_with("data:image/avif;"));
    }
    false
}

fn contains_unsafe_css_pattern(css: &str) -> bool {
    let compact: String = css
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    compact.contains("javascript:")
        || compact.contains("vbscript:")
        || compact.contains("expression(")
        || compact.contains("@import")
        || compact.contains("-moz-binding")
        || compact.contains("behavior:")
        || compact.contains("data:text/html")
        || compact.contains("data:image/svg+xml")
}

fn sanitize_stylesheet_text(css: &str) -> String {
    css.split('}')
        .filter_map(|block| {
            let trimmed = block.trim();
            if trimmed.is_empty() || contains_unsafe_css_pattern(trimmed) {
                None
            } else {
                Some(format!("{trimmed}}}"))
            }
        })
        .collect::<Vec<_>>()
        .join("")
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

fn clean_start_tag<'a>(
    src: &BytesStart<'a>,
    tag: &'a str,
    precision: usize,
    preserve_copyright: bool,
) -> BytesStart<'static> {
    let mut elem = BytesStart::new(tag.to_string());

    for attr in src.attributes().flatten() {
        let Ok(key) = std::str::from_utf8(attr.key.as_ref()) else {
            continue;
        };
        if is_junk_attribute(key, preserve_copyright) {
            continue;
        }
        let val = attr
            .unescape_value()
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).into_owned());

        if is_uri_attribute(key) && is_unsafe_uri(&val) {
            continue;
        }

        if (key == "class" || key == "style") && val.trim().is_empty() {
            continue;
        }

        let final_val = if key.eq_ignore_ascii_case("style") {
            minify_inline_style(&val)
        } else if is_numeric_geometry_attr(key) {
            round_svg_numbers(&val, precision)
        } else {
            val
        };

        if key.eq_ignore_ascii_case("style") && final_val.is_empty() {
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
        .filter(|decl| !contains_unsafe_css_pattern(decl))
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
        let formatted = if !has_dot || has_exp {
            token.to_string()
        } else if let Ok(num) = token.parse::<f64>() {
            let rounded = format!("{num:.precision$}");
            let trimmed = rounded.trim_end_matches('0').trim_end_matches('.');
            if trimmed == "-0" || trimmed.is_empty() {
                "0".to_string()
            } else {
                trimmed.to_string()
            }
        } else {
            token.to_string()
        };

        // Prevent compact SVG path numbers like `M0.12.34` from merging into `M0.120.34`
        if matches!(out.as_bytes().last(), Some(prev) if prev.is_ascii_digit() || *prev == b'.')
            && matches!(formatted.as_bytes().first(), Some(next) if next.is_ascii_digit() || *next == b'.')
        {
            out.push(' ');
        }
        out.push_str(&formatted);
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
    fn svg_preserves_metadata_and_rdf_when_copyright_enabled() {
        let raw = br#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/"><metadata><rdf:RDF><dc:rights>Copyright 2026 RustPix</dc:rights></rdf:RDF></metadata><rect width="10" height="10"/></svg>"#;
        let out = optimize_svg(raw, 80, true).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.contains("Copyright 2026 RustPix"));
        assert!(s.contains("rdf:RDF"));
        assert!(s.contains("dc:rights"));
        assert!(s.contains("xmlns:dc"));
    }

    #[test]
    fn svg_sanitizes_xss_payloads_even_with_copyright_preserved() {
        let raw = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)">
  <script>alert('xss')</script>
  <foreignObject><iframe src="https://evil.example"></iframe></foreignObject>
  <a href="JaVaScRiPt:alert(1)" xlink:href="data:text/html,<script>1</script>"><rect width="10" height="10" onclick="alert(2)" style="fill:red;background:expression(alert(3));"/></a>
  <image href="data:image/png;base64,iVBORw0KGgo=" width="5" height="5"/>
  <style>.a{fill:blue} .b{background:url(javascript:alert(1))}</style>
</svg>"#;
        let out = optimize_svg(raw, 80, true).unwrap();
        let s = String::from_utf8(out).unwrap();
        let lower = s.to_ascii_lowercase();
        assert!(!lower.contains("<script"));
        assert!(!lower.contains("foreignobject"));
        assert!(!lower.contains("<iframe"));
        assert!(!lower.contains("onload"));
        assert!(!lower.contains("onclick"));
        assert!(!lower.contains("javascript:"));
        assert!(!lower.contains("data:text/html"));
        assert!(!lower.contains("expression("));
        assert!(s.contains("fill:red"));
        assert!(s.contains(".a{fill:blue}"));
        assert!(s.contains("data:image/png;base64,"));
    }

    #[test]
    fn svg_compact_path_numbers_do_not_merge() {
        let raw =
            br#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M0.123.456 L10-.001"/></svg>"#;
        let out = optimize_svg(raw, 80, false).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.contains("M0.12 0.46 L10 0"));
    }

    #[test]
    fn is_svg_handles_utf8_prefix_boundary() {
        let mut data = b"<!-- ".to_vec();
        data.extend(std::iter::repeat_n("é".as_bytes(), 2046).flatten());
        data.extend_from_slice(b" --><svg xmlns=\"http://www.w3.org/2000/svg\"/>");
        assert!(!is_svg(&data, None)); // beyond 4096 prefix unless path has .svg
        let mut short_boundary = vec![b' '; 4095];
        short_boundary.extend_from_slice("é".as_bytes());
        short_boundary[..5].copy_from_slice(b"<svg ");
        assert!(is_svg(&short_boundary, None));
    }
}
