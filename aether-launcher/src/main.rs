#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod save_locations;
#[cfg(windows)]
mod windows_folders;

use serde::Serialize;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, RunEvent, WebviewWindowBuilder,
};

#[derive(Serialize)]
struct GameLocations {
    title: &'static str,
    steam_app_id: u32,
    result: ScanResult,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum ScanResult {
    #[cfg(windows)]
    Ready { locations: Vec<Location> },
    #[cfg(windows)]
    WaitingForSave,
    #[cfg(windows)]
    Error { message: String },
    #[cfg(not(windows))]
    Unsupported,
}

#[cfg(windows)]
#[derive(Serialize)]
struct Location {
    profile: Option<String>,
    directory: String,
}

#[tauri::command]
async fn scan_save_locations() -> Result<Vec<GameLocations>, String> {
    tauri::async_runtime::spawn_blocking(scan_games)
        .await
        .map_err(|error| error.to_string())
}

fn scan_games() -> Vec<GameLocations> {
    #[cfg(windows)]
    let (witcher, elden_ring) = {
        use windows_folders::known_folder;
        use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, FOLDERID_RoamingAppData};

        let witcher = known_folder(&FOLDERID_Documents)
            .and_then(|path| save_locations::witcher_locations(&path));
        let elden_ring = known_folder(&FOLDERID_RoamingAppData)
            .and_then(|path| save_locations::elden_ring_locations(&path));
        (scan_result(witcher), scan_result(elden_ring))
    };
    #[cfg(not(windows))]
    let (witcher, elden_ring) = (ScanResult::Unsupported, ScanResult::Unsupported);

    vec![
        GameLocations {
            title: "The Witcher 3: Wild Hunt",
            steam_app_id: 292030,
            result: witcher,
        },
        GameLocations {
            title: "Elden Ring",
            steam_app_id: 1245620,
            result: elden_ring,
        },
    ]
}

#[cfg(windows)]
fn scan_result(result: std::io::Result<Vec<save_locations::SaveLocation>>) -> ScanResult {
    match result {
        Ok(locations) if locations.is_empty() => ScanResult::WaitingForSave,
        Ok(locations) => ScanResult::Ready {
            locations: locations
                .into_iter()
                .map(|location| Location {
                    profile: location.profile,
                    directory: location.directory.to_string_lossy().into_owned(),
                })
                .collect(),
        },
        Err(error) => ScanResult::Error {
            message: error.to_string(),
        },
    }
}

fn open_main_window(app: &AppHandle) -> tauri::Result<()> {
    static WINDOW_OPEN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = WINDOW_OPEN.lock().expect("Kunci jendela tidak tersedia");
    if let Some(window) = app.get_webview_window("main") {
        window.unminimize()?;
        window.set_focus()?;
    } else {
        WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?.build()?;
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![scan_save_locations])
        .setup(|app| {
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
