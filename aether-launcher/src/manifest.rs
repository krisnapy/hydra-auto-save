//! Linux save discovery. Remote input is data only. Never execute launch or registry rules.
use crate::save_locations::{SaveLocation, Source};
use rusqlite::{params, Connection, OpenFlags};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const URL:&str="https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/refs/heads/data/data/manifest.yaml";
const DAY: Duration = Duration::from_secs(86400);
const MAX: u64 = 40 * 1024 * 1024;
const SEED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/seed.gz"));

#[derive(Default, Deserialize)]
#[serde(default)]
struct Game {
    files: BTreeMap<String, Rule>,
    steam: Steam,
    id: Ids,
    alias: Option<String>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Steam {
    id: Option<u32>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Ids {
    #[serde(rename = "steamExtra")]
    extra: Vec<u32>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Rule {
    tags: Vec<String>,
    when: Vec<Filter>,
}
#[derive(Deserialize)]
struct Filter {
    os: Option<String>,
    store: Option<String>,
}

fn normalized(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn index(path: &Path, bytes: &[u8], etag: &str, min: usize) -> Result<()> {
    if bytes.len() as u64 > MAX {
        return Err("manifest too large".into());
    }
    let games: BTreeMap<String, Game> = serde_yaml::from_slice(bytes)?;
    let temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    let mut db = Connection::open(temp.path())?;
    let tx = db.transaction()?;
    tx.execute_batch(
        "CREATE TABLE meta(etag TEXT);CREATE TABLE rules(k TEXT,path TEXT,os TEXT,steam INTEGER);",
    )?;
    tx.execute("INSERT INTO meta VALUES (?)", [etag])?;
    let mut count = 0;
    {
        let mut insert = tx.prepare("INSERT INTO rules VALUES (?,?,?,?)")?;
        for (title, g) in &games {
            let g = g.alias.as_ref().and_then(|a| games.get(a)).unwrap_or(g);
            let mut keys = vec![format!("t{}", normalized(title))];
            if g.alias.is_none() {
                keys.extend(
                    g.steam
                        .id
                        .iter()
                        .chain(&g.id.extra)
                        .map(|id| format!("s{id}")),
                );
            }
            let mut matched = false;
            for (pattern, rule) in &g.files {
                if pattern.len() > 512
                    || (!rule.tags.is_empty() && !rule.tags.iter().any(|t| t == "save"))
                {
                    continue;
                }
                let any = Filter {
                    os: None,
                    store: None,
                };
                let filters = if rule.when.is_empty() {
                    std::slice::from_ref(&any)
                } else {
                    &rule.when[..]
                };
                for f in filters {
                    let os = f.os.as_deref().unwrap_or("");
                    if !matches!(os, "" | "linux" | "windows")
                        || !matches!(f.store.as_deref(), None | Some("steam"))
                    {
                        continue;
                    }
                    for key in &keys {
                        insert.execute(params![key, pattern, os, f.store.is_some()])?;
                    }
                    matched = true;
                }
            }
            count += matched as usize;
        }
    }
    if count < min {
        return Err("incomplete manifest".into());
    }
    tx.execute_batch("CREATE INDEX lookup ON rules(k)")?;
    tx.commit()?;
    drop(db);
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}
fn file(data: &Path) -> PathBuf {
    data.join("aether-launcher/manifest-v1.sqlite")
}
fn open(path: &Path) -> Option<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.query_row("SELECT etag FROM meta", [], |r| r.get::<_, String>(0))
        .ok()?;
    Some(db)
}
pub fn database(data: &Path) -> Option<Connection> {
    let path = file(data);
    if let Some(db) = open(&path) {
        return Some(db);
    }
    if SEED.is_empty() {
        return None;
    }
    let dir = path.parent()?;
    fs::create_dir_all(dir).ok()?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).ok()?;
    std::io::copy(&mut flate2::read::GzDecoder::new(SEED), &mut tmp).ok()?;
    open(tmp.path())?;
    let _ = tmp.persist_noclobber(&path);
    open(&path)
}
fn update(data: &Path) -> Result<()> {
    let path = file(data);
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let stamp = dir.join("manifest-v1.checked");
    let etag = database(data).and_then(|db| {
        db.query_row("SELECT etag FROM meta", [], |r| r.get::<_, String>(0))
            .ok()
    });
    if etag.is_some()
        && stamp
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|age| age < DAY)
    {
        return Ok(());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut req = client.get(URL);
    if let Some(tag) = etag.filter(|t| !t.is_empty()) {
        req = req.header("If-None-Match", tag)
    }
    let res = req.send()?;
    match res.status().as_u16() {
        304 => {}
        200 => {
            let tag = res
                .headers()
                .get("etag")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned();
            let mut bytes = vec![];
            res.take(MAX + 1).read_to_end(&mut bytes)?;
            index(&path, &bytes, &tag, 5000)?;
        }
        _ => return Err("manifest unavailable".into()),
    }
    fs::write(stamp, [])?;
    Ok(())
}
pub fn start() {
    std::thread::spawn(|| {
        let Some(home) = std::env::home_dir() else {
            return;
        };
        let data = crate::linux::xdg("XDG_DATA_HOME", &home.join(".local/share"));
        loop {
            if crate::launch::playing() {
                std::thread::sleep(Duration::from_secs(300));
                continue;
            }
            if let Err(e) = update(&data) {
                eprintln!("Manifest: {e}")
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

pub struct Context<'a> {
    pub native: [&'a Path; 3],
    pub libraries: &'a BTreeSet<PathBuf>,
    pub profiles: &'a [(u32, PathBuf)],
}
impl Context<'_> {
    pub fn find(
        &self,
        db: &Connection,
        title: &str,
        id: Option<u32>,
        root: &Path,
        private: &Path,
    ) -> Vec<SaveLocation> {
        let Ok(mut stmt) =
            db.prepare("SELECT DISTINCT path,os,steam FROM rules WHERE k=? LIMIT 128")
        else {
            return vec![];
        };
        let mut rules = vec![];
        for key in id
            .map(|i| format!("s{i}"))
            .into_iter()
            .chain([format!("t{}", normalized(title))])
        {
            if let Ok(rows) = stmt.query_map([key], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, bool>(2)?,
                ))
            }) {
                rules.extend(rows.flatten());
            }
            if !rules.is_empty() {
                break;
            }
        }
        if rules.is_empty() {
            return vec![];
        }
        let [home, data, config] = self.native;
        let mut roots = vec![
            ("<base>", root.to_owned(), ""),
            ("<home>", home.to_owned(), "linux"),
            ("<xdgData>", data.to_owned(), "linux"),
            ("<xdgConfig>", config.to_owned(), "linux"),
        ];
        let mut prefixes = vec![
            private.join("umu"),
            private.join("wine"),
            private.join("pfx"),
        ];
        if let Some(i) = id {
            prefixes.extend(
                self.libraries
                    .iter()
                    .map(|lib| lib.join(format!("steamapps/compatdata/{i}/pfx"))),
            );
            for (_, profile) in self.profiles.iter().take(32) {
                roots.push(("<root>/userdata/<storeUserId>", profile.clone(), ""));
            }
        }
        for prefix in prefixes {
            let users = prefix.join("drive_c/users");
            if !crate::save_locations::inside(&prefix, &users) {
                continue;
            }
            for e in fs::read_dir(users).into_iter().flatten().take(16).flatten() {
                if !e.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                for (token, dir) in [
                    ("<home>", ""),
                    ("<winAppData>", "AppData/Roaming"),
                    ("<winLocalAppData>", "AppData/Local"),
                    ("<winLocalAppDataLow>", "AppData/LocalLow"),
                    ("<winDocuments>", "Documents"),
                    ("<winDocuments>", "My Documents"),
                    ("<winSavedGames>", "Saved Games"),
                ] {
                    let p = e.path().join(dir);
                    if crate::save_locations::inside(&prefix, &p) {
                        roots.push((token, p, "windows"))
                    }
                }
            }
        }
        let mut found = BTreeSet::new();
        let mut budget = 8192;
        for (pattern, os, steam) in rules {
            if steam && id.is_none() {
                continue;
            }
            for (token, base, system) in &roots {
                if !os.is_empty() && !system.is_empty() && os != *system {
                    continue;
                }
                let Some(tail) = pattern
                    .strip_prefix(token)
                    .and_then(|s| s.strip_prefix('/'))
                else {
                    continue;
                };
                if *token == "<root>/userdata/<storeUserId>"
                    && !id.is_some_and(|i| tail.starts_with(&format!("{i}/")))
                {
                    continue;
                }
                let tail = tail.replace("<storeUserId>", "*");
                let parts: Vec<_> = tail.split('/').collect();
                if parts.len() > 16
                    || parts[0].contains(['*', '?', '['])
                    || parts.iter().any(|p| {
                        p.is_empty()
                            || p.starts_with('.')
                            || p.contains(['<', '>', '\\', ':', '\0'])
                            || *p == "**"
                    })
                {
                    continue;
                }
                // Shared roots must never become backup targets.
                if *token == "<home>"
                    && matches!(
                        parts[0],
                        "Documents"
                            | "AppData"
                            | "Downloads"
                            | "Desktop"
                            | "Saved Games"
                            | "Pictures"
                            | "Music"
                            | "Videos"
                    )
                {
                    continue;
                }
                walk(base, base, &parts, &mut budget, &mut found);
            }
        }
        found
            .into_iter()
            .map(|directory| SaveLocation {
                directory,
                profile: None,
                source: Source::Manifest,
            })
            .collect()
    }
}
fn walk(base: &Path, dir: &Path, parts: &[&str], budget: &mut usize, out: &mut BTreeSet<PathBuf>) {
    if *budget == 0 || out.len() >= 64 {
        return;
    }
    *budget -= 1;
    let Some((part, rest)) = parts.split_first() else {
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.take((*budget).min(512)).flatten() {
                *budget -= 1;
                if e.file_type().is_ok_and(|t| t.is_file())
                    && e.metadata().is_ok_and(|m| m.len() > 0)
                {
                    if let Ok(c) = dir.canonicalize() {
                        out.insert(c);
                    }
                    break;
                }
            }
        }
        return;
    };
    let mut paths = Vec::new();
    if part.contains(['*', '?', '[']) {
        let Ok(p) = glob::Pattern::new(part) else {
            return;
        };
        if part.matches('*').count() > 2 {
            return;
        }
        for e in fs::read_dir(dir)
            .into_iter()
            .flatten()
            .take((*budget).min(1024))
            .flatten()
        {
            *budget -= 1;
            if e.file_name()
                .to_str()
                .is_some_and(|n| !n.starts_with('.') && p.matches(n))
            {
                paths.push(e.path())
            }
        }
    } else {
        paths.push(dir.join(part))
    }
    for path in paths {
        let Ok(meta) = path.symlink_metadata() else {
            continue;
        };
        if meta.is_dir() {
            walk(base, &path, rest, budget, out)
        } else if meta.is_file() && meta.len() > 0 && rest.is_empty() && dir != base {
            if let Ok(c) = dir.canonicalize() {
                out.insert(c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_seed() {
        let Some(input) = std::env::var_os("AETHER_YAML") else {
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("db");
        index(&path, &fs::read(input).unwrap(), "", 5000).unwrap();
        let db = open(&path).unwrap();
        assert!(
            db.query_row("SELECT count(*) FROM rules WHERE k='s292030'", [], |r| {
                r.get::<_, usize>(0)
            })
            .unwrap()
                > 0
        );
        let mut gzip = flate2::write::GzEncoder::new(
            fs::File::create("target/seed.gz").unwrap(),
            flate2::Compression::default(),
        );
        std::io::copy(&mut fs::File::open(path).unwrap(), &mut gzip).unwrap();
        gzip.finish().unwrap();
    }
    #[test]
    fn hybrid() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let db = dir.join("db");
        index(
            &db,
            br#"Example:
  steam: {id: 123}
  files:
    <xdgData>/Game/Profiles/*/*.xyz: {when: [{os: linux}]}
    <winLocalAppData>/Project/Saved/*.sav: {tags: [save]}
    <base>/config: {tags: [config]}
    <base>/../../etc: {}
    <base>/link/*.xyz: {}
    <home>/.ssh: {}
    <home>/Documents: {}
    <base>/empty: {}
    <base>/unsupported: {when: [{os: mac}]}
"#,
            "old",
            1,
        )
        .unwrap();
        for name in [
            "Game/Profiles/42/p.xyz",
            "umu/drive_c/users/user/AppData/Local/Project/Saved/p.sav",
            "config/file",
            "Documents/file",
            ".ssh/file",
            "unsupported/1",
            "other/a.xyz",
        ] {
            let p = dir.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "x").unwrap();
        }
        std::os::unix::fs::symlink(dir.join("other"), dir.join("link")).unwrap();
        assert!(index(&db, b"{", "bad", 1).is_err());
        assert!(index(&db, b"{}", "bad", 1).is_err());
        let db = open(&db).unwrap();
        let ctx = Context {
            native: [dir; 3],
            libraries: &BTreeSet::new(),
            profiles: &[],
        };
        for (title, id) in [("unknown", Some(123)), ("EX-ample", None)] {
            let results = ctx.find(&db, title, id, dir, dir);
            assert_eq!(results.len(), 2, "{results:?}");
            assert!(results.iter().any(|r| r.directory.ends_with("Profiles/42")));
            assert!(results
                .iter()
                .any(|r| r.directory.ends_with("Project/Saved")));
        }
    }
}
