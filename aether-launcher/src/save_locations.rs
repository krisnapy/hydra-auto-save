use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub enum Source {
    GameRule,
    SteamCloud,
    Candidate,
}

#[derive(Default)]
pub struct Folders {
    pub documents: Option<PathBuf>,
    pub roaming: Option<PathBuf>,
    pub local: Option<PathBuf>,
    pub local_low: Option<PathBuf>,
    pub saved_games: Option<PathBuf>,
    pub program_data: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SaveLocation {
    pub profile: Option<String>,
    pub directory: PathBuf,
    pub source: Source,
}

pub fn witcher_locations(documents: &Path) -> io::Result<Vec<SaveLocation>> {
    let directory = documents.join("The Witcher 3").join("gamesaves");
    match fs::metadata(&directory) {
        Ok(metadata) if metadata.is_dir() => Ok(vec![SaveLocation {
            profile: None,
            directory,
            source: Source::GameRule,
        }]),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Lokasi gamesaves bukan folder.",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

pub fn elden_ring_locations(roaming: &Path) -> io::Result<Vec<SaveLocation>> {
    let candidates = match fs::read_dir(roaming.join("EldenRing")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };

    let mut locations = Vec::new();
    for candidate in candidates {
        let candidate = candidate?;
        let name = candidate.file_name();
        let Some(profile) = name.to_str() else {
            continue;
        };
        // SteamID64 names distinguish game-created account folders from auxiliary data.
        if profile.len() == 17
            && profile.starts_with("7656119")
            && profile.bytes().all(|digit| digit.is_ascii_digit())
            && candidate.file_type()?.is_dir()
            && is_regular_save(&candidate.path().join("ER0000.sl2"))?
        {
            locations.push(SaveLocation {
                profile: Some(profile.to_owned()),
                directory: candidate.path(),
                source: Source::GameRule,
            });
        }
    }
    locations.sort_by(|a, b| a.profile.cmp(&b.profile));
    Ok(locations)
}

fn is_regular_save(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_file() && metadata.len() > 0),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn relative_path(value: &str) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for component in value.split(['/', '\\']) {
        if component.is_empty()
            || component.ends_with(['.', ' '])
            || component
                .chars()
                .any(|c| c.is_control() || "<>:\"|?*".contains(c))
        {
            return None;
        }
        path.push(component);
    }
    Some(path)
}

pub fn inside(root: &Path, path: &Path) -> bool {
    match (root.canonicalize(), path.canonicalize()) {
        (Ok(root), Ok(path)) => path.starts_with(root),
        _ => false,
    }
}

pub fn candidate_locations(title: &str, install: &Path, folders: &Folders) -> Vec<SaveLocation> {
    let mut locations = BTreeMap::new();
    let display_name = title.replace(['™', '®'], "");
    let names = [
        Some(display_name.trim()),
        install.file_name().and_then(|name| name.to_str()),
    ];
    let names = names
        .into_iter()
        .flatten()
        .filter_map(|name| relative_path(name).filter(|path| path.components().count() == 1))
        .collect::<BTreeSet<_>>();
    for root in [
        &folders.documents,
        &folders.roaming,
        &folders.local,
        &folders.local_low,
        &folders.saved_games,
    ]
    .into_iter()
    .flatten()
    {
        for name in &names {
            inspect_candidate(root, &root.join(name), true, &mut locations);
            if Some(root) == folders.documents.as_ref() {
                inspect_candidate(
                    root,
                    &root.join("My Games").join(name),
                    true,
                    &mut locations,
                );
            }
        }
    }
    // Unity often uses LocalLow/<publisher>/<game>. List only one level of
    // publishers and check for an exact game folder under each.
    if let Some(root) = &folders.local_low {
        if let Ok(publishers) = fs::read_dir(root) {
            for publisher in publishers.flatten() {
                if publisher.file_type().is_ok_and(|kind| kind.is_dir()) {
                    for name in &names {
                        inspect_candidate(root, &publisher.path().join(name), true, &mut locations);
                    }
                }
            }
        }
    }
    inspect_candidate(install, install, false, &mut locations);
    locations
        .into_values()
        .map(|directory| SaveLocation {
            profile: None,
            directory,
            source: Source::Candidate,
        })
        .collect()
}

fn inspect_candidate(
    root: &Path,
    game_directory: &Path,
    scan_root: bool,
    locations: &mut BTreeMap<PathBuf, PathBuf>,
) {
    let mut directories = vec!["save", "saves", "gamesaves", "SaveGames", "Saved/SaveGames"];
    if scan_root {
        directories.push("");
    }
    for subdirectory in directories {
        let directory = game_directory.join(subdirectory);
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        if inside(root, &directory)
            && entries.flatten().any(|file| {
                file.path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "sav" | "save" | "savegame" | "sl2" | "ess" | "fos"
                        )
                    })
                    && is_regular_save(&file.path()).unwrap_or(false)
            })
        {
            // Canonicalization also deduplicates differently cased Windows folder names.
            if let Ok(canonical) = directory.canonicalize() {
                locations.entry(canonical).or_insert(directory);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    pub(crate) struct Fixture(pub PathBuf);

    impl Fixture {
        pub(crate) fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("aether-{}-{stamp}-{sequence}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn discovers_candidate_from_title_and_save_pattern_without_game_rule() {
        let fixture = Fixture::new();
        let install = fixture.0.join("Installed/SpaceQuest9");
        let local = fixture.0.join("Local");
        let saves = local.join("SpaceQuest9/Saved/SaveGames");
        let unrelated = local.join("Other Game/Saved/SaveGames");
        fs::create_dir_all(&saves).unwrap();
        fs::create_dir_all(&unrelated).unwrap();
        fs::create_dir_all(&install).unwrap();
        fs::write(unrelated.join("slot.sav"), b"unrelated").unwrap();
        fs::write(saves.join("config.ini"), b"config only").unwrap();
        let folders = Folders {
            local: Some(local),
            ..Folders::default()
        };
        assert!(candidate_locations("Space Quest 9", &install, &folders).is_empty());
        fs::write(saves.join("slot.sav"), b"save").unwrap();
        let found = candidate_locations("Space Quest 9", &install, &folders);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].directory, saves);
        assert_eq!(found[0].source, Source::Candidate);
    }

    #[test]
    fn redirected_documents_with_79_saves_yields_one_destination() {
        let fixture = Fixture::new();
        let documents = fixture.0.join("OneDrive").join("Dokumen");
        assert!(witcher_locations(&documents).unwrap().is_empty());
        let directory = documents.join("The Witcher 3").join("gamesaves");
        fs::create_dir_all(&directory).unwrap();
        for file in 1..=79 {
            fs::write(directory.join(format!("AutoSave_{file}.sav")), b"fixture").unwrap();
        }
        assert_eq!(
            witcher_locations(&documents).unwrap(),
            vec![SaveLocation {
                profile: None,
                directory,
                source: Source::GameRule
            }]
        );
    }

    #[test]
    fn elden_ring_distinguishes_fresh_install_one_and_multiple_profiles() {
        let fixture = Fixture::new();
        let root = fixture.0.join("EldenRing");
        assert!(elden_ring_locations(&fixture.0).unwrap().is_empty());
        let first = root.join("76561197960271872");
        let second = root.join("76561197960271873");
        let unrelated = root.join("Other");
        for path in [&first, &second, &unrelated] {
            fs::create_dir_all(path).unwrap();
        }
        fs::write(unrelated.join("ER0000.sl2"), b"unrelated").unwrap();
        fs::write(second.join("ER0000.sl2"), b"").unwrap();
        assert!(elden_ring_locations(&fixture.0).unwrap().is_empty());
        fs::write(first.join("ER0000.sl2"), b"fixture").unwrap();
        assert_eq!(elden_ring_locations(&fixture.0).unwrap().len(), 1);
        fs::write(second.join("ER0000.sl2"), b"fixture").unwrap();
        let profiles = elden_ring_locations(&fixture.0).unwrap();
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].profile.as_deref(), Some("76561197960271872"));
        assert_eq!(profiles[1].profile.as_deref(), Some("76561197960271873"));
    }
}
