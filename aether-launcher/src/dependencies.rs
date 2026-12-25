//! Read only PE headers and import descriptors. Never execute bundled setup programs.
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

fn block<const N: usize>(f: &mut File, pos: u64) -> Option<[u8; N]> {
    let mut b = [0; N];
    f.seek(SeekFrom::Start(pos)).ok()?;
    f.read_exact(&mut b).ok()?;
    Some(b)
}
fn word(b: &[u8]) -> u64 {
    u16::from_le_bytes([b[0], b[1]]) as u64
}
fn dword(b: &[u8]) -> u64 {
    word(b) + (word(&b[2..]) << 16)
}

fn imports(path: &Path) -> Option<(bool, Vec<String>)> {
    let mut f = File::open(path).ok()?;
    let dos = block::<64>(&mut f, 0)?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let pe = dword(&dos[60..]);
    let header = block::<26>(&mut f, pe)?;
    if &header[..4] != b"PE\0\0" {
        return None;
    }
    let x64 = match word(&header[24..]) {
        0x20b => true,
        0x10b => false,
        _ => return None,
    };
    let import = dword(&block::<4>(&mut f, pe + 24 + if x64 { 120 } else { 104 })?);
    if import == 0 {
        return None;
    }
    let mut sections = vec![];
    for n in 0..word(&header[6..]).min(96) {
        let b = block::<40>(&mut f, pe + 24 + word(&header[20..]) + 40 * n)?;
        sections.push((dword(&b[12..]), dword(&b[16..]), dword(&b[20..])));
    }
    let offset = |rva: u64| {
        sections
            .iter()
            .find(|&&(start, len, _)| rva >= start && rva < start + len)
            .map(|&(start, _, pos)| pos + rva - start)
    };
    let table = offset(import)?;
    let mut dlls = vec![];
    for i in 0..512 {
        let desc = block::<20>(&mut f, table + i * 20)?;
        let name = dword(&desc[12..]);
        if name == 0 {
            break;
        }
        let b = block::<64>(&mut f, offset(name)?)?;
        if let Some(end) = b.iter().position(|&v| v == 0) {
            dlls.push(std::str::from_utf8(&b[..end]).ok()?.to_ascii_lowercase());
        }
    }
    Some((x64, dlls))
}

fn verb(dll: &str) -> Option<&'static str> {
    Some(match dll {
        "msvcp140.dll" | "msvcp140_1.dll" | "msvcp140_2.dll" | "vcruntime140.dll"
        | "vcruntime140_1.dll" | "concrt140.dll" => "vcrun2022",
        "msvcr120.dll" | "msvcp120.dll" => "vcrun2013",
        "msvcr110.dll" | "msvcp110.dll" => "vcrun2012",
        "msvcr100.dll" | "msvcp100.dll" => "vcrun2010",
        "d3dx9_43.dll" => "d3dx9_43",
        "d3dcompiler_43.dll" => "d3dcompiler_43",
        "xinput1_3.dll" => "xinput",
        _ => return None,
    })
}
fn files(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .take(20000)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .map(|v| v.to_ascii_lowercase())
        .collect()
}
fn missing(prefix: &Path, dir: &Path, x64: bool, dlls: Vec<String>) -> Vec<String> {
    let windows = prefix.join("drive_c/windows");
    let system = if !x64 && windows.join("syswow64").is_dir() {
        "syswow64"
    } else {
        "system32"
    };
    let local = files(dir);
    let installed = files(&windows.join(system));
    let done = fs::read_to_string(prefix.join("winetricks.log")).unwrap_or_default();
    dlls.iter()
        .filter_map(|dll| {
            let v = verb(dll)?;
            if local.contains(dll)
                || installed.contains(dll)
                || done.lines().any(|line| line.trim() == v)
            {
                None
            } else {
                Some(v.to_owned())
            }
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
pub fn suggest_vc(root: &Path, file: &Path, prefix: &Path) -> bool {
    if fs::read_to_string(prefix.join("winetricks.log"))
        .is_ok_and(|s| s.lines().any(|l| l.trim() == "vcrun2022"))
    {
        return false;
    }
    let bundled = [
        "_CommonRedist/vcredist",
        "_Redist",
        "Redist",
        "Engine/Extras/Redist/en-us",
    ]
    .iter()
    .any(|dir| {
        fs::read_dir(root.join(dir))
            .into_iter()
            .flatten()
            .flatten()
            .take(128)
            .any(|e| {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                n.starts_with("vc_redist")
                    || n.starts_with("vcredist")
                    || n.starts_with("ueprereq")
                    || matches!(n.as_str(), "2015" | "2017" | "2019" | "2022")
            })
    });
    let script = File::open(root.join("installscript.vdf"))
        .ok()
        .filter(|f| f.metadata().is_ok_and(|m| m.is_file()))
        .is_some_and(|f| {
            let mut s = String::new();
            let _ = f.take(131072).read_to_string(&mut s);
            let s = s.to_ascii_lowercase();
            s.contains("vc_redist") || s.contains("vcredist")
        });
    (bundled || script || root.join("Engine/Binaries/Win64").is_dir())
        && !plan(file, prefix).iter().any(|v| v == "vcrun2022")
}
pub fn plan(file: &Path, prefix: &Path) -> Vec<String> {
    if let (Some(dir), Some((x64, dlls))) = (file.parent(), imports(file)) {
        return missing(prefix, dir, x64, dlls);
    }
    vec![]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pe_imports_are_scoped_and_allowlisted() {
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("test.exe");
        let mut b = vec![0u8; 1024];
        b[..2].copy_from_slice(b"MZ");
        b[60] = 64;
        b[64..68].copy_from_slice(b"PE\0\0");
        b[70] = 1;
        b[84] = 240;
        b[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
        for (at, value) in [
            (208, 4096u32),
            (340, 4096),
            (344, 512),
            (348, 512),
            (524, 4200),
        ] {
            b[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        b[616..628].copy_from_slice(b"MSVCP140.dll");
        fs::write(&exe, b).unwrap();
        let prefix = t.path().join("prefix");
        assert_eq!(plan(&exe, &prefix), ["vcrun2022"]);
        fs::create_dir(&prefix).unwrap();
        fs::write(prefix.join("winetricks.log"), "vcrun2022\n").unwrap();
        assert!(plan(&exe, &prefix).is_empty());
        fs::write(t.path().join("MSVCP140.DLL"), "local").unwrap();
        assert!(plan(&exe, &t.path().join("other")).is_empty());
        assert_eq!(verb("setup.exe"), None);
    }
}

#[cfg(test)]
#[test]
fn unreal_is_only_a_hint_and_never_executes_setup() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path();
    let prefix = root.join("umu");
    fs::create_dir_all(root.join("Engine/Binaries/Win64")).unwrap();
    fs::create_dir(&prefix).unwrap();
    let exe = root.join("PBZ.exe");
    fs::write(&exe, b"fixture").unwrap();
    assert!(suggest_vc(root, &exe, &prefix));
    assert!(plan(&exe, &prefix).is_empty());
    fs::write(prefix.join("winetricks.log"), "vcrun2022\n").unwrap();
    assert!(!suggest_vc(root, &exe, &prefix));
}
