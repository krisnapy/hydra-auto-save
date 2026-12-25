use crate::save_locations::{self, Folders, SaveLocation};
use crate::steam::{self, Installation};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

pub fn xdg(name: &str, fallback: &Path) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| fallback.to_owned())
}

type GameScan = (Installation, io::Result<Vec<SaveLocation>>);

pub fn scan(home: &Path, data: &Path, config: &Path) -> Vec<GameScan> {
    let roots: BTreeSet<_> = [
        data.join("Steam"),
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/data/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ]
    .into_iter()
    .filter_map(|root| root.canonicalize().ok())
    .collect();
    let mut games = BTreeMap::new();
    let mut profiles = Vec::new();
    let mut libraries = BTreeSet::new();
    for root in roots {
        libraries.extend(steam::libraries(&root));
        profiles.extend(steam::profiles(&root));
        for game in steam::installations(&root) {
            if game.title.starts_with("Steam Linux Runtime")
                || game.title.starts_with("Proton ")
                || game.title == "Steamworks Common Redistributables"
            {
                continue;
            }
            games.entry(game.app_id).or_insert(game);
        }
    }
    games
        .into_values()
        .map(|game| {
            let locations = locations(&game, &libraries, &profiles, [home, data, config]);
            (game, locations)
        })
        .collect()
}

fn locations(
    game: &Installation,
    libraries: &BTreeSet<PathBuf>,
    profiles: &[(u32, PathBuf)],
    native: [&Path; 3],
) -> io::Result<Vec<SaveLocation>> {
    let mut found = BTreeMap::new();
    let mut add = |locations: Vec<SaveLocation>| {
        for location in locations {
            let key = location
                .directory
                .canonicalize()
                .unwrap_or_else(|_| location.directory.clone());
            found.entry(key).or_insert(location);
        }
    };
    let mut prefixes = Vec::new();
    for library in libraries {
        let drive = library
            .join("steamapps/compatdata")
            .join(game.app_id.to_string())
            .join("pfx/drive_c");
        let user = drive.join("users/steamuser");
        if !user.is_dir() {
            continue;
        }
        let documents = user.join("Documents");
        let documents = if documents.is_dir() {
            documents
        } else {
            user.join("My Documents")
        };
        let roaming = user.join("AppData/Roaming");
        match game.app_id {
            292030 => add(save_locations::witcher_locations(&documents)?),
            1245620 => add(save_locations::elden_ring_locations(&roaming)?),
            _ => prefixes.push(Folders {
                documents: Some(documents),
                roaming: Some(roaming),
                local: Some(user.join("AppData/Local")),
                local_low: Some(user.join("AppData/LocalLow")),
                saved_games: Some(user.join("Saved Games")),
                program_data: Some(drive.join("ProgramData")),
            }),
        }
    }
    if !matches!(game.app_id, 292030 | 1245620) {
        if prefixes.is_empty() {
            prefixes.push(Folders::default());
        }
        for folders in &prefixes {
            add(steam::cached_locations(
                game,
                folders,
                profiles,
                Some(native),
            ));
        }
        if found.is_empty() {
            let [home, data, config] = native;
            prefixes.push(Folders {
                local: Some(data.into()),
                roaming: Some(config.into()),
                local_low: Some(config.join("unity3d")),
                documents: Some(home.join("Documents")),
                ..Folders::default()
            });
            for folders in prefixes {
                for location in
                    save_locations::candidate_locations(&game.title, &game.directory, &folders)
                {
                    found.entry(location.directory.clone()).or_insert(location);
                }
            }
        }
    }
    Ok(found.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_locations::tests::Fixture;
    use std::fs;

    #[test]
    fn native_and_proton_on_second_drive() {
        let fixture = Fixture::new();
        let home = &fixture.0;
        let data = home.join("xdg-data");
        let steam = data.join("Steam");
        let library = home.join("Extra Disk");
        let apps = library.join("steamapps");
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!(
                r#""libraryfolders" {{ "1" {{ "path" "{}" }} }}"#,
                library.display()
            ),
        )
        .unwrap();
        for (id, name) in [
            (42, "Native"),
            (1245620, "Elden Ring"),
            (292030, "Witcher"),
            (55, "Proton Experimental"),
        ] {
            fs::create_dir_all(apps.join("common").join(name)).unwrap();
            fs::write(apps.join(format!("appmanifest_{id}.acf")), format!(
                r#""AppState" {{ "appid" "{id}" "name" "{name}" "installdir" "{name}" "StateFlags" "4" }}"#
            )).unwrap();
        }
        let cache = steam.join("userdata/123/42");
        fs::create_dir_all(&cache).unwrap();
        fs::write(
            cache.join("remotecache.vdf"),
            r#""42" { "studio/custom/slot.dat" { "root" "15" } }"#,
        )
        .unwrap();
        fs::create_dir_all(data.join("studio/custom")).unwrap();
        fs::write(data.join("studio/custom/slot.dat"), b"save").unwrap();
        let run = || scan(home, &data, &home.join(".config"));
        let initial = run();
        assert_eq!(initial.len(), 3);
        assert_eq!(
            initial[0].1.as_ref().unwrap()[0].directory,
            data.join("studio/custom")
        );
        assert!(initial[2].1.as_ref().unwrap().is_empty());
        let user = apps.join("compatdata/1245620/pfx/drive_c/users/steamuser");
        let save = user.join("AppData/Roaming/EldenRing/76561197960271872");
        fs::create_dir_all(&save).unwrap();
        fs::write(save.join("ER0000.sl2"), b"progress").unwrap();
        let witcher = apps.join(
            "compatdata/292030/pfx/drive_c/users/steamuser/Documents/The Witcher 3/gamesaves",
        );
        fs::create_dir_all(&witcher).unwrap();
        let result = run();
        assert_eq!(result[1].1.as_ref().unwrap()[0].directory, witcher);
        assert_eq!(result[2].1.as_ref().unwrap()[0].directory, save);
    }
}
