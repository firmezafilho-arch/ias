//! IAS Nexus — orquestrador de IAs.
//!
//! A janela fica invisível até a interface chamar `app_ready`.
//! As API keys ficam no cofre; o backend é o único que as lê, na hora de chamar a IA.

mod commands;
mod council;
mod db;
mod detect;
mod diagnostics;
mod error;
mod llm;
mod logging;
mod providers;
mod settings;
mod state;
mod tray;
mod vault;

use std::time::Instant;
use tauri::{Manager, WindowEvent};

pub fn run() {
    let started = Instant::now();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(move |app| {
            let data_dir = app.path().app_data_dir()?;
            let log_dir = app.path().app_log_dir()?;
            logging::init(&log_dir);
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "IAS Nexus iniciando");

            let db = db::Database::open(&data_dir.join("nexus.db"))?;
            app.manage(state::AppState::new(db, data_dir, log_dir, started));

            tray::setup(app.handle())?;

            // Rede de segurança: se a interface não avisar a tempo, mostra a janela mesmo assim.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1800));
                if let Some(w) = handle.get_webview_window("main") {
                    if !w.is_visible().unwrap_or(false) {
                        let _ = w.show();
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let to_tray = window.state::<state::AppState>().settings().minimize_to_tray;
                if to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_ready,
            commands::get_settings,
            commands::save_settings,
            commands::vault_list,
            commands::vault_detect,
            commands::vault_connect,
            commands::vault_remove,
            commands::vault_probe,
            commands::vault_test,
            commands::council_start,
            commands::council_compare,
            commands::council_status,
            commands::get_diagnostics,
            commands::log_from_ui,
            commands::open_folder,
        ])
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o IAS Nexus");
}
