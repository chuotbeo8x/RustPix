//! "Clean SVG" tool: sanitizes a file, applies the optional color and viewBox changes, and offers
//! smaller candidates. The UI draws every candidate next to `reference` and saves the first one
//! that looks the same, so nothing here needs an SVG renderer.

use crate::svg_opt::{
    local_name, map_css_rules, rewrite_svg, split_css_declarations, RewriteOptions, RewriteReport,
};
use quick_xml::events::{BytesStart, BytesText, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use svgm_core::{optimize_with_config, Config as SvgmConfig};
use walkdir::WalkDir;

pub const MAX_SVG_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_SVG_FILES: usize = 1000;
const OUTPUT_DIR_NAME: &str = "RustPix_SVG";
/// The path optimizer walks the tree recursively and compares neighbouring paths, so very deep or
/// very large files only get the safe cleanup.
const MAX_OPTIMIZE_DEPTH: usize = 200;
const MAX_OPTIMIZE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SvgCleanLevel {
    Safe,
    #[default]
    Balanced,
    Strong,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SvgCleanOptions {
    pub level: SvgCleanLevel,
    pub strip_remote: bool,
    pub keep_author: bool,
    pub current_color: bool,
    pub add_view_box: bool,
}

impl Default for SvgCleanOptions {
    fn default() -> Self {
        Self {
            level: SvgCleanLevel::Balanced,
            strip_remote: true,
            keep_author: false,
            current_color: false,
            add_view_box: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorStatus {
    Off,
    Changed,
    /// The icon already follows the text color.
    Already,
    /// Several colors, a gradient, or a picture: changing it would lose information.
    Multicolor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewBoxStatus {
    Present,
    Added,
    Missing,
}

#[derive(Debug, Clone, Serialize)]
pub struct SvgCandidate {
    pub level: SvgCleanLevel,
    pub svg: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SvgCleanResult {
    pub original: String,
    /// Sanitized file with the requested changes and untouched drawing data.
    pub reference: String,
    /// Smaller versions of `reference`, best first.
    pub candidates: Vec<SvgCandidate>,
    pub removed: RewriteReport,
    pub color: ColorStatus,
    pub view_box: ViewBoxStatus,
    /// Something was removed on purpose, so the original must not be written back.
    pub must_change: bool,
    /// `reference` may look different from `original` on purpose.
    pub look_changed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SvgFileItem {
    pub path: String,
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SvgScanResult {
    pub files: Vec<SvgFileItem>,
    /// More files were found than one run accepts.
    pub truncated: bool,
}

fn is_svg_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

/// Lists SVG files from picked files and folders, skipping folders this tool wrote.
pub fn scan_svg_files(paths: &[String]) -> SvgScanResult {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for raw in paths {
        let walker = WalkDir::new(raw)
            .follow_links(false)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| {
                e.depth() == 0
                    || !e.file_type().is_dir()
                    || !e
                        .file_name()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(OUTPUT_DIR_NAME)
            });
        for entry in walker.flatten() {
            let path = entry.path();
            if !entry.file_type().is_file() || !is_svg_path(path) {
                continue;
            }
            if !seen.insert(path.to_path_buf()) {
                continue;
            }
            if files.len() == MAX_SVG_FILES {
                return SvgScanResult {
                    files,
                    truncated: true,
                };
            }
            files.push(SvgFileItem {
                path: path.to_string_lossy().to_string(),
                name: entry.file_name().to_string_lossy().to_string(),
                size: entry.metadata().map(|m| m.len()).unwrap_or(0),
            });
        }
    }
    SvgScanResult {
        files,
        truncated: false,
    }
}

pub fn clean_svg_file(path: &Path, options: &SvgCleanOptions) -> Result<SvgCleanResult, String> {
    let size = fs::metadata(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?
        .len();
    if size > MAX_SVG_BYTES {
        return Err("SVG file is larger than 20 MB".to_string());
    }
    let bytes = fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let text = String::from_utf8(bytes).map_err(|_| "SVG file is not valid UTF-8".to_string())?;
    clean_svg(&text, options)
}

pub fn clean_svg(text: &str, options: &SvgCleanOptions) -> Result<SvgCleanResult, String> {
    if text.len() as u64 > MAX_SVG_BYTES {
        return Err("SVG file is larger than 20 MB".to_string());
    }
    let rewrite = RewriteOptions {
        precision: None,
        preserve_copyright: options.keep_author,
        keep_desc: true,
        strip_remote: options.strip_remote,
    };
    let (sanitized, removed) = rewrite_svg(text, &rewrite)?;
    let (sanitized, namespace_added) = declare_namespaces(sanitized);
    let paint = analyze_paint(&sanitized)?;
    let color = if options.current_color {
        paint.status()
    } else {
        ColorStatus::Off
    };
    let (reference, view_box) = apply_changes(
        &sanitized,
        (color == ColorStatus::Changed).then_some(&paint),
        options.add_view_box,
    )?;

    // Only a still picture can be compared, so animated files stop at the safe cleanup.
    let can_optimize = options.level != SvgCleanLevel::Safe
        && !removed.animated
        && removed.max_depth <= MAX_OPTIMIZE_DEPTH
        && reference.len() <= MAX_OPTIMIZE_BYTES;
    let candidates = if can_optimize {
        build_candidates(&reference, options)
    } else {
        Vec::new()
    };

    Ok(SvgCleanResult {
        original: text.to_string(),
        candidates,
        color,
        view_box,
        must_change: namespace_added
            || removed.removed_active_content()
            || removed.remote_links > 0
            || color == ColorStatus::Changed
            || view_box == ViewBoxStatus::Added,
        look_changed: removed.embedded_html > 0
            || removed.unsafe_css > 0
            || removed.remote_links > 0
            || color == ColorStatus::Changed,
        reference,
        removed,
    })
}

/// Tries settings from smallest output to most careful. Later entries exist so that one icon that
/// needs more decimals does not lose the whole optimization.
fn build_candidates(reference: &str, options: &SvgCleanOptions) -> Vec<SvgCandidate> {
    let boost = match drawing_size(reference) {
        Some(size) if size <= 2.0 => 2,
        Some(size) if size <= 10.0 => 1,
        _ => 0,
    };
    let mut attempts = vec![
        (SvgCleanLevel::Balanced, 3 + boost, true),
        (SvgCleanLevel::Balanced, 4 + boost, true),
        (SvgCleanLevel::Balanced, 4 + boost, false),
    ];
    if options.level == SvgCleanLevel::Strong {
        attempts.insert(0, (SvgCleanLevel::Strong, 2 + boost, true));
    }

    let mut candidates: Vec<SvgCandidate> = Vec::new();
    for (level, precision, merge_paths) in attempts {
        let Some(svg) = run_optimizer(reference, precision, merge_paths, options.keep_author)
        else {
            continue;
        };
        if svg.len() < reference.len() && candidates.iter().all(|c| c.svg != svg) {
            candidates.push(SvgCandidate { level, svg });
        }
    }
    candidates
}

fn run_optimizer(
    reference: &str,
    precision: u32,
    merge_paths: bool,
    keep_author: bool,
) -> Option<String> {
    let mut config = SvgmConfig {
        precision: Some(precision),
        ..SvgmConfig::default()
    };
    // Titles and descriptions are read aloud by screen readers.
    config.pass_overrides.insert("removeDesc".into(), false);
    if !merge_paths {
        config.pass_overrides.insert("mergePaths".into(), false);
    }
    if keep_author {
        config.pass_overrides.insert("removeMetadata".into(), false);
        // This pass also drops `rdf:*`; editor data is already gone from `reference`.
        config
            .pass_overrides
            .insert("removeEditorData".into(), false);
    }
    // A defect in the optimizer must not stop the remaining files.
    let svg = std::panic::catch_unwind(|| optimize_with_config(reference, &config))
        .ok()?
        .ok()?
        .data;
    is_safe_to_write(&svg).then_some(svg)
}

/// Whether the text is well-formed SVG without active content.
fn is_safe_to_write(svg: &str) -> bool {
    let options = RewriteOptions {
        preserve_copyright: true,
        keep_desc: true,
        ..RewriteOptions::default()
    };
    rewrite_svg(svg, &options).is_ok_and(|(_, report)| !report.removed_active_content())
}

/// Writes one cleaned file without ever replacing an existing one. Returns the path written.
pub fn save_clean_svg(
    svg: &str,
    file_name: &str,
    input_path: Option<&Path>,
    output_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    if !is_safe_to_write(svg) {
        return Err("Refusing to save an SVG that contains active content".to_string());
    }
    let dir = match (output_dir, input_path.and_then(Path::parent)) {
        (Some(dir), _) => dir.to_path_buf(),
        (None, Some(parent)) => parent.join(OUTPUT_DIR_NAME),
        (None, None) => return Err("Choose an output folder first".to_string()),
    };
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("icon");

    for index in 1..10_000 {
        let name = if index == 1 {
            format!("{stem}.svg")
        } else {
            format!("{stem}-{index}.svg")
        };
        let target = dir.join(name);
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Failed to create {}: {e}", target.display())),
        };
        if let Err(e) = file.write_all(svg.as_bytes()) {
            drop(file);
            let _ = fs::remove_file(&target);
            return Err(format!("Failed to write {}: {e}", target.display()));
        }
        return Ok(target);
    }
    Err(format!(
        "Too many copies of {stem}.svg in {}",
        dir.display()
    ))
}

fn attribute(src: &BytesStart<'_>, key: &str) -> Option<String> {
    src.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key.as_bytes())
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

/// Converts an absolute SVG length to pixels. Percentages and font units have no fixed size.
fn length_to_px(value: &str) -> Option<f64> {
    let value = value.trim();
    let split = value
        .find(|c: char| c.is_ascii_alphabetic() || c == '%')
        .unwrap_or(value.len());
    let number: f64 = value[..split].trim().parse().ok()?;
    let factor = match value[split..].to_ascii_lowercase().as_str() {
        "" | "px" => 1.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        _ => return None,
    };
    let px = number * factor;
    (px.is_finite() && px > 0.0).then_some(px)
}

fn root_element(svg: &str) -> Option<BytesStart<'_>> {
    let mut reader = Reader::from_str(svg);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) => return Some(e),
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
    }
}

/// Code copied from a web page often lacks `xmlns`, and a file without it does not open as a picture.
fn declare_namespaces(svg: String) -> (String, bool) {
    let missing = match root_element(&svg) {
        Some(root) if root.name().as_ref() == b"svg" => {
            let mut missing = String::new();
            if attribute(&root, "xmlns").is_none() {
                missing.push_str(r#" xmlns="http://www.w3.org/2000/svg""#);
            }
            if svg.contains("xlink:") && attribute(&root, "xmlns:xlink").is_none() {
                missing.push_str(r#" xmlns:xlink="http://www.w3.org/1999/xlink""#);
            }
            missing
        }
        _ => return (svg, false),
    };
    if missing.is_empty() {
        return (svg, false);
    }
    // `rewrite_svg` drops everything before the root except text, which cannot contain "<svg".
    (svg.replacen("<svg", &format!("<svg{missing}"), 1), true)
}

/// Longest side of the drawing in its own units.
fn drawing_size(svg: &str) -> Option<f64> {
    let root = root_element(svg)?;
    if let Some(view_box) = attribute(&root, "viewBox") {
        let nums: Vec<f64> = view_box
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|n| n.parse().ok())
            .collect();
        if let [_, _, w, h] = nums[..] {
            return Some(w.max(h));
        }
    }
    let width = attribute(&root, "width").and_then(|v| length_to_px(&v))?;
    let height = attribute(&root, "height").and_then(|v| length_to_px(&v))?;
    Some(width.max(height))
}

const BLACK: &str = "#000000";

/// Colors found in the visible drawing.
#[derive(Debug, Default)]
struct PaintInfo {
    colors: BTreeSet<String>,
    /// A shape relies on the default black fill.
    implicit_black: bool,
    /// Gradients, pictures, or variables that a single color cannot replace.
    complex: bool,
}

impl PaintInfo {
    fn status(&self) -> ColorStatus {
        let mut colors = self.colors.clone();
        if self.implicit_black {
            colors.insert(BLACK.to_string());
        }
        match (self.complex, colors.len()) {
            (true, _) => ColorStatus::Multicolor,
            (false, 0) => ColorStatus::Already,
            (false, 1) => ColorStatus::Changed,
            _ => ColorStatus::Multicolor,
        }
    }

    fn record(&mut self, property: &str, value: &str) {
        match property {
            "fill" | "stroke" => match normalize_color(value) {
                Paint::Color(color) => {
                    self.colors.insert(color);
                }
                Paint::Keep => {}
                Paint::Complex => self.complex = true,
            },
            "color" | "stop-color" | "flood-color" | "lighting-color"
                if !matches!(normalize_color(value), Paint::Keep) =>
            {
                self.complex = true;
            }
            _ => {}
        }
    }
}

enum Paint {
    Color(String),
    /// `none`, `currentColor`, and similar values that already work.
    Keep,
    Complex,
}

fn normalize_color(value: &str) -> Paint {
    let lower = value
        .trim()
        .trim_end_matches("!important")
        .trim_end()
        .to_ascii_lowercase();
    match lower.as_str() {
        "" | "none" | "transparent" | "inherit" | "currentcolor" => return Paint::Keep,
        "black" => return Paint::Color(BLACK.to_string()),
        "white" => return Paint::Color("#ffffff".to_string()),
        _ => {}
    }
    if lower.contains("url(") || lower.contains("var(") || lower.starts_with("context-") {
        return Paint::Complex;
    }
    if let Some(hex) = lower.strip_prefix('#') {
        if hex.len() == 3 {
            return Paint::Color(hex.chars().fold("#".to_string(), |mut out, c| {
                out.push(c);
                out.push(c);
                out
            }));
        }
    }
    if let Some(args) = lower
        .strip_prefix("rgb(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let channels: Vec<u8> = args
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect();
        if let [r, g, b] = channels[..] {
            return Paint::Color(format!("#{r:02x}{g:02x}{b:02x}"));
        }
    }
    Paint::Color(lower)
}

#[derive(Clone, Copy, Default)]
struct PaintScope {
    /// Inside a mask or clip path, where colors mean visibility.
    excluded: bool,
    has_fill: bool,
}

fn is_paint_excluded(local: &str) -> bool {
    matches!(local, "mask" | "clipPath")
}

fn is_filled_shape(local: &str) -> bool {
    matches!(
        local,
        "path" | "rect" | "circle" | "ellipse" | "polygon" | "polyline" | "text"
    )
}

fn analyze_paint(svg: &str) -> Result<PaintInfo, String> {
    let mut reader = Reader::from_str(svg);
    let mut info = PaintInfo::default();
    let mut scopes = vec![PaintScope::default()];
    let mut in_style = false;
    let mut css_has_fill = false;
    // Shapes with a class may get their fill from a stylesheet that comes later in the file.
    let mut classed_without_fill = false;

    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(event @ (Event::Start(_) | Event::Empty(_))) => {
                let (e, is_start) = match &event {
                    Event::Start(e) => (e, true),
                    Event::Empty(e) => (e, false),
                    _ => unreachable!("matched above"),
                };
                let name = e.name();
                let local = local_name(std::str::from_utf8(name.as_ref()).unwrap_or(""));
                let mut scope = scopes.last().copied().unwrap_or_default();
                scope.excluded |= is_paint_excluded(local);
                let mut has_class = false;
                for attr in e.attributes().flatten() {
                    let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                    let Ok(value) = attr.unescape_value() else {
                        continue;
                    };
                    let mut visit = |property: &str, value: &str| {
                        if property == "fill" && !value.trim().eq_ignore_ascii_case("inherit") {
                            scope.has_fill = true;
                        }
                        if !scope.excluded {
                            info.record(property, value);
                        }
                    };
                    if key == "style" {
                        for decl in split_css_declarations(&value) {
                            if let Some((k, v)) = decl.split_once(':') {
                                visit(&k.trim().to_ascii_lowercase(), v);
                            }
                        }
                    } else if key == "class" {
                        has_class = true;
                    } else {
                        visit(key, &value);
                    }
                }
                if !scope.excluded {
                    if matches!(local, "image" | "feImage") {
                        info.complex = true;
                    }
                    if is_filled_shape(local) && !scope.has_fill {
                        if has_class {
                            classed_without_fill = true;
                        } else {
                            info.implicit_black = true;
                        }
                    }
                }
                if is_start {
                    in_style = local == "style";
                    scopes.push(scope);
                }
            }
            Ok(Event::End(_)) => {
                in_style = false;
                scopes.pop();
            }
            Ok(Event::Text(e)) if in_style => {
                let css = e.unescape().map_err(|e| format!("SVG style error: {e}"))?;
                map_css_rules(
                    &css,
                    &mut |_, body| {
                        for decl in split_css_declarations(body) {
                            if let Some((k, v)) = decl.split_once(':') {
                                let property = k.trim().to_ascii_lowercase();
                                css_has_fill |= property == "fill";
                                info.record(&property, v);
                            }
                        }
                        None
                    },
                    &mut |text| Some(text.to_string()),
                );
            }
            Ok(_) => {}
            Err(e) => return Err(format!("SVG parse error: {e}")),
        }
    }
    info.implicit_black |= classed_without_fill && !css_has_fill;
    Ok(info)
}

fn recolor(property: &str, value: &str) -> Option<&'static str> {
    (matches!(property, "fill" | "stroke") && matches!(normalize_color(value), Paint::Color(_)))
        .then_some("currentColor")
}

fn recolor_declarations(css: &str) -> String {
    split_css_declarations(css)
        .into_iter()
        .map(|decl| match decl.split_once(':') {
            Some((k, v)) => {
                let property = k.trim();
                let value = recolor(&property.to_ascii_lowercase(), v).unwrap_or(v.trim());
                format!("{property}:{value}")
            }
            None => decl.to_string(),
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// Applies the changes the user asked for: text color and a missing viewBox.
fn apply_changes(
    svg: &str,
    paint: Option<&PaintInfo>,
    add_view_box: bool,
) -> Result<(String, ViewBoxStatus), String> {
    let mut reader = Reader::from_str(svg);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let mut excluded = vec![false];
    let mut in_style = false;
    let mut view_box = None;

    loop {
        let event = reader
            .read_event()
            .map_err(|e| format!("SVG parse error: {e}"))?;
        let out = match event {
            Event::Eof => break,
            Event::Start(e) => {
                let is_root = view_box.is_none();
                let (elem, skip) = change_element(
                    &e,
                    paint,
                    add_view_box,
                    is_root.then_some(&mut view_box),
                    excluded.last().copied().unwrap_or(false),
                )?;
                in_style =
                    local_name(std::str::from_utf8(e.name().as_ref()).unwrap_or("")) == "style";
                excluded.push(skip);
                Event::Start(elem)
            }
            Event::Empty(e) => {
                let is_root = view_box.is_none();
                let (elem, _) = change_element(
                    &e,
                    paint,
                    add_view_box,
                    is_root.then_some(&mut view_box),
                    excluded.last().copied().unwrap_or(false),
                )?;
                Event::Empty(elem)
            }
            Event::End(e) => {
                in_style = false;
                excluded.pop();
                Event::End(e)
            }
            Event::Text(e) if in_style && paint.is_some() => {
                let css = e.unescape().map_err(|e| format!("SVG style error: {e}"))?;
                let css = map_css_rules(
                    &css,
                    &mut |_, body| Some(recolor_declarations(body)),
                    &mut |text| Some(text.to_string()),
                );
                Event::Text(BytesText::from_escaped(quick_xml::escape::escape(css)))
            }
            other => other,
        };
        writer
            .write_event(out)
            .map_err(|e| format!("SVG write error: {e}"))?;
    }

    let status = view_box.ok_or_else(|| "The file has no <svg> element".to_string())?;
    let svg = String::from_utf8(writer.into_inner().into_inner())
        .map_err(|e| format!("SVG write error: {e}"))?;
    Ok((svg, status))
}

fn change_element(
    src: &BytesStart<'_>,
    paint: Option<&PaintInfo>,
    add_view_box: bool,
    root: Option<&mut Option<ViewBoxStatus>>,
    parent_excluded: bool,
) -> Result<(BytesStart<'static>, bool), String> {
    let name = src.name();
    let tag = std::str::from_utf8(name.as_ref()).unwrap_or("");
    let local = local_name(tag);
    let excluded = parent_excluded || is_paint_excluded(local);

    let mut elem = BytesStart::new(tag.to_string());
    for attr in src.attributes().flatten() {
        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
        let value = attr
            .unescape_value()
            .map_err(|e| format!("SVG attribute error: {e}"))?;
        if paint.is_some() && !excluded {
            if key == "style" {
                elem.push_attribute((key, recolor_declarations(&value).as_str()));
                continue;
            }
            if let Some(color) = recolor(key, &value) {
                elem.push_attribute((key, color));
                continue;
            }
        }
        elem.push_attribute((key, value.as_ref()));
    }

    if let Some(view_box) = root {
        if local != "svg" {
            return Err("The file has no <svg> element".to_string());
        }
        if paint.is_some_and(|p| p.implicit_black) && attribute(src, "fill").is_none() {
            elem.push_attribute(("fill", "currentColor"));
        }
        let size = attribute(src, "width")
            .and_then(|w| length_to_px(&w))
            .zip(attribute(src, "height").and_then(|h| length_to_px(&h)));
        *view_box = Some(match (attribute(src, "viewBox"), size) {
            (Some(_), _) => ViewBoxStatus::Present,
            (None, Some((w, h))) if add_view_box => {
                let round = |n: f64| (n * 1000.0).round() / 1000.0;
                let value = format!("0 0 {} {}", round(w), round(h));
                elem.push_attribute(("viewBox", value.as_str()));
                ViewBoxStatus::Added
            }
            _ => ViewBoxStatus::Missing,
        });
    }
    Ok((elem, excluded))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;

    fn run(body: &str, options: &SvgCleanOptions) -> SvgCleanResult {
        clean_svg(body, options).unwrap()
    }

    fn color_options() -> SvgCleanOptions {
        SvgCleanOptions {
            current_color: true,
            ..SvgCleanOptions::default()
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rustpix-svg-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reports_and_removes_active_and_remote_content() {
        let raw = format!(
            r#"<svg {NS} viewBox="0 0 9 9" onload="x()"><!-- c --><title>T</title><desc>D</desc><script>a()</script><image href="https://e.example/a.png"/><style>@font-face{{font-family:F;src:url(https://e.example/f.woff)}}.a{{fill:red;filter:url(//e.example/f)}}</style><a href="https://ok.example"><rect class="a" width="9" height="9"/></a></svg>"#
        );
        let res = run(&raw, &SvgCleanOptions::default());
        assert_eq!(res.removed.scripts, 1);
        assert_eq!(res.removed.event_handlers, 1);
        assert_eq!(res.removed.remote_links, 3);
        assert_eq!(res.removed.comments, 1);
        assert!(res.must_change);
        assert!(!res.candidates.is_empty());
        for svg in std::iter::once(&res.reference).chain(res.candidates.iter().map(|c| &c.svg)) {
            assert!(!svg.contains("e.example"), "{svg}");
            assert!(!svg.contains("<script"), "{svg}");
            assert!(svg.contains("https://ok.example"), "{svg}");
            assert!(svg.contains("<title>T</title><desc>D</desc>"), "{svg}");
        }

        let keep = SvgCleanOptions {
            strip_remote: false,
            ..SvgCleanOptions::default()
        };
        let res = run(&raw, &keep);
        assert_eq!(res.removed.remote_links, 0);
        assert!(res.reference.contains("https://e.example/a.png"));
    }

    #[test]
    fn single_color_icons_follow_text_color() {
        for body in [
            r#"<path d="M0 0h9v9z"/>"#,
            r##"<path fill="#000" d="M0 0h9v9z"/><path style="fill:black;stroke:none" d="M0 0h9v9z"/>"##,
            r#"<style>.a{fill:red}</style><path class="a" d="M0 0h9v9z"/>"#,
            r#"<g fill="none" stroke="red"><path d="M0 0h9v9z"/></g>"#,
            r##"<mask id="m"><rect fill="#fff" width="9" height="9"/></mask><path fill="red" mask="url(#m)" d="M0 0h9v9z"/>"##,
        ] {
            let raw = format!(r#"<svg {NS} viewBox="0 0 9 9">{body}</svg>"#);
            let res = run(&raw, &color_options());
            assert_eq!(res.color, ColorStatus::Changed, "{body}");
            assert!(res.reference.contains("currentColor"), "{}", res.reference);
            assert!(!res.reference.contains("red"), "{}", res.reference);
            assert_eq!(
                body.contains("<mask"),
                res.reference.contains("#fff"),
                "{}",
                res.reference
            );
        }
    }

    #[test]
    fn multicolor_icons_are_left_alone() {
        for body in [
            r#"<path fill="red" d="M0 0h9v9z"/><path d="M0 0h9v9z"/>"#,
            r#"<path fill="red" stroke="blue" d="M0 0h9v9z"/>"#,
            r##"<linearGradient id="g"><stop stop-color="red"/></linearGradient><path fill="url(#g)" d="M0 0h9v9z"/>"##,
        ] {
            let raw = format!(r#"<svg {NS} viewBox="0 0 9 9">{body}</svg>"#);
            let res = run(&raw, &color_options());
            assert_eq!(res.color, ColorStatus::Multicolor, "{body}");
            assert!(!res.reference.contains("currentColor"));
        }
        let raw = format!(r#"<svg {NS} fill="currentColor"><path d="M0 0h9v9z"/></svg>"#);
        assert_eq!(run(&raw, &color_options()).color, ColorStatus::Already);
    }

    #[test]
    fn adds_missing_view_box_from_absolute_size() {
        let raw = format!(r#"<svg {NS} width="1in" height="48px"><path d="M0 0h9v9z"/></svg>"#);
        let res = run(&raw, &SvgCleanOptions::default());
        assert_eq!(res.view_box, ViewBoxStatus::Added);
        assert!(res.reference.contains(r#"viewBox="0 0 96 48""#));

        let raw = format!(r#"<svg {NS} width="100%" height="48"><path d="M0 0h9v9z"/></svg>"#);
        let res = run(&raw, &SvgCleanOptions::default());
        assert_eq!(res.view_box, ViewBoxStatus::Missing);
    }

    #[test]
    fn code_without_namespaces_becomes_a_working_file() {
        let raw = r##"<svg viewBox="0 0 9 9"><use xlink:href="#a"/><path id="a" d="M 0 0 L 9 9 L 0 9 Z"/></svg>"##;
        let res = run(raw, &SvgCleanOptions::default());
        assert!(res.must_change && !res.candidates.is_empty());
        assert!(res.reference.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox"#));
    }

    #[test]
    fn animated_deep_and_safe_level_files_skip_path_optimization() {
        let path = r#"<path d="M 0.0000 0.0000 L 9.0000 9.0000 L 0.0000 9.0000 Z"/>"#;
        let animated =
            format!(r#"<svg {NS}><g><animate attributeName="opacity" to="0"/>{path}</g></svg>"#);
        let res = run(&animated, &SvgCleanOptions::default());
        assert!(res.removed.animated && res.candidates.is_empty());

        let deep = format!(
            "<svg {NS}>{}{path}{}</svg>",
            "<g>".repeat(50_000),
            "</g>".repeat(50_000)
        );
        assert!(run(&deep, &SvgCleanOptions::default())
            .candidates
            .is_empty());

        let still = format!(r#"<svg {NS}>{path}</svg>"#);
        let safe = SvgCleanOptions {
            level: SvgCleanLevel::Safe,
            ..SvgCleanOptions::default()
        };
        let res = run(&still, &safe);
        assert!(res.candidates.is_empty() && res.reference.contains("M 0.0000 0.0000"));
        assert!(!run(&still, &SvgCleanOptions::default())
            .candidates
            .is_empty());
    }

    #[test]
    fn keeps_author_only_when_asked() {
        let raw = format!(
            r#"<svg {NS} xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/"><metadata><rdf:RDF><dc:creator>Lan</dc:creator></rdf:RDF></metadata><path d="M 0 0 L 9 9 L 0 9 Z"/></svg>"#
        );
        assert!(!run(&raw, &SvgCleanOptions::default())
            .reference
            .contains("Lan"));
        let keep = SvgCleanOptions {
            keep_author: true,
            ..SvgCleanOptions::default()
        };
        let res = run(&raw, &keep);
        assert!(!res.candidates.is_empty());
        assert!(res.candidates.iter().all(|c| c.svg.contains("Lan")));
    }

    #[test]
    fn broken_files_are_errors() {
        for raw in ["", "hello", "<html></html>", "<svg><g></svg>", "<svg><g>"] {
            assert!(
                clean_svg(raw, &SvgCleanOptions::default()).is_err(),
                "{raw}"
            );
        }
    }

    #[test]
    fn saving_never_overwrites_and_rescans_skip_output() {
        let dir = temp_dir("save");
        let source = dir.join("icon.svg");
        let svg = format!("<svg {NS}/>");
        fs::write(&source, "original").unwrap();

        let first = save_clean_svg(&svg, "icon.svg", Some(&source), None).unwrap();
        let second = save_clean_svg(&svg, "icon.svg", Some(&source), None).unwrap();
        assert_eq!(first, dir.join("RustPix_SVG").join("icon.svg"));
        assert_eq!(second, dir.join("RustPix_SVG").join("icon-2.svg"));

        // Choosing the source folder itself must still keep the original.
        let third = save_clean_svg(&svg, "../icon.svg", None, Some(&dir)).unwrap();
        assert_eq!(third, dir.join("icon-2.svg"));
        assert_eq!(fs::read_to_string(&source).unwrap(), "original");

        assert!(save_clean_svg("<svg onload='x()'/>", "a", None, Some(&dir)).is_err());
        assert!(save_clean_svg(&svg, "a", None, None).is_err());

        let scan = scan_svg_files(&[dir.to_string_lossy().to_string()]);
        assert_eq!(scan.files.len(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }
}
