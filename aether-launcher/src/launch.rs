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
    #[serde(skip)]
    pub(crate) steam_root: Option<PathBuf>,
    pub(crate) save_checks: Vec<PathBuf>,
    mangohud: bool,
    hud_modes: [&'static str; 2],
    pub(crate) id: String,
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

// MangoHud uses fractional low percentiles. 0.01 gives the FPS threshold
// exceeded by 99% of frames, not the fastest percentile.
const HUD_MODES: [&str; 2] = [
    "fps,fps_metrics=0.01,frametime,cpu_stats,gpu_stats",
    "fps,fps_metrics=0.01,frametime,frame_timing,cpu_stats,cpu_temp,gpu_stats,gpu_temp,vram,ram",
];
#[derive(Clone)]
struct Hud {
    wrapper: PathBuf,
    config: String,
}
impl Hud {
    fn selected(mode: u8, position: &str) -> Result<Option<Self>, String> {
        if mode == 0 {
            return Ok(None);
        }
        let metrics = HUD_MODES
            .get(usize::from(mode) - 1)
            .ok_or("Mode overlay tidak valid.")?;
        if !matches!(
            position,
            "top-left" | "top-right" | "bottom-left" | "bottom-right"
        ) {
            return Err("Posisi overlay tidak valid.".into());
        }
        let wrapper = system("mangohud")
            .ok_or("Pasang mangohud terlebih dahulu atau nonaktifkan overlay.")?;
        Ok(Some(Self {
            wrapper,
            config: format!("{metrics},position={position}"),
        }))
    }
    fn apply(&self, cmd: Command, runner: &Runner) -> Command {
        // Avoid injecting host OpenGL libraries into the Proton container.
        let mut game = if matches!(runner, Runner::Native | Runner::Wine(_)) {
            let mut wrapped = Command::new(&self.wrapper);
            wrapped.arg(cmd.get_program()).args(cmd.get_args());
            for (key, value) in cmd.get_envs() {
                if let Some(v) = value {
                    wrapped.env(key, v);
                } else {
                    wrapped.env_remove(key);
                }
            }
            wrapped
        } else {
            cmd
        };
        game.env("MANGOHUD", "1")
            .env("MANGOHUD_CONFIG", &self.config);
        game
    }
}

#[derive(Clone)]
struct Target {
    hud: Option<Hud>,
    id: String,
    file: PathBuf,
    root: PathBuf,
    runner: Runner,
    data: PathBuf,
}

type Targets = BTreeMap<String, Target>;
static TARGETS: Mutex<Targets> = Mutex::new(BTreeMap::new());

pub(crate) fn achievement_prefixes(id: &str) -> BTreeSet<PathBuf> {
    TARGETS
        .lock()
        .unwrap()
        .values()
        .filter(|target| target.id == id)
        .filter_map(|target| target.runner.prefix(&target.data.join("prefixes").join(id)))
        .collect()
}

pub(crate) fn achievement_search_roots(id: &str) -> Vec<PathBuf> {
    let targets = TARGETS.lock().unwrap();
    let Some(target) = targets.values().find(|target| target.id == id) else {
        return Vec::new();
    };
    let base = target.data.join("prefixes").join(id);
    let mut roots = vec![target.file.parent().unwrap_or(&target.root).to_path_buf()];
    if roots[0] != target.root {
        roots.push(target.root.clone());
    }
    roots.extend(["umu", "pfx", "wine"].map(|name| base.join(name).join("drive_c/users")));
    roots
}

#[derive(Clone, Serialize)]
pub struct Session {
    running: bool,
    message: String,
}
type Sessions = BTreeMap<String, Session>;
static SESSIONS: Mutex<Sessions> = Mutex::new(BTreeMap::new());

pub fn active(id: &str) -> bool {
    if SESSIONS.lock().unwrap().get(id).is_some_and(|s| s.running) {
        return true;
    }
    let root = TARGETS
        .lock()
        .unwrap()
        .values()
        .find(|t| t.id == id)
        .map(|t| t.root.clone());
    root.is_some_and(|root| game_process(&root))
}

// Steam's xdg-open exits before the actual game. Inspect executable and Wine cwd,
// without reading command-line arguments or process environments.
fn matches_game(process: &Path, root: &Path) -> bool {
    let Ok(exe) = fs::read_link(process.join("exe")) else {
        return false;
    };
    exe.starts_with(root)
        || (exe
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("wine"))
            && fs::read_link(process.join("cwd")).is_ok_and(|p| p.starts_with(root)))
}
fn find_process(root: &Path) -> Option<PathBuf> {
    if !root.is_absolute() || root.parent().is_none() {
        return None;
    }
    fs::read_dir("/proc")
        .ok()?
        .flatten()
        .find(|e| {
            e.file_name().to_string_lossy().parse::<u32>().is_ok() && matches_game(&e.path(), root)
        })
        .map(|e| e.path())
}
fn game_process(root: &Path) -> bool {
    find_process(root).is_some()
}
fn wait_for_game(root: &Path, steam: bool, started: impl FnOnce()) -> bool {
    use std::{thread::sleep, time::Duration};
    let mut pid = find_process(root);
    if steam {
        for _ in 0..45 {
            if pid.is_some() {
                break;
            }
            sleep(Duration::from_secs(1));
            pid = find_process(root);
        }
    }
    let Some(mut process) = pid else { return false };
    started();
    let mut misses = 0;
    while misses < 3 {
        sleep(Duration::from_secs(2));
        // Only look up the known process while it lives. Rescan on launcher handoff.
        if matches_game(&process, root) {
            misses = 0
        } else if let Some(next) = find_process(root) {
            process = next;
            misses = 0
        } else {
            misses += 1
        }
    }
    true
}
pub fn playing() -> bool {
    SESSIONS.lock().unwrap().values().any(|s| s.running)
}

#[derive(Clone, Copy, Default)]
struct Policy {
    prevent: bool,
    tray: bool,
}
impl Policy {
    #[cfg(target_os = "linux")]
    fn enter(self, id: &str) -> Option<crate::desktop::Gaming> {
        let (guard, message) = crate::desktop::Gaming::begin(self.prevent, self.tray);
        if let Some(s) = SESSIONS.lock().unwrap().get_mut(id) {
            s.message = message
        }
        guard
    }
    #[cfg(not(target_os = "linux"))]
    fn enter(self, _id: &str) -> Option<()> {
        None
    }
}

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

pub(crate) fn digest(bytes: &[u8]) -> String {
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

    pub fn steam(&mut self, app: u32, root: PathBuf) -> Options {
        let id = format!("steam-{app}");
        self.targets.insert(
            id.clone(),
            Target {
                hud: None,
                id: id.clone(),
                file: PathBuf::new(),
                root: root.clone(),
                runner: Runner::Steam(app),
                data: self.data.clone(),
            },
        );
        Options {
            steam_root: Some(root),
            save_checks: vec![],
            hud_modes: HUD_MODES,
            mangohud: system("mangohud").is_some(),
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
                        hud: None,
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
            steam_root: None,
            save_checks: vec![],
            hud_modes: HUD_MODES,
            mangohud: system("mangohud").is_some(),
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
        if let Some(hud) = &self.hud {
            cmd = hud.apply(cmd, &self.runner)
        }
        cmd.current_dir(file.parent().unwrap());
        Ok(cmd)
    }

    #[cfg(test)]
    fn start(&self) -> Result<Session, String> {
        self.spawn(self.command()?, None, false)
    }

    fn runtime_command(&self, verbs: &[String]) -> Result<Command, String> {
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
        cmd.current_dir(&base).args(verbs);
        Ok(cmd)
    }

    fn process(cmd: &mut Command, output: fs::File) -> Result<std::process::Child, String> {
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
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(output)
            .spawn()
            .map_err(|e| format!("Gagal memulai proses. {e}"))
    }

    fn spawn(
        &self,
        cmd: Command,
        components: Option<String>,
        resume: bool,
    ) -> Result<Session, String> {
        self.spawn_with_policy(cmd, components, resume, Policy::default())
    }
    fn spawn_with_policy(
        &self,
        mut cmd: Command,
        components: Option<String>,
        resume: bool,
        policy: Policy,
    ) -> Result<Session, String> {
        let installing = components.is_some();
        let logs = self.data.join("logs");
        fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
        let log = logs.join(format!(
            "{}{}.log",
            self.id,
            if installing { "-runtime" } else { "" }
        ));
        let _guard = crate::backups::IO
            .try_lock()
            .map_err(|_| "Tunggu operasi save selesai.")?;
        if installing && game_process(&self.root) {
            return Err("Tutup game sebelum memasang komponen.".into());
        }
        let mut sessions = SESSIONS.lock().unwrap();
        if sessions.get(&self.id).is_some_and(|s| s.running) {
            return Err("Game atau pemasangan komponen masih berjalan.".into());
        }
        let output = fs::File::create(&log).map_err(|e| e.to_string())?;
        let mut child = Self::process(&mut cmd, output)?;
        let steam = matches!(self.runner, Runner::Steam(_));
        let started = (!installing && !steam).then(std::time::Instant::now);
        let state = Session {
            running: true,
            message: if let Some(names) = components {
                format!("Memasang {names} di prefix game…")
            } else if steam {
                "Menghubungi Steam…".into()
            } else {
                "Proses peluncuran aktif".into()
            },
        };
        let target = self.clone();
        let id = self.id.clone();
        sessions.insert(id.clone(), state.clone());
        std::thread::spawn(move || {
            let mut started = started;
            let mut gaming = if !installing && !steam {
                policy.enter(&id)
            } else {
                None
            };
            let mut installing = installing;
            let mut result = child.wait().map_err(|e| e.to_string());
            if resume && result.as_ref().is_ok_and(|s| s.success()) {
                installing = false;
                SESSIONS.lock().unwrap().get_mut(&id).unwrap().message =
                    "Komponen siap. Menjalankan game…".into();
                result = (|| {
                    let mut cmd = target.command()?;
                    let output = fs::OpenOptions::new()
                        .append(true)
                        .open(&log)
                        .map_err(|e| e.to_string())?;
                    let mut resumed = Self::process(&mut cmd, output)?;
                    started = Some(std::time::Instant::now());
                    gaming = policy.enter(&id);
                    resumed.wait().map_err(|e| e.to_string())
                })();
            }
            let mut confirmed = !steam;
            if !installing
                && !matches!(target.runner, Runner::Native)
                && result.as_ref().is_ok_and(|s| s.success())
            {
                let observed = wait_for_game(&target.root, steam, || {
                    if steam {
                        started = Some(std::time::Instant::now());
                        gaming = policy.enter(&id)
                    }
                });
                confirmed |= observed;
            }
            drop(gaming);
            #[cfg(not(test))]
            let playtime_error = started
                .filter(|_| result.is_ok() && !installing && confirmed)
                .and_then(|start| crate::playtime::record(&id, start).err());
            let mut message=match result{
                Ok(status) if status.success()&&installing=>"Winetricks selesai. Coba jalankan game kembali.".into(),
                Ok(status) if status.success()&&!confirmed=>"Proses Steam tidak terkonfirmasi. Periksa pengaturan daya dan backup secara manual.".into(),
                Ok(status) if status.success()=>crate::backups::after_exit(&id).unwrap_or_else(|e|format!("Backup otomatis gagal. {e}")),
                Ok(status) => format!("Proses gagal ({status}). Lihat {}", log.display()),
                Err(e) => e.to_string(),
            };
            #[cfg(not(test))]
            if let Some(error) = playtime_error {
                message.push_str(&format!(" Waktu main gagal disimpan. {error}"));
            }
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
pub async fn runtime_hint(key: String, manual_path: Option<String>) -> Result<bool, String> {
    let mut target = TARGETS
        .lock()
        .unwrap()
        .get(&key)
        .cloned()
        .ok_or("Periksa ulang pustaka.")?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(path) = manual_path {
            target.set_manual(&path)?
        }
        let Some(prefix) = target
            .runner
            .prefix(&target.data.join("prefixes").join(&target.id))
        else {
            return Ok(false);
        };
        Ok(target.runner.winetricks_supported()
            && crate::dependencies::suggest_vc(&target.root, &target.file, &prefix))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn play(
    prevent_idle: Option<bool>,
    tray_on_play: Option<bool>,
    key: String,
    manual_path: Option<String>,
    auto_runtime: Option<bool>,
    approve_vc: Option<bool>,
    overlay: Option<u8>,
    position: Option<String>,
) -> Result<Session, String> {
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
        if !matches!(target.runner, Runner::Steam(_)) {
            target.hud = Hud::selected(
                overlay.unwrap_or_default(),
                position.as_deref().unwrap_or("top-left"),
            )?;
        }
        let policy = Policy {
            prevent: prevent_idle.unwrap_or(true),
            tray: tray_on_play.unwrap_or(true),
        };
        if auto_runtime.unwrap_or(true) && target.runner.winetricks_supported() {
            let prefix = target
                .runner
                .prefix(&target.data.join("prefixes").join(&target.id))
                .unwrap();
            let mut verbs = crate::dependencies::plan(&target.file, &prefix);
            if approve_vc == Some(true) && !verbs.iter().any(|v| v == "vcrun2022") {
                verbs.push("vcrun2022".into())
            }
            if !verbs.is_empty() {
                return target.spawn_with_policy(
                    target.runtime_command(&verbs)?,
                    Some(verbs.join(", ")),
                    true,
                    policy,
                );
            }
        }
        target.spawn_with_policy(target.command()?, None, false, policy)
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
    tauri::async_runtime::spawn_blocking(move || {
        target.spawn(
            target.runtime_command(&["vcrun2022".into()])?,
            Some("vcrun2022".into()),
            false,
        )
    })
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
        let _serial = super::PROCESS_TEST.lock().unwrap();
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
        let view = catalog.steam(292030, PathBuf::new());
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
            hud: None,
            id: "example".into(),
            file,
            root: root.clone(),
            data: root.clone(),
            runner: Runner::Umu("/usr/bin/umu-run".into(), None),
        };
        let game = target.command().unwrap();
        let setup = target.runtime_command(&["vcrun2022".into()]).unwrap();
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
            assert!(target.runtime_command(&["vcrun2022".into()]).is_err());
        }
    }
    #[test]
    fn manual_selection_is_scoped_and_sets_cwd() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().canonicalize().unwrap();
        let root = data.join("Phantom Blade Zero");
        fs::create_dir_all(root.join("steam")).unwrap();
        let mut target = Target {
            hud: None,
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
            hud: None,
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

#[cfg(test)]
static PROCESS_TEST: Mutex<()> = Mutex::new(());
#[cfg(test)]
#[test]
fn successful_runtime_resumes_game_and_failed_runtime_stops() {
    let _serial = PROCESS_TEST.lock().unwrap();
    use std::{thread, time::Duration};
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let runner = root.join("umu-run");
    let file = root.join("PBZ.exe");
    fs::write(&file, "fixture").unwrap();
    for success in [true, false] {
        fs::write(&runner,format!("#!/bin/sh\nif [ \"$1\" = winetricks ]; then echo \"$2\" > \"$WINEPREFIX/installed\"; exit {}; fi\necho started > \"$WINEPREFIX/started\"\n",if success {0}else{1})).unwrap();
        fs::set_permissions(&runner, fs::Permissions::from_mode(0o755)).unwrap();
        let id = format!("fixture-{success}");
        let target = Target {
            hud: None,
            id: id.clone(),
            root: root.join("game"),
            file: file.clone(),
            data: root.clone(),
            runner: Runner::Umu(runner.clone(), None),
        };
        let cmd = target.runtime_command(&["vcrun2022".into()]).unwrap();
        target.spawn(cmd, Some("vcrun2022".into()), true).unwrap();
        for _ in 0..250 {
            if !sessions()[&id].running {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!sessions()[&id].running);
        let prefix = root.join("prefixes").join(&id).join("umu");
        assert_eq!(
            fs::read_to_string(prefix.join("installed")).unwrap(),
            "vcrun2022\n"
        );
        assert_eq!(prefix.join("started").exists(), success);
    }
}

#[cfg(test)]
#[test]
fn overlay_wraps_game_only_and_preserves_runner_context() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let file = root.join("PBZ.exe");
    fs::write(&file, "fixture").unwrap();
    let mut target = Target {
        id: "hud".into(),
        file: file.clone(),
        data: root.clone(),
        root: root.clone(),
        runner: Runner::Umu("/usr/bin/umu-run".into(), None),
        hud: Some(Hud {
            wrapper: "/usr/bin/mangohud".into(),
            config: HUD_MODES[1].into(),
        }),
    };
    let game = target.command().unwrap();
    assert_eq!(game.get_program(), "/usr/bin/umu-run");
    assert!(game.get_envs().any(|(k, v)| k == "MANGOHUD_CONFIG"
        && v.unwrap().to_string_lossy().contains("fps_metrics=0.01")));
    let install = target.runtime_command(&["vcrun2022".into()]).unwrap();
    assert!(!install.get_envs().any(|(k, _)| k == "MANGOHUD"));
    target.runner = Runner::Wine("/usr/bin/wine".into());
    let game = target.command().unwrap();
    assert_eq!(game.get_program(), "/usr/bin/mangohud");
    assert_eq!(game.get_args().next().unwrap(), "/usr/bin/wine");
    assert_eq!(game.get_current_dir(), Some(root.as_path()));
    assert!(game.get_envs().any(|(k, _)| k == "WINEPREFIX"));
    assert!(Hud::selected(1, "top-left,other").is_err());
    assert!(Hud::selected(0, "").unwrap().is_none());
}
