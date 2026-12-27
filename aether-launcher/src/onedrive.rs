//! Personal Microsoft accounts. Keep device codes and tokens out of the webview.
use crate::archive;
use reqwest::{
    blocking::{Client, RequestBuilder, Response},
    Url,
};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, String>;
const ROOT: &str = "https://graph.microsoft.com/v1.0/me/drive/special/approot";
const SCOPE: &str = "https://graph.microsoft.com/Files.ReadWrite.AppFolder offline_access";
const NET: &str = "OneDrive gagal dihubungi. Periksa koneksi lalu coba lagi.";
const VAULT: &str =
    "Pasang libsecret (secret-tool) dan buka keyring Secret Service di desktop Linux.";
const LOGIN: &str = "Hubungkan kembali akun OneDrive.";
struct Device {
    code: String,
    url: String,
    until: Instant,
    next: Instant,
    interval: u64,
}
static DEVICE: Mutex<Option<Device>> = Mutex::new(None);
static AUTH: Mutex<()> = Mutex::new(());
fn client() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(90))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| NET.into())
}
fn vault(action: &str, token: Option<&str>) -> Result<String> {
    secret_service("onedrive", action, token)
}

pub(crate) fn secret_service(service: &str, action: &str, token: Option<&str>) -> Result<String> {
    let mut cmd = Command::new("/usr/bin/secret-tool");
    cmd.arg(action)
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LD_PRELOAD");
    if token.is_some() {
        cmd.arg(format!("--label=Aether Launcher · {service}"));
    }
    let mut proc = cmd
        .args([
            "application",
            "com.aetherlauncher.desktop",
            "service",
            service,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| VAULT)?;
    if let Some(t) = token {
        proc.stdin
            .take()
            .unwrap()
            .write_all(t.as_bytes())
            .map_err(|_| VAULT)?
    }
    let output = proc.wait_with_output().map_err(|_| VAULT)?;
    if !output.status.success() {
        return Err(VAULT.into());
    }
    Ok(String::from_utf8(output.stdout)
        .map_err(|_| VAULT)?
        .trim()
        .to_owned())
}
fn parse(resp: Response) -> Result<Value> {
    serde_json::from_reader(resp.take(4 * 1024 * 1024))
        .map_err(|_| "Jawaban Microsoft tidak dikenali.".into())
}
fn request(builder: RequestBuilder) -> Result<Response> {
    let resp = builder.send().map_err(|_| NET)?;
    if !resp.status().is_success() {
        return Err(format!(
            "OneDrive gagal (HTTP {}). Periksa izin, kuota dan koneksi.",
            resp.status().as_u16()
        ));
    }
    Ok(resp)
}
fn oauth(endpoint: &str, params: &[(&str, &str)]) -> Result<Value> {
    let id = option_env!("AETHER_V2_ONEDRIVE_CLIENT_ID")
        .filter(|id| id.len() == 36)
        .ok_or("Build ini belum dikonfigurasi untuk OneDrive.")?;
    let mut form = params.to_vec();
    form.push(("client_id", id));
    let resp = client()?
        .post(format!(
            "https://login.microsoftonline.com/consumers/oauth2/v2.0/{endpoint}"
        ))
        .form(&form)
        .send()
        .map_err(|_| NET)?;
    let ok = resp.status().is_success();
    let value = parse(resp)?;
    if !ok
        && !matches!(
            value["error"].as_str(),
            Some("authorization_pending" | "slow_down")
        )
    {
        return Err("Login Microsoft ditolak atau kedaluwarsa. Hubungkan ulang OneDrive.".into());
    }
    Ok(value)
}
fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| LOGIN.into())
}
pub fn login(action: &str) -> Result<Value> {
    let _auth = AUTH.lock().unwrap();
    let mut slot = DEVICE.lock().unwrap();
    match action {
        "connect" => {
            if !Path::new("/usr/bin/secret-tool").is_file() {
                return Err(VAULT.into());
            }
            let v = oauth("devicecode", &[("scope", SCOPE)])?;
            let url = field(&v, "verification_uri")?;
            if !matches!(
                url,
                "https://www.microsoft.com/link"
                    | "https://microsoft.com/link"
                    | "https://www.microsoft.com/devicelogin"
                    | "https://microsoft.com/devicelogin"
            ) {
                return Err("Alamat login tidak dikenali.".into());
            }
            let interval = v["interval"].as_u64().unwrap_or(5).clamp(5, 60);
            let now = Instant::now();
            *slot = Some(Device {
                code: field(&v, "device_code")?.into(),
                url: url.into(),
                until: now + Duration::from_secs(v["expires_in"].as_u64().unwrap_or(900).min(1800)),
                interval,
                next: now + Duration::from_secs(interval),
            });
            Ok(json!({"code":field(&v,"user_code")?,"url":url,"wait":interval}))
        }
        "cancel" => {
            *slot = None;
            Ok(Value::Null)
        }
        "disconnect" => {
            *slot = None;
            vault("clear", None)?;
            Ok(Value::Null)
        }
        "open" | "poll" => {
            let d = slot.as_mut().ok_or(LOGIN)?;
            if Instant::now() >= d.until {
                *slot = None;
                return Err("Kode login kedaluwarsa.".into());
            }
            if action == "open" {
                Command::new("/usr/bin/xdg-open")
                    .env_remove("LD_LIBRARY_PATH")
                    .arg(&d.url)
                    .spawn()
                    .map(|mut c| {
                        std::thread::spawn(move || c.wait());
                    })
                    .map_err(|_| "Buka URL Microsoft di browser.")?;
                return Ok(Value::Null);
            }
            if Instant::now() < d.next {
                return Ok(json!({"wait":d.interval}));
            }
            let v = oauth(
                "token",
                &[
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("device_code", &d.code),
                ],
            )?;
            if v["error"].is_string() {
                if v["error"] == "slow_down" {
                    d.interval = (d.interval + 5).min(60)
                }
                d.next = Instant::now() + Duration::from_secs(d.interval);
                return Ok(json!({"wait":d.interval}));
            }
            let (account, _) = account(field(&v, "access_token")?)?;
            vault("store", Some(field(&v, "refresh_token")?))?;
            *slot = None;
            Ok(json!({"account":account}))
        }
        _ => Err("Aksi login tidak valid.".into()),
    }
}
fn account(token: &str) -> Result<(String, String)> {
    let root = parse(request(client()?.get(ROOT).bearer_auth(token))?)?;
    Ok((
        crate::launch::digest(field(&root, "id")?.as_bytes()),
        location(&root),
    ))
}
fn location(root: &Value) -> String {
    let parent = root["parentReference"]["path"]
        .as_str()
        .and_then(|p| p.split_once("root:"))
        .map(|(_, p)| p.trim_matches('/'))
        .filter(|p| !p.is_empty())
        .unwrap_or("Apps");
    format!(
        "OneDrive/{}/{}",
        parent,
        root["name"].as_str().unwrap_or("[folder aplikasi]")
    )
}
#[test]
fn actual_folder() {
    assert_eq!(
        location(
            &json!({"name":"Hydra Backup","parentReference":{"path":"/drive/root:/Aplikasi"}})
        ),
        "OneDrive/Aplikasi/Hydra Backup"
    );
}
pub struct Drive {
    pub location: String,
    client: Client,
    token: String,
}
impl Drive {
    pub fn connect(expected: &str) -> Result<Self> {
        if expected.is_empty() {
            return Err(LOGIN.into());
        }
        let _lock = AUTH.lock().unwrap();
        let refresh = vault("lookup", None)?;
        let v = oauth(
            "token",
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", &refresh),
                ("scope", SCOPE),
            ],
        )?;
        let token = field(&v, "access_token")?.to_owned();
        if let Some(t) = v["refresh_token"].as_str() {
            vault("store", Some(t))?;
        }
        let (id, location) = account(&token)?;
        if id != expected {
            return Err("Akun OneDrive berubah. Hubungkan ulang.".into());
        }
        Ok(Self {
            location,
            client: client()?,
            token,
        })
    }
    pub fn list(&self, game: &str) -> Result<Vec<String>> {
        let prefix = format!("Aether-{game}-");
        let mut next = format!("{ROOT}/children?$select=name&$top=200");
        let mut names = vec![];
        for _ in 0..100 {
            if !next.starts_with("https://graph.microsoft.com/v1.0/") {
                return Err(NET.into());
            }
            let page = parse(request(self.client.get(next).bearer_auth(&self.token))?)?;
            for item in page["value"].as_array().ok_or(NET)? {
                if let Some(name) = item["name"]
                    .as_str()
                    .and_then(|s| s.strip_prefix(&prefix))
                    .filter(|v| archive::valid(v))
                {
                    names.push(name.to_owned())
                }
            }
            match page["@odata.nextLink"].as_str() {
                Some(link) => next = link.into(),
                None => {
                    names.sort();
                    names.reverse();
                    return Ok(names);
                }
            }
        }
        Err("Batas daftar OneDrive tercapai.".into())
    }
    pub fn upload(&self, dir: &Path, game: &str, name: &str) -> Result<()> {
        if !archive::valid(name) || name.starts_with('s') {
            return Err("Pilih versi normal.".into());
        }
        let path = dir.join(name);
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err("Backup lokal tidak ditemukan.".into());
        }
        let mut f = File::open(path).map_err(|e| e.to_string())?;
        archive::validate(&mut f, name).map_err(|e| e.to_string())?;
        let size = f.metadata().map_err(|e| e.to_string())?.len();
        let filename = format!("Aether-{game}-{name}");
        let v = parse(request(
            self.client
                .put(format!("{ROOT}:/{filename}:/content"))
                .bearer_auth(&self.token)
                .header("Content-Type", "application/octet-stream")
                .body(f),
        )?)?;
        if v["name"] != filename || v["size"] != size {
            return Err("Unggahan tidak terverifikasi.".into());
        }
        Ok(())
    }
    pub fn download(&self, dir: &Path, game: &str, name: &str) -> Result<()> {
        if !archive::valid(name) {
            return Err("Versi tidak valid.".into());
        }
        let url = format!("{ROOT}:/Aether-{game}-{name}:/content");
        let mut resp = self
            .client
            .get(url)
            .bearer_auth(&self.token)
            .send()
            .map_err(|_| NET)?;
        for _ in 0..5 {
            if !resp.status().is_redirection() {
                break;
            }
            let addr = resp
                .headers()
                .get("location")
                .and_then(|h| h.to_str().ok())
                .ok_or(NET)?;
            let url = resp.url().join(addr).map_err(|_| NET)?;
            if !safe_url(&url) {
                return Err("Alamat unduhan OneDrive ditolak.".into());
            }
            resp = self.client.get(url).send().map_err(|_| NET)?;
        }
        if !resp.status().is_success() {
            return Err("Unduhan OneDrive gagal.".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        std::io::copy(&mut resp.take(archive::LIMIT + 1), &mut tmp).map_err(|_| NET)?;
        archive::validate(tmp.as_file_mut(), name).map_err(|e| e.to_string())?;
        tmp.persist_noclobber(dir.join(name))
            .map_err(|e| format!("Gagal menyimpan versi lokal. {}", e.error))?;
        Ok(())
    }
}
fn safe_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.host_str().is_some_and(|h| {
            h == "my.microsoftpersonalcontent.com"
                || [".1drv.com", ".sharepoint.com", ".storage.live.com"]
                    .iter()
                    .any(|suffix| h.ends_with(suffix))
        })
}
#[cfg(test)]
#[test]
fn restricts_graph_redirects() {
    assert!(safe_url(&Url::parse("https://a.1drv.com/file").unwrap()));
    for url in [
        "https://a.1drv.com.evil.test/x",
        "http://a.1drv.com",
        "https://user@a.1drv.com",
    ] {
        assert!(!safe_url(&Url::parse(url).unwrap()))
    }
}
