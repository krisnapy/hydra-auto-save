//! Read-only discovery. Never launch binaries or load game DLLs.
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub struct Game {
    pub title: String,
    pub root: PathBuf,
    #[cfg(unix)]
    pub executables: Vec<PathBuf>,
    pub bin: PathBuf,
    pub app_id: Option<u32>,
}

fn name(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("")
}

fn ignored(s: &str) -> bool {
    s.starts_with(['.', '$'])
        || matches!(
            s,
            "windows"
                | "users"
                | "system volume information"
                | "programdata"
                | "lost+found"
                | "recovery"
                | "boot"
                | "efi"
                | "perflogs"
                | "windowsapps"
                | "node_modules"
                | "steamapps"
                | "userdata"
                | "compatdata"
                | "drive_c"
                | "pfx"
                | "redist"
                | "__redist"
                | "_redist"
                | "_commonredist"
                | "engine"
                | "prerequisites"
                | "thirdparty"
                | "__installer"
                | "redistributables"
                | "support"
                | "directx"
                | "easyanticheat"
                | "battleye"
                | "saves"
                | "saved"
        )
}
pub(crate) fn helper(s: &str) -> bool {
    if matches!(
        s,
        "epicwebhelper.exe" | "checkenv.exe" | "8za_v2.exe" | "quicksfv.exe" | "dxwebsetup.exe"
    ) {
        return true;
    }
    [
        "unins",
        "uninst",
        "install",
        "setup",
        "update",
        "patcher",
        "crashhandler",
        "unitycrash",
        "ue4prereq",
        "ueprereq",
        "dxsetup",
        "vcredist",
        "vc_redist",
        "easyanticheat",
        "reporter",
        "benchmark",
        "config",
        "dotnet",
        "steamservice",
        "steamwebhelper",
        "steam.exe",
        "start_protected_game",
    ]
    .iter()
    .any(|prefix| s.starts_with(prefix))
        || [
            "uninstall",
            "installer",
            "crashreport",
            "crashpad",
            "-editor",
        ]
        .iter()
        .any(|part| s.contains(part))
}

// ProductName is a UTF-16 string record in the PE version resource. This is a
// display hint only. Bound reads even for multi-GB executables.
fn product_name(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut header = [0; 2];
    f.read_exact(&mut header).ok()?;
    if &header != b"MZ" {
        return None;
    }
    let offset = f.metadata().ok()?.len().saturating_sub(262144) & !3;
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::new();
    f.take(262144).read_to_end(&mut bytes).ok()?;
    let key: Vec<_> = "ProductName\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let i = bytes.windows(key.len()).position(|w| w == key)?;
    let len = u16::from_le_bytes(bytes.get(i.checked_sub(4)?..i - 2)?.try_into().ok()?) as usize;
    if !(3..=128).contains(&len) || bytes.get(i - 2..i)? != [1, 0] {
        return None;
    }
    let start = (i + key.len()).next_multiple_of(4);
    let units: Vec<_> = bytes
        .get(start..start + len * 2)?
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    let value = String::from_utf16(&units).ok()?;
    let title = value.trim_end_matches('\0').trim();
    (!title.is_empty()
        && !title.chars().any(char::is_control)
        && !matches!(
            title.to_ascii_lowercase().as_str(),
            "unreal engine"
                | "unreal engine 4"
                | "unreal engine 5"
                | "unity player"
                | "game"
                | "launcher"
                | "json.net"
                | "newtonsoft.json"
                | "microsoft .net"
                | "bootstrap_packagedgame"
        ))
    .then(|| title.to_owned())
}

fn game_root<'a>(dir: &'a Path, base: &Path) -> &'a Path {
    let mut root = dir;
    while root != base
        && matches!(
            name(root).to_ascii_lowercase().as_str(),
            "win64"
                | "win32"
                | "x64"
                | "x64_dx12"
                | "x64_dx11"
                | "x64_dx10"
                | "dx11"
                | "dx12"
                | "vulkan"
                | "d3d11"
                | "d3d12"
                | "x86"
                | "bin"
                | "binaries"
                | "linux"
                | "linux64"
                | "release"
                | "retail"
                | "steam"
                | "platform"
                | "x86_64"
                | "launcher"
        )
    {
        let Some(parent) = root.parent() else { break };
        if parent == base && name(base).eq_ignore_ascii_case("games") {
            break;
        }
        root = parent;
    }
    if dir != root && root != base {
        if let Some(parent) = root.parent() {
            if parent.join("Engine").is_dir()
                || (parent != base
                    && parent.join("platform/steam").is_dir()
                    && dir.strip_prefix(root).is_ok_and(|path| {
                        path.components()
                            .next()
                            .is_some_and(|c| c.as_os_str().eq_ignore_ascii_case("binaries"))
                    }))
            {
                return parent;
            }
        }
    }
    root
}
fn app_id(root: &Path, bin: &Path) -> Option<u32> {
    [bin, root].into_iter().find_map(|folder| {
        let path = folder.join("steam_appid.txt");
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 32 {
            return None;
        }
        fs::read_to_string(path)
            .ok()?
            .trim()
            .parse()
            .ok()
            // Ignore the shared Steamworks sample AppID.
            .filter(|id| *id > 0 && *id != 480)
    })
}
fn game_folder(s: &str) -> bool {
    matches!(
        s,
        "games"
            | "game"
            | "gog games"
            | "epic games"
            | "my games"
            | "pc games"
            | "windows games"
            | "jeux"
            | "permainan"
    )
}

#[cfg(unix)]
fn rank(root: &Path, file: &Path) -> (bool, bool, bool, usize) {
    let stem = file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let folder = name(root).to_lowercase();
    let initials: String = folder
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .collect();
    let compact = folder.replace([' ', '-', '_'], "");
    let game_like = stem.replace([' ', '-', '_'], "") == compact
        || (initials.len() >= 2 && initials == stem)
        || stem.ends_with("-shipping");
    let at_root = file.parent() == Some(root);
    (
        !game_like,
        !at_root,
        !stem.ends_with("-shipping"),
        file.components().count(),
    )
}

pub fn scan(roots: impl IntoIterator<Item = PathBuf>) -> Vec<Game> {
    let mut found = BTreeMap::new();
    // Keep alternatives only inside a recognized install, even when its
    // bootstrapper and game binary live in different directories.
    #[cfg(unix)]
    let mut alternatives: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for base in roots {
        if !base.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let mut queue = VecDeque::from([(
            base.clone(),
            0,
            game_folder(&name(&base).to_ascii_lowercase()),
        )]);
        let mut budget = 24000;
        for _ in 0..1200 {
            let Some((dir, depth, collection)) = queue.pop_front() else {
                break;
            };
            if budget == 0 {
                break;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            let mut children = Vec::new();
            let mut binaries = Vec::new();
            let mut marker = false;
            let mut engine = false;
            let mut data = false;
            let mut unity = Vec::new();
            for entry in entries.take(budget.min(2048)).flatten() {
                budget -= 1;
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let s = entry.file_name().to_string_lossy().to_ascii_lowercase();
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if entry
                        .metadata()
                        .map_or(true, |meta| meta.file_attributes() & 0x400 != 0)
                    {
                        continue;
                    }
                }
                if kind.is_dir() {
                    engine |= s == "engine";
                    marker |= matches!(
                        s.as_str(),
                        "steam_settings" | "gamedata" | "game_data" | "renpy" | "goggame"
                    );
                    data |= matches!(
                        s.as_str(),
                        "data" | "content" | "assets" | "paks" | "saved" | "saves" | "save"
                    );
                    if let Some(stem) = s.strip_suffix("_data") {
                        unity.push(stem.to_owned());
                    }
                    if depth < 6 && !ignored(&s) && !s.ends_with("_data") {
                        children.push((entry.path(), depth + 1, collection || game_folder(&s)));
                    }
                } else if kind.is_file() {
                    marker |= matches!(
                        s.as_str(),
                        "steam_api.dll"
                            | "steam_api64.dll"
                            | "libsteam_api.so"
                            | "steam_appid.txt"
                            | "unityplayer.dll"
                            | "unityplayer.so"
                            | "gameassembly.dll"
                            | "galaxy64.dll"
                            | "galaxy.dll"
                            | "data.win"
                            | "steam_api.ini"
                            | "eossdk-win64-shipping.dll"
                    ) || s.ends_with(".pck")
                        || (collection && s.ends_with(".pak"))
                        || (s.starts_with("goggame-") && s.ends_with(".info"));
                    if helper(&s) {
                        continue;
                    }
                    let native = cfg!(unix)
                        && !s.contains('.')
                        && (collection || entry.metadata().is_ok_and(|m| m.len() > 65536));
                    if s.ends_with(".exe")
                        || s.ends_with(".x86_64")
                        || s.ends_with(".x86")
                        || native
                    {
                        binaries.push((s, entry.path(), native));
                    }
                }
            }
            binaries.sort_by_key(|(s, _, _)| {
                (
                    !s.contains("shipping"),
                    s.ends_with("launcher.exe"),
                    s.len(),
                    s.clone(),
                )
            });
            let platform = name(&dir).eq_ignore_ascii_case("steam")
                && dir
                    .parent()
                    .is_some_and(|p| name(p).eq_ignore_ascii_case("platform"));
            #[cfg(unix)]
            if !binaries.is_empty() {
                let root = game_root(&dir, &base);
                if root != base && !game_folder(&name(root).to_ascii_lowercase()) {
                    alternatives.entry(root.to_owned()).or_default().extend(
                        binaries
                            .iter()
                            .filter(|(s, _, _)| s.ends_with(".exe"))
                            .map(|(_, p, _)| p.clone()),
                    );
                }
            }
            let mut matches = binaries.iter().filter(|(s, path, native)| {
                let stem = s.rsplit_once('.').map_or(s.as_str(), |(stem, _)| stem);
                let same_name = name(&dir)
                    .replace([' ', '-', '_'], "")
                    .eq_ignore_ascii_case(&stem.replace([' ', '-', '_'], ""));
                let signal = marker
                    || engine
                    || unity.iter().any(|u| u == stem)
                    || s.contains("-win64-shipping")
                    || s.contains("-linux-shipping")
                    || (collection && data)
                    || (dir != base && same_name && (collection || data))
                    || (collection
                        && dir != base
                        && binaries.len() == 1
                        && s.ends_with(".exe")
                        && !s.ends_with("launcher.exe")
                        && path.metadata().is_ok_and(|m| m.len() >= 1024 * 1024));
                if !signal {
                    return false;
                }
                if *native {
                    let mut magic = [0; 4];
                    return fs::File::open(path).is_ok_and(|mut f| {
                        f.read_exact(&mut magic).is_ok() && &magic == b"\x7fELF"
                    });
                }
                true
            });
            let executable = matches.next();
            if executable.is_some() || (platform && marker && binaries.is_empty()) {
                let root = game_root(&dir, &base);
                let product = executable.and_then(|(_, p, _)| product_name(p));
                let title = product.unwrap_or_else(|| {
                    if root == base || game_folder(&name(root).to_ascii_lowercase()) {
                        if let Some((_, path, _)) = executable {
                            return path.file_stem().unwrap().to_string_lossy().into_owned();
                        }
                    }
                    name(root).to_owned()
                });
                if !title.is_empty() {
                    let game = found.entry(root.to_owned()).or_insert_with(|| Game {
                        title,
                        root: root.to_owned(),
                        app_id: app_id(root, &dir),
                        #[cfg(unix)]
                        executables: Vec::new(),
                        bin: dir.clone(),
                    });
                    if game.app_id.is_none() {
                        game.app_id = app_id(root, &dir);
                    }
                    #[cfg(unix)]
                    game.executables.extend(
                        executable
                            .into_iter()
                            .chain(matches)
                            .map(|(_, p, _)| p.clone()),
                    );
                }
                if dir != base {
                    // Still inspect platform and engine launch directories. Avoid asset trees.
                    children.retain(|(p, _, _)| {
                        game_root(p, &base) != p
                            || engine
                            || p.join("Binaries").is_dir()
                            || matches!(name(p).to_ascii_lowercase().as_str(), "launcher" | "game")
                    });
                }
            }
            for child in children {
                if child.2 && (!collection || depth < 2) {
                    queue.push_front(child);
                } else {
                    queue.push_back(child);
                }
            }
        }
    }
    #[cfg(unix)]
    for game in found.values_mut() {
        if let Some(files) = alternatives.remove(&game.root) {
            game.executables.extend(files);
        }
        game.executables.sort();
        game.executables.dedup();
        game.executables.sort_by_cached_key(|p| rank(&game.root, p));
    }
    found.into_values().collect()
}

#[cfg(windows)]
pub fn drives() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let mask = unsafe { GetLogicalDrives() };
    let mut roots = Vec::new();
    for letter in b'A'..=b'Z' {
        if mask & (1 << (letter - b'A')) == 0 {
            continue;
        }
        let drive = format!("{}:\\", letter as char);
        let wide: Vec<_> = drive.encode_utf16().chain([0]).collect();
        if matches!(unsafe { GetDriveTypeW(wide.as_ptr()) }, 2 | 3) {
            roots.push(PathBuf::from(drive));
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        roots.push(PathBuf::from(home).join("Games"));
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_locations::tests::Fixture;
    fn files(root: &Path, paths: &[&str]) {
        for path in paths {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"fixture").unwrap();
        }
    }
    #[test]
    fn detects_unregistered_games_and_prunes_tools() {
        let f = Fixture::new();
        files(
            &f.0,
            &[
                "Archive/AAA/Dusk/Bin/x64/Dusk.EXE",
                "Archive/AAA/Dusk/Bin/x64/STEAM_API64.DLL",
                "Games/Blue Lake/BlueLake.exe",
                "Games/Blue Lake/BlueLake_Data/level0",
                "Indie/Aster/Aster.exe",
                "Indie/Aster/steam_settings/options.ini",
                "Fantasy/Engine/stuff",
                "Fantasy/Project/Binaries/Win64/Project-Win64-Shipping.exe",
                "Games/Puzzle/Puzzle.exe",
                "Games/Puzzle/setup.exe",
                "Games/Tools/UnityCrashHandler64.exe",
                "Games/Tools/unins000.exe",
                "Games/Tools/steam_api.dll",
                "Setup/setup.exe",
                "Setup/steam_api64.dll",
                "Browser/Browser.exe",
                "Browser/resources.pak",
                "SteamLibrary/steamapps/common/Already installed/play.exe",
                "SteamLibrary/steamapps/common/Already installed/steam_api.dll",
                "a/b/c/d/e/f/g/game.exe",
                "a/b/c/d/e/f/g/steam_api.dll",
            ],
        );
        let games = scan([f.0.clone(), f.0.clone()]);
        let mut titles = games.iter().map(|g| g.title.as_str()).collect::<Vec<_>>();
        titles.sort();
        assert_eq!(titles, ["Aster", "Blue Lake", "Dusk", "Fantasy", "Puzzle"]);
    }
    #[cfg(unix)]
    #[test]
    fn titles_and_alternative_executables_on_mounted_disks() {
        let f = Fixture::new();
        let games = f.0.join("Games");
        files(
            &games,
            &[
                "Grand Theft Auto VI/steam_api64.dll",
                "The Witcher 3 - Remastered/bin/x64_dx12/witcher3.exe",
                "The Witcher 3 - Remastered/bin/x64_dx12/steam_api64.dll",
                "The Witcher 3 - Remastered/bin/x64/witcher3.exe",
                "Phantom Blade Zero/PBZ.exe",
                "Phantom Blade Zero/Engine/ignored.exe",
                "Phantom Blade Zero/platform/steam/PBZ.exe",
                "Phantom Blade Zero/platform/steam/steam_api64.dll",
                "Phantom Blade Zero/PBZ/Binaries/Win64/PBZ-Win64-Shipping.exe",
                "Phantom Blade Zero/Setup.exe",
            ],
        );
        let mut pe = b"MZ\0\0\0\0\x09\0\x01\0".to_vec();
        pe.extend("ProductName\0".encode_utf16().flat_map(u16::to_le_bytes));
        pe.extend([0, 0]);
        pe.extend("Json.NET\0".encode_utf16().flat_map(u16::to_le_bytes));
        fs::write(games.join("Grand Theft Auto VI/Game.exe"), pe).unwrap();
        let found = scan([games]);
        assert_eq!(
            found.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(),
            [
                "Grand Theft Auto VI",
                "Phantom Blade Zero",
                "The Witcher 3 - Remastered"
            ]
        );
        let pbz = &found[1];
        assert_eq!(pbz.executables.len(), 3);
        assert_eq!(pbz.executables[0], pbz.root.join("PBZ.exe"));
        assert!(pbz
            .executables
            .contains(&pbz.root.join("platform/steam/PBZ.exe")));
        assert_eq!(found[2].executables.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn platform_and_shipping_without_engine() {
        let f = Fixture::new();
        files(
            &f.0,
            &[
                "Neon Moon/platform/steam/NM.exe",
                "Neon Moon/platform/steam/steam_api64.dll",
                "Neon Moon/NM/Binaries/Win64/NM-Win64-Shipping.exe",
                "Neon Moon/Tools/Update.exe",
            ],
        );
        let games = scan([f.0.clone()]);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Neon Moon");
        assert_eq!(games[0].executables.len(), 2);
        assert!(games[0].executables[0].ends_with("NM-Win64-Shipping.exe"));
    }
    #[cfg(unix)]
    #[test]
    fn two_pbz_entries_without_installers_or_tools() {
        let f = Fixture::new();
        let root = f.0.join("Phantom Blade Zero");
        files(
            &root,
            &[
                "Engine/Binaries/Win64/EpicWebHelper.exe",
                "platform/steam/PBZ.exe",
                "platform/steam/steam_api64.dll",
                "ProjectPBZ/Binaries/Win64/8za_v2.exe",
                "ProjectPBZ/Binaries/Win64/CheckEnv.exe",
                "ProjectPBZ/Binaries/Win64/crashpad_handler.exe",
                "steam/PBZ.exe",
                "unins000.exe",
                "_Redist/dxwebsetup.exe",
                "_Redist/QuickSFV.EXE",
            ],
        );
        let games = scan([f.0.clone()]);
        assert_eq!(games.len(), 1);
        assert_eq!(
            games[0].executables,
            [
                root.join("steam/PBZ.exe"),
                root.join("platform/steam/PBZ.exe")
            ]
        );
    }
    #[test]
    fn metadata_and_numeric_id_from_nested_executable() {
        let f = Fixture::new();
        let dir = f.0.join("Bundle/bin");
        fs::create_dir_all(&dir).unwrap();
        let mut pe = b"MZ\0\0\0\0\x06\0\x01\0".to_vec();
        pe.extend("ProductName\0".encode_utf16().flat_map(u16::to_le_bytes));
        pe.extend([0, 0]);
        pe.extend("Ocean\0".encode_utf16().flat_map(u16::to_le_bytes));
        fs::write(dir.join("main.exe"), pe).unwrap();
        fs::write(dir.join("steam_appid.txt"), b"2345").unwrap();
        let games = scan([f.0.clone()]);
        assert_eq!(games[0].title, "Ocean");
        assert_eq!(games[0].app_id, Some(2345));
    }
    #[cfg(unix)]
    #[test]
    fn native_elf_and_symlink_loop() {
        let f = Fixture::new();
        let games = f.0.join("Games");
        files(
            &games,
            &[
                "Moon/libsteam_api.so",
                "Shell/libsteam_api.so",
                "Shell/runner",
            ],
        );
        fs::write(games.join("Moon/moon"), b"\x7fELF").unwrap();
        std::os::unix::fs::symlink(&games, games.join("loop")).unwrap();
        let found = scan([games]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Moon");
    }
}
