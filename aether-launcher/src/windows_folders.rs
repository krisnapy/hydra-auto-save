pub fn known_folder(id: &windows_sys::core::GUID) -> std::io::Result<std::path::PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr};
    use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::SHGetKnownFolderPath};

    let mut raw = ptr::null_mut();
    // A zero flag value requests the current path, including Windows redirection.
    let result = unsafe { SHGetKnownFolderPath(id, 0, ptr::null_mut(), &mut raw) };
    let path = if result < 0 || raw.is_null() {
        Err(std::io::Error::other(format!(
            "Windows Known Folder 0x{:08X}",
            result as u32
        )))
    } else {
        let mut length = 0;
        unsafe {
            while *raw.add(length) != 0 {
                length += 1;
            }
            Ok(OsString::from_wide(std::slice::from_raw_parts(raw, length)).into())
        }
    };
    unsafe { CoTaskMemFree(raw.cast()) };
    path
}

pub fn save_folders() -> crate::save_locations::Folders {
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_Documents, FOLDERID_LocalAppData, FOLDERID_LocalAppDataLow, FOLDERID_ProgramData,
        FOLDERID_RoamingAppData, FOLDERID_SavedGames,
    };

    crate::save_locations::Folders {
        documents: known_folder(&FOLDERID_Documents).ok(),
        roaming: known_folder(&FOLDERID_RoamingAppData).ok(),
        local: known_folder(&FOLDERID_LocalAppData).ok(),
        local_low: known_folder(&FOLDERID_LocalAppDataLow).ok(),
        saved_games: known_folder(&FOLDERID_SavedGames).ok(),
        program_data: known_folder(&FOLDERID_ProgramData).ok(),
    }
}

pub fn steam_root() -> Option<std::path::PathBuf> {
    use windows_sys::Win32::{
        System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_SUBKEY_WOW6432KEY},
        UI::Shell::FOLDERID_ProgramFilesX86,
    };

    [
        registry_text(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath", 0)
            .map(std::path::PathBuf::from),
        registry_text(
            HKEY_LOCAL_MACHINE,
            "Software\\Valve\\Steam",
            "InstallPath",
            RRF_SUBKEY_WOW6432KEY,
        )
        .map(std::path::PathBuf::from),
        known_folder(&FOLDERID_ProgramFilesX86)
            .ok()
            .map(|path| path.join("Steam")),
    ]
    .into_iter()
    .flatten()
    .find(|path| path.is_absolute() && path.join("steamapps").is_dir())
}

fn registry_text(
    key: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    value: &str,
    flags: u32,
) -> Option<std::ffi::OsString> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr};
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};

    let subkey: Vec<_> = subkey.encode_utf16().chain([0]).collect();
    let value: Vec<_> = value.encode_utf16().chain([0]).collect();
    let mut byte_count = 0;
    let status = unsafe {
        RegGetValueW(
            key,
            subkey.as_ptr(),
            value.as_ptr(),
            flags | RRF_RT_REG_SZ,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut byte_count,
        )
    };
    if status != 0 || byte_count == 0 || byte_count > 65536 {
        return None;
    }
    let mut buffer = vec![0u16; (byte_count as usize).div_ceil(2)];
    let status = unsafe {
        RegGetValueW(
            key,
            subkey.as_ptr(),
            value.as_ptr(),
            flags | RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut byte_count,
        )
    };
    if status != 0 {
        return None;
    }
    let end = buffer.iter().position(|unit| *unit == 0)?;
    (end > 0).then(|| OsString::from_wide(&buffer[..end]))
}

pub fn gog_installations() -> Vec<crate::stores::Installation> {
    use std::{collections::BTreeMap, path::PathBuf, ptr};
    use windows_sys::Win32::{
        Foundation::ERROR_NO_MORE_ITEMS,
        System::Registry::{
            RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_READ,
            KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        },
    };

    let subkey: Vec<_> = "Software\\GOG.com\\Games"
        .encode_utf16()
        .chain([0])
        .collect();
    let mut games = BTreeMap::new();
    for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
        let mut key = ptr::null_mut();
        if unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                subkey.as_ptr(),
                0,
                KEY_READ | view,
                &mut key,
            )
        } != 0
        {
            continue;
        }
        for index in 0.. {
            let mut buffer = [0u16; 256];
            let mut len = buffer.len() as u32;
            let status = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    buffer.as_mut_ptr(),
                    &mut len,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status != 0 {
                break;
            }
            let Ok(id) = String::from_utf16(&buffer[..len as usize]) else {
                continue;
            };
            if id.parse::<u64>().is_err() {
                continue;
            }
            let (Some(path), Some(title)) = (
                registry_text(key, &id, "path", 0),
                registry_text(key, &id, "gameName", 0),
            ) else {
                continue;
            };
            let directory = PathBuf::from(path);
            let title = title.to_string_lossy().trim().to_owned();
            if let Some(game) = crate::stores::gog_installation(&id, title, directory) {
                games.entry(id).or_insert(game);
            }
        }
        unsafe { RegCloseKey(key) };
    }
    games.into_values().collect()
}
