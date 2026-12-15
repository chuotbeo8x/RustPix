pub mod api;
pub mod cli;
mod clipboard;
mod color;
mod commands;
mod config;
mod favicon;
mod gif_opt;
mod processor;
mod shell_ext;
mod svg_opt;
mod visual;
mod watcher;
mod watermark;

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    run_with_startup_paths(Vec::new());
}

pub fn run_with_startup_paths(startup_paths: Vec<String>) {
    let initial_cfg = config::load_or_init_config()
        .map(|(cfg, _)| cfg)
        .unwrap_or_default();
    let watch_manager = watcher::WatchManager::new(initial_cfg.clone());
    let api_manager = api::ApiManager::new(initial_cfg.clone());
    let cancel_manager = commands::CancelManager::new();
    let startup_state = commands::StartupPaths(std::sync::Mutex::new(startup_paths));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(watch_manager)
        .manage(api_manager)
        .manage(cancel_manager)
        .manage(startup_state)
        .setup(move |app| {
            // System Tray icon + menu so Watch Folder and Local HTTP API can stay running in background
            let show_item = MenuItem::with_id(app, "show", "Mở RustPix", true, None::<&str>)?;
            let paste_item =
                MenuItem::with_id(app, "paste", "Dán & nén ảnh Clipboard", true, None::<&str>)?;
            let toggle_watch_item = MenuItem::with_id(
                app,
                "toggle_watch",
                "Bật / Tắt Watch Folder",
                true,
                None::<&str>,
            )?;
            let quit_item =
                MenuItem::with_id(app, "quit", "Thoát hoàn toàn", true, None::<&str>)?;

            let tray_menu =
                Menu::with_items(app, &[&show_item, &paste_item, &toggle_watch_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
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
                        let st = wm.status();
                        let mut cfg = wm.current_config();
                        cfg.watch_folder.enabled = !st.active;
                        let _ = config::save_config_to_disk(&cfg);
                        let _ = wm.start_or_update(
                            app_handle.clone(),
                            cfg.watch_folder.clone(),
                            cfg,
                        );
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

            if initial_cfg.watch_folder.enabled && initial_cfg.watch_folder.folder_path.is_some()
            {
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
                if window.app_handle().state::<watcher::WatchManager>().minimize_to_tray() {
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
            commands::get_comparison_preview,
            commands::optimize_clipboard,
            commands::copy_image_to_clipboard,
            commands::get_watch_status,
            commands::configure_watch_folder,
            commands::get_api_status,
            commands::configure_http_api,
            commands::cancel_optimization,
            commands::reveal_in_explorer,
            commands::open_portable_dir,
            commands::reset_config,
            commands::take_startup_paths,
            commands::scan_input_paths,
            commands::preview_live_comparison,
            commands::preview_live_optimize,
            commands::get_file_base64_data_uri,
            commands::inspect_image_metadata,
            commands::generate_favicon_bundle,
            commands::get_context_menu_status,
            commands::set_context_menu_enabled,
            commands::get_app_version,
            commands::reset_usage_stats,
            commands::optimize_images
        ])
        .run(tauri::generate_context!())
        .expect("error while running RustPix tauri application");
}
