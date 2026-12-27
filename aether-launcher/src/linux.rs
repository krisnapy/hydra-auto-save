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
    pub launch: crate::launch::Options,
    pub installation: Option<PathBuf>,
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

fn mounted_libraries(mounts: &str, home: &Path) -> BTreeSet<PathBuf> {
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

pub fn steam_roots(home: &Path, data: &Path) -> BTreeSet<PathBuf> {
    [
        data.join("Steam"),
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/data/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ]
    .into_iter()
    .filter_map(|root| root.canonicalize().ok())
    .collect()
}

fn scan_with_mounts(home: &Path, data: &Path, config: &Path, mounts: &str) -> Vec<GameScan> {
    let roots = steam_roots(home, data);
    let paths = mounts
        .lines()
        .filter_map(local_mount)
        .filter(|path| path != home)
        .chain([home.join("Games"), home.join("games"), data.join("games")]);
    let prefs = crate::library::Library::read(data).unwrap_or_default();
    let mut standalone = crate::standalone::scan(paths.chain(prefs.folders.iter().cloned()));
    prefs.merge(&mut standalone);
    let mut libraries = BTreeSet::new();
    for root in &roots {
        libraries.extend(steam::libraries(root));
    }
    // Only consider runners from configured libraries, never arbitrary mounted disks.
    let mut catalog = crate::launch::Catalog::new(data, &roots, &libraries);
    libraries.extend(mounted_libraries(mounts, home));
    libraries.extend(
        prefs
            .folders
            .iter()
            .filter(|p| p.join("steamapps").is_dir())
            .cloned(),
    );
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
                    launch: catalog.steam(game.app_id, game.directory.clone()),
                    installation: None,
                },
                locations,
            )
        })
        .collect();
    for game in standalone {
        let dir = game.root;
        let title = game.title.as_str();
        let app_id = game.app_id;
        let platform = game.bin;
        if games.iter().any(|(g, _)| {
            g.title.eq_ignore_ascii_case(title) || app_id.is_some() && g.app_id == app_id
        }) {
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
        let launch = catalog.local(&dir, game.executables);
        if let Ok(items) = &mut saves {
            if platform != dir {
                items.extend(save_locations::candidate_locations(
                    title,
                    &platform,
                    &Folders::default(),
                ));
            }
        }
        let base = catalog.prefix_base(&launch);
        let mut fallback = Vec::new();
        prefix_saves(&base, title, &dir, saves.as_mut().unwrap_or(&mut fallback));
        if !fallback.is_empty() {
            saves = Ok(fallback);
        }
        games.push((
            LinuxGame {
                title: title.to_owned(),
                launch,
                installation: Some(dir),
                app_id,
            },
            saves,
        ));
    }
    // Unreal titles may store progress beside the game, outside the Wine prefix.
    games.retain(|(g, _)| !prefs.hidden.contains_key(&g.launch.id));
    let manifest = crate::manifest::database(data);
    let ctx = crate::manifest::Context {
        native: [home, data, config],
        libraries: &libraries,
        profiles: &profiles,
    };
    for (game, result) in &mut games {
        let Some(root) = game
            .installation
            .as_ref()
            .or(game.launch.steam_root.as_ref())
        else {
            continue;
        };
        let (mut found, checked) = installed_saves(root);
        if let Some(db) = &manifest {
            found.extend(ctx.find(
                db,
                &game.title,
                game.app_id,
                root,
                &catalog.prefix_base(&game.launch),
            ));
        }
        game.launch.save_checks = checked;
        if !found.is_empty() {
            if result.is_err() {
                *result = Ok(vec![])
            }
            let Ok(items) = result else { continue };
            for location in found {
                if let Some(old) = items
                    .iter_mut()
                    .find(|l| l.directory.canonicalize().as_ref().ok() == Some(&location.directory))
                {
                    if old.source == save_locations::Source::Candidate
                        && location.source == save_locations::Source::Manifest
                    {
                        old.source = save_locations::Source::Manifest;
                    }
                    if old.profile.is_none() {
                        old.profile = location.profile
                    }
                } else {
                    items.push(location)
                }
            }
        }
    }
    catalog.publish();
    games
}

// Only inspect fixed Saved/SaveGames subtrees, not arbitrary installation files.
fn installed_saves(root: &Path) -> (Vec<SaveLocation>, Vec<PathBuf>) {
    let mut projects = vec![root.to_owned()];
    for e in std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .take(256)
        .flatten()
    {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            projects.push(e.path())
        }
    }
    let mut checked = vec![];
    let mut found = vec![];
    let mut budget = 4096usize;
    for project in projects {
        let saved = project.join("Saved");
        let base = saved.join("SaveGames");
        if !saved.symlink_metadata().is_ok_and(|m| m.is_dir())
            || !base.symlink_metadata().is_ok_and(|m| m.is_dir())
        {
            if project
                .file_name()
                .is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("project"))
            {
                checked.push(base)
            }
            continue;
        }
        checked.push(base.clone());
        let mut pending = vec![(base.clone(), 0)];
        while let Some((path, depth)) = pending.pop() {
            if budget == 0 {
                break;
            }
            let mut hit = false;
            for item in std::fs::read_dir(&path)
                .into_iter()
                .flatten()
                .take(budget.min(1024))
                .flatten()
            {
                budget -= 1;
                let Ok(kind) = item.file_type() else { continue };
                if kind.is_dir() && depth < 3 {
                    if depth == 0 && item.file_name().eq_ignore_ascii_case("steam") {
                        checked.push(item.path())
                    }
                    pending.push((item.path(), depth + 1));
                } else if kind.is_file() && !hit && save_locations::looks_like_save(&item.path()) {
                    hit = true;
                }
            }
            if !hit || !save_locations::inside(root, &path) {
                continue;
            }
            let Ok(directory) = path.canonicalize() else {
                continue;
            };
            let profile = path
                .strip_prefix(&base)
                .ok()
                .and_then(|p| p.file_name())
                .filter(|n| !n.eq_ignore_ascii_case("steam"))
                .map(|n| n.to_string_lossy().into_owned());
            found.push(SaveLocation {
                directory,
                profile,
                source: save_locations::Source::Candidate,
            });
        }
    }
    found.sort_by(|a, b| a.directory.cmp(&b.directory));
    (found, checked)
}

// Private Aether prefixes belong to a single installation. A project folder
// (e.g. ProjectPBZ) need not match its display title or executable name.
fn prefix_saves(base: &Path, title: &str, install: &Path, items: &mut Vec<SaveLocation>) {
    if !base.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return;
    }
    let mut seen: BTreeSet<_> = items
        .iter()
        .filter_map(|l| l.directory.canonicalize().ok())
        .collect();
    for (kind, label) in [("umu", "UMU"), ("wine", "Wine"), ("pfx", "Proton")] {
        let prefix = base.join(kind);
        let users = prefix.join("drive_c/users");
        if !users.is_dir() || !save_locations::inside(base, &users) {
            continue;
        }
        let mut budget = 4096;
        let mut visited = BTreeSet::new();
        for user in std::fs::read_dir(&users)
            .into_iter()
            .flatten()
            .take(16)
            .flatten()
        {
            if !user.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let mut pending = Vec::new();
            for folder in [
                "AppData/Local",
                "AppData/Roaming",
                "AppData/LocalLow",
                "Saved Games",
                "Documents",
                "My Documents",
            ] {
                let path = user.path().join(folder);
                if !path.is_dir() {
                    continue;
                }
                if save_locations::inside(&prefix, &path) {
                    pending.push((path, 0));
                } else if matches!(folder, "Documents" | "My Documents") {
                    // Wine can link Documents to the host. Only check game-specific paths there.
                    let folders = Folders {
                        documents: Some(path.clone()),
                        ..Folders::default()
                    };
                    let mut matches = save_locations::candidate_locations(title, install, &folders);
                    if title.to_lowercase().contains("witcher 3") {
                        matches
                            .extend(save_locations::witcher_locations(&path).unwrap_or_default());
                    }
                    for location in matches {
                        if let Ok(key) = location.directory.canonicalize() {
                            if seen.insert(key) {
                                items.push(location);
                            }
                        }
                    }
                }
            }
            while let Some((dir, depth)) = pending.pop() {
                if budget == 0 {
                    break;
                }
                if depth == 0 && !visited.insert(dir.canonicalize().unwrap_or_else(|_| dir.clone()))
                {
                    continue;
                }
                let Ok(entries) = std::fs::read_dir(&dir) else {
                    continue;
                };
                let mut hit = false;
                for entry in entries.take(budget.min(1024)).flatten() {
                    budget -= 1;
                    let Ok(ty) = entry.file_type() else {
                        continue;
                    };
                    if ty.is_dir() && depth < 6 {
                        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                        if !matches!(
                            name.as_str(),
                            "microsoft"
                                | "temp"
                                | "cache"
                                | "logs"
                                | "crashes"
                                | "shadercache"
                                | "packages"
                        ) {
                            pending.push((entry.path(), depth + 1));
                        }
                    } else if ty.is_file() && !hit && save_locations::looks_like_save(&entry.path())
                    {
                        hit = true;
                        if let Ok(key) = dir.canonicalize() {
                            if seen.insert(key) {
                                items.push(SaveLocation {
                                    profile: Some(label.into()),
                                    directory: dir.clone(),
                                    source: save_locations::Source::Candidate,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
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
    fn pbz_install_profiles_outside_prefix() {
        let f = Fixture::new();
        let root = f.0.join("Games/Phantom Blade Zero");
        let exe = root.join("platform/steam");
        fs::create_dir_all(&exe).unwrap();
        fs::write(exe.join("PBZ.exe"), b"game").unwrap();
        fs::write(exe.join("steam_api64.dll"), b"steam").unwrap();
        fs::create_dir_all(root.join("ProjectPBZ/Binaries/Win64")).unwrap();
        let steam = root.join("ProjectPBZ/Saved/SaveGames/Steam");
        for id in ["111", "222", "333"] {
            fs::create_dir_all(steam.join(id)).unwrap();
            fs::write(
                steam.join(id).join("Slot.SAV"),
                if id == "333" { "" } else { "progress" },
            )
            .unwrap();
        }
        let other = f.0.join("unrelated");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("unrelated.sav"), "x").unwrap();
        std::os::unix::fs::symlink(other, steam.join("foreign")).unwrap();
        let games = scan_with_mounts(&f.0, &f.0.join("data"), &f.0.join("config"), "");
        let (game, result) = games
            .iter()
            .find(|(g, _)| g.installation.as_ref() == Some(&root))
            .unwrap();
        assert!(game.launch.save_checks.contains(&steam));
        let locations = result.as_ref().unwrap();
        assert_eq!(locations.len(), 2);
        assert_eq!(locations[0].profile.as_deref(), Some("111"));
        assert_eq!(
            locations[1].directory,
            steam.join("222").canonicalize().unwrap()
        );
    }

    #[test]
    fn standalone_private_prefixes_are_scoped_and_deduplicated() {
        let f = Fixture::new();
        let data = f.0.join("data");
        let config = f.0.join("config");
        let root = f.0.join("Games/Phantom Blade Zero");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("PBZ.exe"), b"fixture").unwrap();
        fs::write(root.join("steam_api64.dll"), b"fixture").unwrap();
        let mut catalog = crate::launch::Catalog::new(&data, &BTreeSet::new(), &BTreeSet::new());
        let options = catalog.local(&root, vec![root.join("PBZ.exe")]);
        let base = catalog.prefix_base(&options);
        let scan = || {
            scan_with_mounts(&f.0, &data, &config, "")
                .remove(0)
                .1
                .unwrap()
        };
        assert!(scan().is_empty());
        for (kind, relative) in [
            (
                "umu",
                "steamuser/AppData/Local/ProjectPBZ/Saved/SaveGames/123",
            ),
            ("wine", "krisna/Documents/An Internal Name/gamesaves"),
            ("pfx", "steamuser/Saved Games/ProjectPBZ"),
        ] {
            let folder = base.join(kind).join("drive_c/users").join(relative);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("slot1.sav"), b"save").unwrap();
            fs::write(folder.join("slot2.sav"), b"save").unwrap();
        }
        let foreign = base
            .parent()
            .unwrap()
            .join("foreign/umu/drive_c/users/steamuser/Documents");
        fs::create_dir_all(&foreign).unwrap();
        fs::write(foreign.join("other.sav"), b"save").unwrap();
        std::os::unix::fs::symlink(
            &foreign,
            base.join("umu/drive_c/users/steamuser/AppData/Local/other"),
        )
        .unwrap();
        let saves = scan();
        assert_eq!(saves.len(), 3);
        assert!(saves.iter().all(
            |s| s.directory.starts_with(&base) && s.source == save_locations::Source::Candidate
        ));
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
