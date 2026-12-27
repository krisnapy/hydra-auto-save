use crate::{keyvalues, linux, metadata, save_locations};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::Instant,
};

const LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Clone, Serialize)]
struct Definition {
    id: String,
    name: String,
    description: String,
    icon: Option<String>,
    locked_icon: Option<String>,
    hidden: bool,
}

#[derive(Serialize)]
struct Row {
    #[serde(flatten)]
    definition: Definition,
    unlocked: Option<bool>,
}

#[derive(Serialize)]
pub struct Achievements {
    items: Vec<Row>,
    progress_available: bool,
    progress_hint: Option<&'static str>,
    progress_candidates: BTreeSet<PathBuf>,
}

type CatalogCache = HashMap<u32, (Instant, Vec<Definition>)>;
static CATALOG: LazyLock<Mutex<CatalogCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn bounded(reader: impl Read) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= LIMIT).then_some(bytes)
}

fn icon(app: u32, filename: &Value) -> Option<String> {
    let filename = filename.as_str()?;
    let (hash, ext) = filename.split_once('.')?;
    (hash.len() == 40
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && matches!(ext, "jpg" | "png" | "jpeg"))
    .then(|| {
        format!("https://shared.steamstatic.com/community_assets/images/apps/{app}/{filename}")
    })
}

fn public_catalog(page: &str, app: u32) -> Option<Vec<Definition>> {
    let script = page
        .split_once("id=\"valve-ssr-data\"")?
        .1
        .split_once('>')?
        .1
        .split_once("</script>")?
        .0;
    let ssr: Value = serde_json::from_str(script).ok()?;
    let queries: Value = serde_json::from_str(ssr["renderContext"]["queryData"].as_str()?).ok()?;
    let query = queries["queries"]
        .as_array()?
        .iter()
        .find(|query| query["queryKey"] == serde_json::json!(["achievements", app, "schema_v2"]))?;
    let data = &query["state"]["data"];
    if data["appid"].as_u64()? != u64::from(app) {
        return None;
    }
    let mut ids = HashSet::new();
    Some(
        data["groups"]
            .as_array()?
            .iter()
            .filter_map(|group| group["achievements"].as_array())
            .flatten()
            .filter_map(|item| {
                let id = item["api_name"].as_str()?.trim();
                let name = item["name"].as_str()?.trim();
                if id.is_empty()
                    || name.is_empty()
                    || item["archived"].as_bool() == Some(true)
                    || !ids.insert(id)
                {
                    return None;
                }
                Some(Definition {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    description: item["description"].as_str().unwrap_or_default().to_owned(),
                    icon: icon(app, &item["icon_achieved"]),
                    locked_icon: icon(app, &item["icon_unachieved"]),
                    hidden: item["hidden"].as_bool().unwrap_or_default(),
                })
            })
            .collect(),
    )
}

fn catalog(app: u32) -> Option<Vec<Definition>> {
    if let Some((_, items)) = CATALOG
        .lock()
        .ok()?
        .get(&app)
        .filter(|(created, _)| created.elapsed().as_secs() < 900)
    {
        return Some(items.clone());
    }
    let response = metadata::client()
        .ok()?
        .get(format!(
            "https://steamcommunity.com/achievements/{app}?l=english"
        ))
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let body = bounded(response)?;
    let items = public_catalog(std::str::from_utf8(&body).ok()?, app)?;
    let mut cache = CATALOG.lock().ok()?;
    if cache.len() >= 64 {
        cache.clear();
    }
    cache.insert(app, (Instant::now(), items.clone()));
    Some(items)
}

// Steam stores its local game stats as binary KeyValues. Keep integer bit patterns
// intact and reject truncated records or unsupported field types.
fn binary_object(input: &mut &[u8], depth: u8) -> Option<keyvalues::Object> {
    fn string<'a>(input: &mut &'a [u8]) -> Option<&'a str> {
        let end = input.iter().position(|byte| *byte == 0)?;
        let (value, tail) = input.split_at_checked(end + 1)?;
        *input = tail;
        std::str::from_utf8(&value[..end]).ok()
    }

    if depth > 24 {
        return None;
    }
    let mut fields = Vec::new();
    loop {
        let (kind, rest) = input.split_first()?;
        *input = rest;
        if *kind == 8 {
            return Some(fields);
        }
        let key = string(input)?.to_owned();
        let value = match kind {
            0 => keyvalues::Value::Object(binary_object(input, depth + 1)?),
            1 => keyvalues::Value::Text(string(input)?.to_owned()),
            2..=4 | 6 | 7 | 10 => {
                let size = if matches!(kind, 7 | 10) { 8 } else { 4 };
                let (raw, tail) = input.split_at_checked(size)?;
                *input = tail;
                let number = u32::from_le_bytes(raw[..4].try_into().ok()?);
                keyvalues::Value::Text(number.to_string())
            }
            _ => return None,
        };
        fields.push((key, value));
        if input.is_empty() && depth == 0 {
            return Some(fields);
        }
    }
}

fn binary_file(path: &Path) -> Option<keyvalues::Object> {
    binary_object(&mut bounded(File::open(path).ok()?)?.as_slice(), 0)
}

fn read_steam_progress(root: &Path, app: u32) -> Option<HashSet<String>> {
    use keyvalues::{entries, field, Value::Object};

    let login = keyvalues::read(&root.join("config/loginusers.vdf")).ok()?;
    let mut accounts = entries(&login, "users")?.iter().filter_map(|(id, value)| {
        let Object(fields) = value else { return None };
        (field(fields, "MostRecent") == Some("1")).then(|| id.parse::<u64>().ok())?
    });
    let user = accounts.next()?;
    if accounts.next().is_some() {
        return None;
    }
    let account = u32::try_from(user.checked_sub(76561197960265728)?).ok()?;
    let stats = root.join("appcache/stats");
    let data = binary_file(&stats.join(format!("UserGameStats_{account}_{app}.bin")))
        .or_else(|| binary_file(&stats.join(format!("UserGameStats_{user}_{app}.bin"))))?;
    let schema = binary_file(&stats.join(format!("UserGameStatsSchema_{app}.bin")))?;
    let groups = entries(entries(&schema, &app.to_string())?, "stats")?;
    let cache = entries(&data, "cache")?;
    let mut unlocked = HashSet::new();
    for (group, _) in groups {
        let Some(bits) = entries(groups, group).and_then(|group| entries(group, "bits")) else {
            continue;
        };
        let Some(mask) = entries(cache, group).and_then(|data| field(data, "data")) else {
            continue;
        };
        let mask: u32 = mask.parse().ok()?;
        for (bit, _) in bits {
            let Some(flag) = bit.parse().ok().and_then(|shift| 1u32.checked_shl(shift)) else {
                continue;
            };
            if mask & flag != 0 {
                if let Some(id) = entries(bits, bit).and_then(|record| field(record, "name")) {
                    unlocked.insert(id.to_owned());
                }
            }
        }
    }
    Some(unlocked)
}

fn standalone_progress(id: &str, app: u32) -> Result<HashSet<String>, &'static str> {
    let mut files = HashSet::new();
    let prefixes = crate::launch::achievement_prefixes(id);
    if !prefixes
        .iter()
        .any(|prefix| prefix.join("drive_c/users").is_dir())
    {
        return Err("Prefix game belum ditemukan. Periksa runner di pengaturan peluncuran game.");
    }
    for prefix in prefixes {
        let users = prefix.join("drive_c/users");
        for entry in std::fs::read_dir(users)
            .into_iter()
            .flatten()
            .take(64)
            .flatten()
        {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let path = entry
                .path()
                .join("AppData/Roaming/GSE Saves")
                .join(app.to_string())
                .join("achievements.json");
            if path.is_file() && save_locations::inside(&prefix, &path) {
                if let Ok(path) = path.canonicalize() {
                    files.insert(path);
                }
            }
        }
    }
    let path =
        match files.len() {
            0 => return Err("File progres kompatibel tidak ditemukan di prefix Aether."),
            1 => files.into_iter().next().unwrap(),
            _ => return Err(
                "Ada beberapa file progres di prefix Aether. Profil aktif belum bisa ditentukan.",
            ),
        };
    let invalid =
        "File progres ditemukan, tetapi formatnya belum didukung atau filenya tidak dapat dibaca.";
    let contents = bounded(File::open(path).map_err(|_| invalid)?).ok_or(invalid)?;
    let data: Value = serde_json::from_slice(&contents).map_err(|_| invalid)?;
    let records = data.as_object().ok_or(invalid)?;
    if !records.values().all(|item| item["earned"].is_boolean()) {
        return Err(invalid);
    }
    Ok(records
        .iter()
        .filter(|(_, item)| item["earned"].as_bool() == Some(true))
        .map(|(id, _)| id.clone())
        .collect())
}

fn progress_candidates(roots: Vec<PathBuf>) -> BTreeSet<PathBuf> {
    let mut candidates = BTreeSet::new();
    for root in roots {
        let mut folders = VecDeque::from([(root, 0)]);
        let mut remaining = 2048;
        while let Some((folder, depth)) = folders.pop_front() {
            if remaining == 0 || candidates.len() == 12 {
                break;
            }
            for entry in std::fs::read_dir(folder)
                .into_iter()
                .flatten()
                .take(remaining)
            {
                remaining -= 1;
                let Ok(entry) = entry else { continue };
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() && depth < 8 {
                    folders.push_back((entry.path(), depth + 1));
                } else if kind.is_file() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if name == "achievements.json"
                        || name == "achievements.ini"
                        || name == "achievements.txt"
                        || name.starts_with("usergamestats_") && name.ends_with(".bin")
                    {
                        candidates.insert(entry.path());
                        if candidates.len() == 12 {
                            break;
                        }
                    }
                }
            }
        }
    }
    candidates
}

fn steam_progress(app: u32) -> Option<HashSet<String>> {
    let home = std::env::home_dir()?;
    let data = linux::xdg("XDG_DATA_HOME", &home.join(".local/share"));
    let mut entries = linux::steam_roots(&home, &data)
        .into_iter()
        .filter_map(|root| read_steam_progress(&root, app));
    let unlocked = entries.next()?;
    entries.all(|other| other == unlocked).then_some(unlocked)
}

#[tauri::command]
pub async fn game_achievements(app: u32, id: String) -> Result<Achievements, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let items = catalog(app).ok_or("Katalog achievement Steam belum tersedia.")?;
        let (unlocked, progress_hint) = if id == format!("steam-{app}") {
            (steam_progress(app), None)
        } else {
            match standalone_progress(&id, app) {
                Ok(items) => (Some(items), None),
                Err(hint) => (None, Some(hint)),
            }
        };
        let progress_candidates = if !items.is_empty() && progress_hint.is_some() {
            progress_candidates(crate::launch::achievement_search_roots(&id))
        } else {
            BTreeSet::new()
        };
        Ok(Achievements {
            progress_available: unlocked.is_some(),
            progress_hint,
            progress_candidates,
            items: items
                .into_iter()
                .map(|definition| Row {
                    unlocked: unlocked.as_ref().map(|ids| ids.contains(&definition.id)),
                    definition,
                })
                .collect(),
        })
    })
    .await
    .map_err(|_| "Daftar achievement gagal dimuat.")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_the_requested_public_catalog_and_builds_steam_icons() {
        let records = serde_json::json!({
            "queries": [{
                "queryKey": ["achievements", 292030, "schema_v2"],
                "state": {"data": {"appid": 292030, "groups": [{"achievements": [
                    {"api_name":"WIN", "name":"First victory", "description":"Win a duel.",
                     "icon_achieved":"1234567890123456789012345678901234567890.jpg",
                     "icon_unachieved":"../../other.jpg"},
                    {"api_name":"ARCHIVE", "name":"Archived", "archived":true}
                ]}]}}
            }]
        });
        let ssr = serde_json::json!({"renderContext":{"queryData":records.to_string()}});
        let html = format!("<script id=\"valve-ssr-data\">{ssr}</script>");
        let items = public_catalog(&html, 292030).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].description, "Win a duel.");
        assert!(items[0].icon.as_deref().unwrap().contains("/292030/"));
        assert!(items[0].locked_icon.is_none());
        assert!(public_catalog(&html, 4115450).is_none());
    }

    #[test]
    fn reads_earned_bits_for_the_most_recent_local_steam_profile() {
        use std::fs;

        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path();
        let stats = root.join("appcache/stats");
        fs::create_dir_all(&stats).unwrap();
        fs::create_dir(root.join("config")).unwrap();
        fs::write(
            root.join("config/loginusers.vdf"),
            r#"
            "users" {
                "76561197960265729" { "MostRecent" "0" }
                "76561197960265730" { "MostRecent" "1" }
            }
        "#,
        )
        .unwrap();
        let mut schema = b"\x00".to_vec();
        schema.extend_from_slice(b"292030\0\x00stats\0");
        schema.extend_from_slice(b"\x001\0\x00bits\0");
        schema.extend_from_slice(b"\x000\0\x01name\0LOCKED\0\x08");
        schema.extend_from_slice(b"\x0031\0\x01name\0WIN\0\x08");
        schema.extend_from_slice(b"\x08\x08\x08\x08\x08");
        fs::write(stats.join("UserGameStatsSchema_292030.bin"), schema).unwrap();
        let mut user_stats = b"\x00cache\0\x001\0\x02data\0".to_vec();
        user_stats.extend_from_slice(&(1u32 << 31).to_le_bytes());
        user_stats.extend_from_slice(b"\x08\x08\x08");
        fs::write(stats.join("UserGameStats_2_292030.bin"), user_stats).unwrap();
        assert_eq!(
            read_steam_progress(root, 292030),
            Some(HashSet::from(["WIN".into()]))
        );
        assert!(read_steam_progress(root, 4115450).is_none());
    }
}
