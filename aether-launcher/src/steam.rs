use crate::keyvalues::{self, Value};
use crate::save_locations::{self, Folders, SaveLocation, Source};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Installation {
    pub app_id: u32,
    pub title: String,
    pub directory: PathBuf,
}

pub fn libraries(steam: &Path) -> BTreeSet<PathBuf> {
    let mut libraries = BTreeSet::from([steam.to_owned()]);
    for location in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
        let Ok(file) = keyvalues::read(&steam.join(location)) else {
            continue;
        };
        if let Some(entries) = keyvalues::entries(&file, "libraryfolders") {
            for (key, value) in entries {
                if key.parse::<u32>().is_err() {
                    continue;
                }
                let path = match value {
                    Value::Text(path) => Some(path.as_str()),
                    Value::Object(fields) => keyvalues::field(fields, "path"),
                };
                if let Some(path) = path.map(Path::new).filter(|path| path.is_absolute()) {
                    libraries.insert(path.to_owned());
                }
            }
        }
    }
    libraries
}

pub fn installations(steam: &Path) -> Vec<Installation> {
    from_libraries(&libraries(steam))
}

pub fn from_libraries(libraries: &BTreeSet<PathBuf>) -> Vec<Installation> {
    let mut games = BTreeMap::new();
    for library in libraries {
        let steamapps = library.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            if let Some(game) = read_installation(&entry.path(), &steamapps) {
                games.entry(game.app_id).or_insert(game);
            }
        }
    }
    games.into_values().collect()
}

fn read_installation(manifest: &Path, steamapps: &Path) -> Option<Installation> {
    let name = manifest.file_name()?.to_str()?;
    let app_id: u32 = name
        .strip_prefix("appmanifest_")?
        .strip_suffix(".acf")?
        .parse()
        .ok()?;
    if app_id == 228980 {
        return None; // Steamworks Common Redistributables
    }
    let file = keyvalues::read(manifest).ok()?;
    let fields = keyvalues::entries(&file, "AppState")?;
    if keyvalues::field(fields, "appid")?.parse::<u32>().ok()? != app_id {
        return None;
    }
    let state: u32 = keyvalues::field(fields, "StateFlags")?.parse().ok()?;
    if state & 4 == 0 {
        return None; // Steam's FullyInstalled bit can coexist with update flags.
    }
    let title = keyvalues::field(fields, "name")?.trim();
    let name = keyvalues::field(fields, "installdir")?;
    let directory = steamapps
        .join("common")
        .join(save_locations::relative_path(name)?);
    (!title.is_empty() && directory.is_dir()).then(|| Installation {
        app_id,
        title: title.to_owned(),
        directory,
    })
}

pub fn profiles(steam: &Path) -> Vec<(u32, PathBuf)> {
    fs::read_dir(steam.join("userdata"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let account = entry.file_name().to_str()?.parse::<u32>().ok()?;
            (account > 0 && entry.file_type().ok()?.is_dir()).then(|| (account, entry.path()))
        })
        .collect()
}

pub fn cloud_locations(
    game: &Installation,
    folders: &Folders,
    profiles: &[(u32, PathBuf)],
) -> Vec<SaveLocation> {
    cached_locations(game, folders, profiles, None)
}

pub fn cached_locations(
    game: &Installation,
    folders: &Folders,
    profiles: &[(u32, PathBuf)],
    linux: Option<[&Path; 3]>,
) -> Vec<SaveLocation> {
    let mut found = BTreeMap::new();
    let app_id = game.app_id.to_string();
    for (account, profile_dir) in profiles {
        let app = profile_dir.join(&app_id);
        let Ok(file) = keyvalues::read(&app.join("remotecache.vdf")) else {
            continue;
        };
        let Some(entries) = keyvalues::entries(&file, &app_id) else {
            continue;
        };
        let remote = app.join("remote");
        for (name, value) in entries {
            let Value::Object(fields) = value else {
                continue;
            };

            let (root, profile): (Option<&Path>, _) = match keyvalues::field(fields, "root") {
                Some("0") => (Some(&remote), Some(account.to_string())),
                Some("1") => (Some(&game.directory), None),
                Some("2") => (folders.documents.as_deref(), None),
                Some("3") => (folders.local.as_deref(), None),
                Some("4") => (folders.roaming.as_deref(), None),
                Some("9") => (folders.saved_games.as_deref(), None),
                Some("10") => (folders.program_data.as_deref(), None),
                Some("12") => (folders.local_low.as_deref(), None),
                Some("14") => (linux.map(|paths| paths[0]), None),
                Some("15") => (linux.map(|paths| paths[1]), None),
                Some("16") => (linux.map(|paths| paths[2]), None),
                _ => continue,
            };
            let (Some(root), Some(relative)) = (root, save_locations::relative_path(name)) else {
                continue;
            };
            let path = root.join(&relative);
            // Require an existing file and reject links that resolve outside the declared root.
            if !path.is_file() || !save_locations::inside(root, &path) {
                continue;
            }
            let directory = path.parent().expect("Steam save path has a parent");
            found.entry(directory.to_owned()).or_insert(SaveLocation {
                directory: directory.to_owned(),
                profile,
                source: Source::SteamCloud,
            });
        }
    }
    found.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_locations::tests::Fixture;

    #[test]
    fn discovers_unknown_game_on_secondary_library_and_skips_bad_manifests() {
        let fixture = Fixture::new();
        let steam = fixture.0.join("Steam");
        let library = fixture.0.join("Second Library");
        let steamapps = library.join("steamapps");
        let install = steamapps.join("common/New Game");
        fs::create_dir_all(&install).unwrap();
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        let escaped = library.to_str().unwrap().replace('\\', "\\\\");
        fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!(
                r#"
            // Secondary drive
            "libraryfolders" {{ "1" {{ "path" "{escaped}" "apps" {{ "123456" "50" }} }} }}
        "#
            ),
        )
        .unwrap();
        fs::write(steamapps.join("appmanifest_123456.acf"),
            r#""AppState" { "appid" "123456" "name" "New Game" "installdir" "New Game" "StateFlags" "6" }"#
        ).unwrap();
        fs::write(
            steamapps.join("appmanifest_999.acf"),
            r#""AppState" {"appid" "999""#,
        )
        .unwrap();
        fs::write(steamapps.join("appmanifest_888.acf"),
            r#""AppState" { "appid" "888" "name" "Removed Game" "installdir" "Not Present" "StateFlags" "4" }"#
        ).unwrap();
        let games = installations(&steam);
        assert_eq!(games.len(), 1);
        assert_eq!(
            (games[0].app_id, games[0].title.as_str()),
            (123456, "New Game")
        );
        assert_eq!(games[0].directory, install);
    }

    #[test]
    fn resolves_cloud_files_under_current_documents_and_multiple_steam_accounts() {
        let fixture = Fixture::new();
        let docs = fixture.0.join("OneDrive/Dokumen");
        let saves = docs.join("New Game/Save");
        fs::create_dir_all(&saves).unwrap();
        fs::write(docs.join("unrelated.sav"), b"fixture").unwrap();
        for name in ["first.sav", "second.sav"] {
            fs::write(saves.join(name), b"fixture").unwrap();
        }
        for account in ["11", "22"] {
            let app = fixture.0.join("userdata").join(account).join("123456");
            fs::create_dir_all(app.join("remote")).unwrap();
            fs::write(app.join("remote/profile.sav"), b"fixture").unwrap();
            fs::write(
                app.join("remotecache.vdf"),
                r#""123456" {
                "New Game/Save/first.sav" { "root" "2" }
                "New Game/Save/second.sav" { "root" "2" }
                "profile.sav" { "root" "0" }
                "New Game/Save/missing.sav" { "root" "2" }
                "../unrelated.sav" { "root" "2" }
                "unrelated.sav" { "root" "6" }
            }"#,
            )
            .unwrap();
        }
        let game = Installation {
            app_id: 123456,
            title: "New Game".into(),
            directory: fixture.0.clone(),
        };
        let folders = Folders {
            documents: Some(docs.clone()),
            ..Folders::default()
        };
        let found = cloud_locations(&game, &folders, &profiles(&fixture.0));
        assert_eq!(found.len(), 3);
        assert!(found
            .iter()
            .any(|location| location.directory == saves && location.profile.is_none()));
        assert!(found
            .iter()
            .any(|location| location.profile.as_deref() == Some("11")));
        assert!(found
            .iter()
            .any(|location| location.profile.as_deref() == Some("22")));
        assert!(!found.iter().any(|location| location.directory == docs));
    }
}
