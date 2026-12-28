use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;
use serde::Serialize;
use std::collections::HashMap;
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

/// What [`rewrite_svg`] removed, plus facts later steps need.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RewriteReport {
    pub scripts: usize,
    pub event_handlers: usize,
    pub unsafe_links: usize,
    pub embedded_html: usize,
    pub unsafe_css: usize,
    pub remote_links: usize,
    pub comments: usize,
    pub metadata: usize,
    pub editor_data: usize,
    pub animated: bool,
    #[serde(skip)]
    pub max_depth: usize,
}

impl RewriteReport {
    pub fn removed_active_content(&self) -> bool {
        self.scripts
            + self.event_handlers
            + self.unsafe_links
            + self.embedded_html
            + self.unsafe_css
            > 0
    }
}

#[derive(Debug, Clone, Default)]
pub struct RewriteOptions {
    /// Decimals to keep; `None` leaves every number as written.
    pub precision: Option<usize>,
    pub preserve_copyright: bool,
    /// Keeps `<desc>`, which screen readers announce.
    pub keep_desc: bool,
    /// Removes images, fonts, and references loaded from outside the file. Plain `<a>` links stay.
    pub strip_remote: bool,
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
    let options = RewriteOptions {
        precision: Some(precision),
        preserve_copyright,
        ..RewriteOptions::default()
    };
    rewrite_svg(text, &options).map(|(svg, _)| svg.into_bytes())
}

/// Reads `<!ENTITY name "value">` declarations. Older Illustrator files keep their namespaces there.
fn parse_entities(doctype: &str) -> HashMap<String, String> {
    const MAX_ENTITY_LEN: usize = 1024;
    let mut entities = HashMap::new();
    for decl in doctype.split("<!ENTITY").skip(1) {
        let decl = decl.trim_start();
        let Some((name, rest)) = decl.split_once(char::is_whitespace) else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            continue;
        };
        if let Some((value, _)) = rest[1..].split_once(quote) {
            if value.len() <= MAX_ENTITY_LEN {
                entities
                    .entry(name.to_string())
                    .or_insert_with(|| value.to_string());
            }
        }
    }
    entities
}

/// Sanitizes one SVG document and reports what was removed.
pub fn rewrite_svg(
    text: &str,
    options: &RewriteOptions,
) -> Result<(String, RewriteReport), String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = Reader::from_str(text);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let mut ctx = RewriteContext {
        options,
        report: RewriteReport::default(),
        entities: HashMap::new(),
        precision: None,
        keep_space: text.contains("<text"),
    };

    let mut skip_depth: usize = 0;
    let mut preserve_text_depth: usize = 0;
    let mut in_style_depth: usize = 0;
    let mut open_depth: usize = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Eof) => {
                if open_depth > 0 || skip_depth > 0 {
                    return Err("SVG parse error: the file ends before all tags close".to_string());
                }
                break;
            }
            Ok(Event::Comment(_)) => ctx.report.comments += 1,
            Ok(Event::DocType(e)) => {
                ctx.entities = parse_entities(&String::from_utf8_lossy(e.as_ref()));
            }
            Ok(Event::Decl(_)) | Ok(Event::PI(_)) => {}
            Ok(Event::Start(e)) => {
                if skip_depth > 0 {
                    skip_depth += 1;
                    continue;
                }
                let tag_bytes = e.name();
                let tag = std::str::from_utf8(tag_bytes.as_ref()).unwrap_or("");
                if ctx.drops_element(tag, &e) {
                    skip_depth = 1;
                    continue;
                }
                if local_name(tag).eq_ignore_ascii_case("style") {
                    in_style_depth += 1;
                }
                if is_text_preserving_element(tag) {
                    preserve_text_depth += 1;
                }
                open_depth += 1;
                ctx.report.max_depth = ctx.report.max_depth.max(open_depth);
                let cleaned = ctx.clean_start_tag(&e, tag);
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
                if ctx.drops_element(tag, &e) {
                    continue;
                }
                let cleaned = ctx.clean_start_tag(&e, tag);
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
                open_depth = open_depth.saturating_sub(1);
                writer
                    .write_event(Event::End(BytesEnd::new(tag)))
                    .map_err(|err| format!("SVG write end error: {err}"))?;
            }
            Ok(Event::Text(e)) => {
                if skip_depth > 0 {
                    continue;
                }
                let decoded = e.unescape_with(|name| ctx.resolve_entity(name));
                if in_style_depth > 0 {
                    let raw = decoded
                        .map(|c| c.into_owned())
                        .unwrap_or_else(|_| String::from_utf8_lossy(e.as_ref()).into_owned());
                    let safe_css = ctx.sanitize_stylesheet(&raw);
                    writer
                        .write_event(Event::Text(BytesText::new(&safe_css)))
                        .map_err(|err| format!("SVG write style text error: {err}"))?;
                    continue;
                }
                if preserve_text_depth == 0 && e.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                let event = match &decoded {
                    // Entities declared in the dropped DOCTYPE must be written out in full.
                    Ok(value) if !ctx.entities.is_empty() => Event::Text(BytesText::new(value)),
                    _ => Event::Text(e.borrow()),
                };
                writer
                    .write_event(event)
                    .map_err(|err| format!("SVG write text error: {err}"))?;
            }
            Ok(Event::CData(e)) => {
                if skip_depth > 0 {
                    continue;
                }
                if in_style_depth > 0 {
                    let raw = String::from_utf8_lossy(e.as_ref());
                    let safe_css = ctx.sanitize_stylesheet(&raw);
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

    let svg = String::from_utf8(writer.into_inner().into_inner())
        .map_err(|err| format!("SVG write error: {err}"))?;
    Ok((svg, ctx.report))
}

pub(crate) fn local_name(tag: &str) -> &str {
    tag.rsplit_once(':').map(|(_, name)| name).unwrap_or(tag)
}

fn is_script_element(tag: &str) -> bool {
    matches!(
        local_name(tag).to_ascii_lowercase().as_str(),
        "script" | "handler" | "listener"
    )
}

fn is_embedded_html_element(tag: &str) -> bool {
    matches!(
        local_name(tag).to_ascii_lowercase().as_str(),
        "foreignobject" | "iframe" | "object" | "embed" | "applet"
    )
}

fn is_metadata_element(lower: &str) -> bool {
    lower == "metadata"
        || lower.starts_with("rdf:")
        || lower.starts_with("cc:")
        || lower.starts_with("dc:")
}

fn is_editor_element(lower: &str) -> bool {
    lower.starts_with("inkscape:")
        || lower.starts_with("sodipodi:")
        || lower.starts_with("sketch:")
        || lower.starts_with("illustrator:")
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
            "data-name" | "enable-background" | "version"
        )
}

fn is_uri_attribute(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "href" | "xlink:href" | "src" | "action" | "formaction" | "poster"
    )
}

fn is_script_uri(val: &str) -> bool {
    let compact: String = val
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    compact.starts_with("javascript:") || compact.starts_with("vbscript:")
}

fn is_unsafe_uri(val: &str) -> bool {
    let compact: String = val
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if is_script_uri(&compact) {
        return true;
    }
    if is_unsafe_data_uri(&compact) {
        return true;
    }
    false
}

fn is_unsafe_data_uri(compact: &str) -> bool {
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

/// Resolves CSS escapes such as `\\6a avascript`, which would otherwise hide unsafe keywords.
fn unescape_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut chars = css.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut code = 0u32;
        let mut digits = 0;
        while digits < 6 {
            let Some(d) = chars.peek().and_then(|c| c.to_digit(16)) else {
                break;
            };
            code = code * 16 + d;
            digits += 1;
            chars.next();
        }
        if digits == 0 {
            continue;
        }
        if chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
    }
    out
}

fn compact_css(css: &str) -> String {
    unescape_css(css)
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
}

fn contains_unsafe_css_pattern(css: &str) -> bool {
    let compact = compact_css(css);
    compact.contains("javascript:")
        || compact.contains("vbscript:")
        || compact.contains("expression(")
        || compact.contains("@import")
        || compact.contains("-moz-binding")
        || compact.contains("behavior:")
        || compact.contains("data:text/html")
        || compact.contains("data:image/svg+xml")
}

fn is_remote_uri(uri: &str) -> bool {
    let compact: String = uri
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
        .replace('\\', "/");
    ["http:", "https:", "ftp:", "file:", "//"]
        .iter()
        .any(|scheme| compact.starts_with(scheme))
}

fn has_remote_css_reference(css: &str) -> bool {
    let compact = compact_css(css);
    ["url(", "src(", "image-set("].iter().any(|func| {
        compact.match_indices(func).any(|(at, _)| {
            is_remote_uri(compact[at + func.len()..].trim_start_matches(['"', '\'']))
        })
    })
}

/// Splits `a:b;c:d` at top level, ignoring separators inside quotes and parentheses.
pub(crate) fn split_css_declarations(css: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut quote: Option<char> = None;
    let mut parens = 0usize;
    let mut escaped = false;
    let mut start = 0;
    for (i, c) in css.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (c, quote) {
            ('\\', _) => escaped = true,
            (c, Some(q)) if c == q => quote = None,
            (_, Some(_)) => {}
            ('"' | '\'', None) => quote = Some(c),
            ('(', None) => parens += 1,
            (')', None) => parens = parens.saturating_sub(1),
            (';', None) if parens == 0 => {
                parts.push(css[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(css[start..].trim());
    parts.retain(|p| !p.is_empty());
    parts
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

/// Walks a stylesheet and rebuilds it. `rule` receives each prelude with its declarations and
/// `statement` receives top-level text such as `@charset …;`; returning `None` drops that part.
pub(crate) fn map_css_rules(
    css: &str,
    rule: &mut dyn FnMut(&str, &str) -> Option<String>,
    statement: &mut dyn FnMut(&str) -> Option<String>,
) -> String {
    map_css_level(css, 0, rule, statement)
}

fn map_css_level(
    css: &str,
    nesting: usize,
    rule: &mut dyn FnMut(&str, &str) -> Option<String>,
    statement: &mut dyn FnMut(&str) -> Option<String>,
) -> String {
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
                    let mapped = if !body.contains('{') {
                        rule(prelude, body)
                    } else if nesting < MAX_CSS_NESTING && statement(prelude).is_some() {
                        Some(map_css_level(body, nesting + 1, rule, statement))
                    } else {
                        None
                    };
                    let Some(safe_body) = mapped.filter(|b| !b.is_empty()) else {
                        continue;
                    };
                    out.push_str(prelude);
                    out.push('{');
                    out.push_str(&safe_body);
                    out.push('}');
                }
            }
            ';' if depth == 0 => {
                let text = css[start..=i].trim();
                start = i + 1;
                if let Some(kept) = statement(text) {
                    out.push_str(&kept);
                }
            }
            _ => {}
        }
    }

    // Declarations may trail nested rules inside a block; an unclosed rule is dropped.
    let tail = css[start..].trim();
    if depth == 0 && quote.is_none() && !tail.is_empty() {
        if let Some(kept) = statement(tail) {
            out.push_str(&kept);
        }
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

struct RewriteContext<'o> {
    options: &'o RewriteOptions,
    report: RewriteReport,
    entities: HashMap<String, String>,
    /// Decimals for this document, fixed once the root size is known.
    precision: Option<usize>,
    keep_space: bool,
}

impl RewriteContext<'_> {
    fn resolve_entity(&self, name: &str) -> Option<&str> {
        self.entities
            .get(name)
            .map(String::as_str)
            .or_else(|| resolve_predefined_entity(name))
    }

    fn attribute_value(&self, attr: &Attribute<'_>) -> String {
        attr.unescape_value_with(|name| self.resolve_entity(name))
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).into_owned())
    }

    /// Decides whether to drop an element with everything inside it, and records why.
    fn drops_element(&mut self, tag: &str, src: &BytesStart<'_>) -> bool {
        let lower = tag.to_ascii_lowercase();
        if is_script_element(tag) {
            self.report.scripts += 1;
            return true;
        }
        if is_embedded_html_element(tag) {
            self.report.embedded_html += 1;
            return true;
        }
        if is_metadata_element(&lower) {
            if self.options.preserve_copyright {
                return false;
            }
            self.report.metadata += 1;
            return true;
        }
        if lower == "desc" {
            return !(self.options.preserve_copyright || self.options.keep_desc);
        }
        if is_editor_element(&lower) {
            self.report.editor_data += 1;
            return true;
        }
        let local = local_name(&lower);
        if matches!(
            local,
            "animate" | "animatetransform" | "animatemotion" | "animatecolor" | "set"
        ) {
            self.report.animated = true;
        }
        if self.options.strip_remote && matches!(local, "image" | "use") {
            let remote = src.attributes().flatten().any(|attr| {
                std::str::from_utf8(attr.key.as_ref()).is_ok_and(is_uri_attribute)
                    && is_remote_uri(&self.attribute_value(&attr))
            });
            if remote {
                self.report.remote_links += 1;
                return true;
            }
        }
        false
    }

    /// Filters `a:b;c:d` declarations and writes them without extra spaces.
    fn sanitize_declarations(&mut self, css: &str) -> String {
        let mut parts = Vec::new();
        for decl in split_css_declarations(css) {
            if contains_unsafe_css_pattern(decl) {
                self.report.unsafe_css += 1;
                continue;
            }
            if self.options.strip_remote && has_remote_css_reference(decl) {
                self.report.remote_links += 1;
                continue;
            }
            parts.push(match decl.split_once(':') {
                Some((k, v)) => format!("{}:{}", k.trim(), v.trim()),
                None => decl.to_string(),
            });
        }
        parts.join(";")
    }

    fn sanitize_stylesheet(&mut self, css: &str) -> String {
        let css = strip_css_comments(css);
        let lower = css.to_ascii_lowercase();
        if lower.contains("animation") || lower.contains("transition") {
            self.report.animated = true;
        }
        let ctx = std::cell::RefCell::new(self);
        map_css_rules(
            &css,
            &mut |prelude, body| {
                let mut ctx = ctx.borrow_mut();
                if contains_unsafe_css_pattern(prelude) {
                    ctx.report.unsafe_css += 1;
                    return None;
                }
                let is_font_face = prelude.to_ascii_lowercase().starts_with("@font-face");
                if is_font_face && ctx.options.strip_remote && has_remote_css_reference(body) {
                    ctx.report.remote_links += 1;
                    return None;
                }
                Some(ctx.sanitize_declarations(body))
            },
            &mut |text| {
                if contains_unsafe_css_pattern(text) {
                    ctx.borrow_mut().report.unsafe_css += 1;
                    return None;
                }
                Some(text.to_string())
            },
        )
    }

    fn clean_start_tag(&mut self, src: &BytesStart<'_>, tag: &str) -> BytesStart<'static> {
        let preserve_copyright = self.options.preserve_copyright;
        let precision = self.options.precision.map(|base| {
            *self
                .precision
                .get_or_insert_with(|| base + precision_boost(src))
        });
        let is_anchor = local_name(tag).eq_ignore_ascii_case("a");
        let mut elem = BytesStart::new(tag.to_string());

        for attr in src.attributes().flatten() {
            let Ok(key) = std::str::from_utf8(attr.key.as_ref()) else {
                continue;
            };
            let lower = key.to_ascii_lowercase();
            if lower.starts_with("on") && lower.len() > 2 {
                self.report.event_handlers += 1;
                continue;
            }
            if is_junk_attribute(key, preserve_copyright) {
                if lower.starts_with("inkscape:") || lower.starts_with("sodipodi:") {
                    self.report.editor_data += 1;
                }
                continue;
            }
            if lower == "xml:space" && !self.keep_space {
                continue;
            }
            let val = self.attribute_value(&attr);

            // `<animate>` can also write a link target through these attributes.
            let is_animated_value = matches!(lower.as_str(), "to" | "from" | "by" | "values");
            if (is_uri_attribute(key) && is_unsafe_uri(&val))
                || (is_animated_value && val.split(';').any(is_script_uri))
            {
                self.report.unsafe_links += 1;
                continue;
            }
            if self.options.strip_remote
                && (lower == "xml:base"
                    || (is_uri_attribute(key) && !is_anchor && is_remote_uri(&val))
                    || (is_animated_value && val.split(';').any(is_remote_uri))
                    || (lower != "style" && has_remote_css_reference(&val)))
            {
                self.report.remote_links += 1;
                continue;
            }

            let final_val = if lower == "style" {
                if val.to_ascii_lowercase().contains("animation") {
                    self.report.animated = true;
                }
                self.sanitize_declarations(&val)
            } else {
                match precision {
                    Some(p) if key == "d" => round_path_data(&val, p).unwrap_or(val),
                    // These values scale the whole drawing, so a small rounding error becomes visible.
                    Some(p) if matches!(key, "transform" | "viewBox") => {
                        round_svg_numbers(&val, p + SCALE_EXTRA_PRECISION)
                    }
                    Some(p) if is_numeric_geometry_attr(key) => round_svg_numbers(&val, p),
                    _ => val,
                }
            };

            if matches!(lower.as_str(), "class" | "style") && final_val.trim().is_empty() {
                continue;
            }
            elem.push_attribute((key, final_val.as_str()));
        }

        elem
    }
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
    fn svg_illustrator_entities_are_resolved() {
        let raw = r#"<?xml version="1.0"?><!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
  <!ENTITY ns_svg "http://www.w3.org/2000/svg">
  <!ENTITY note "A &amp; B">
]><svg xmlns="&ns_svg;" width="10" height="10"><text>&note; &lt;</text></svg>"#;
        let s = clean(raw, 80);
        assert!(s.contains(r#"xmlns="http://www.w3.org/2000/svg""#), "{s}");
        assert!(!s.contains("&note;"), "{s}");
        assert!(s.contains("&lt;"), "{s}");
    }

    #[test]
    fn svg_truncated_file_is_an_error() {
        let raw = br#"<svg xmlns="http://www.w3.org/2000/svg"><g><path d="M0 0"/>"#;
        assert!(optimize_svg(raw, 80, false).is_err());
    }

    #[test]
    fn svg_escaped_css_and_animated_links_are_removed() {
        let raw = r#"<svg xmlns="http://www.w3.org/2000/svg"><style>.a{background:url(\6a avascript:alert(1));fill:red}</style><a><set attributeName="href" to="java script:alert(1)"/></a></svg>"#;
        let s = clean(raw, 80);
        assert!(s.contains(".a{fill:red}"), "{s}");
        assert!(!s.contains("alert"), "{s}");
    }

    #[test]
    fn svg_embedded_png_in_style_survives() {
        let raw = r#"<svg xmlns="http://www.w3.org/2000/svg"><rect style="fill:red; background:url(data:image/png;base64,iVBORw0KGgo=)"/></svg>"#;
        assert!(
            clean(raw, 80).contains("fill:red;background:url(data:image/png;base64,iVBORw0KGgo=)")
        );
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
