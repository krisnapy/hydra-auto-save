use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub struct SaveLocation {
    pub profile: Option<String>,
    pub directory: PathBuf,
}

pub fn witcher_locations(documents: &Path) -> io::Result<Vec<SaveLocation>> {
    let directory = documents.join("The Witcher 3").join("gamesaves");
    match fs::metadata(&directory) {
        Ok(metadata) if metadata.is_dir() => Ok(vec![SaveLocation {
            profile: None,
            directory,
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("aether-{}-{stamp}", std::process::id()));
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
                directory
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
