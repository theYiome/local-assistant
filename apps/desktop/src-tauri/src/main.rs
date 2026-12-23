#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bridge;
mod file_worker;
mod local_runtime;
mod process_cleanup;
mod service;
use service::*;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager,
};

fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--file-worker")) {
        std::process::exit(file_worker::worker_main());
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .setup(|app| {
            let path = app.path().app_data_dir()?.join("memory.json");
            app.manage(AppState::new(path, app.handle().clone()));
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                handle.state::<AppState>().initialize_voice().await;
            });
            let toggle =
                MenuItem::with_id(app, "voice", "Toggle wake listening", true, None::<&str>)?;
            let show = MenuItem::with_id(app, "show", "Open Local Assistant", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit Local Assistant", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &toggle, &quit])?;
            // A generated icon keeps the prototype independent of external image assets.
            let mut rgba = vec![0u8; 22 * 22 * 4];
            for y in 3..19 {
                for x in 3..19 {
                    if (x as i32 - 11).pow(2) + (y as i32 - 11).pow(2) < 60 {
                        let i = (y * 22 + x) * 4;
                        rgba[i..i + 4].copy_from_slice(&[24, 39, 32, 255]);
                    }
                }
            }
            TrayIconBuilder::with_id("assistant")
                .icon(tauri::image::Image::new_owned(rgba, 22, 22))
                .tooltip("Local Assistant")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "quit" => app.exit(0),
                    "voice" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = handle.state::<AppState>().toggle_voice_listening().await;
                        });
                    }
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            service::daily::connect_media,
            service::daily::connect_calendar,
            service::daily::file_roots,
            service::daily::tools_snapshot,
            service::daily::run_tool,
            service::daily::save_search_key,
            service::daily::open_tool_source,
            snapshot,
            refresh_catalog,
            submit,
            plan_request,
            run_proposal,
            teach,
            remove_recipe,
            set_recipe_enabled,
            save_settings,
            check_local_planner,
            listen,
            stop_listening,
            speak,
            stop_speaking,
            request_accessibility,
            open_privacy_settings,
            save_voice_settings,
            preview_feedback,
            voice_devices,
            speech_voices,
            preview_speech,
            save_speech_settings
        ])
        .build(tauri::generate_context!())
        .expect("Could not build Local Assistant")
        .run(|app, event| {
            // macOS's native Quit menu can go straight to Exit, without an
            // ExitRequested event. Finish owned-child cleanup before teardown.
            if matches!(event, tauri::RunEvent::Exit) {
                tauri::async_runtime::block_on(app.state::<AppState>().shutdown());
            }
            if let tauri::RunEvent::ExitRequested { ref api, code, .. } = event {
                if app.state::<AppState>().begin_shutdown() {
                    api.prevent_exit();
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        handle.state::<AppState>().shutdown().await;
                        handle.exit(code.unwrap_or(0));
                    });
                }
            }
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}
