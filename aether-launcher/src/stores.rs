use serde::{de::DeserializeOwned, Deserialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

pub struct Installation {
    pub title: String,
    pub directory: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicManifest {
    app_name: String,
    display_name: String,
    install_location: PathBuf,
    launch_executable: String,
    #[serde(default)]
    main_game_app_name: String,
    #[serde(default, rename = "bIsIncompleteInstall")]
    incomplete_install: bool,
}

pub fn epic_installations(program_data: &Path) -> Vec<Installation> {
    let manifests = program_data.join("Epic/EpicGamesLauncher/Data/Manifests");
    let mut games = BTreeMap::new();
    for entry in std::fs::read_dir(manifests).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "item") {
            continue;
        }
        let Some(manifest) = read_manifest::<EpicManifest>(&path) else {
            continue;
        };
        let Some(executable) = crate::save_locations::relative_path(&manifest.launch_executable)
        else {
            continue;
        };
        let title = manifest.display_name.trim();
        if manifest.incomplete_install
            || manifest.app_name.is_empty()
            || title.is_empty()
            || (!manifest.main_game_app_name.is_empty()
                && manifest.main_game_app_name != manifest.app_name)
            || !manifest.install_location.is_absolute()
            || !manifest.install_location.join(executable).is_file()
        {
            continue;
        }
        games
            .entry(manifest.app_name)
            .or_insert_with(|| Installation {
                title: title.to_owned(),
                directory: manifest.install_location,
            });
    }
    games.into_values().collect()
}

fn read_manifest<T: DeserializeOwned>(path: &Path) -> Option<T> {
    const LIMIT: u64 = 2 * 1024 * 1024;
    let mut contents = String::new();
    File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_string(&mut contents)
        .ok()?;
    if contents.len() as u64 > LIMIT {
        return None;
    }
    serde_json::from_str(contents.trim_start_matches('\u{feff}')).ok()
}

#[cfg(any(windows, test))]
pub fn gog_installation(id: &str, title: String, directory: PathBuf) -> Option<Installation> {
    if title.is_empty() || !directory.is_absolute() {
        return None;
    }
    let info = read_manifest::<serde_json::Value>(&directory.join(format!("goggame-{id}.info")))?;
    if info
        .get("rootGameId")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|root| !root.is_empty() && root != id)
        || info
            .get("playTasks")
            .and_then(serde_json::Value::as_array)
            .is_none_or(Vec::is_empty)
    {
        return None;
    }
    Some(Installation { title, directory })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_locations::tests::Fixture;
    use std::fs;

    #[test]
    fn epic_excludes_dlc_pending_and_missing_installations() {
        let fixture = Fixture::new();
        let manifests = fixture.0.join("Epic/EpicGamesLauncher/Data/Manifests");
        let install = fixture.0.join("Games/Test Game");
        fs::create_dir_all(&manifests).unwrap();
        fs::create_dir_all(&install).unwrap();
        fs::write(install.join("Game.exe"), b"fixture").unwrap();
        for (id, main, pending, executable) in [
            ("test", "test", false, "Game.exe"),
            ("dlc", "test", false, "Game.exe"),
            ("pending", "", true, "Game.exe"),
            ("missing", "", false, "Missing.exe"),
        ] {
            let manifest = serde_json::json!({
                "AppName": id,
                "MainGameAppName": main,
                "DisplayName": "A Game",
                "InstallLocation": install,
                "LaunchExecutable": executable,
                "bIsIncompleteInstall": pending
            });
            fs::write(manifests.join(format!("{id}.item")), manifest.to_string()).unwrap();
        }
        let installed = epic_installations(&fixture.0);
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0].title, "A Game");
        assert_eq!(installed[0].directory, install);
    }

    #[test]
    fn gog_excludes_addons_and_stale_registry_entries() {
        let fixture = Fixture::new();
        fs::write(
            fixture.0.join("goggame-100.info"),
            r#"{"rootGameId":"100","playTasks":[{"type":"FileTask"}]}"#,
        )
        .unwrap();
        fs::write(
            fixture.0.join("goggame-200.info"),
            r#"{"rootGameId":"100","playTasks":[{"type":"FileTask"}]}"#,
        )
        .unwrap();
        assert!(gog_installation("100", "Game".into(), fixture.0.clone()).is_some());
        assert!(gog_installation("200", "DLC".into(), fixture.0.clone()).is_none());
        assert!(gog_installation("300", "Removed".into(), fixture.0.clone()).is_none());
    }
}
