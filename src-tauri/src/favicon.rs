use crate::color;
use crate::processor::{metadata, transforms};
use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{DynamicImage, RgbaImage};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct FaviconFileItem {
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub size: u64,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FaviconBundleResult {
    pub output_dir: String,
    pub files: Vec<FaviconFileItem>,
    pub html_snippet: String,
}

/// Center-crops an image into a 1:1 square before generating icons.
fn crop_square_rgba(img: &DynamicImage) -> RgbaImage {
    let rgba = img.to_rgba8();
    let w = rgba.width();
    let h = rgba.height();
    if w == h {
        return rgba;
    }
    let side = w.min(h);
    let ox = (w - side) / 2;
    let oy = (h - side) / 2;
    let mut out = RgbaImage::new(side, side);
    for y in 0..side {
        for x in 0..side {
            out.put_pixel(x, y, *rgba.get_pixel(ox + x, oy + y));
        }
    }
    out
}

fn resize_rgba_lanczos(src: &RgbaImage, size: u32) -> Result<RgbaImage, String> {
    if src.width() == size && src.height() == size {
        return Ok(src.clone());
    }
    let src_fir = FirImage::from_vec_u8(
        src.width(),
        src.height(),
        src.as_raw().clone(),
        PixelType::U8x4,
    )
    .map_err(|e| format!("Favicon resize buffer error: {e}"))?;
    let mut dst_fir = FirImage::new(size, size, PixelType::U8x4);
    let opts = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3))
        .use_alpha(true);
    let mut resizer = Resizer::new();
    resizer
        .resize(&src_fir, &mut dst_fir, Some(&opts))
        .map_err(|e| format!("Favicon resize error ({size}x{size}): {e}"))?;
    RgbaImage::from_raw(size, size, dst_fir.into_vec())
        .ok_or_else(|| format!("Failed to rebuild RGBA image at {size}x{size}"))
}

fn encode_optimized_rgba_png(rgba: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut png_buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_buf, rgba.width(), rgba.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("Favicon PNG header error: {e}"))?;
        writer
            .write_image_data(rgba.as_raw())
            .map_err(|e| format!("Favicon PNG data error: {e}"))?;
    }
    let mut oxi_opts = oxipng::Options::from_preset(2);
    oxi_opts.strip = oxipng::StripChunks::Safe;
    Ok(oxipng::optimize_from_memory(&png_buf, &oxi_opts).unwrap_or(png_buf))
}

/// Packs multiple PNG images into a valid multi-resolution Windows `.ico` container.
pub fn encode_ico_from_pngs(entries: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    let count = entries.len().min(u16::MAX as usize);
    let header_len = 6usize;
    let dir_len = count * 16;
    let total_payload: usize = entries.iter().take(count).map(|(_, _, b)| b.len()).sum();
    let mut ico = Vec::with_capacity(header_len + dir_len + total_payload);

    // ICONDIR header: Reserved=0, Type=1 (ICO), Count=count
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(count as u16).to_le_bytes());

    let mut offset = (header_len + dir_len) as u32;
    for (w, h, data) in entries.iter().take(count) {
        let wb = if *w >= 256 { 0u8 } else { *w as u8 };
        let hb = if *h >= 256 { 0u8 } else { *h as u8 };
        let bytes_len = data.len() as u32;

        ico.push(wb);
        ico.push(hb);
        ico.push(0); // Color palette count (0 = >256 colors)
        ico.push(0); // Reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // Color planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // Bits per pixel
        ico.extend_from_slice(&bytes_len.to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());

        offset = offset.saturating_add(bytes_len);
    }

    for (_, _, data) in entries.iter().take(count) {
        ico.extend_from_slice(data);
    }

    ico
}

fn derive_manifest_names(input_path: &Path, custom_name: Option<&str>) -> (String, String) {
    if let Some(explicit) = custom_name.map(str::trim).filter(|s| !s.is_empty()) {
        return (explicit.to_string(), explicit.chars().take(16).collect());
    }
    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("App");
    let words: Vec<String> = stem
        .split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    let full = if words.is_empty() {
        "App".to_string()
    } else {
        words.join(" ")
    };
    let short: String = full.chars().take(16).collect();
    (full, short)
}

/// Generates a complete Web & App Favicon bundle (`favicon.ico`, PNG icons, `site.webmanifest`)
/// inside `<target_base>/rustpix_favicons/` after applying EXIF orientation and sRGB normalization.
#[allow(dead_code)]
pub fn generate_favicon_bundle(
    input_path: &Path,
    output_dir: Option<&Path>,
) -> Result<FaviconBundleResult, String> {
    generate_favicon_bundle_with_options(input_path, output_dir, None, None)
}

pub fn generate_favicon_bundle_with_options(
    input_path: &Path,
    output_dir: Option<&Path>,
    app_name: Option<&str>,
    theme_color: Option<&str>,
) -> Result<FaviconBundleResult, String> {
    let raw = fs::read(input_path)
        .map_err(|e| format!("Không thể đọc ảnh gốc {}: {e}", input_path.display()))?;
    let exif_ori = metadata::read_exif_orientation(&raw);
    let (decoded, meta) = color::decode_with_metadata(&raw)?;
    let (oriented, _) =
        transforms::apply_exif_and_decoder_orientation(decoded, exif_ori, meta.decoder_orientation);
    let (normalized, _) = color::normalize_to_srgb(oriented, meta.icc_profile.as_deref());
    let square = crop_square_rgba(&normalized);

    let base_dir = match output_dir {
        Some(dir) => dir.to_path_buf(),
        None => input_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    let out_dir = base_dir.join("rustpix_favicons");
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("Không thể tạo thư mục {}: {e}", out_dir.display()))?;

    let specs: [(&str, u32); 6] = [
        ("favicon-16x16.png", 16),
        ("favicon-32x32.png", 32),
        ("favicon-48x48.png", 48),
        ("apple-touch-icon.png", 180),
        ("android-chrome-192x192.png", 192),
        ("android-chrome-512x512.png", 512),
    ];

    let mut files = Vec::new();
    let mut ico_entries = Vec::new();

    for (name, dim) in specs {
        let resized = resize_rgba_lanczos(&square, dim)?;
        let png_bytes = encode_optimized_rgba_png(&resized)?;
        let out_path = out_dir.join(name);
        fs::write(&out_path, &png_bytes).map_err(|e| format!("Không thể ghi {name}: {e}"))?;

        if dim <= 48 {
            ico_entries.push((dim, dim, png_bytes.clone()));
        }

        files.push(FaviconFileItem {
            file_name: name.to_string(),
            width: dim,
            height: dim,
            size: png_bytes.len() as u64,
            path: out_path.to_string_lossy().to_string(),
        });
    }

    let ico_bytes = encode_ico_from_pngs(&ico_entries);
    let ico_path = out_dir.join("favicon.ico");
    fs::write(&ico_path, &ico_bytes).map_err(|e| format!("Không thể ghi favicon.ico: {e}"))?;
    files.insert(
        0,
        FaviconFileItem {
            file_name: "favicon.ico".to_string(),
            width: 48,
            height: 48,
            size: ico_bytes.len() as u64,
            path: ico_path.to_string_lossy().to_string(),
        },
    );

    let (full_name, short_name) = derive_manifest_names(input_path, app_name);
    let accent = theme_color
        .map(str::trim)
        .filter(|s| s.starts_with('#') && (s.len() == 7 || s.len() == 4))
        .unwrap_or("#c2410c");
    let manifest_json = serde_json::json!({
        "name": full_name,
        "short_name": short_name,
        "icons": [
            { "src": "/android-chrome-192x192.png", "sizes": "192x192", "type": "image/png" },
            { "src": "/android-chrome-512x512.png", "sizes": "512x512", "type": "image/png" }
        ],
        "theme_color": accent,
        "background_color": "#ffffff",
        "display": "standalone"
    });
    let manifest = serde_json::to_string_pretty(&manifest_json)
        .map_err(|e| format!("Failed to serialize site.webmanifest: {e}"))?;
    let manifest_path = out_dir.join("site.webmanifest");
    fs::write(&manifest_path, manifest.as_bytes())
        .map_err(|e| format!("Không thể ghi site.webmanifest: {e}"))?;
    files.push(FaviconFileItem {
        file_name: "site.webmanifest".to_string(),
        width: 0,
        height: 0,
        size: manifest.len() as u64,
        path: manifest_path.to_string_lossy().to_string(),
    });

    let html_snippet = [
        r#"<link rel="icon" href="/favicon.ico" sizes="any" />"#,
        r#"<link rel="icon" type="image/png" sizes="32x32" href="/favicon-32x32.png" />"#,
        r#"<link rel="icon" type="image/png" sizes="16x16" href="/favicon-16x16.png" />"#,
        r#"<link rel="apple-touch-icon" sizes="180x180" href="/apple-touch-icon.png" />"#,
        r#"<link rel="manifest" href="/site.webmanifest" />"#,
    ]
    .join("\n");

    Ok(FaviconBundleResult {
        output_dir: out_dir.to_string_lossy().to_string(),
        files,
        html_snippet,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_multi_entry_ico() {
        let p16 = vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4];
        let p32 = vec![0x89, b'P', b'N', b'G', 5, 6, 7, 8, 9];
        let ico = encode_ico_from_pngs(&[(16, 16, p16.clone()), (32, 32, p32.clone())]);

        assert_eq!(&ico[0..6], &[0, 0, 1, 0, 2, 0]);
        assert_eq!(ico.len(), 6 + 32 + p16.len() + p32.len());
        assert_eq!(ico[6], 16);
        assert_eq!(ico[7], 16);
        assert_eq!(ico[22], 32);
        assert_eq!(ico[23], 32);
    }

    #[test]
    fn derives_manifest_name_from_filename() {
        let (full, short) = derive_manifest_names(Path::new("/tmp/my-cool_brand.png"), None);
        assert_eq!(full, "My Cool Brand");
        assert_eq!(short, "My Cool Brand");
    }

    #[test]
    fn generate_bundle_with_custom_name_and_theme_color() {
        let base = std::env::temp_dir().join(format!("rustpix_fav_test_{}", std::process::id()));
        let out_base = base.join("out");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&out_base).unwrap();

        let src_path = base.join("logo.png");
        let img = RgbaImage::from_pixel(32, 32, image::Rgba([20, 120, 220, 255]));
        DynamicImage::ImageRgba8(img).save(&src_path).unwrap();

        let res = generate_favicon_bundle_with_options(
            &src_path,
            Some(&out_base),
            Some("My Brand"),
            Some("#123456"),
        )
        .unwrap();

        assert_eq!(res.files.len(), 8);
        let manifest_path = out_base.join("rustpix_favicons").join("site.webmanifest");
        let manifest_raw = fs::read_to_string(&manifest_path).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&manifest_raw).unwrap();
        assert_eq!(manifest["name"], "My Brand");
        assert_eq!(manifest["short_name"], "My Brand");
        assert_eq!(manifest["theme_color"], "#123456");

        let _ = fs::remove_dir_all(&base);
    }
}
