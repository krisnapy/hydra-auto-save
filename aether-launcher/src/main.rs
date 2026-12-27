#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "linux", test))]
mod keyvalues;
#[cfg(any(windows, target_os = "linux", test))]
mod save_locations;
#[cfg(any(windows, target_os = "linux", test))]
mod steam;
#[cfg(any(windows, test))]
mod stores;
#[cfg(windows)]
mod windows_folders;

#[cfg(any(target_os = "linux", all(test, unix)))]
mod achievements;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod archive;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod backups;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod dependencies;
#[cfg(target_os = "linux")]
mod desktop;
mod discovery;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod launch;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod library;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod manifest;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod metadata;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod onedrive;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod playtime;
#[cfg(any(windows, target_os = "linux", test))]
mod standalone;
mod updates;

use discovery::{scan_games, ScanReport};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, RunEvent, WebviewWindowBuilder,
};

#[tauri::command]
async fn scan_save_locations() -> Result<ScanReport, String> {
    tauri::async_runtime::spawn_blocking(scan_games)
        .await
        .map_err(|error| error.to_string())
}

fn open_main_window(app: &AppHandle) -> tauri::Result<()> {
    #[cfg(target_os = "linux")]
    desktop::opened();
    static WINDOW_OPEN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = WINDOW_OPEN.lock().expect("Kunci jendela tidak tersedia");
    if let Some(window) = app.get_webview_window("main") {
        window.show()?;
        window.unminimize()?;
        window.set_focus()?;
    } else {
        WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?.build()?;
    }
    Ok(())
}

fn main() {
    #[cfg(target_os = "linux")]
    let Some(listener) = desktop::primary().expect("Tidak dapat membuka sesi Aether") else {
        return;
    };
    let builder = tauri::Builder::default();
    #[cfg(any(target_os = "linux", all(test, unix)))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        scan_save_locations,
        updates::launcher_version,
        updates::check_update,
        updates::install_update,
        backups::saves,
        library::library,
        launch::runtime_hint,
        launch::play,
        launch::install_vcredist,
        launch::sessions,
        metadata::game_metadata,
        metadata::game_completion,
        metadata::open_completion,
        achievements::game_achievements,
        metadata::metadata_setup,
        playtime::playtimes
    ]);
    #[cfg(not(any(target_os = "linux", all(test, unix))))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        scan_save_locations,
        updates::launcher_version,
        updates::check_update,
        updates::install_update
    ]);
    builder
        .setup(move |app| {
            #[cfg(target_os = "linux")]
            {
                backups::retry_pending();
                manifest::start();
            }
            let open = MenuItem::with_id(app, "open", "Buka Aether Launcher", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("Aether Launcher")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => {
                        let app = app.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            if let Err(error) = open_main_window(&app) {
                                eprintln!("Gagal membuka Aether Launcher: {error}");
                            }
                        });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            open_main_window(app.handle())?;
            #[cfg(target_os = "linux")]
            desktop::attach(app.handle().clone(), listener);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Gagal menjalankan Aether Launcher")
        .run(|_, event| {
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}
