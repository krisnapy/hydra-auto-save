use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Default, Serialize)]
pub struct Metadata {
    cover: Option<String>,
    banner: Option<String>,
    story_seconds: Option<u64>,
    completion_seconds: Option<u64>,
    achievements: Vec<Achievement>,
    personal: bool,
    igdb_configured: bool,
    steam_configured: bool,
}

#[derive(Clone, Serialize)]
struct Achievement {
    name: String,
    unlocked: Option<bool>,
    percent: Option<f64>,
}

#[derive(Clone, Deserialize)]
struct Token {
    access_token: String,
    expires_in: u64,
}

static TOKEN: Mutex<Option<(u64, Instant, Token)>> = Mutex::new(None);
type Cache = HashMap<(u64, String, Option<u32>), (Instant, Metadata)>;
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn json(response: Response) -> Option<Value> {
    use std::io::Read;
    let response = response.error_for_status().ok()?;
    let mut bytes = Vec::new();
    response
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn token(client: &Client, id: &str, secret: &str, revision: u64) -> Option<String> {
    let mut cached = TOKEN.lock().ok()?;
    if let Some((version, created, token)) = cached.as_ref() {
        if *version == revision && created.elapsed().as_secs() < token.expires_in.saturating_sub(60)
        {
            return Some(token.access_token.clone());
        }
    }
    let token = request_token(client, id, secret)?;
    let access = token.access_token.clone();
    *cached = Some((revision, Instant::now(), token));
    Some(access)
}

fn request_token(client: &Client, id: &str, secret: &str) -> Option<Token> {
    let value = json(
        client
            .post("https://id.twitch.tv/oauth2/token")
            .form(&[
                ("client_id", id),
                ("client_secret", secret),
                ("grant_type", "client_credentials"),
            ])
            .send()
            .ok()?,
    )?;
    serde_json::from_value(value).ok()
}

fn image(value: &Value, size: &str) -> Option<String> {
    let id = value.as_str()?;
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return None;
    }
    Some(format!(
        "https://images.igdb.com/igdb/image/upload/t_{size}/{id}.jpg"
    ))
}

fn igdb(
    client: &Client,
    title: &str,
    credentials: &Credentials,
    revision: u64,
    output: &mut Metadata,
) -> Option<()> {
    let token = token(client, &credentials.id, &credentials.secret, revision)?;
    let query = |endpoint: &str, body: String| {
        json(
            client
                .post(format!("https://api.igdb.com/v4/{endpoint}"))
                .header("Client-ID", &credentials.id)
                .bearer_auth(&token)
                .body(body)
                .send()
                .ok()?,
        )
    };
    let name = serde_json::to_string(title).ok()?;
    let games = query("games", format!("search {name}; fields name,cover.image_id,artworks.image_id,screenshots.image_id; limit 20;"))?;
    let mut matches = games.as_array()?.iter().filter(|game| {
        game["name"]
            .as_str()
            .is_some_and(|name| name.to_lowercase() == title.to_lowercase())
    });
    let game = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    output.cover = image(&game["cover"]["image_id"], "cover_big");
    output.banner = image(&game["artworks"][0]["image_id"], "720p")
        .or_else(|| image(&game["screenshots"][0]["image_id"], "720p"));
    let game_id = game["id"].as_u64()?;
    let times = query(
        "game_time_to_beats",
        format!("fields hastily,completely; where game_id = {game_id}; limit 1;"),
    )?;
    output.story_seconds = times[0]["hastily"].as_u64().filter(|v| *v > 0);
    output.completion_seconds = times[0]["completely"].as_u64().filter(|v| *v > 0);
    Some(())
}

fn steam(client: &Client, app: u32, credentials: Option<Credentials>, output: &mut Metadata) {
    let app = app.to_string();
    if let Some(Credentials {
        id: user,
        secret: key,
    }) = credentials
    {
        output.steam_configured = true;
        let progress = client
            .get("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/v1/")
            .query(&[
                ("appid", &app),
                ("key", &key),
                ("steamid", &user),
                ("l", &"english".to_owned()),
            ])
            .send()
            .ok()
            .and_then(json);
        if let Some(items) = progress
            .as_ref()
            .and_then(|v| v["playerstats"]["achievements"].as_array())
        {
            output.achievements = items
                .iter()
                .filter_map(|item| {
                    Some(Achievement {
                        name: item["name"]
                            .as_str()
                            .or_else(|| item["apiname"].as_str())?
                            .into(),
                        unlocked: item["achieved"].as_u64().map(|v| v == 1),
                        percent: None,
                    })
                })
                .collect();
            output.personal = !output.achievements.is_empty();
            if output.personal {
                return;
            }
        }
    }
    let global = client.get("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/")
        .query(&[("gameid", &app)]).send().ok().and_then(json);
    if let Some(items) = global
        .as_ref()
        .and_then(|v| v["achievementpercentages"]["achievements"].as_array())
    {
        output.achievements = items
            .iter()
            .filter_map(|item| {
                Some(Achievement {
                    name: item["name"].as_str()?.into(),
                    unlocked: None,
                    percent: item["percent"].as_f64(),
                })
            })
            .collect();
    }
}

#[tauri::command]
pub async fn game_metadata(title: String, app: Option<u32>) -> Result<Metadata, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (key, steam_credentials, igdb_credentials) = {
            let mut sources = SOURCES.lock().unwrap();
            let key = (
                sources.revision,
                title.trim().chars().take(200).collect::<String>(),
                app,
            );
            if let Some((_, data)) = CACHE
                .lock()
                .unwrap()
                .get(&key)
                .filter(|(time, _)| time.elapsed().as_secs() < 900)
            {
                return Ok(data.clone());
            }
            let steam = app.and_then(|_| sources.effective(Provider::Steam));
            let igdb = sources.effective(Provider::Igdb);
            (key, steam, igdb)
        };
        let mut result = Metadata::default();
        let client = client()?;
        if let Some(credentials) = igdb_credentials {
            result.igdb_configured = true;
            igdb(&client, &key.1, &credentials, key.0, &mut result);
        }
        if let Some(app) = app {
            steam(&client, app, steam_credentials, &mut result);
        }
        let sources = SOURCES.lock().unwrap();
        if key.0 != sources.revision {
            return Err("Sumber metadata berubah. Buka ulang detail game.".into());
        }
        let mut cache = CACHE.lock().unwrap();
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(key, (Instant::now(), result.clone()));
        Ok(result)
    })
    .await
    .map_err(|_| "Metadata gagal dimuat.")?
}

#[derive(Clone, Deserialize, Serialize)]
struct Credentials {
    id: String,
    secret: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Steam,
    Igdb,
}

impl Provider {
    fn service(self) -> &'static str {
        match self {
            Self::Steam => "steam-metadata",
            Self::Igdb => "igdb-metadata",
        }
    }

    fn environment(self) -> Option<Credentials> {
        let (id, secret) = match self {
            Self::Steam => ("AETHER_STEAM_ID", "AETHER_STEAM_KEY"),
            Self::Igdb => ("AETHER_IGDB_ID", "AETHER_IGDB_SECRET"),
        };
        Some(Credentials {
            id: std::env::var(id).ok()?,
            secret: std::env::var(secret).ok()?,
        })
    }
}

#[derive(Default)]
struct Sources {
    steam: Option<Option<Credentials>>,
    igdb: Option<Option<Credentials>>,
    revision: u64,
}

static SOURCES: LazyLock<Mutex<Sources>> = LazyLock::new(|| Mutex::new(Sources::default()));

impl Sources {
    fn slot(&mut self, provider: Provider) -> &mut Option<Option<Credentials>> {
        match provider {
            Provider::Steam => &mut self.steam,
            Provider::Igdb => &mut self.igdb,
        }
    }

    fn saved(&mut self, provider: Provider) -> Option<Credentials> {
        if let Some(saved) = self.slot(provider) {
            return saved.clone();
        }
        let saved = crate::onedrive::secret_service(provider.service(), "lookup", None)
            .ok()
            .and_then(|value| serde_json::from_str(&value).ok());
        // Retry a missing or locked keyring on a later request.
        if saved.is_some() {
            *self.slot(provider) = Some(saved.clone());
        }
        saved
    }

    fn effective(&mut self, provider: Provider) -> Option<Credentials> {
        self.saved(provider).or_else(|| provider.environment())
    }
}

fn client() -> Result<Client, String> {
    Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(7))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Layanan metadata tidak tersedia.".into())
}

fn validate(provider: Provider, credentials: &Credentials) -> Result<(), String> {
    let Credentials { id, secret } = credentials;
    if id.is_empty()
        || secret.is_empty()
        || id.len() > 128
        || secret.len() > 128
        || !id.bytes().all(|c| c.is_ascii_alphanumeric())
        || !secret.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        return Err("Periksa format ID dan kunci.".into());
    }
    let client = client()?;
    match provider {
        Provider::Steam => {
            if id.len() != 17 || id.parse::<u64>().is_err() {
                return Err("Gunakan SteamID64 yang terdiri dari 17 angka.".into());
            }
            let result = client
                .get("https://api.steampowered.com/ISteamUser/GetPlayerSummaries/v2/")
                .query(&[("key", secret), ("steamids", id)])
                .send()
                .ok()
                .and_then(json);
            if !result.is_some_and(|value| {
                value["response"]["players"][0]["steamid"].as_str() == Some(id)
            }) {
                return Err("Steam tidak dapat memverifikasi akun. Periksa API key, SteamID64, dan koneksi.".into());
            }
        }
        Provider::Igdb => {
            let token = request_token(&client, id, secret)
                .ok_or("Twitch tidak dapat memverifikasi kredensial IGDB. Periksa Client ID, Client Secret, dan koneksi.")?;
            client
                .post("https://api.igdb.com/v4/games")
                .header("Client-ID", id)
                .bearer_auth(token.access_token)
                .body("fields id; limit 1;")
                .send()
                .ok()
                .and_then(json)
                .filter(Value::is_array)
                .ok_or("Aplikasi Twitch belum dapat mengakses IGDB.")?;
        }
    }
    Ok(())
}

#[derive(Serialize)]
pub struct SetupStatus {
    source: &'static str,
    id: Option<String>,
    keyring_available: bool,
}

#[tauri::command]
pub async fn metadata_setup(
    provider: Provider,
    action: String,
    id: Option<String>,
    secret: Option<String>,
) -> Result<SetupStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut sources = SOURCES.lock().unwrap();
        let service = provider.service();
        match action.as_str() {
            "save" | "test" => {
                let credentials = match (id, secret) {
                    (Some(id), Some(secret)) => Credentials {
                        id: id.trim().into(),
                        secret: secret.trim().into(),
                    },
                    (None, None) if action == "test" => sources
                        .effective(provider)
                        .ok_or("Masukkan kredensial terlebih dahulu.")?,
                    _ => return Err("Masukkan ID dan kunci lengkap.".into()),
                };
                validate(provider, &credentials)?;
                if action == "save" {
                    let encoded = serde_json::to_string(&credentials)
                        .map_err(|_| "Kredensial gagal disiapkan.")?;
                    crate::onedrive::secret_service(service, "store", Some(&encoded))?;
                    *sources.slot(provider) = Some(Some(credentials));
                    sources.revision = sources.revision.wrapping_add(1);
                    CACHE.lock().unwrap().clear();
                    *TOKEN.lock().unwrap() = None;
                }
            }
            "clear" => {
                crate::onedrive::secret_service(service, "clear", None)?;
                *sources.slot(provider) = Some(None);
                sources.revision = sources.revision.wrapping_add(1);
                CACHE.lock().unwrap().clear();
                *TOKEN.lock().unwrap() = None;
            }
            "status" => {}
            _ => return Err("Aksi metadata tidak dikenali.".into()),
        }
        let (source, credentials) = if let Some(saved) = sources.saved(provider) {
            ("keyring", Some(saved))
        } else if let Some(env) = provider.environment() {
            ("environment", Some(env))
        } else {
            ("none", None)
        };
        Ok(SetupStatus {
            source,
            id: credentials.map(|c| c.id),
            keyring_available: std::path::Path::new("/usr/bin/secret-tool").is_file(),
        })
    })
    .await
    .map_err(|_| "Pengaturan metadata gagal diproses.")?
}
