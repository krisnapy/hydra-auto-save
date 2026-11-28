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
