use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::blocking::Client;
use ring::signature::{UnparsedPublicKey, ED25519};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, Manager};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "krisnapy/hydra-auto-save";
const LIMIT: u64 = 256 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone, Copy, PartialEq)]
enum Package {
    Windows,
    Image,
    Arch,
}
impl Package {
    fn current(app: &AppHandle) -> Result<Self> {
        let _ = app;
        #[cfg(windows)]
        return Ok(Self::Windows);
        #[cfg(target_os = "linux")]
        {
            if app.env().appimage.is_some() {
                return Ok(Self::Image);
            }
            if std::env::current_exe().map_err(err)? == Path::new("/usr/bin/aether-launcher") {
                return Ok(Self::Arch);
            }
        }
        #[cfg(not(windows))]
        Err("Pembaruan tersedia untuk NSIS, AppImage dan paket pacman.".into())
    }
    fn platform(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Image | Self::Arch => "linux",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Windows => "aether-setup.exe",
            Self::Image => "aether.AppImage",
            Self::Arch => "aether-launcher.pkg.tar.zst",
        }
    }
}

#[derive(serde::Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}
struct Release {
    version: String,
    hash: String,
    envelope: Envelope,
    package: Package,
}

fn verify(bytes: &[u8], channel: &str, package: Package, key: &[u8]) -> Result<Release> {
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(err)?;
    let sig = STANDARD.decode(&envelope.signature).map_err(err)?;
    UnparsedPublicKey::new(&ED25519, key)
        .verify(envelope.payload.as_bytes(), &sig)
        .map_err(|_| "Tanda tangan update tidak valid.")?;
    let fields: Vec<_> = envelope.payload.split(' ').collect();
    if channel == "stable" && envelope.payload == "stable empty" {
        return Ok(Release {
            version: "0.0.0".into(),
            hash: String::new(),
            envelope,
            package,
        });
    }
    if fields.len() != 5
        || fields[0] != channel
        || fields[2..]
            .iter()
            .any(|h| h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err("Manifest update tidak valid.".into());
    }
    let version = Version::parse(fields[1]).map_err(err)?;
    if !version.build.is_empty() || (channel == "stable" && !version.pre.is_empty()) {
        return Err("Versi tidak sesuai kanal.".into());
    }
    let hash = fields[match package {
        Package::Windows => 2,
        Package::Image => 3,
        Package::Arch => 4,
    }]
    .to_owned();
    if hash.bytes().all(|b| b == b'0') {
        return Err("Paket tidak tersedia untuk platform ini.".into());
    }
    Ok(Release {
        version: version.to_string(),
        hash,
        envelope,
        package,
    })
}

fn public_key() -> Result<Vec<u8>> {
    let der = STANDARD
        .decode(
            include_str!("../update-public.pem")
                .lines()
                .nth(1)
                .ok_or("Kunci tidak ada")?,
        )
        .map_err(err)?;
    der.get(12..)
        .filter(|k| k.len() == 32)
        .map(|k| k.to_vec())
        .ok_or("Kunci tidak valid".into())
}
fn valid(path: &Path, hash: &str) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut digest = Sha256::new();
    let mut file = file.take(LIMIT + 1);
    let mut buf = [0; 65536];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => digest.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    file.limit() > 0
        && digest
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
            == hash
}
fn fetch(client: &Client, url: &str, path: &Path, hash: &str) -> Result<()> {
    if valid(path, hash) {
        return Ok(());
    }
    let response = client
        .get(url)
        .send()
        .map_err(err)?
        .error_for_status()
        .map_err(err)?;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(err)?;
    let size = std::io::copy(&mut response.take(LIMIT + 1), &mut tmp).map_err(err)?;
    if size == 0 || size > LIMIT || !valid(tmp.path(), hash) {
        return Err("Checksum paket tidak cocok.".into());
    }
    tmp.persist(path).map_err(err)?;
    Ok(())
}

#[derive(Default)]
struct State {
    pending: Option<(Release, PathBuf)>,
}
static STATE: Mutex<State> = Mutex::new(State { pending: None });
#[derive(serde::Serialize)]
pub struct Check {
    available: Option<String>,
    server: String,
    checked_at: u64,
    cached: bool,
    fallback_failed: bool,
}

fn manifest(client: &Client, url: String, api: bool) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let accept = if api {
        "application/vnd.github.raw+json"
    } else {
        "application/json"
    };
    client
        .get(url)
        .header("Accept", accept)
        .header("Cache-Control", "no-cache")
        .header("User-Agent", concat!("Aether/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15))
        .send()
        .map_err(err)?
        .error_for_status()
        .map_err(err)?
        .take(16385)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() > 16384 {
        return Err("Manifest terlalu besar.".into());
    }
    Ok(bytes)
}

type Feed = Result<(Vec<u8>, Release)>;
fn choose_feed(raw: Feed, api: Feed, fallback_failed: &mut bool) -> Feed {
    Ok(match (raw, api) {
        (Ok(a), Ok(b)) => {
            if Version::parse(&a.1.version).map_err(err)?
                >= Version::parse(&b.1.version).map_err(err)?
            {
                a
            } else {
                b
            }
        }
        (Ok(a), Err(_)) => {
            *fallback_failed = true;
            a
        }
        (Err(_), Ok(b)) => b,
        (Err(a), Err(b)) => return Err(format!("{a}. API GitHub juga gagal. {b}")),
    })
}

fn check(app: AppHandle, channel: String, manual: bool) -> Result<Check> {
    if !matches!(channel.as_str(), "stable" | "alpha") {
        return Err("Kanal tidak valid".into());
    }
    let mut state = STATE.try_lock().map_err(|_| "Pembaruan sedang berjalan.")?;
    state.pending = None;
    let package = Package::current(&app)?;
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(err)?
        .join("updates")
        .join(package.platform())
        .join(&channel);
    fs::create_dir_all(&dir).map_err(err)?;
    let cache = dir.join("manifest.json");
    let client = Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(300))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(err)?;
    let recent = cache
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|d| d < Duration::from_secs(21600));
    let fresh = manual || !recent;
    let key = public_key()?;
    let validate = |data: Vec<u8>| {
        let release = verify(&data, &channel, package, &key)?;
        Ok::<_, String>((data, release))
    };
    let current = Version::parse(VERSION).map_err(err)?;
    let mut fallback_failed = false;
    let (data, release) = if fresh {
        let path = format!("updates/{}/{channel}.json", package.platform());
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(err)?
            .as_millis();
        let raw = manifest(
            &client,
            format!("https://raw.githubusercontent.com/{REPO}/v2/aether-launcher/{path}?t={now}"),
            false,
        )
        .and_then(validate);
        if raw.is_err()
            || (manual
                && raw
                    .as_ref()
                    .is_ok_and(|(_, r)| Version::parse(&r.version).is_ok_and(|v| v <= current)))
        {
            let api = manifest(
                &client,
                format!(
                    "https://api.github.com/repos/{REPO}/contents/{path}?ref=v2%2Faether-launcher"
                ),
                true,
            )
            .and_then(validate);
            choose_feed(raw, api, &mut fallback_failed)?
        } else {
            raw?
        }
    } else {
        validate(fs::read(&cache).map_err(err)?)?
    };
    let server = release.version.clone();
    let path = dir.join(package.name());
    let mut result = None;
    if Version::parse(&release.version).map_err(err)? > Version::parse(VERSION).map_err(err)? {
        let url = format!(
            "https://github.com/{REPO}/releases/download/aether-v{}/{}",
            release.version,
            package.name()
        );
        fetch(&client, &url, &path, &release.hash)?;
        result = Some(release.version.clone());
        state.pending = Some((release, path));
    }
    if fresh {
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        tmp.write_all(&data).map_err(err)?;
        tmp.persist(&cache).map_err(err)?;
    }
    Ok(Check {
        available: result,
        server,
        cached: !fresh,
        fallback_failed,
        checked_at: cache
            .metadata()
            .and_then(|m| m.modified())
            .map_err(err)?
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(err)?
            .as_secs(),
    })
}

#[tauri::command]
pub fn launcher_version() -> &'static str {
    VERSION
}

#[tauri::command]
pub async fn check_update(app: AppHandle, channel: String, manual: bool) -> Result<Check> {
    tauri::async_runtime::spawn_blocking(move || check(app, channel, manual))
        .await
        .map_err(err)?
}

#[cfg(unix)]
fn replace_image(image: &Path, source: &Path, hash: &str) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let image = image.canonicalize().map_err(err)?;
    let mut tmp =
        tempfile::NamedTempFile::new_in(image.parent().ok_or("Lokasi AppImage tidak valid")?)
            .map_err(err)?;
    std::io::copy(&mut fs::File::open(source).map_err(err)?, &mut tmp).map_err(err)?;
    if !valid(tmp.path(), hash) {
        return Err("AppImage tidak valid.".into());
    }
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))
        .map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    tmp.persist(image).map_err(err)?;
    Ok(())
}
fn install(app: AppHandle, version: String) -> Result<()> {
    #[cfg(target_os = "linux")]
    if crate::launch::playing() {
        return Err("Tutup game sebelum memperbarui Aether.".into());
    }
    let state = STATE.try_lock().map_err(|_| "Pembaruan sedang berjalan.")?;
    let (release, path) = state.pending.as_ref().ok_or("Periksa update kembali.")?;
    if release.version != version
        || release.package != Package::current(&app)?
        || !valid(path, &release.hash)
    {
        return Err("Paket berubah. Periksa update kembali.".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new(path)
            .args(["/P", "/R"])
            .spawn()
            .map_err(err)?;
        app.exit(0);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(image) = app.env().appimage.as_ref() {
            replace_image(Path::new(image), path, &release.hash)?;
        } else {
            use std::process::{Command, Stdio};
            let mut child = Command::new("/usr/bin/pkexec")
                .arg("/usr/lib/aether-launcher/install-update")
                .stdin(Stdio::piped())
                .spawn()
                .map_err(err)?;
            let write = (|| -> std::io::Result<()> {
                let mut pipe = child.stdin.take().unwrap();
                writeln!(
                    pipe,
                    "{}\n{}",
                    release.envelope.payload, release.envelope.signature
                )?;
                std::io::copy(&mut fs::File::open(path)?, &mut pipe)?;
                Ok(())
            })();
            if !child.wait().map_err(err)?.success() || write.is_err() {
                return Err("Pembaruan pacman dibatalkan atau gagal.".into());
            }
        }
        app.restart();
    }
    #[cfg(not(target_os = "linux"))]
    Ok(())
}
#[tauri::command]
pub async fn install_update(app: AppHandle, version: String) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || install(app, version))
        .await
        .map_err(err)?
}
#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    #[test]
    fn newer_verified_feed_wins() {
        let feed = |version: &str| {
            Ok((
                vec![],
                Release {
                    version: version.into(),
                    hash: String::new(),
                    package: Package::Arch,
                    envelope: Envelope {
                        payload: String::new(),
                        signature: String::new(),
                    },
                },
            ))
        };
        let mut failed = false;
        let a = "2.0.0-alpha.9";
        let b = "2.0.0-alpha.10";
        assert_eq!(
            choose_feed(feed(a), feed(b), &mut failed)
                .unwrap()
                .1
                .version,
            b
        );
        assert_eq!(
            choose_feed(feed(b), feed(a), &mut failed)
                .unwrap()
                .1
                .version,
            b
        );
        assert!(choose_feed(Err("raw".into()), feed(b), &mut failed).is_ok());
        assert!(!failed);
        assert!(choose_feed(feed(a), Err("api".into()), &mut failed).is_ok());
        assert!(failed);
        assert!(choose_feed(Err("raw".into()), Err("api".into()), &mut failed).is_err());
    }
    #[test]
    fn independent_platform_feeds() {
        assert_eq!(Package::Windows.platform(), "windows");
        assert_eq!(Package::Image.platform(), "linux");
        assert_eq!(Package::Arch.platform(), "linux");
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        for (windows, linux) in [("0", "1"), ("1", "0")] {
            let payload = format!(
                "alpha 2.0.0-alpha.7 {} {} {}",
                windows.repeat(64),
                linux.repeat(64),
                linux.repeat(64)
            );
            let signature = STANDARD.encode(key.sign(payload.as_bytes()).as_ref());
            let data = serde_json::json!({"payload":payload,"signature":signature}).to_string();
            for p in [Package::Windows, Package::Image, Package::Arch] {
                let allowed = if p == Package::Windows {
                    windows
                } else {
                    linux
                };
                assert_eq!(
                    verify(data.as_bytes(), "alpha", p, key.public_key().as_ref()).is_ok(),
                    allowed == "1"
                );
            }
        }
    }

    #[test]
    fn signed_manifest_binds_channel_and_all_packages() {
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let payload = format!(
            "alpha 2.0.0-alpha.10 {} {} {}",
            "1".repeat(64),
            "2".repeat(64),
            "3".repeat(64)
        );
        let signature = STANDARD.encode(key.sign(payload.as_bytes()).as_ref());
        let data = serde_json::json!({"payload":payload,"signature":signature}).to_string();
        let read = |s: &str, c, p| verify(s.as_bytes(), c, p, key.public_key().as_ref());
        for (p, d) in [
            (Package::Windows, "1"),
            (Package::Image, "2"),
            (Package::Arch, "3"),
        ] {
            assert_eq!(read(&data, "alpha", p).unwrap().hash, d.repeat(64));
        }
        assert!(read(&data, "stable", Package::Image).is_err());
        assert!(read(
            &data.replace("alpha.10", "alpha.11"),
            "alpha",
            Package::Windows
        )
        .is_err());
        assert!(verify(
            data.as_bytes(),
            "alpha",
            Package::Arch,
            &public_key().unwrap()
        )
        .is_err());
    }
    #[cfg(unix)]
    #[test]
    fn corrupt_image_preserves_original() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("Aether.AppImage");
        let update = dir.path().join("download");
        fs::write(&image, b"old").unwrap();
        fs::write(&update, b"abc").unwrap();
        assert!(replace_image(&image, &update, "bad").is_err());
        assert_eq!(fs::read(&image).unwrap(), b"old");
        replace_image(
            &image,
            &update,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )
        .unwrap();
        assert_eq!(fs::read(&image).unwrap(), b"abc");
    }
}
