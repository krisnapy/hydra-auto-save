//! Launch scanned targets by ID. A manual override stays within the same installation.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};

#[derive(Serialize)]
pub struct Options {
    id: String,
    choices: Vec<Choice>,
    needs_runner: bool,
    unavailable: Vec<String>,
}

#[derive(Serialize)]
struct Choice {
    key: String,
    executable: String,
    path: String,
    bytes: u64,
    runner: String,
    prefix: Option<PathBuf>,
    runtime: bool,
}

#[derive(Clone, Debug)]
enum Runner {
    Steam(u32),
    Native,
    Wine(PathBuf),
    Umu(PathBuf, Option<PathBuf>),
    Proton(PathBuf, PathBuf),
}

impl Runner {
    fn prefix(&self, base: &Path) -> Option<PathBuf> {
        Some(base.join(match self {
            Self::Wine(_) => "wine",
            Self::Umu(..) => "umu",
            Self::Proton(..) => "pfx",
            _ => return None,
        }))
    }
    fn winetricks_supported(&self) -> bool {
        match self {
            Self::Wine(_) | Self::Umu(_, None) => true,
            Self::Umu(_, Some(tool)) => tool.join("protonfixes/winetricks").is_file(),
            _ => false,
        }
    }
    fn umu_command(path: &Path, tool: Option<&Path>, prefix: &Path) -> Command {
        let mut c = Command::new(path);
        c.env("GAMEID", "umu-default").env("WINEPREFIX", prefix);
        if let Some(tool) = tool {
            c.env("PROTONPATH", tool);
        } else {
            c.env_remove("PROTONPATH");
        }
        c
    }
}

#[derive(Clone)]
struct Target {
    id: String,
    file: PathBuf,
    root: PathBuf,
    runner: Runner,
    data: PathBuf,
}

type Targets = BTreeMap<String, Target>;
static TARGETS: Mutex<Targets> = Mutex::new(BTreeMap::new());
#[derive(Clone, Serialize)]
pub struct Session {
    running: bool,
    message: String,
}
type Sessions = BTreeMap<String, Session>;
static SESSIONS: Mutex<Sessions> = Mutex::new(BTreeMap::new());

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn system(name: &str) -> Option<PathBuf> {
    ["/usr/bin", "/usr/local/bin", "/bin"]
        .into_iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|p| executable(p))
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub struct Catalog {
    data: PathBuf,
    runners: Vec<(String, Runner)>,
    targets: Targets,
}

impl Catalog {
    pub fn new(data: &Path, roots: &BTreeSet<PathBuf>, libraries: &BTreeSet<PathBuf>) -> Self {
        let umu = system("umu-run");
        let mut runners = Vec::new();
        if let Some(path) = &umu {
            runners.push((
                "UMU · Proton otomatis".into(),
                Runner::Umu(path.clone(), None),
            ));
        }
        let mut tools = BTreeSet::new();
        for dir in roots
            .iter()
            .map(|r| r.join("compatibilitytools.d"))
            .chain(libraries.iter().map(|r| r.join("steamapps/common")))
            .chain([
                data.join("umu"),
                PathBuf::from("/usr/share/steam/compatibilitytools.d"),
            ])
        {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if entry
                    .file_name()
                    .to_string_lossy()
                    .to_lowercase()
                    .contains("proton")
                    && executable(&path.join("proton"))
                {
                    if let Ok(real) = path.canonicalize() {
                        tools.insert(real);
                    }
                }
            }
        }
        for tool in tools.into_iter().rev() {
            let name = tool.file_name().unwrap_or_default().to_string_lossy();
            if let Some(path) = &umu {
                runners.push((
                    format!("UMU · {name}"),
                    Runner::Umu(path.clone(), Some(tool)),
                ));
            } else if let Some(root) = roots.first() {
                runners.push((
                    name.into_owned(),
                    Runner::Proton(tool.join("proton"), root.clone()),
                ));
            }
        }
        if let Some(path) = system("wine") {
            runners.push(("Wine".into(), Runner::Wine(path)));
        }
        Self {
            data: data.join("aether-launcher"),
            runners,
            targets: Targets::new(),
        }
    }

    pub fn prefix_base(&self, options: &Options) -> PathBuf {
        self.data.join("prefixes").join(&options.id)
    }

    pub fn publish(self) {
        *TARGETS.lock().unwrap() = self.targets;
    }

    pub fn steam(&mut self, app: u32) -> Options {
        let id = format!("steam-{app}");
        self.targets.insert(
            id.clone(),
            Target {
                id: id.clone(),
                file: PathBuf::new(),
                root: PathBuf::new(),
                runner: Runner::Steam(app),
                data: self.data.clone(),
            },
        );
        Options {
            id: id.clone(),
            needs_runner: false,
            unavailable: Vec::new(),
            choices: vec![Choice {
                key: id,
                executable: String::new(),
                path: String::new(),
                bytes: 0,
                runner: "Steam".into(),
                prefix: None,
                runtime: false,
            }],
        }
    }

    pub fn local(&mut self, root: &Path, files: Vec<PathBuf>) -> Options {
        let mut id = digest(root.as_os_str().as_encoded_bytes());
        // Preserve a single existing prefix from alpha.6 when normalizing DX folders.
        let prefixes = self.data.join("prefixes");
        if !prefixes.join(&id).exists() {
            let old: BTreeSet<_> = files
                .iter()
                .filter_map(|f| f.parent())
                .filter(|p| p.starts_with(root) && *p != root)
                .map(|p| digest(p.as_os_str().as_encoded_bytes()))
                .filter(|key| prefixes.join(key).is_dir())
                .collect();
            if old.len() == 1 {
                id = old.into_iter().next().unwrap();
            }
        }
        let mut choices = Vec::new();
        let mut unavailable = Vec::new();
        for file in files {
            if !file.is_absolute()
                || file.canonicalize().as_ref().ok() != Some(&file)
                || !file.starts_with(root)
            {
                continue;
            }
            let native = [("Linux native".to_string(), Runner::Native)];
            let runners = if file
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                self.runners.as_slice()
            } else {
                &native
            };
            if runners.is_empty() {
                unavailable.push(file.to_string_lossy().into_owned());
            }
            let bytes = file.metadata().map_or(0, |m| m.len());
            for (label, runner) in runners {
                let key = digest(format!("{id}:{file:?}:{runner:?}").as_bytes());
                self.targets.insert(
                    key.clone(),
                    Target {
                        id: id.clone(),
                        file: file.clone(),
                        root: root.to_owned(),
                        runner: runner.clone(),
                        data: self.data.clone(),
                    },
                );
                choices.push(Choice {
                    key,
                    executable: file
                        .strip_prefix(root)
                        .unwrap_or(&file)
                        .to_string_lossy()
                        .into_owned(),
                    path: file.to_string_lossy().into_owned(),
                    bytes,
                    runner: label.clone(),
                    prefix: runner.prefix(&prefixes.join(&id)),
                    runtime: runner.winetricks_supported(),
                });
            }
        }
        Options {
            id,
            choices,
            needs_runner: !unavailable.is_empty(),
            unavailable,
        }
    }
}

impl Target {
    fn set_manual(&mut self, input: &str) -> Result<(), String> {
        use std::io::Read;
        use std::path::Component;
        if self.root.as_os_str().is_empty() || matches!(self.runner, Runner::Steam(_)) {
            return Err("Game Steam memakai launcher Steam.".into());
        }
        let path = self.root.join(input.trim());
        if path.components().any(|c| matches!(c, Component::ParentDir))
            || !path.starts_with(&self.root)
            || path.canonicalize().as_ref().ok() != Some(&path)
            || !path.is_file()
        {
            return Err(
                "Pilih file yang ada di dalam folder game. Symlink dan .. tidak diizinkan.".into(),
            );
        }
        let name = path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        if crate::standalone::helper(&name) {
            return Err("Pilih executable game. File ini terdeteksi sebagai alat bantu.".into());
        }
        let mut magic = [0; 4];
        fs::File::open(&path)
            .and_then(|mut f| f.read_exact(&mut magic))
            .map_err(|_| "File game tidak dapat dibaca.")?;
        match self.runner {
            Runner::Native if &magic == b"\x7fELF" => {}
            Runner::Native => return Err("Runner Linux memerlukan executable ELF.".into()),
            _ if name.ends_with(".exe") && &magic[..2] == b"MZ" => {}
            _ => return Err("Pilih executable Windows (.exe) untuk runner ini.".into()),
        }
        self.file = path;
        Ok(())
    }

    fn command(&self) -> Result<Command, String> {
        let file = &self.file;
        if let Runner::Steam(app) = self.runner {
            let mut cmd = Command::new(system("xdg-open").ok_or("Pasang xdg-utils dan Steam.")?);
            cmd.arg(format!("steam://rungameid/{app}"));
            return Ok(cmd);
        }
        if !file.is_file() || file.canonicalize().as_ref().ok() != Some(file) {
            return Err("File game berubah atau partisi belum terpasang. Periksa ulang.".into());
        }
        let base = self.data.join("prefixes").join(&self.id);
        let prefix = self.runner.prefix(&base);
        if let Some(prefix) = &prefix {
            fs::create_dir_all(prefix).map_err(|e| format!("Gagal membuat prefix game. {e}"))?;
        }
        let mut cmd = match &self.runner {
            Runner::Steam(_) => unreachable!(),
            Runner::Native => {
                if !executable(file) {
                    return Err("File game belum memiliki izin eksekusi (+x).".into());
                }
                Command::new(file)
            }
            Runner::Wine(wine) => {
                let mut c = Command::new(wine);
                c.env("WINEPREFIX", prefix.unwrap()).arg(file);
                c
            }
            Runner::Umu(umu, tool) => {
                let mut c = Runner::umu_command(umu, tool.as_deref(), &prefix.unwrap());
                c.arg(file);
                c
            }
            Runner::Proton(proton, steam) => {
                let mut c = Command::new(proton);
                c.env("STEAM_COMPAT_DATA_PATH", base)
                    .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", steam)
                    .arg("run")
                    .arg(file);
                c
            }
        };
        cmd.current_dir(file.parent().unwrap());
        Ok(cmd)
    }

    fn start(&self) -> Result<Session, String> {
        self.spawn(self.command()?, false)
    }

    fn runtime_command(&self) -> Result<Command, String> {
        if !self.runner.winetricks_supported() {
            return Err("Gunakan Wine, UMU-Proton atau GE-Proton untuk Winetricks.".into());
        }
        let base = self.data.join("prefixes").join(&self.id);
        let prefix = self.runner.prefix(&base).ok_or("Prefix tidak tersedia.")?;
        let mut cmd = match &self.runner {
            Runner::Umu(umu, tool) => {
                let mut c = Runner::umu_command(umu, tool.as_deref(), &prefix);
                c.arg("winetricks");
                c
            }
            Runner::Wine(wine) => {
                let mut c = Command::new(
                    system("winetricks")
                        .ok_or("Pasang paket winetricks di Linux terlebih dahulu.")?,
                );
                c.env("WINE", wine).env("WINEPREFIX", &prefix);
                c
            }
            _ => return Err("Runner tidak didukung.".into()),
        };
        fs::create_dir_all(&prefix).map_err(|e| e.to_string())?;
        cmd.current_dir(&base).arg("vcrun2022");
        Ok(cmd)
    }

    fn spawn(&self, mut cmd: Command, installing: bool) -> Result<Session, String> {
        let logs = self.data.join("logs");
        fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
        let log = logs.join(format!(
            "{}{}.log",
            self.id,
            if installing { "-vcrun2022" } else { "" }
        ));
        let mut sessions = SESSIONS.lock().unwrap();
        if sessions.get(&self.id).is_some_and(|s| s.running) {
            return Err("Game atau pemasangan komponen masih berjalan.".into());
        }
        let output = fs::File::create(&log).map_err(|e| e.to_string())?;
        // AppImage libraries must not shadow the host's graphics stack.
        if std::env::var_os("APPIMAGE").is_some() {
            for name in [
                "LD_LIBRARY_PATH",
                "LD_PRELOAD",
                "GTK_PATH",
                "GIO_MODULE_DIR",
                "GDK_PIXBUF_MODULE_FILE",
                "APPDIR",
                "APPIMAGE",
            ] {
                cmd.env_remove(name);
            }
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(output)
            .spawn()
            .map_err(|e| format!("Gagal menjalankan game. Periksa izin partisi dan runner. {e}"))?;
        let steam = matches!(self.runner, Runner::Steam(_));
        let state = Session {
            running: true,
            message: if installing {
                "Memasang Microsoft Visual C++ di prefix game…"
            } else if steam {
                "Menghubungi Steam…"
            } else {
                "Proses peluncuran aktif"
            }
            .into(),
        };
        let id = self.id.clone();
        sessions.insert(id.clone(), state.clone());
        std::thread::spawn(move || {
            let message = match child.wait() {
                Ok(status) if status.success() && installing => {
                    "Winetricks selesai. Coba jalankan game kembali.".into()
                }
                Ok(status) if status.success() && steam => "Permintaan dikirim ke Steam.".into(),
                Ok(status) if status.success() => {
                    "Proses game selesai. Pilih Periksa ulang untuk mencari save baru.".into()
                }
                Ok(status) => format!("Proses gagal ({status}). Lihat {}", log.display()),
                Err(e) => e.to_string(),
            };
            SESSIONS.lock().unwrap().insert(
                id,
                Session {
                    running: false,
                    message,
                },
            );
        });
        Ok(state)
    }
}

#[tauri::command]
pub async fn play(key: String, manual_path: Option<String>) -> Result<Session, String> {
    let mut target = TARGETS
        .lock()
        .unwrap()
        .get(&key)
        .cloned()
        .ok_or("Periksa ulang pustaka game.")?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(path) = manual_path {
            target.set_manual(&path)?;
        }
        target.start()
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_vcredist(key: String) -> Result<Session, String> {
    let target = TARGETS
        .lock()
        .unwrap()
        .get(&key)
        .cloned()
        .ok_or("Periksa ulang pustaka game.")?;
    tauri::async_runtime::spawn_blocking(move || target.spawn(target.runtime_command()?, true))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn sessions() -> Sessions {
    SESSIONS.lock().unwrap().clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::symlink, thread, time::Duration};

    #[test]
    fn standalone_launch_keeps_cwd_and_arguments_and_reaps_child() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let dir = root.join("Phantom Blade Zero/platform/steam");
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("PBZ.exe");
        fs::write(&exe, b"fixture").unwrap();
        fs::write(dir.join("setup.exe"), b"fixture").unwrap();
        fs::write(dir.join("steam_api64.dll"), b"fixture").unwrap();
        let game = crate::standalone::scan([root.clone()]).pop().unwrap();
        assert_eq!(game.executables, vec![exe.clone()]);
        let fake = root.join("wine");
        fs::write(&fake,b"#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$1\" \"$WINEPREFIX\" > called\nsleep 0.2\nexit 7\n").unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        let mut catalog = Catalog {
            data: root.clone(),
            runners: vec![("Wine".into(), Runner::Wine(fake))],
            targets: Targets::new(),
        };
        let view = catalog.local(&game.root, game.executables);
        let target = &catalog.targets[&view.choices[0].key];
        assert!(target.start().unwrap().running);
        assert!(target.start().is_err());
        for _ in 0..200 {
            if !sessions()[&view.id].running {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(sessions()[&view.id].message.contains("7"));
        let prefix = root.join("prefixes").join(&view.id).join("wine");
        assert_eq!(
            fs::read_to_string(dir.join("called")).unwrap(),
            format!(
                "{}\n{}\n{}\n",
                dir.display(),
                exe.display(),
                prefix.display()
            )
        );
        fs::remove_file(&exe).unwrap();
        symlink("/bin/sh", exe).unwrap();
        assert!(target.command().is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn steam_dispatch_uses_registered_id_only() {
        let mut catalog = Catalog::new(Path::new("/tmp"), &BTreeSet::new(), &BTreeSet::new());
        let view = catalog.steam(292030);
        let cmd = catalog.targets[&view.choices[0].key].command().unwrap();
        assert_eq!(cmd.get_args().next().unwrap(), "steam://rungameid/292030");
    }

    #[test]
    fn relative_choices_keep_exact_paths_and_existing_prefix() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().canonicalize().unwrap();
        let root = data.join("The Witcher 3 - Remastered");
        let dx12 = root.join("bin/x64_dx12");
        let legacy = digest(dx12.as_os_str().as_encoded_bytes());
        fs::create_dir_all(data.join("prefixes").join(&legacy)).unwrap();
        let files = [dx12, root.join("bin/x64")].map(|dir| {
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join("witcher3.exe");
            fs::write(&path, b"fixture").unwrap();
            path
        });
        let mut catalog = Catalog {
            data,
            runners: vec![],
            targets: Targets::new(),
        };
        let unavailable = catalog.local(&root, files.to_vec());
        assert!(unavailable.needs_runner);
        assert_eq!(unavailable.unavailable.len(), 2);
        catalog
            .runners
            .push(("Wine".into(), Runner::Wine("/usr/bin/wine".into())));
        let options = catalog.local(&root, files.to_vec());
        assert_eq!(options.id, legacy);
        assert_ne!(options.choices[0].executable, options.choices[1].executable);
        for (choice, file) in options.choices.iter().zip(files) {
            assert_eq!(Path::new(&choice.path), file);
            assert_eq!(catalog.targets[&choice.key].file, file);
        }
    }

    #[test]
    fn winetricks_is_bound_to_selected_game_runner() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("PBZ.exe");
        fs::write(&file, b"fixture").unwrap();
        let mut target = Target {
            id: "example".into(),
            file,
            root: root.clone(),
            data: root.clone(),
            runner: Runner::Umu("/usr/bin/umu-run".into(), None),
        };
        let game = target.command().unwrap();
        let setup = target.runtime_command().unwrap();
        assert_eq!(setup.get_program(), game.get_program());
        assert_eq!(
            setup.get_envs().collect::<Vec<_>>(),
            game.get_envs().collect::<Vec<_>>()
        );
        assert_eq!(
            setup
                .get_args()
                .map(|v| v.to_str().unwrap())
                .collect::<Vec<_>>(),
            ["winetricks", "vcrun2022"]
        );
        assert!(setup
            .get_envs()
            .any(|(k, v)| k == "WINEPREFIX"
                && v == Some(root.join("prefixes/example/umu").as_os_str())));
        for runner in [
            Runner::Native,
            Runner::Steam(123),
            Runner::Proton("proton".into(), root.clone()),
        ] {
            target.runner = runner;
            assert!(target.runtime_command().is_err());
        }
    }
    #[test]
    fn manual_selection_is_scoped_and_sets_cwd() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().canonicalize().unwrap();
        let root = data.join("Phantom Blade Zero");
        fs::create_dir_all(root.join("steam")).unwrap();
        let mut target = Target {
            id: "pbz".into(),
            file: root.join("platform/steam/PBZ.exe"),
            root: root.clone(),
            runner: Runner::Wine("/usr/bin/wine".into()),
            data: data.clone(),
        };
        let manual = root.join("steam/PBZ.exe");
        fs::write(&manual, b"MZ00").unwrap();
        fs::write(data.join("other.exe"), b"MZ00").unwrap();
        fs::write(root.join("unins000.exe"), b"MZ00").unwrap();
        fs::write(root.join("broken.exe"), b"text").unwrap();
        symlink(&manual, root.join("alias.exe")).unwrap();
        for path in [
            "alias.exe",
            "broken.exe",
            "unins000.exe",
            "missing.exe",
            "../other.exe",
            data.join("other.exe").to_str().unwrap(),
        ] {
            assert!(target.set_manual(path).is_err());
        }
        target.set_manual("steam/PBZ.exe").unwrap();
        target.set_manual(manual.to_str().unwrap()).unwrap();
        let cmd = target.command().unwrap();
        assert_eq!(cmd.get_current_dir(), manual.parent());
        assert_eq!(cmd.get_args().next(), Some(manual.as_os_str()));
    }
    #[test]
    fn native_permissions_and_proton_arguments() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().canonicalize().unwrap();
        let file = data.join("Game with spaces.x86_64");
        fs::write(&file, b"#!/bin/sh\nexit 0\n").unwrap();
        let mut target = Target {
            root: data.clone(),
            id: "test".into(),
            file: file.clone(),
            runner: Runner::Native,
            data: data.clone(),
        };
        assert!(target.command().is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(target.command().unwrap().status().unwrap().success());
        target.runner = Runner::Proton("/usr/bin/proton".into(), data.clone());
        let cmd = target.command().unwrap();
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            vec![std::ffi::OsStr::new("run"), file.as_os_str()]
        );
        target.runner = Runner::Umu("/usr/bin/umu-run".into(), Some(data.clone()));
        let cmd = target.command().unwrap();
        assert!(cmd
            .get_envs()
            .any(|(k, v)| k == "PROTONPATH" && v == Some(data.as_os_str())));
    }
}
