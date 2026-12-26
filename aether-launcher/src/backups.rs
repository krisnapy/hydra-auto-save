use crate::{
    archive,
    onedrive::{self, Drive},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone)]
pub struct Game {
    key: String,
    roots: Vec<PathBuf>,
}
pub fn register(title: &str, app: Option<u32>, roots: Vec<PathBuf>) -> Game {
    let key = app.map(|n| format!("steam-{n}")).unwrap_or_else(|| {
        format!(
            "local-{}",
            crate::launch::digest(title.trim().to_lowercase().as_bytes())
        )
    });
    Game { key, roots }
}
pub static GAMES: Mutex<BTreeMap<String, Game>> = Mutex::new(BTreeMap::new());
pub static IO: Mutex<()> = Mutex::new(());
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    folder: Option<PathBuf>,
    account: String,
    auto: BTreeMap<String, PathBuf>,
    pending: BTreeMap<String, String>,
}
fn config() -> Result<PathBuf> {
    let home = std::env::home_dir().ok_or("Direktori pengguna tidak tersedia.")?;
    Ok(crate::linux::xdg("XDG_CONFIG_HOME", &home.join(".config"))
        .join("aether-launcher/backups.json"))
}
impl Settings {
    fn read() -> Result<Self> {
        match fs::read(config()?) {
            Ok(b) => serde_json::from_slice(&b).map_err(err),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(err(e)),
        }
    }
    fn save(&self) -> Result<()> {
        let path = config()?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir).map_err(err)?;
        let mut f = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        f.write_all(&serde_json::to_vec(self).map_err(err)?)
            .map_err(err)?;
        f.persist(path).map_err(err)?;
        Ok(())
    }
    fn dir(&self, key: &str) -> Result<PathBuf> {
        if !key.starts_with("steam-") && !key.starts_with("local-")
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("Identitas game tidak valid.".into());
        }
        let root = self
            .folder
            .as_ref()
            .ok_or("Pilih folder backup lokal di pengaturan save.")?;
        if root.canonicalize().as_ref().ok() != Some(root) {
            return Err("Folder backup berubah atau belum terpasang.".into());
        }
        let mut dir = root.clone();
        for component in ["AetherBackups", key] {
            dir.push(component);
            if !dir.exists() {
                fs::create_dir(&dir).map_err(err)?
            }
            if dir.canonicalize().map_err(err)? != dir || !dir.is_dir() {
                return Err("Folder backup tidak aman.".into());
            }
        }
        Ok(dir)
    }
    fn backup(&mut self, game: &Game, root: &Path) -> Result<String> {
        let key = &game.key;
        let dir = self.dir(key)?;
        let name = archive::snapshot(root, &dir, key, false).map_err(err)?;
        if self.account.is_empty() {
            return Ok("Backup lokal tersimpan.".into());
        }
        self.pending
            .insert(format!("{key}/{name}"), self.account.clone());
        if let Err(e) = self.save() {
            return Ok(format!("Backup lokal tersimpan. Antrean gagal. {e}"));
        }
        match self.upload(key, &name) {
            Ok(()) => Ok("Backup lokal dan OneDrive tersimpan.".into()),
            Err(e) => {
                retry_pending();
                Ok(format!("Backup lokal tersimpan. Unggahan tertunda. {e}"))
            }
        }
    }
    fn upload(&mut self, key: &str, name: &str) -> Result<()> {
        let id = format!("{key}/{name}");
        if self.pending.get(&id).is_some_and(|a| a != &self.account) {
            return Err("Antrean milik akun OneDrive lain.".into());
        }
        Drive::connect(&self.account)?.upload(&self.dir(key)?, key, name)?;
        self.pending.remove(&id);
        self.save()
    }
}
// At most one retry worker. No timer or login prompt when there is no queue.
pub fn retry_pending() {
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        time::Duration,
    };
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(|| {
        let mut wait = 10;
        loop {
            let guard = IO.lock().unwrap();
            let Ok(cfg) = Settings::read() else { break };
            if cfg.account.is_empty() || !cfg.pending.values().any(|v| v == &cfg.account) {
                break;
            }
            drop(guard);
            std::thread::sleep(Duration::from_secs(wait));
            if crate::launch::playing() {
                wait = 60;
                continue;
            }
            let mut failed = false;
            for (entry, owner) in &cfg.pending {
                if owner != &cfg.account {
                    continue;
                }
                let Some((key, name)) = entry.split_once('/') else {
                    continue;
                };
                if !archive::valid(name) {
                    continue;
                }
                let Ok(dir) = cfg.dir(key) else {
                    failed = true;
                    continue;
                };
                if !dir.join(name).is_file() {
                    failed = true;
                    continue;
                }
                {
                    let _lock = IO.lock().unwrap();
                    let Ok(current) = Settings::read() else { break };
                    if current.account != cfg.account
                        || current.folder != cfg.folder
                        || current.pending.get(entry) != Some(owner)
                    {
                        continue;
                    }
                }
                if Drive::connect(owner)
                    .and_then(|drive| drive.upload(&dir, key, name))
                    .is_err()
                {
                    failed = true;
                    break;
                }
                let _lock = IO.lock().unwrap();
                if let Ok(mut current) = Settings::read() {
                    if current.folder == cfg.folder && current.pending.get(entry) == Some(owner) {
                        current.pending.remove(entry);
                        if current.save().is_err() {
                            failed = true;
                        }
                    }
                }
            }
            wait = if failed { (wait * 2).min(300) } else { 10 };
        }
        STARTED.store(false, Ordering::Release);
    });
}

pub fn pick(folder: bool, title: &str) -> Result<Option<PathBuf>> {
    let mut cmd = if Path::new("/usr/bin/kdialog").is_file() {
        let mut c = Command::new("/usr/bin/kdialog");
        c.args([
            if folder {
                "--getexistingdirectory"
            } else {
                "--getopenfilename"
            },
            ".",
            "--title",
            title,
        ]);
        c
    } else {
        let mut c = Command::new("/usr/bin/zenity");
        c.arg("--file-selection").arg(format!("--title={title}"));
        if folder {
            c.arg("--directory");
        }
        c
    };
    let output = cmd
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LD_PRELOAD")
        .env_remove("GTK_PATH")
        .output()
        .map_err(|_| "Pasang zenity atau kdialog untuk memilih folder.")?;
    if !output.status.success() {
        return Ok(None);
    }
    let p = PathBuf::from(
        String::from_utf8(output.stdout)
            .map_err(err)?
            .trim_end_matches('\n'),
    );
    if !p.is_absolute() || (if folder { !p.is_dir() } else { !p.is_file() }) {
        return Err("Pilih folder yang tersedia.".into());
    }
    Ok(Some(p.canonicalize().map_err(err)?))
}
pub fn after_exit(id: &str) -> Result<String> {
    let _guard = IO.lock().unwrap();
    let mut cfg = Settings::read()?;
    let Some(root) = cfg.auto.get(id).cloned() else {
        return Ok("Game selesai. Periksa ulang untuk mencari save baru.".into());
    };
    let game = game(id)?;
    if !game.roots.contains(&root) {
        return Err("Lokasi save berubah. Pilih ulang untuk backup otomatis.".into());
    }
    if game.key != id && crate::launch::active(&game.key) {
        return Err("Steam masih menjalankan game ini.".into());
    }
    cfg.backup(&game, &root)
}
fn game(id: &str) -> Result<Game> {
    GAMES
        .lock()
        .unwrap()
        .get(id)
        .cloned()
        .ok_or_else(|| "Periksa ulang pustaka game.".into())
}
fn run(action: &str, id: &str, path: &str, name: &str) -> Result<Value> {
    let _guard = IO
        .try_lock()
        .map_err(|_| "Operasi save sedang berjalan. Coba lagi.")?;
    let mut cfg = Settings::read()?;
    match action {
        "connect" | "cancel" | "disconnect" | "open" | "poll" => {
            let reply = onedrive::login(action)?;
            if action == "disconnect" {
                cfg.account.clear();
                cfg.save()?
            }
            if let Some(account) = reply["account"].as_str() {
                cfg.account = account.into();
                cfg.save()?;
                retry_pending()
            }
            return Ok(reply);
        }
        "choose" => {
            if let Some(folder) = pick(true, "Pilih folder backup Aether")? {
                if cfg.folder.as_ref() != Some(&folder) {
                    cfg.auto.clear();
                    cfg.pending.clear();
                    cfg.folder = Some(folder);
                    cfg.save()?;
                }
            }
        }
        "drivePath" => return Ok(json!(Drive::connect(&cfg.account)?.location)),
        "settings" => {}
        _ => {
            let g = game(id)?;
            let key = &g.key;
            if action == "cloud" {
                return Ok(json!(Drive::connect(&cfg.account)?.list(key)?));
            }
            let dir = cfg.dir(key)?;
            match action {
                "history" => {
                    let mut names = vec![];
                    for item in fs::read_dir(dir).map_err(err)? {
                        let e = item.map_err(err)?;
                        let n = e.file_name().to_string_lossy().into_owned();
                        if e.file_type().map_err(err)?.is_file() && archive::valid(&n) {
                            names.push(n)
                        }
                    }
                    names.sort_by_key(|n| std::cmp::Reverse(n.trim_start_matches('s').to_owned()));
                    let pending: Vec<_> = names
                        .iter()
                        .filter(|n| cfg.pending.get(&format!("{key}/{n}")) == Some(&cfg.account))
                        .collect();
                    return Ok(
                        json!({"cloudPrefix":format!("Aether-{key}-"),"names":names,"auto":cfg.auto.get(id),"pending":pending}),
                    );
                }
                "download" => {
                    Drive::connect(&cfg.account)?.download(&dir, key, name)?;
                    return Ok(json!("Versi diunduh ke riwayat lokal."));
                }
                "upload" => {
                    cfg.upload(key, name)?;
                    return Ok(json!("Backup terunggah."));
                }
                "off" => {
                    cfg.auto.remove(id);
                    cfg.save()?;
                    return Ok(json!("Backup otomatis nonaktif."));
                }
                _ => {}
            }
            let root = Path::new(path);
            if !g.roots.iter().any(|p| p == root)
                || !root.is_absolute()
                || root.canonicalize().as_deref().ok() != Some(root)
            {
                return Err("Pilih lokasi save aktif yang terdeteksi.".into());
            }
            if root.starts_with(&dir) || dir.starts_with(root) {
                return Err("Pisahkan folder backup dan save.".into());
            }
            if crate::launch::active(id) {
                return Err("Tutup game terlebih dahulu.".into());
            }
            return match action {
                "auto" => {
                    cfg.auto.insert(id.into(), root.to_owned());
                    cfg.save()?;
                    Ok(json!("Backup otomatis aktif untuk lokasi ini."))
                }
                "backup" => Ok(json!(cfg.backup(&g, root)?)),
                "restore" => {
                    archive::restore(root, &dir, key, name).map_err(err)?;
                    Ok(json!("Save dipulihkan. Salinan pengaman tersimpan lokal."))
                }
                _ => Err("Aksi save tidak tersedia.".into()),
            };
        }
    }
    Ok(
        json!({"folder":cfg.folder,"connected":!cfg.account.is_empty(),"pending":cfg.pending.values().filter(|a|**a==cfg.account).count()}),
    )
}
#[tauri::command]
pub async fn saves(
    action: String,
    id: Option<String>,
    path: Option<String>,
    name: Option<String>,
) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        run(
            &action,
            id.as_deref().unwrap_or(""),
            path.as_deref().unwrap_or(""),
            name.as_deref().unwrap_or(""),
        )
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_backup_and_restore_79_files_in_one_profile() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let root = base.join("The Witcher 3/gamesaves");
        fs::create_dir_all(&root).unwrap();
        for i in 0..79 {
            fs::write(root.join(format!("{i}.sav")), i.to_string()).unwrap()
        }
        let g = register("Test", Some(292030), vec![root.clone()]);
        let mut cfg = Settings {
            folder: Some(base),
            ..Default::default()
        };
        cfg.backup(&g, &root).unwrap();
        let dir = cfg.dir(&g.key).unwrap();
        let name = fs::read_dir(&dir)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .file_name()
            .into_string()
            .unwrap();
        assert!(cfg.pending.is_empty());
        fs::write(root.join("4.sav"), "later").unwrap();
        fs::remove_file(root.join("5.sav")).unwrap();
        archive::restore(&root, &dir, &g.key, &name).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 79);
        assert_eq!(fs::read(root.join("4.sav")).unwrap(), b"4");
        assert!(cfg.dir("../bad").is_err());
    }
    #[test]
    fn blocks_symlink_and_cross_account_upload() {
        let t = tempfile::tempdir().unwrap();
        let base = t.path().canonicalize().unwrap();
        std::os::unix::fs::symlink(&base, base.join("AetherBackups")).unwrap();
        let mut cfg = Settings {
            folder: Some(base),
            account: "new".into(),
            ..Default::default()
        };
        assert!(cfg.dir("steam-1").is_err());
        cfg.pending.insert("steam-1/file".into(), "old".into());
        assert!(cfg
            .upload("steam-1", "file")
            .unwrap_err()
            .contains("akun OneDrive lain"));
    }
}
