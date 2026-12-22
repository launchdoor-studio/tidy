#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod shell;

use std::sync::Mutex;
use tauri::{Manager, RunEvent, WindowEvent};
use tidy_core::host::Host;
use tidy_core::{store, Store};

pub struct App {
    pub store: Mutex<Store>,
    pub host: Mutex<Option<Host>>,
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| shell::show_main(app)))
        .plugin(tauri_plugin_window_state::Builder::new().with_denylist(&["companion"])
            .with_state_flags(tauri_plugin_window_state::StateFlags::SIZE | tauri_plugin_window_state::StateFlags::POSITION | tauri_plugin_window_state::StateFlags::MAXIMIZED).build())
        .plugin(tauri_plugin_autostart::Builder::new().args(["--hidden"]).build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![api::api])
        .setup(|app| {
            let home = store::default_home();
            let store = Store::open(&home)?;
            app.asset_protocol_scope().allow_directory(home.join("attachments"), true)?;
            app.manage(App { store: Mutex::new(store), host: Mutex::new(None) });
            shell::build(app.handle(), std::env::args().any(|a| a == "--hidden"))?;
            #[cfg(debug_assertions)]
            api::bridge(app.handle().clone());
            let handle = app.handle().clone();
            let host = Host::start(&home, move |s| shell::on_signal(&handle, s))?;
            *app.state::<App>().host.lock().unwrap() = Some(host);
            Ok(())
        })
        .on_window_event(|w, e| {
            // Closing the window keeps the schedule running in the tray.
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("Tidy couldn't start")
        .run(|app, e| match e {
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => shell::show_main(app),
            RunEvent::Exit => {
                shell::save_companion(app);
                let host = app.state::<App>().host.lock().unwrap().take();
                if let Some(mut h) = host { h.stop(); }
            }
            _ => {}
        });
}
