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
    description: Option<String>,
    catalog_title: Option<String>,
    story_seconds: Option<u64>,
    completion_seconds: Option<u64>,
    steam_app_id: Option<u32>,
    igdb_configured: bool,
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

fn normalized(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn unique_match<T: Eq>(
    items: &Value,
    title: &str,
    identify: impl Fn(&Value) -> Option<T>,
) -> Option<T> {
    let title = normalized(title);
    if title.is_empty() {
        return None;
    }
    let mut matches = items
        .as_array()?
        .iter()
        .filter(|item| {
            item["name"]
                .as_str()
                .is_some_and(|name| normalized(name) == title)
        })
        .filter_map(identify);
    let first = matches.next()?;
    matches.all(|id| id == first).then_some(first)
}

fn steam_app(client: &Client, title: &str) -> Option<u32> {
    if matches!(
        normalized(title).as_str(),
        "thewitcher3remastered" | "thewitcher3wildhunt" | "thewitcher3wildhuntremastered"
    ) {
        return Some(292030);
    }
    let response = json(
        client
            .get("https://store.steampowered.com/api/storesearch/")
            .query(&[("term", title), ("l", "english"), ("cc", "US")])
            .send()
            .ok()?,
    )?;
    unique_match(&response["items"], title, |item| {
        if item["type"].as_str() != Some("app") {
            return None;
        }
        u32::try_from(item["id"].as_u64()?)
            .ok()
            .filter(|id| *id > 0)
    })
}

fn steam_art_url(app: u32, assets: &Value, names: &[&str]) -> Option<String> {
    let file = names.iter().find_map(|name| {
        let file = assets[*name].as_str()?;
        let valid = file.len() <= 190
            && file
                .split('/')
                .all(|part| !part.is_empty() && part != "." && part != "..")
            && file
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"/_.-".contains(&c));
        valid.then_some(file)
    })?;
    Some(format!(
        "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app}/{file}"
    ))
}

fn steam_art(client: &Client, app: u32, output: &mut Metadata) -> Option<()> {
    let query = serde_json::json!({
        "ids": [{"appid": app}],
        "context": {"language": "english", "country_code": "US"},
        "data_request": {"include_assets": true, "include_basic_info": true}
    });
    let value = json(
        client
            .get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
            .query(&[("input_json", query.to_string())])
            .send()
            .ok()?,
    )?;
    let game = value["response"]["store_items"]
        .as_array()?
        .iter()
        .find(|item| item["appid"].as_u64() == Some(u64::from(app)))?;
    output.catalog_title = bounded_text(&game["name"], 200);
    output.description = bounded_text(&game["basic_info"]["short_description"], 1000);
    let assets = &game["assets"];
    output.cover = steam_art_url(app, assets, &["library_capsule", "main_capsule"]);
    output.banner = steam_art_url(app, assets, &["library_hero", "hero_capsule", "header"]);
    Some(())
}

fn bounded_text(value: &Value, limit: usize) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.chars().take(limit).collect())
}

fn proxy() -> Option<&'static str> {
    https_endpoint(option_env!("AETHER_IGDB_PROXY_URL"))
}

fn https_endpoint(config: Option<&str>) -> Option<&str> {
    let base = config?.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(base).ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none())
    .then_some(base)
}

fn igdb(
    client: &Client,
    title: &str,
    credentials: Option<&Credentials>,
    revision: u64,
    output: &mut Metadata,
) -> Option<()> {
    let endpoint = proxy();
    let token = if endpoint.is_none() {
        let credentials = credentials?;
        Some(token(
            client,
            &credentials.id,
            &credentials.secret,
            revision,
        )?)
    } else {
        None
    };
    let query = |resource: &str, body: String| {
        let request = if let Some(base) = endpoint {
            client.post(format!("{base}/v4/{resource}"))
        } else {
            client
                .post(format!("https://api.igdb.com/v4/{resource}"))
                .header("Client-ID", &credentials?.id)
                .bearer_auth(token.as_deref()?)
        };
        json(
            request
                .header("Accept", "application/json")
                .body(body)
                .send()
                .ok()?,
        )
    };
    let name = serde_json::to_string(title).ok()?;
    let games = query("games", format!("search {name}; fields name,summary,cover.image_id,artworks.image_id,screenshots.image_id; limit 20;"))?;
    let game_id = unique_match(&games, title, |g| g["id"].as_u64())?;
    let game = games
        .as_array()?
        .iter()
        .find(|g| g["id"].as_u64() == Some(game_id))?;
    if output.description.is_none() {
        output.description = bounded_text(&game["summary"], 1000);
    }
    if output.cover.is_none() {
        output.cover = image(&game["cover"]["image_id"], "cover_big");
    }
    if output.banner.is_none() {
        output.banner = image(&game["artworks"][0]["image_id"], "720p")
            .or_else(|| image(&game["screenshots"][0]["image_id"], "720p"));
    }
    let times = query(
        "game_time_to_beats",
        format!("fields hastily,completely; where game_id = {game_id}; limit 1;"),
    )?;
    output.story_seconds = times[0]["hastily"].as_u64().filter(|v| *v > 0);
    output.completion_seconds = times[0]["completely"].as_u64().filter(|v| *v > 0);
    Some(())
}

#[derive(Serialize)]
pub struct CompletionEstimate {
    id: u32,
    main_seconds: Option<u64>,
    extras_seconds: Option<u64>,
    completion_seconds: Option<u64>,
}

fn completion_estimate(value: &Value, title: &str) -> Option<CompletionEstimate> {
    if normalized(value["name"].as_str()?) != normalized(title) {
        return None;
    }
    let seconds = |field: &str| {
        value[field]
            .as_u64()
            .filter(|v| (1..=36_000_000).contains(v))
    };
    let id = u32::try_from(value["id"].as_u64()?)
        .ok()
        .filter(|id| *id > 0)?;
    let estimate = CompletionEstimate {
        id,
        main_seconds: seconds("main_seconds"),
        extras_seconds: seconds("extras_seconds"),
        completion_seconds: seconds("completion_seconds"),
    };
    (estimate.main_seconds.is_some()
        || estimate.extras_seconds.is_some()
        || estimate.completion_seconds.is_some())
    .then_some(estimate)
}

#[tauri::command]
pub async fn game_completion(
    title: String,
    app: Option<u32>,
) -> Result<Option<CompletionEstimate>, String> {
    let Some(endpoint) = https_endpoint(option_env!("AETHER_HLTB_PROXY_URL")) else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || {
        let title = title.trim().chars().take(200).collect::<String>();
        if normalized(&title).is_empty() {
            return Ok(None);
        }
        let app = app.map(|id| id.to_string()).unwrap_or_default();
        let response = client()?
            .get(endpoint)
            .query(&[("title", title.as_str()), ("steam_app_id", app.as_str())])
            .send()
            .ok()
            .and_then(json);
        Ok(response.and_then(|value| completion_estimate(&value, &title)))
    })
    .await
    .map_err(|_| "Estimasi tamat gagal dimuat.".to_string())?
}

#[tauri::command]
pub fn open_completion(title: String, id: Option<u32>) -> Result<(), String> {
    let mut url = reqwest::Url::parse("https://howlongtobeat.com/").expect("URL HowLongToBeat");
    if let Some(id) = id.filter(|id| *id > 0) {
        url.set_path(&format!("/game/{id}"));
    } else {
        let title = title.trim().chars().take(200).collect::<String>();
        url.query_pairs_mut().append_pair("q", &title);
    }
    std::process::Command::new("/usr/bin/xdg-open")
        .arg(url.as_str())
        .spawn()
        .map(|mut child| {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        })
        .map_err(|_| "Browser tidak dapat dibuka.".into())
}

#[tauri::command]
pub async fn game_metadata(title: String, app: Option<u32>) -> Result<Metadata, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (key, igdb_credentials) = {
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
            let igdb = if proxy().is_none() {
                sources.effective(Provider::Igdb)
            } else {
                None
            };
            (key, igdb)
        };
        let mut result = Metadata::default();
        let client = client()?;
        result.steam_app_id = app.or_else(|| steam_app(&client, &key.1));
        if let Some(id) = result.steam_app_id {
            steam_art(&client, id, &mut result);
        }
        result.igdb_configured = proxy().is_some() || igdb_credentials.is_some();
        if result.igdb_configured {
            igdb(
                &client,
                &key.1,
                igdb_credentials.as_ref(),
                key.0,
                &mut result,
            );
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
    Igdb,
}

impl Provider {
    fn service(self) -> &'static str {
        match self {
            Self::Igdb => "igdb-metadata",
        }
    }

    fn environment(self) -> Option<Credentials> {
        let (id, secret) = match self {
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
    igdb: Option<Option<Credentials>>,
    revision: u64,
}

static SOURCES: LazyLock<Mutex<Sources>> = LazyLock::new(|| Mutex::new(Sources::default()));

impl Sources {
    fn slot(&mut self, provider: Provider) -> &mut Option<Option<Credentials>> {
        match provider {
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

pub(crate) fn client() -> Result<Client, String> {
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
        let (source, credentials) = if proxy().is_some() {
            ("managed", None)
        } else if let Some(saved) = sources.saved(provider) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_estimate_requires_a_matching_title_and_valid_duration() {
        let result = serde_json::json!({
            "name": "The Witcher 3: Wild Hunt",
            "id": 123,
            "main_seconds": 180000,
            "extras_seconds": 0,
            "completion_seconds": 500000
        });
        let match_found = completion_estimate(&result, "The Witcher 3 Wild Hunt").unwrap();
        assert_eq!(match_found.main_seconds, Some(180000));
        assert_eq!(match_found.extras_seconds, None);
        assert_eq!(match_found.completion_seconds, Some(500000));
        assert!(completion_estimate(&result, "The Witcher 3: Blood and Wine").is_none());
        assert!(completion_estimate(
            &serde_json::json!({"name": "Hades II", "id": 456, "main_seconds": 0}),
            "Hades II"
        )
        .is_none());
    }

    use serde_json::json;

    #[test]
    fn selects_only_a_unique_normalized_title() {
        let games = json!([
            {"name": "Phantom Blade Zero", "id": 4115450},
            {"name": "Phantom Blade Zero Deluxe Edition Upgrade", "id": 5041150}
        ]);
        let find = |items, name| unique_match(items, name, |item| item["id"].as_u64());
        assert_eq!(find(&games, "Phantom Blade Zero™"), Some(4115450));
        assert_eq!(find(&games, "Blade Zero"), None);
        let ambiguous = json!([
            {"name": "Title", "id": 1},
            {"name": "Title™", "id": 2}
        ]);
        assert_eq!(find(&ambiguous, "Title"), None);
    }

    #[test]
    fn steam_artwork_uses_only_safe_paths_under_the_selected_app() {
        let assets = json!({
            "library_capsule": "471e77854/library_capsule.jpg",
            "library_hero": "../../../unexpected.jpg",
            "hero_capsule": "50119189/hero_capsule.jpg"
        });
        assert_eq!(
            steam_art_url(4115450, &assets, &["library_capsule"]).as_deref(),
            Some("https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/4115450/471e77854/library_capsule.jpg")
        );
        assert!(steam_art_url(4115450, &assets, &["library_hero"]).is_none());
        assert!(
            steam_art_url(4115450, &assets, &["library_hero", "hero_capsule"])
                .unwrap()
                .ends_with("/4115450/50119189/hero_capsule.jpg")
        );
    }
}
