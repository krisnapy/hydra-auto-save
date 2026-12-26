use crate::standalone::{self, Game};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[derive(Default, Serialize, Deserialize)]
pub struct Library {
    pub folders: BTreeSet<PathBuf>,
    files: BTreeMap<PathBuf, String>,
    pub hidden: BTreeMap<String, String>,
}
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn executable(path: &Path) -> Result<PathBuf> {
    let file = path.canonicalize().map_err(err)?;
    let meta = file.metadata().map_err(err)?;
    let name = file
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if !meta.is_file() || standalone::helper(&name) || file.parent() == Some(Path::new("/")) {
        return Err("Pilih file utama game.".into());
    }
    let mut magic = [0; 4];
    fs::File::open(&file)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map_err(err)?;
    if (name.ends_with(".exe") && &magic[..2] == b"MZ")
        || (&magic == b"\x7fELF" && meta.permissions().mode() & 0o111 != 0)
    {
        Ok(file)
    } else {
        Err("Pilih .exe Windows atau executable ELF Linux dengan izin eksekusi.".into())
    }
}
fn config(data: &Path) -> PathBuf {
    data.join("aether-launcher/library.json")
}
impl Library {
    pub fn read(data: &Path) -> Result<Self> {
        match fs::read(config(data)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(err),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(err(e)),
        }
    }
    fn change(&mut self, data: &Path, action: &str, path: &str, title: &str) -> Result<()> {
        let p = Path::new(path.trim());
        match action {
            "folder" | "add" if !p.is_absolute() => return Err("Masukkan jalur lengkap.".into()),
            "folder" => {
                let root = p.canonicalize().map_err(err)?;
                if !root.is_dir() || root.parent().is_none() {
                    return Err("Pilih folder pustaka.".into());
                }
                self.folders.insert(root);
            }
            "add" => {
                let file = executable(p)?;
                let name = title.trim();
                if name.is_empty() || name.len() > 200 {
                    return Err("Masukkan judul game.".into());
                }
                self.hidden.remove(&crate::launch::digest(
                    file.parent().unwrap().as_os_str().as_encoded_bytes(),
                ));
                self.files.insert(file, name.to_owned());
            }
            "forget" => {
                self.files.remove(p);
                self.folders.remove(p);
            }
            "hide" => {
                if crate::launch::active(path) {
                    return Err("Tutup game terlebih dahulu.".into());
                }
                self.hidden.insert(path.into(), title.into());
            }
            "show" => {
                self.hidden.remove(path);
            }
            _ => return Err("Aksi tidak dikenal.".into()),
        }
        let file = config(data);
        let dir = file.parent().unwrap();
        fs::create_dir_all(dir).map_err(err)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        tmp.write_all(&serde_json::to_vec(self).map_err(err)?)
            .map_err(err)?;
        tmp.persist(file).map_err(err)?;
        Ok(())
    }
    pub fn merge(&self, games: &mut Vec<Game>) {
        for (file, title) in &self.files {
            if executable(file).as_ref().ok() != Some(file) {
                continue;
            }
            let dir = file.parent().unwrap();
            if let Some(g) = games
                .iter_mut()
                .find(|g| g.executables.contains(file) || g.root == dir)
            {
                g.executables.retain(|f| f != file);
                g.executables.insert(0, file.clone());
                g.title = title.clone();
            } else {
                games.push(Game {
                    title: title.clone(),
                    root: dir.to_owned(),
                    bin: dir.to_owned(),
                    executables: vec![file.clone()],
                    app_id: None,
                })
            }
        }
    }
}
#[tauri::command]
pub async fn library(
    action: String,
    path: Option<String>,
    title: Option<String>,
) -> Result<Library> {
    tauri::async_runtime::spawn_blocking(move || {
        if action == "browse" || action == "browseFolder" {
            let selected = crate::backups::pick(
                action == "browseFolder",
                if action == "browse" {
                    "Pilih executable game"
                } else {
                    "Pilih folder pustaka"
                },
            )?;
            let mut reply = Library::default();
            if let Some(p) = selected {
                reply.folders.insert(p);
            }
            return Ok(reply);
        }
        static LOCK: Mutex<()> = Mutex::new(());
        let _guard = LOCK.lock().map_err(err)?;
        let home = std::env::home_dir().ok_or("Home tidak tersedia.")?;
        let data = crate::linux::xdg("XDG_DATA_HOME", &home.join(".local/share"));
        let mut state = Library::read(&data)?;
        if action != "list" {
            state.change(
                &data,
                &action,
                &path.unwrap_or_default(),
                &title.unwrap_or_default(),
            )?
        }
        Ok(state)
    })
    .await
    .map_err(err)?
}
#[test]
fn persistent_library() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let path = root.join("Unknown.exe");
    let p = path.to_str().unwrap();
    let mut lib = Library::default();
    fs::write(p, b"nope").unwrap();
    assert!(lib.change(&root, "add", p, "Test").is_err());
    fs::write(p, b"MZ00").unwrap();
    lib.change(&root, "add", p, "Test").unwrap();
    lib.change(&root, "folder", root.to_str().unwrap(), "")
        .unwrap();
    let mut games = vec![];
    let mut lib = Library::read(&root).unwrap();
    lib.merge(&mut games);
    lib.merge(&mut games);
    assert_eq!(games.len(), 1);
    assert!(lib.folders.contains(&root));
    lib.change(&root, "hide", "steam-1", "A").unwrap();
    assert_eq!(Library::read(&root).unwrap().hidden["steam-1"], "A");
    lib.change(&root, "show", "steam-1", "").unwrap();
    lib.change(&root, "forget", p, "").unwrap();
    assert!(Library::read(&root).unwrap().files.is_empty());
    assert!(path.exists());
    assert!(lib.hidden.is_empty());
}
