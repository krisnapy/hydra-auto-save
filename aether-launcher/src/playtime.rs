use std::{collections::BTreeMap, fs, path::PathBuf, sync::Mutex, time::Instant};

static LOCK: Mutex<()> = Mutex::new(());

#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct Playtime {
    seconds: u64,
    sessions: u64,
}

fn path() -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    Some(
        crate::linux::xdg("XDG_DATA_HOME", &home.join(".local/share"))
            .join("aether-launcher/playtime.json"),
    )
}

fn read(path: &std::path::Path) -> BTreeMap<String, Playtime> {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub fn playtimes() -> BTreeMap<String, Playtime> {
    let _guard = LOCK.lock().unwrap();
    path().map(|path| read(&path)).unwrap_or_default()
}

pub fn record(id: &str, started: Instant) -> Result<(), String> {
    let _guard = LOCK.lock().unwrap();
    let path = path().ok_or("Folder data pengguna tidak tersedia.")?;
    let mut records = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<BTreeMap<String, Playtime>>(&bytes)
            .map_err(|e| e.to_string())?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
        Err(error) => return Err(error.to_string()),
    };
    let entry = records.entry(id.into()).or_default();
    entry.seconds = entry.seconds.saturating_add(started.elapsed().as_secs());
    entry.sessions = entry.sessions.saturating_add(1);
    let temporary = path.with_extension("tmp");
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(
        &temporary,
        serde_json::to_vec(&records).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    fs::rename(temporary, path).map_err(|e| e.to_string())
}
