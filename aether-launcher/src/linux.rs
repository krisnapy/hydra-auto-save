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

pub struct LinuxGame {
    pub title: String,
    pub app_id: Option<u32>,
}

type GameScan = (LinuxGame, io::Result<Vec<SaveLocation>>);

pub fn scan(home: &Path, data: &Path, config: &Path) -> Vec<GameScan> {
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    scan_with_mounts(home, data, config, &mounts)
}

fn local_mount(line: &str) -> Option<PathBuf> {
    let (fields, device) = line.split_once(" - ")?;
    let mut device = device.split_whitespace();
    let fs = device.next()?;
    let source = device.next()?;
    if !source.starts_with("/dev/")
        || source.starts_with("/dev/loop")
        || !matches!(
            fs,
            "ext2"
                | "ext3"
                | "ext4"
                | "btrfs"
                | "xfs"
                | "f2fs"
                | "ntfs"
                | "ntfs3"
                | "fuseblk"
                | "exfat"
                | "vfat"
                | "bcachefs"
        )
    {
        return None;
    }
    let mount = fields
        .split_whitespace()
        .nth(4)?
        .replace(r"\040", " ")
        .replace(r"\011", "\t")
        .replace(r"\012", "\n")
        .replace(r"\134", r"\");
    let path = PathBuf::from(mount);
    (path.is_absolute()
        && !matches!(
            path.to_str()?,
            "/" | "/home" | "/var" | "/usr" | "/boot" | "/opt" | "/tmp" | "/srv" | "/root"
        )
        && ![
            "/boot",
            "/var/lib",
            "/var/log",
            "/var/cache",
            "/usr",
            "/etc",
            "/sys",
            "/proc",
            "/dev",
        ]
        .iter()
        .any(|dir| path.starts_with(dir)))
    .then_some(path)
}

fn mounted_libraries(
    mounts: &str,
    home: &Path,
    standalone: &mut BTreeSet<PathBuf>,
) -> BTreeSet<PathBuf> {
    let mut result = BTreeSet::new();
    for mount in mounts.lines().filter_map(local_mount).filter(|p| p != home) {
        // Check the mount, custom top-level libraries and one nested level.
        // Do not walk into arbitrary subtrees, symlinks or installed games.
        let mut pending = vec![(mount.clone(), 0)];
        for name in [
            "SteamLibrary",
            "Steam",
            "Games/SteamLibrary",
            "Games/Steam",
            "Program Files (x86)/Steam",
            "Program Files/Steam",
        ] {
            let path = mount.join(name);
            if path.join("steamapps").is_dir() {
                result.insert(path);
            }
        }
        let mut budget = 512;
        while let Some((dir, depth)) = pending.pop() {
            if dir.join("steamapps").is_dir() {
                result.insert(dir);
                continue;
            }
            if dir.file_name().is_some_and(|n| n == "steamapps") {
                if let Some(parent) = dir.parent() {
                    result.insert(parent.to_owned());
                }
                continue;
            }
            let platform = dir.join("platform/steam");
            if platform.is_dir() && save_locations::inside(&dir, &platform) {
                if platform.join("steamapps").is_dir() {
                    result.insert(platform);
                } else if std::fs::read_dir(platform)
                    .is_ok_and(|mut files| files.any(|entry| entry.is_ok()))
                {
                    standalone.insert(dir);
                }
                continue;
            }
            if depth == 2 || budget == 0 {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.take(budget).flatten() {
                budget -= 1;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with(['.', '$'])
                    || matches!(
                        &*name,
                        "Windows"
                            | "Users"
                            | "System Volume Information"
                            | "ProgramData"
                            | "lost+found"
                    )
                {
                    continue;
                }
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    pending.push((entry.path(), depth + 1));
                }
            }
        }
    }
    result
}

fn scan_with_mounts(home: &Path, data: &Path, config: &Path, mounts: &str) -> Vec<GameScan> {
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
    let mut standalone = BTreeSet::new();
    let mut libraries = mounted_libraries(mounts, home, &mut standalone);
    for root in &roots {
        libraries.extend(steam::libraries(root));
    }
    let profiles: Vec<_> = roots
        .iter()
        .chain(libraries.difference(&roots))
        .flat_map(|root| steam::profiles(root))
        .collect();
    let mut games: Vec<_> = steam::from_libraries(&libraries)
        .into_iter()
        .filter(|game| {
            !game.title.starts_with("Steam Linux Runtime")
                && !game.title.starts_with("Proton ")
                && game.title != "Steamworks Common Redistributables"
        })
        .map(|game| {
            let locations = locations(&game, &libraries, &profiles, [home, data, config]);
            (
                LinuxGame {
                    title: game.title,
                    app_id: Some(game.app_id),
                },
                locations,
            )
        })
        .collect();
    for dir in standalone {
        let Some(title) = dir.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if games
            .iter()
            .any(|(game, _)| game.title.eq_ignore_ascii_case(title))
        {
            continue;
        }
        let platform = dir.join("platform/steam");
        let app_id = [&dir, &platform].into_iter().find_map(|path| {
            let path = path.join("steam_appid.txt");
            let meta = path.symlink_metadata().ok()?;
            if !meta.is_file() || meta.len() > 32 {
                return None;
            }
            std::fs::read_to_string(path)
                .ok()?
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|id| *id > 0)
        });
        if app_id.is_some() && games.iter().any(|(game, _)| game.app_id == app_id) {
            continue;
        }
        let mut saves = match app_id {
            Some(id) => locations(
                &Installation {
                    title: title.to_owned(),
                    app_id: id,
                    directory: dir.clone(),
                },
                &libraries,
                &profiles,
                [home, data, config],
            ),
            None => Ok(save_locations::candidate_locations(
                title,
                &dir,
                &Folders {
                    local: Some(data.into()),
                    roaming: Some(config.into()),
                    local_low: Some(config.join("unity3d")),
                    documents: Some(home.join("Documents")),
                    ..Folders::default()
                },
            )),
        };
        if let Ok(items) = &mut saves {
            items.extend(save_locations::candidate_locations(
                title,
                &platform,
                &Folders::default(),
            ));
        }
        games.push((
            LinuxGame {
                title: title.to_owned(),
                app_id,
            },
            saves,
        ));
    }
    games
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
        let run = || scan_with_mounts(home, &data, &home.join(".config"), "");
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

    #[test]
    fn auto_discovers_mounted_windows_and_custom_libraries_after_rescan() {
        let fixture = Fixture::new();
        let home = &fixture.0;
        let disk = home.join("Data SSD");
        let mount = format!(
            "31 29 8:3 / {} rw - ntfs3 /dev/sdb3 rw",
            disk.display().to_string().replace(' ', r"\040")
        );
        let run =
            |info: &str| scan_with_mounts(home, &home.join("data"), &home.join("config"), info);
        for (id, name) in [
            (292030, "Program Files (x86)/Steam"),
            (32, "Custom/Library"),
            (32, "SteamLibrary"),
        ] {
            let apps = disk.join(name).join("steamapps");
            std::fs::create_dir_all(apps.join("common/Test")).unwrap();
            std::fs::write(apps.join(format!("appmanifest_{id}.acf")),format!(r#""AppState" {{ "appid" "{id}" "name" "Test" "installdir" "Test" "StateFlags" "4" }}"#)).unwrap();
        }
        let saves = disk.join("Program Files (x86)/Steam/steamapps/compatdata/292030/pfx/drive_c/users/steamuser/Documents/The Witcher 3/gamesaves");
        std::fs::create_dir_all(&saves).unwrap();
        assert!(run("").is_empty());
        let games = run(&mount);
        assert_eq!(games.len(), 2);
        assert_eq!(games[1].1.as_ref().unwrap()[0].directory, saves);
        assert!(run(&mount.replace("ntfs3", "nfs")).is_empty());
        assert_eq!(run(&mount.replace("ntfs3", "ext4")).len(), 2);
    }

    #[test]
    fn standalone_platform_on_removable_media() {
        let fixture = Fixture::new();
        let home = &fixture.0;
        let disk = home.join("run/media/krisna/DATA");
        let path = disk.join("Phantom Blade Zero/platform/steam");
        fs::create_dir_all(&path).unwrap();
        let mounts = format!(
            "12 2 8:5 / {} rw - fuseblk /dev/sdc1 rw",
            disk.display().to_string().replace(' ', r"\040")
        );
        let run = || scan_with_mounts(home, &home.join("data"), &home.join("config"), &mounts);
        assert!(run().is_empty());
        fs::write(path.join("steam_api64.dll"), b"fixture").unwrap();
        let results = run();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].0.title, "Phantom Blade Zero");
        assert_eq!(results[0].0.app_id, None);
        assert!(results[0].1.as_ref().unwrap().is_empty());
        fs::write(path.join("steam_appid.txt"), b"12345\n").unwrap();
        fs::create_dir(path.join("saves")).unwrap();
        fs::write(path.join("saves/slot.sav"), b"fixture").unwrap();
        let results = run();
        assert_eq!(results[0].0.app_id, Some(12345));
        assert_eq!(
            results[0].1.as_ref().unwrap()[0].directory,
            path.join("saves")
        );
    }
}
