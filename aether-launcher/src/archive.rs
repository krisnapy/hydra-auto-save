//! Stream snapshots into a private temporary file. Never trust paths from a download.
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;

pub const LIMIT: u64 = 192 * 1024 * 1024;
const MAX_FILES: usize = 10000;
fn invalid() -> io::Error {
    io::Error::other("Paket rusak, terlalu besar, atau berisi lokasi yang tidak aman.")
}
pub fn checksum(file: &mut File) -> io::Result<String> {
    use io::Seek;
    if file.metadata()?.len() > LIMIT {
        return Err(invalid());
    }
    file.rewind()?;
    let mut h = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    file.rewind()?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
pub fn valid(name: &str) -> bool {
    let Some((stamp, hash)) = name.strip_suffix(".aev").and_then(|v| v.split_once('-')) else {
        return false;
    };
    let stamp = stamp.strip_prefix('s').unwrap_or(stamp);
    stamp.len() == 13
        && stamp.bytes().all(|v| v.is_ascii_digit())
        && hash.len() == 64
        && hash.bytes().all(|v| v.is_ascii_hexdigit())
}
fn allowed(p: &Path) -> bool {
    !p.as_os_str().is_empty()
        && p.components().count() <= 16
        && p.components().all(|c| matches!(c, Component::Normal(_)))
        && !p
            .to_string_lossy()
            .split('/')
            .any(|v| v.starts_with('.') || v.contains(['\\', ':', '\0']) || v.is_empty())
        && !matches!(
            p.extension()
                .and_then(|v| v.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "exe"
                | "dll"
                | "bat"
                | "cmd"
                | "sh"
                | "ps1"
                | "lnk"
                | "desktop"
                | "so"
                | "msi"
                | "com"
                | "vbs"
                | "scr"
                | "js"
                | "py"
        )
}

fn collect(
    root: &Path,
    dir: &Path,
    files: &mut Vec<PathBuf>,
    budget: &mut usize,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        *budget = budget.checked_sub(1).ok_or_else(invalid)?;
        let e = entry?;
        let p = e.path();
        let rel = p.strip_prefix(root).map_err(|_| invalid())?;
        let ty = e.file_type()?;
        if !allowed(rel) || ty.is_symlink() {
            continue;
        }
        if ty.is_dir() {
            collect(root, &p, files, budget)?
        } else if ty.is_file() {
            files.push(rel.to_owned())
        }
    }
    Ok(())
}
pub fn snapshot(root: &Path, dir: &Path, game: &str, safety: bool) -> io::Result<String> {
    if root.canonicalize()? != root
        || dir.canonicalize()? != dir
        || dir.starts_with(root)
        || root.starts_with(dir)
    {
        return Err(invalid());
    }
    let mut files = vec![];
    collect(root, root, &mut files, &mut 20000)?;
    if files.is_empty() {
        return Err(io::Error::other("Folder save kosong."));
    }
    if files.len() > MAX_FILES {
        return Err(invalid());
    }
    files.sort();
    let mut tmp = NamedTempFile::new_in(dir)?;
    let mut out = GzEncoder::new(&mut tmp, Compression::fast());
    writeln!(out, "Aether1-{game}")?;
    let mut remaining = 128 * 1024 * 1024u64;
    for rel in files {
        let name = rel.to_str().ok_or_else(invalid)?;
        if name.len() > 4096 {
            return Err(invalid());
        }
        let path = root.join(rel.as_path());
        if path.canonicalize()? != path {
            return Err(invalid());
        }
        let mut f = File::open(path)?;
        let before = f.metadata()?;
        let n = before.len();
        remaining = remaining.checked_sub(n).ok_or_else(invalid)?;
        out.write_all(&(name.len() as u32).to_le_bytes())?;
        out.write_all(name.as_bytes())?;
        out.write_all(&n.to_le_bytes())?;
        if io::copy(&mut (&mut f).take(n), &mut out)? != n
            || before.modified()? != f.metadata()?.modified()?
        {
            return Err(invalid());
        }
    }
    out.write_all(&0u32.to_le_bytes())?;
    out.finish()?;
    tmp.as_file().sync_all()?;
    let hash = checksum(tmp.as_file_mut())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_millis();
    let name = format!("{}{now}-{hash}.aev", if safety { "s" } else { "" });
    tmp.persist_noclobber(dir.join(&name))
        .map_err(|e| e.error)?;
    Ok(name)
}
fn bytes<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}
pub fn validate(file: &mut File, name: &str) -> io::Result<()> {
    if !valid(name) || !name.ends_with(&format!("-{}.aev", checksum(file)?)) {
        return Err(invalid());
    }
    Ok(())
}
fn extract(file: File, stage: &Path, game: &str) -> io::Result<BTreeSet<PathBuf>> {
    let mut r = GzDecoder::new(file);
    let header = format!("Aether1-{game}\n");
    let mut b = vec![0; header.len()];
    r.read_exact(&mut b)?;
    if b != header.as_bytes() {
        return Err(invalid());
    }
    let mut list = BTreeSet::new();
    let mut remaining = 128 * 1024 * 1024u64;
    loop {
        let n = u32::from_le_bytes(bytes(&mut r)?) as usize;
        if n == 0 {
            break;
        }
        if n > 4096 || list.len() >= MAX_FILES {
            return Err(invalid());
        }
        let mut b = vec![0; n];
        r.read_exact(&mut b)?;
        let rel = PathBuf::from(String::from_utf8(b).map_err(|_| invalid())?);
        if !allowed(&rel) || !list.insert(rel.clone()) {
            return Err(invalid());
        }
        let len = u64::from_le_bytes(bytes(&mut r)?);
        remaining = remaining.checked_sub(len).ok_or_else(invalid)?;
        let path = stage.join(rel);
        fs::create_dir_all(path.parent().unwrap())?;
        let mut f = File::create_new(path)?;
        if io::copy(&mut (&mut r).take(len), &mut f)? != len {
            return Err(invalid());
        }
    }
    if list.is_empty() || r.read(&mut [0])? != 0 {
        return Err(invalid());
    }
    Ok(list)
}
pub fn restore(root: &Path, dir: &Path, game: &str, name: &str) -> io::Result<String> {
    if !valid(name) || root.canonicalize()? != root {
        return Err(invalid());
    }
    let path = dir.join(name);
    if !path.symlink_metadata()?.is_file() {
        return Err(invalid());
    }
    let mut f = File::open(path)?;
    validate(&mut f, name)?;
    let stage = tempfile::tempdir_in(root)?;
    let list = extract(f, stage.path(), game)?;
    for rel in &list {
        let mut p = root.to_owned();
        for c in rel.components() {
            p.push(c);
            match p.symlink_metadata() {
                Ok(m)
                    if (p == root.join(rel) && m.is_file())
                        || (p != root.join(rel) && m.is_dir()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => break,
                _ => return Err(invalid()),
            }
        }
    }
    let safety = snapshot(root, dir, game, true)?;
    // Keep the old files on the same filesystem until the last replacement succeeds.
    let undo = tempfile::tempdir_in(root)?;
    let mut changed = Vec::new();
    let apply = (|| -> io::Result<()> {
        for rel in list {
            let dest = root.join(&rel);
            let parent = dest.parent().unwrap();
            fs::create_dir_all(parent)?;
            if parent.canonicalize()? != parent {
                return Err(invalid());
            }
            let old = if dest.try_exists()? {
                let copy = undo.path().join(changed.len().to_string());
                fs::rename(&dest, &copy)?;
                Some(copy)
            } else {
                None
            };
            changed.push((dest.clone(), old));
            fs::rename(stage.path().join(rel), dest)?;
        }
        Ok(())
    })();
    if let Err(error) = apply {
        for (dest, old) in changed.into_iter().rev() {
            let result = match old {
                Some(copy) => fs::rename(copy, dest),
                None if dest.exists() => fs::remove_file(dest),
                _ => Ok(()),
            };
            if result.is_err() {
                let retained = undo.keep();
                return Err(io::Error::other(format!(
                    "Pemulihan terhenti. Periksa {safety} dan {}.",
                    retained.display()
                )));
            }
        }
        return Err(error);
    }
    Ok(safety)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restores_with_safety_and_rejects_wrong_game_and_tampering() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().canonicalize().unwrap();
        let root = d.join("save");
        let dir = d.join("backup");
        fs::create_dir_all(root.join("slot")).unwrap();
        fs::create_dir(&dir).unwrap();
        let f = root.join("slot/a.sav");
        fs::write(&f, "first").unwrap();
        let name = snapshot(&root, &dir, "id", false).unwrap();
        fs::write(&f, "second").unwrap();
        assert!(restore(&root, &dir, "wrong", &name).is_err());
        let safety = restore(&root, &dir, "id", &name).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"first");
        restore(&root, &dir, "id", &safety).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"second");
        fs::write(dir.join(&name), "broken").unwrap();
        assert!(restore(&root, &dir, "id", &name).is_err());
        assert_eq!(fs::read(&f).unwrap(), b"second");
    }
    #[test]
    fn rejects_unsafe_paths() {
        for p in [
            "../a",
            "/etc/passwd",
            "folder/../x",
            ".hidden",
            "game.dll",
            "C:\\bad",
        ] {
            assert!(!allowed(Path::new(p)))
        }
        assert!(!valid("../bad.aev"));
    }
}
