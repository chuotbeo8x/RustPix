use crate::api;
use crate::config::{
    self, effective_dedicated_output_dir, AppConfig, OutputFormat, OutputMode, ResizeMode,
};
use crate::processor::{
    collect_scanned_images, process_single_image_with_allocator, FileProcessResult,
    OutputPathAllocator,
};
use clap::{Parser, Subcommand};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Parser)]
#[command(
    name = "rustpix",
    version,
    about = "RustPix — 100% Portable Image Optimizer (GUI, CLI & Local HTTP API)"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Tối ưu ảnh hoặc thư mục ảnh (đệ quy, đa luồng)
    Optimize(Box<OptimizeArgs>),

    /// Khởi chạy Local HTTP API không cần mở giao diện
    Serve {
        /// Địa chỉ lắng nghe (mặc định 127.0.0.1)
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// Cổng lắng nghe (mặc định 3845)
        #[arg(short, long, default_value_t = 3845)]
        port: u16,

        /// Cho phép lắng nghe địa chỉ ngoài loopback (vd 0.0.0.0) trong mạng LAN
        #[arg(long)]
        allow_lan: bool,
    },

    /// Liệt kê các Preset đã lưu trong config.json portable
    Presets {
        /// Xuất dạng JSON
        #[arg(long)]
        json: bool,
    },

    /// In ra JSON cấu hình mặc định sạch để đóng gói bản phân phối Portable
    #[command(name = "default-config")]
    DefaultConfig,
}

#[derive(clap::Args)]
pub struct OptimizeArgs {
    /// Danh sách đường dẫn file hoặc thư mục
    #[arg(required = true)]
    paths: Vec<String>,

    /// Định dạng đầu ra: original, auto, jpeg, png, webp, avif
    #[arg(short, long)]
    format: Option<String>,

    /// Chất lượng nén (1..100)
    #[arg(short, long)]
    quality: Option<u8>,

    /// Chiều rộng tối đa (px)
    #[arg(short = 'w', long)]
    max_width: Option<u32>,

    /// Chiều cao tối đa (px)
    #[arg(long)]
    max_height: Option<u32>,

    /// Chế độ resize khi có giới hạn chiều: fit, longest_edge
    #[arg(long)]
    resize_mode: Option<String>,

    /// Cắt tỷ lệ trung tâm (vd: 1:1, 16:9, 4:5)
    #[arg(long)]
    crop: Option<String>,

    /// Tự cắt viền trong suốt / đồng màu
    #[arg(long)]
    auto_trim: bool,

    /// Dung lượng mục tiêu tối đa (KB)
    #[arg(long)]
    target_kb: Option<u32>,

    /// Màu nền ghép khi chuyển PNG -> JPEG (vd: #FFFFFF)
    #[arg(long)]
    bg_color: Option<String>,

    /// Mẫu đổi tên đầu ra (vd: {name}-opt, {name}_{w}x{h})
    #[arg(long)]
    rename: Option<String>,

    /// Chế độ lưu đầu ra: dedicated, sibling, overwrite
    #[arg(long)]
    output_mode: Option<String>,

    /// Thư mục đầu ra tùy chỉnh khi dùng chế độ dedicated
    #[arg(short, long)]
    output_dir: Option<String>,

    /// Mức tối ưu Oxipng (0..6)
    #[arg(long)]
    png_preset: Option<u8>,

    /// Ghi đè trực tiếp lên file gốc thay vì lưu ra thư mục riêng
    #[arg(long)]
    overwrite: bool,

    /// Bật dò ngưỡng sai lệch thị giác DSSIM (vd: 0.006)
    #[arg(long)]
    dssim: Option<f64>,

    /// Áp dụng preset theo ID hoặc tên (vd: web-blog, email, archive)
    #[arg(short, long)]
    preset: Option<String>,

    /// Xuất thêm bộ ảnh srcset theo danh sách chiều rộng (vd: 480,768,1200)
    #[arg(long)]
    srcset: Option<String>,

    /// Tắt chuẩn hóa ICC -> sRGB
    #[arg(long)]
    no_srgb: bool,

    /// Giữ lại Copyright/Author metadata trong JPEG/PNG/SVG
    #[arg(long)]
    preserve_copyright: bool,

    /// Xuất kết quả dạng JSON
    #[arg(long)]
    json: bool,
}

/// Entry point when `rustpix` is invoked with CLI arguments.
pub fn run_cli() -> i32 {
    let cli = Cli::parse();

    if matches!(cli.command, Commands::DefaultConfig) {
        let pkg = AppConfig::default_for_package();
        println!(
            "{}",
            serde_json::to_string_pretty(&pkg).unwrap_or_else(|_| "{}".to_string())
        );
        return 0;
    }

    let mut cfg = config::load_or_init_config()
        .map(|(c, _)| c)
        .unwrap_or_default();

    match cli.command {
        Commands::DefaultConfig => 0,
        Commands::Presets { json } => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&cfg.presets).unwrap_or_else(|_| "[]".to_string())
                );
            } else {
                println!("Danh sách Presets trong config.json:");
                for p in &cfg.presets {
                    let tag = if p.builtin {
                        "Mặc định"
                    } else {
                        "Tùy chỉnh"
                    };
                    println!("  - {} ({}) [{}]: {}", p.id, p.name, tag, p.description);
                }
            }
            0
        }
        Commands::Serve {
            host,
            port,
            allow_lan,
        } => {
            if let Err(e) = api::run_blocking_server(&host, port, allow_lan, cfg) {
                eprintln!("Lỗi HTTP API: {e}");
                return 1;
            }
            0
        }
        Commands::Optimize(opt_args) => {
            let OptimizeArgs {
                paths,
                format,
                quality,
                max_width,
                max_height,
                resize_mode,
                crop,
                auto_trim,
                target_kb,
                bg_color,
                rename,
                output_mode,
                output_dir,
                png_preset,
                overwrite,
                dssim,
                preset,
                srcset,
                no_srgb,
                preserve_copyright,
                json,
            } = *opt_args;
            if let Some(ref p) = preset {
                if !cfg.apply_preset_by_id(p) {
                    eprintln!(
                        "Không tìm thấy preset '{p}'. Dùng `rustpix presets` để xem danh sách."
                    );
                    return 1;
                }
            }

            if let Some(ref fmt) = format {
                match fmt.to_ascii_lowercase().as_str() {
                    "original" => cfg.output_format = OutputFormat::Original,
                    "auto" => cfg.output_format = OutputFormat::Auto,
                    "jpeg" | "jpg" => cfg.output_format = OutputFormat::Jpeg,
                    "png" => cfg.output_format = OutputFormat::Png,
                    "webp" => cfg.output_format = OutputFormat::Webp,
                    "avif" => cfg.output_format = OutputFormat::Avif,
                    other => {
                        eprintln!("Định dạng không hỗ trợ: {other}");
                        return 1;
                    }
                }
            }

            if let Some(ref rm) = resize_mode {
                match rm.to_ascii_lowercase().as_str() {
                    "fit" => cfg.resize_mode = ResizeMode::Fit,
                    "longest_edge" | "longest-edge" | "longest" => {
                        cfg.resize_mode = ResizeMode::LongestEdge;
                    }
                    other => {
                        eprintln!("Chế độ resize không hỗ trợ: {other}");
                        return 1;
                    }
                }
            }

            if let Some(ref om) = output_mode {
                match om.to_ascii_lowercase().as_str() {
                    "dedicated" => {
                        cfg.output_mode = OutputMode::Dedicated;
                        cfg.overwrite_original = false;
                    }
                    "sibling" => {
                        cfg.output_mode = OutputMode::Sibling;
                        cfg.overwrite_original = false;
                    }
                    "overwrite" => {
                        cfg.output_mode = OutputMode::Overwrite;
                        cfg.overwrite_original = true;
                    }
                    other => {
                        eprintln!("Chế độ output không hỗ trợ: {other}");
                        return 1;
                    }
                }
            }

            if let Some(ref dir) = output_dir {
                cfg.output_dir = Some(dir.clone());
                if output_mode.is_none() && !overwrite {
                    cfg.output_mode = OutputMode::Dedicated;
                    cfg.overwrite_original = false;
                }
            }

            if let Some(pp) = png_preset {
                cfg.png_preset = pp.clamp(0, 6);
            }

            if let Some(q) = quality {
                cfg.quality = q.clamp(1, 100);
            }
            if let Some(mw) = max_width {
                cfg.max_width = if mw > 0 { Some(mw) } else { None };
            }
            if let Some(mh) = max_height {
                cfg.max_height = if mh > 0 { Some(mh) } else { None };
            }
            if let Some(ref c) = crop {
                cfg.crop_aspect = Some(c.clone());
            }
            if auto_trim {
                cfg.auto_trim = true;
            }
            if let Some(tkb) = target_kb {
                cfg.target_size_kb = if tkb > 0 { Some(tkb) } else { None };
            }
            if let Some(ref bg) = bg_color {
                cfg.jpeg_bg_color = bg.clone();
            }
            if let Some(ref pat) = rename {
                cfg.rename_pattern = pat.clone();
            }
            if overwrite {
                cfg.overwrite_original = true;
                cfg.output_mode = OutputMode::Overwrite;
            }
            if let Some(d) = dssim {
                cfg.dssim_enabled = true;
                cfg.dssim_target = d;
            }
            if let Some(ref widths_str) = srcset {
                let parsed: Vec<u32> = widths_str
                    .split([',', ' ', ';'])
                    .filter_map(|s| s.trim().parse::<u32>().ok())
                    .filter(|&w| w > 0)
                    .collect();
                if !parsed.is_empty() {
                    cfg.srcset_enabled = true;
                    cfg.srcset_widths = parsed;
                }
            }
            if no_srgb {
                cfg.normalize_srgb = false;
            }
            if preserve_copyright {
                cfg.preserve_copyright = true;
            }

            let clean_cfg = cfg.sanitized();
            let started = Instant::now();
            let exclude_dir = if clean_cfg.output_mode == OutputMode::Dedicated {
                Some(effective_dedicated_output_dir(&clean_cfg))
            } else {
                None
            };
            let items = collect_scanned_images(&paths, exclude_dir.as_deref());
            if items.is_empty() {
                if json {
                    println!("{{\"total_files\":0,\"results\":[]}}");
                } else {
                    println!("Không tìm thấy file ảnh hợp lệ.");
                }
                return 0;
            }

            let allocator = OutputPathAllocator::new();
            let results: Vec<FileProcessResult> = items
                .par_iter()
                .map(|item| {
                    process_single_image_with_allocator(
                        &PathBuf::from(&item.input_path),
                        item.rel_dir.as_deref().map(Path::new),
                        item.source_root.as_deref().map(Path::new),
                        &clean_cfg,
                        Some(&allocator),
                    )
                })
                .collect();

            let mut succeeded = 0u64;
            let mut failed = 0usize;
            let mut total_orig = 0u64;
            let mut total_new = 0u64;

            for r in &results {
                if r.status == "error" {
                    failed += 1;
                } else {
                    succeeded += 1;
                    total_orig += r.original_size;
                    total_new += r.new_size;
                }
            }

            let saved = total_orig as i64 - total_new as i64;
            if succeeded > 0 {
                let _ = config::record_usage_stats(succeeded, total_orig, saved.max(0) as u64);
            }
            let saved_pct = if total_orig > 0 {
                (saved as f64 / total_orig as f64) * 100.0
            } else {
                0.0
            };
            let elapsed_ms = started.elapsed().as_millis();

            if json {
                let out = serde_json::json!({
                    "total_files": results.len(),
                    "failed": failed,
                    "total_original_size": total_orig,
                    "total_new_size": total_new,
                    "total_saved_bytes": saved,
                    "total_saved_percent": saved_pct,
                    "elapsed_ms": elapsed_ms,
                    "results": results,
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                for r in &results {
                    if r.status == "error" {
                        eprintln!(
                            "[ERR] {} -> {}",
                            r.file_name,
                            r.error.as_deref().unwrap_or("unknown")
                        );
                    } else if r.kept_original {
                        println!(
                            "[KEEP] {} ({} B) -> giữ nguyên",
                            r.file_name, r.original_size
                        );
                    } else {
                        println!(
                            "[OK] {} | {} B -> {} B (-{:.1}%) [{}]",
                            r.file_name,
                            r.original_size,
                            r.new_size,
                            r.saved_percent,
                            r.output_format
                        );
                    }
                }
                println!(
                    "Hoàn tất {}/{} ảnh trong {:.2}s | {} B -> {} B (tiết kiệm {:.1}%)",
                    results.len() - failed,
                    results.len(),
                    elapsed_ms as f64 / 1000.0,
                    total_orig,
                    total_new,
                    saved_pct
                );
            }

            if failed > 0 {
                1
            } else {
                0
            }
        }
    }
}
