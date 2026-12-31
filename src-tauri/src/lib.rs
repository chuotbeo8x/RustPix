pub mod ai;
pub mod api;
mod avif_dec;
pub mod cli;
mod clipboard;
mod color;
mod commands;
mod config;
mod doc_crop;
mod favicon;
mod gif_opt;
mod processor;
mod shell_ext;
mod svg_clean;
mod svg_opt;
pub mod tools;
mod update;
mod visual;
mod watcher;
mod watermark;
pub(crate) mod xml_reader;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub(crate) fn build_tray_menu(
    app: &tauri::AppHandle,
    lang: &str,
) -> tauri::Result<Menu<tauri::Wry>> {
    let is_vi = lang.eq_ignore_ascii_case("vi")
        || (lang.eq_ignore_ascii_case("auto")
            && std::env::var("LANG")
                .map(|l| l.to_ascii_lowercase().starts_with("vi"))
                .unwrap_or(false));

    let (lbl_show, lbl_paste, lbl_watch, lbl_quit) = if is_vi {
        (
            "Mở RustPix",
            "Dán & nén ảnh Clipboard",
            "Bật / Tắt Watch Folder",
            "Thoát hoàn toàn",
        )
    } else {
        (
            "Open RustPix",
            "Paste & Compress Clipboard",
            "Toggle Watch Folder",
            "Quit Completely",
        )
    };

    let show_item = MenuItem::with_id(app, "show", lbl_show, true, None::<&str>)?;
    let paste_item = MenuItem::with_id(app, "paste", lbl_paste, true, None::<&str>)?;
    let toggle_watch_item = MenuItem::with_id(app, "toggle_watch", lbl_watch, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", lbl_quit, true, None::<&str>)?;
    Menu::with_items(
        app,
        &[&show_item, &paste_item, &toggle_watch_item, &quit_item],
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    run_with_startup_paths(Vec::new());
}

pub fn run_with_startup_paths(startup_paths: Vec<String>) {
    let initial_cfg = config::load_or_init_config()
        .map(|(cfg, _)| cfg)
        .unwrap_or_default();
    let initial_lang_str = match initial_cfg.language {
        config::LanguageMode::Vi => "vi",
        config::LanguageMode::En => "en",
        config::LanguageMode::Auto => "auto",
    }
    .to_string();
    let watch_manager = watcher::WatchManager::new(initial_cfg.clone());
    let api_manager = api::ApiManager::new(initial_cfg.clone());
    let cancel_manager = commands::CancelManager::new();
    let overlay_state = commands::OverlayState::new();
    let preview_cache = processor::PreviewCache::new();
    let startup_state = commands::StartupPaths(std::sync::Mutex::new(startup_paths));

    let builder = tauri::Builder::default();

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
        let mut incoming = Vec::new();
        for arg in args.into_iter().skip(1) {
            if arg == "--gui-optimize" || arg.starts_with('-') {
                continue;
            }
            incoming.push(arg);
        }
        if !incoming.is_empty() {
            if let Some(state) = app.try_state::<commands::StartupPaths>() {
                if let Ok(mut guard) = state.0.lock() {
                    guard.extend(incoming.iter().cloned());
                }
            }
            let _ = app.emit("startup-paths", incoming);
        }
        show_main_window(app);
    }));

    builder
        .plugin(tauri_plugin_dialog::init())
        .manage(watch_manager)
        .manage(api_manager)
        .manage(cancel_manager)
        .manage(overlay_state)
        .manage(preview_cache)
        .manage(doc_crop::DocCache::default())
        .manage(ai::AiModelCache::new())
        .manage(update::UpdateManager::default())
        .manage(startup_state)
        .setup(move |app| {
            let tray_menu = build_tray_menu(app.handle(), &initial_lang_str)?;

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&tray_menu)
                .tooltip("RustPix — 100% Portable Image Optimizer")
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .on_menu_event(|app_handle, event| match event.id.as_ref() {
                    "show" => show_main_window(app_handle),
                    "paste" => {
                        let cfg = app_handle.state::<watcher::WatchManager>().current_config();
                        let h = app_handle.clone();
                        std::thread::spawn(move || {
                            match clipboard::optimize_from_clipboard(&cfg) {
                                Ok(res) => {
                                    let saved = res.saved_bytes.max(0) as u64;
                                    let stats =
                                        config::record_usage_stats(1, res.original_size, saved);
                                    let _ = h.emit("stats-updated", stats);
                                    let _ = h.emit("clipboard-tray-processed", res);
                                }
                                Err(err) => {
                                    let _ = h.emit("clipboard-tray-error", err);
                                }
                            }
                        });
                    }
                    "toggle_watch" => {
                        let wm = app_handle.state::<watcher::WatchManager>();
                        let api_m = app_handle.state::<api::ApiManager>();
                        let st = wm.status();
                        let mut cfg = wm.current_config();
                        cfg.watch_folder.enabled = !st.active;
                        if let Ok(saved) = config::save_config_preserving_stats(&cfg) {
                            api_m.update_live_config(saved.clone());
                            let _ = wm.start_or_update(
                                app_handle.clone(),
                                saved.watch_folder.clone(),
                                saved,
                            );
                        }
                    }
                    "quit" => {
                        app_handle.state::<watcher::WatchManager>().stop(None);
                        app_handle.state::<api::ApiManager>().stop(None);
                        app_handle.exit(0);
                    }
                    _ => {}
                });

            if let Some(icon) = app.default_window_icon() {
                let owned_icon = tauri::image::Image::new_owned(
                    icon.rgba().to_vec(),
                    icon.width(),
                    icon.height(),
                );
                tray_builder = tray_builder.icon(owned_icon);
            }
            let tray = tray_builder.build(app)?;
            app.manage(tray);

            if initial_cfg.watch_folder.enabled && initial_cfg.watch_folder.folder_path.is_some() {
                let state = app.state::<watcher::WatchManager>();
                let _ = state.start_or_update(
                    app.handle().clone(),
                    initial_cfg.watch_folder.clone(),
                    initial_cfg.clone(),
                );
            }
            if initial_cfg.http_api.enabled {
                let state = app.state::<api::ApiManager>();
                let _ = state.start_or_update(
                    Some(app.handle().clone()),
                    initial_cfg.http_api.clone(),
                    initial_cfg.clone(),
                );
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window
                    .app_handle()
                    .state::<commands::OverlayState>()
                    .take_open()
                {
                    api.prevent_close();
                    let _ = window.emit("dismiss-active-overlay", ());
                    return;
                }
                if window
                    .app_handle()
                    .state::<watcher::WatchManager>()
                    .minimize_to_tray()
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::pick_files,
            commands::pick_folder,
            commands::pick_watermark_image,
            commands::save_text_file,
            commands::get_comparison_preview,
            commands::optimize_clipboard,
            commands::copy_image_to_clipboard,
            commands::get_watch_status,
            commands::configure_watch_folder,
            commands::get_api_status,
            commands::configure_http_api,
            commands::regenerate_api_token,
            commands::update_tray_language,
            commands::cancel_optimization,
            commands::set_overlay_open,
            commands::reveal_in_explorer,
            commands::open_portable_dir,
            commands::reset_config,
            commands::take_startup_paths,
            commands::scan_input_paths,
            commands::preview_live_comparison,
            commands::preview_live_optimize,
            commands::get_file_base64_data_uri,
            commands::inspect_image_metadata,
            commands::pick_svg_files,
            commands::svg_scan_files,
            commands::svg_clean,
            commands::svg_save_clean,
            commands::doc_scan_images,
            commands::doc_load,
            commands::doc_preview,
            commands::doc_save,
            commands::doc_save_pdf,
            commands::generate_favicon_bundle,
            commands::strip_metadata_lossless,
            commands::extract_color_palette,
            commands::images_to_pdf,
            commands::generate_web_embed,
            commands::generate_social_kit,
            commands::create_image_collage,
            commands::get_ai_models_status,
            commands::download_ai_model,
            commands::import_ai_model,
            commands::delete_ai_model,
            commands::ai_remove_background,
            commands::ai_upscale_image,
            commands::get_context_menu_status,
            commands::set_context_menu_enabled,
            commands::get_app_version,
            commands::check_for_update,
            commands::download_update,
            commands::cancel_update,
            commands::install_update,
            commands::finish_update,
            commands::open_release_page,
            commands::reset_usage_stats,
            commands::optimize_images
        ])
        .build(tauri::generate_context!())
        .expect("error while running RustPix tauri application")
        .run(|_app, _event| {
            // The close button hides the window, so clicking the Dock icon has to bring it back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show_main_window(_app);
            }
        });
}
