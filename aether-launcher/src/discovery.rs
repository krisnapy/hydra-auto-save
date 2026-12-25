use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct ScanReport {
    supported: bool,
    games: Vec<GameLocations>,
}

#[derive(Serialize)]
struct GameLocations {
    #[cfg(any(target_os = "linux", all(test, unix)))]
    launch: crate::launch::Options,
    title: String,
    steam_app_id: Option<u32>,
    store: &'static str,
    installation: Option<String>,
    result: ScanResult,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum ScanResult {
    #[cfg(any(windows, target_os = "linux", all(test, unix)))]
    Ready { locations: Vec<Location> },
    #[cfg(any(windows, target_os = "linux", all(test, unix)))]
    WaitingForSave,
    #[cfg(any(windows, target_os = "linux", all(test, unix)))]
    Unknown,
    #[cfg(any(windows, target_os = "linux", all(test, unix)))]
    Error { message: String },
}

#[cfg(any(windows, target_os = "linux", all(test, unix)))]
#[derive(Serialize)]
struct Location {
    profile: Option<String>,
    directory: String,
    source: &'static str,
}

#[cfg(not(any(windows, target_os = "linux", all(test, unix))))]
pub(crate) fn scan_games() -> ScanReport {
    ScanReport {
        supported: false,
        games: Vec::new(),
    }
}

#[cfg(windows)]
pub(crate) fn scan_games() -> ScanReport {
    use crate::{save_locations, steam, stores, windows_folders};
    use save_locations::{elden_ring_locations, witcher_locations};

    let folders = windows_folders::save_folders();
    let steam_root = windows_folders::steam_root();
    let (installations, profiles) = steam_root
        .as_deref()
        .map(|root| (steam::installations(root), steam::profiles(root)))
        .unwrap_or_default();

    let witcher = || {
        folders
            .documents
            .as_deref()
            .map(witcher_locations)
            .unwrap_or_else(|| Ok(Vec::new()))
    };
    let elden_ring = || {
        folders
            .roaming
            .as_deref()
            .map(elden_ring_locations)
            .unwrap_or_else(|| Ok(Vec::new()))
    };
    let mut games: Vec<_> = installations
        .iter()
        .map(|game| {
            let result = match game.app_id {
                292030 => known_result(witcher()),
                1245620 => known_result(elden_ring()),
                _ => {
                    let locations = steam::cloud_locations(game, &folders, &profiles);
                    if locations.is_empty() {
                        candidate_result(&game.title, &game.directory, &folders)
                    } else {
                        ready(locations)
                    }
                }
            };
            GameLocations {
                installation: None,
                title: game.title.clone(),
                steam_app_id: Some(game.app_id),
                store: "Steam",
                result,
            }
        })
        .collect();

    let epic = folders
        .program_data
        .as_deref()
        .map(stores::epic_installations)
        .unwrap_or_default();
    for (store, installations) in [
        ("Epic Games", epic),
        ("GOG", windows_folders::gog_installations()),
    ] {
        for game in installations {
            let result = match known_game(&game.title) {
                Some(292030) => known_result(witcher()),
                Some(1245620) => known_result(elden_ring()),
                _ => candidate_result(&game.title, &game.directory, &folders),
            };
            games.push(GameLocations {
                installation: None,
                title: game.title,
                store,
                steam_app_id: None,
                result,
            });
        }
    }

    for game in crate::standalone::scan(crate::standalone::drives()) {
        if games.iter().any(|g| {
            g.title.eq_ignore_ascii_case(&game.title)
                || game.app_id.is_some() && game.app_id == g.steam_app_id
        }) {
            continue;
        }
        let result = match game.app_id.or_else(|| known_game(&game.title)) {
            Some(292030) => known_result(witcher()),
            Some(1245620) => known_result(elden_ring()),
            _ => {
                let mut locations =
                    save_locations::candidate_locations(&game.title, &game.root, &folders);
                if game.bin != game.root {
                    locations.extend(save_locations::candidate_locations(
                        &game.title,
                        &game.bin,
                        &Default::default(),
                    ));
                }
                if locations.is_empty() {
                    ScanResult::Unknown
                } else {
                    ready(locations)
                }
            }
        };
        games.push(GameLocations {
            installation: Some(game.root.to_string_lossy().into_owned()),
            title: game.title,
            steam_app_id: game.app_id,
            store: "Game lokal · kandidat",
            result,
        });
    }

    // Preserve discovery of existing saves when no launcher lists the game.
    for (app_id, title, locations) in [
        (292030, "The Witcher 3: Wild Hunt", witcher()),
        (1245620, "Elden Ring", elden_ring()),
    ] {
        if games
            .iter()
            .any(|game| game.steam_app_id.or_else(|| known_game(&game.title)) == Some(app_id))
        {
            continue;
        }
        if let Ok(locations) = locations {
            if !locations.is_empty() {
                games.push(GameLocations {
                    installation: None,
                    title: title.into(),
                    store: "Save lokal",
                    steam_app_id: None,
                    result: ready(locations),
                });
            }
        }
    }

    games.sort_by_cached_key(|game| game.title.to_lowercase());
    ScanReport {
        supported: true,
        games,
    }
}

#[cfg(windows)]
fn known_game(title: &str) -> Option<u32> {
    let title = title.trim().to_ascii_lowercase().replace(['™', '®'], "");
    match title.as_str() {
        "elden ring" => Some(1245620),
        "the witcher 3: wild hunt"
        | "the witcher 3: wild hunt - complete edition"
        | "the witcher 3: wild hunt - game of the year edition" => Some(292030),
        _ => None,
    }
}

#[cfg(windows)]
fn candidate_result(
    title: &str,
    install: &std::path::Path,
    folders: &crate::save_locations::Folders,
) -> ScanResult {
    let locations = crate::save_locations::candidate_locations(title, install, folders);
    if locations.is_empty() {
        ScanResult::Unknown
    } else {
        ready(locations)
    }
}

#[cfg(any(windows, target_os = "linux", all(test, unix)))]
fn known_result(result: std::io::Result<Vec<crate::save_locations::SaveLocation>>) -> ScanResult {
    match result {
        Ok(locations) if locations.is_empty() => ScanResult::WaitingForSave,
        Ok(locations) => ready(locations),
        Err(error) => ScanResult::Error {
            message: error.to_string(),
        },
    }
}

#[cfg(any(windows, target_os = "linux", all(test, unix)))]
fn ready(locations: Vec<crate::save_locations::SaveLocation>) -> ScanResult {
    use crate::save_locations::Source;
    ScanResult::Ready {
        locations: locations
            .into_iter()
            .map(|location| Location {
                profile: location.profile,
                directory: location.directory.to_string_lossy().into_owned(),
                source: match location.source {
                    Source::GameRule => "game_rule",
                    Source::SteamCloud => "steam_cloud",
                    Source::Manifest => "manifest",
                    Source::Candidate => "candidate",
                },
            })
            .collect(),
    }
}

#[cfg(any(target_os = "linux", all(test, unix)))]
pub(crate) fn scan_games() -> ScanReport {
    let mut games = Vec::new();
    if let Some(home) = std::env::home_dir() {
        let data = crate::linux::xdg("XDG_DATA_HOME", &home.join(".local/share"));
        let config = crate::linux::xdg("XDG_CONFIG_HOME", &home.join(".config"));
        for (game, result) in crate::linux::scan(&home, &data, &config) {
            let result = result.map(|mut roots| {
                for location in &mut roots {
                    if let Ok(path) = location.directory.canonicalize() {
                        location.directory = path
                    }
                }
                roots
            });
            let result = match result {
                Ok(locations)
                    if locations.is_empty() && !matches!(game.app_id, Some(292030 | 1245620)) =>
                {
                    ScanResult::Unknown
                }
                result => known_result(result),
            };
            games.push(GameLocations {
                launch: game.launch,
                installation: game
                    .installation
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                title: game.title,
                steam_app_id: game.app_id,
                store: if game.installation.is_some() {
                    "Game lokal · kandidat"
                } else {
                    "Steam"
                },
                result,
            });
        }
    }
    *crate::backups::GAMES.lock().unwrap() = games
        .iter()
        .map(|g| {
            let roots = match &g.result {
                ScanResult::Ready { locations } => locations
                    .iter()
                    .map(|l| std::path::PathBuf::from(&l.directory))
                    .collect(),
                _ => vec![],
            };
            (
                g.launch.id.clone(),
                crate::backups::register(&g.title, g.steam_app_id, roots),
            )
        })
        .collect();
    games.sort_by_cached_key(|game| game.title.to_lowercase());
    ScanReport {
        supported: true,
        games,
    }
}
