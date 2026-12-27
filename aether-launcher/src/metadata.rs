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

static TOKEN: Mutex<Option<(Instant, Token)>> = Mutex::new(None);
type Cache = HashMap<(String, Option<u32>), (Instant, Metadata)>;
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

fn token(client: &Client, id: &str, secret: &str) -> Option<String> {
    let mut cached = TOKEN.lock().ok()?;
    if let Some((created, token)) = cached.as_ref() {
        if created.elapsed().as_secs() < token.expires_in.saturating_sub(60) {
            return Some(token.access_token.clone());
        }
    }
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
    let token: Token = serde_json::from_value(value).ok()?;
    let access = token.access_token.clone();
    *cached = Some((Instant::now(), token));
    Some(access)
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

fn igdb(client: &Client, title: &str, id: &str, secret: &str, output: &mut Metadata) -> Option<()> {
    let token = token(client, id, secret)?;
    let query = |endpoint: &str, body: String| {
        json(
            client
                .post(format!("https://api.igdb.com/v4/{endpoint}"))
                .header("Client-ID", id)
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

fn steam(client: &Client, app: u32, output: &mut Metadata) {
    let app = app.to_string();
    if let (Ok(key), Ok(user)) = (
        std::env::var("AETHER_STEAM_KEY"),
        std::env::var("AETHER_STEAM_ID"),
    ) {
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
        let key = (title.trim().chars().take(200).collect::<String>(), app);
        if let Some((_, data)) = CACHE
            .lock()
            .unwrap()
            .get(&key)
            .filter(|(time, _)| time.elapsed().as_secs() < 900)
        {
            return Ok(data.clone());
        }
        let mut result = Metadata::default();
        let client = Client::builder()
            .timeout(Duration::from_secs(7))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "Layanan metadata tidak tersedia.")?;
        if let (Ok(id), Ok(secret)) = (
            std::env::var("AETHER_IGDB_ID"),
            std::env::var("AETHER_IGDB_SECRET"),
        ) {
            result.igdb_configured = true;
            igdb(&client, &key.0, &id, &secret, &mut result);
        }
        if let Some(app) = app {
            steam(&client, app, &mut result);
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
