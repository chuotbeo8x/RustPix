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
    let base_precision = if quality >= 90 {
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
    let mut root_precision: Option<usize> = None;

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
                let precision =
                    *root_precision.get_or_insert_with(|| base_precision + precision_boost(&e));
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
                let precision =
                    *root_precision.get_or_insert_with(|| base_precision + precision_boost(&e));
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

/// Removes unsafe rules while keeping nested blocks such as `@media { .a { … } }` balanced.
fn sanitize_stylesheet_text(css: &str) -> String {
    sanitize_css_rules(&strip_css_comments(css), 0)
}

fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn sanitize_css_rules(css: &str, nesting: usize) -> String {
    const MAX_CSS_NESTING: usize = 16;
    let mut out = String::with_capacity(css.len());
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start = 0usize;
    let mut body_start = 0usize;

    for (i, c) in css.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '{' => {
                depth += 1;
                if depth == 1 {
                    body_start = i + 1;
                }
            }
            '}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let prelude = css[start..body_start - 1].trim();
                    let body = css[body_start..i].trim();
                    start = i + 1;
                    if contains_unsafe_css_pattern(prelude) {
                        continue;
                    }
                    let safe_body = if body.contains('{') {
                        if nesting >= MAX_CSS_NESTING {
                            continue;
                        }
                        sanitize_css_rules(body, nesting + 1)
                    } else if contains_unsafe_css_pattern(body) {
                        continue;
                    } else {
                        body.to_string()
                    };
                    out.push_str(prelude);
                    out.push('{');
                    out.push_str(&safe_body);
                    out.push('}');
                }
            }
            ';' if depth == 0 => {
                let statement = css[start..=i].trim();
                start = i + 1;
                if !contains_unsafe_css_pattern(statement) {
                    out.push_str(statement);
                }
            }
            _ => {}
        }
    }

    // Declarations may trail nested rules inside a block; an unclosed rule is dropped.
    let tail = css[start..].trim();
    if depth == 0 && quote.is_none() && !contains_unsafe_css_pattern(tail) {
        out.push_str(tail);
    }
    out
}

fn is_numeric_geometry_attr(key: &str) -> bool {
    matches!(
        key,
        "points"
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
        } else if key == "d" {
            round_path_data(&val, precision).unwrap_or(val)
        } else if matches!(key, "transform" | "viewBox") {
            // These values scale the whole drawing, so a small rounding error becomes visible.
            round_svg_numbers(&val, precision + SCALE_EXTRA_PRECISION)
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

const SCALE_EXTRA_PRECISION: usize = 3;

/// Extra decimals for small drawings, where one unit covers many screen pixels.
fn precision_boost(root: &BytesStart<'_>) -> usize {
    let mut view_box = None;
    let mut width = None;
    let mut height = None;
    for attr in root.attributes().flatten() {
        let Ok(val) = attr.unescape_value() else {
            continue;
        };
        match attr.key.as_ref() {
            b"viewBox" => {
                let nums: Vec<f64> = val
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter_map(|n| n.parse().ok())
                    .collect();
                if let [_, _, w, h] = nums[..] {
                    view_box = Some(w.max(h));
                }
            }
            b"width" => width = val.trim_end_matches("px").parse::<f64>().ok(),
            b"height" => height = val.trim_end_matches("px").parse::<f64>().ok(),
            _ => {}
        }
    }
    let size = view_box.or(match (width, height) {
        (Some(w), Some(h)) => Some(w.max(h)),
        (w, h) => w.or(h),
    });
    match size {
        Some(s) if s > 0.0 && s <= 2.0 => 3,
        Some(s) if s > 0.0 && s <= 10.0 => 2,
        Some(s) if s > 0.0 && s <= 100.0 => 1,
        _ => 0,
    }
}

fn format_compact(num: f64, precision: usize) -> String {
    let fixed = format!("{num:.precision$}");
    let trimmed = if fixed.contains('.') {
        fixed.trim_end_matches('0').trim_end_matches('.')
    } else {
        fixed.as_str()
    };
    if matches!(trimmed, "" | "0" | "-0") {
        return "0".to_string();
    }
    if let Some(frac) = trimmed.strip_prefix("0.") {
        format!(".{frac}")
    } else if let Some(frac) = trimmed.strip_prefix("-0.") {
        format!("-.{frac}")
    } else {
        trimmed.to_string()
    }
}

/// Reads one number at `*pos`, skipping leading separators.
fn next_path_number(data: &[u8], pos: &mut usize) -> Option<f64> {
    skip_path_separators(data, pos);
    let start = *pos;
    let mut i = start;
    if matches!(data.get(i), Some(b'-' | b'+')) {
        i += 1;
    }
    while data.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if data.get(i) == Some(&b'.') {
        i += 1;
        while data.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    }
    if matches!(data.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(data.get(j), Some(b'-' | b'+')) {
            j += 1;
        }
        if data.get(j).is_some_and(u8::is_ascii_digit) {
            while data.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1;
            }
            i = j;
        }
    }
    let num = std::str::from_utf8(&data[start..i]).ok()?.parse().ok()?;
    *pos = i;
    Some(num)
}

fn skip_path_separators(data: &[u8], pos: &mut usize) {
    while data
        .get(*pos)
        .is_some_and(|b| *b == b',' || b.is_ascii_whitespace())
    {
        *pos += 1;
    }
}

/// Rounds path data command by command. Arc flags may be written without separators
/// (`a8 8 0 01.5.5`), and relative commands carry their rounding error forward so that long
/// paths do not drift. Returns `None` for malformed data so the caller keeps the original.
fn round_path_data(input: &str, precision: usize) -> Option<String> {
    let data = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;
    // Exact position minus written position, for the current point and the subpath start.
    let mut err = [0f64; 2];
    let mut start_err = [0f64; 2];

    skip_path_separators(data, &mut pos);
    while pos < data.len() {
        let cmd = data[pos];
        pos += 1;
        let relative = cmd.is_ascii_lowercase();
        // Axis per argument: 0 = x, 1 = y, 2 = plain number, 3 = arc flag.
        let axes: &[usize] = match cmd.to_ascii_uppercase() {
            b'M' | b'L' | b'T' => &[0, 1],
            b'H' => &[0],
            b'V' => &[1],
            b'C' => &[0, 1, 0, 1, 0, 1],
            b'S' | b'Q' => &[0, 1, 0, 1],
            b'A' => &[2, 2, 2, 3, 3, 0, 1],
            b'Z' => {
                out.push(cmd as char);
                err = start_err;
                skip_path_separators(data, &mut pos);
                continue;
            }
            _ => return None,
        };
        out.push(cmd as char);
        let mut first_group = true;
        // Whether the last written token ends a number that already has a decimal point.
        let mut prev_has_dot: Option<bool> = None;
        loop {
            let mut next_err = err;
            for (idx, &axis) in axes.iter().enumerate() {
                let token = if axis == 3 {
                    skip_path_separators(data, &mut pos);
                    let flag = *data.get(pos)?;
                    if !matches!(flag, b'0' | b'1') {
                        return None;
                    }
                    pos += 1;
                    (flag as char).to_string()
                } else {
                    let exact = next_path_number(data, &mut pos)?;
                    let target = if axis < 2 && relative {
                        exact + err[axis]
                    } else {
                        exact
                    };
                    let mut token = format_compact(target, precision);
                    if axis == 2 && idx < 2 && token == "0" && exact != 0.0 {
                        // A radius rounded to zero would turn the arc into a straight line.
                        token = exact.to_string();
                    }
                    if axis < 2 {
                        next_err[axis] = target - token.parse::<f64>().ok()?;
                    }
                    token
                };
                let needs_space = match prev_has_dot {
                    None => false,
                    Some(has_dot) => {
                        !(token.starts_with('-') || (has_dot && token.starts_with('.')))
                    }
                };
                if needs_space {
                    out.push(' ');
                }
                prev_has_dot = Some(token.contains('.'));
                out.push_str(&token);
            }
            err = next_err;
            if first_group && cmd.eq_ignore_ascii_case(&b'M') {
                start_err = err;
            }
            first_group = false;
            skip_path_separators(data, &mut pos);
            match data.get(pos) {
                Some(b) if b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.') => {}
                _ => break,
            }
        }
    }
    Some(out)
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
        assert!(s.contains("M.12.46L10 0"), "{s}");
    }

    fn clean(raw: &str, quality: u8) -> String {
        String::from_utf8(optimize_svg(raw.as_bytes(), quality, false).unwrap()).unwrap()
    }

    #[test]
    fn svg_compact_arc_flags_are_kept_separate() {
        let raw = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 12a8 8 0 01.5-3.5l6 6zA8 8 0 1116 0"/></svg>"#;
        let s = clean(raw, 80);
        assert!(
            s.contains(r#"d="M4 12a8 8 0 0 1 .5-3.5l6 6zA8 8 0 1 1 16 0""#),
            "{s}"
        );
    }

    #[test]
    fn svg_small_scales_and_view_boxes_keep_precision() {
        let raw = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path transform="matrix(0.0345 0 0 0.0345 0 0)" d="M0 0H600V600H0z"/></svg>"#;
        assert!(clean(raw, 50).contains("matrix(0.0345 0 0 0.0345 0 0)"));

        let raw = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><path d="M.1234 .4567L.9876 .0123"/></svg>"#;
        assert!(clean(raw, 50).contains(r#"d="M.1234.4567L.9876.0123""#));
    }

    #[test]
    fn svg_relative_path_rounding_does_not_drift() {
        let raw = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 500 500"><path d="M0 0{}"/></svg>"#,
            "h0.44".repeat(100)
        );
        let s = clean(&raw, 50);
        let d = s.split("d=\"M0 0").nth(1).unwrap();
        let total: f64 = d
            .split('"')
            .next()
            .unwrap()
            .split('h')
            .filter_map(|n| n.parse::<f64>().ok())
            .sum();
        assert!((total - 44.0).abs() <= 0.1, "{total}");
    }

    #[test]
    fn svg_malformed_path_is_left_untouched() {
        let raw =
            r#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M0.12345 0.5 L oops"/></svg>"#;
        assert!(clean(raw, 80).contains("M0.12345 0.5 L oops"));
    }

    #[test]
    fn svg_media_queries_stay_balanced_and_sanitized() {
        let raw = r#"<svg xmlns="http://www.w3.org/2000/svg"><style>@media (prefers-color-scheme:dark){.a{fill:#fff}.x{background:url(java/**/script:alert(1))}} .b{fill:blue} @import url(https://evil.example/x.css); .c::before{content:"}"}</style></svg>"#;
        let s = clean(raw, 80);
        assert!(
            s.contains("@media (prefers-color-scheme:dark){.a{fill:#fff}}.b{fill:blue}"),
            "{s}"
        );
        assert!(!s.contains("script"), "{s}");
        assert!(!s.contains("@import"), "{s}");
        assert!(s.contains(".c::before{content:"), "{s}");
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
