use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::{FO_DELETE, SHFILEOPSTRUCTW, SHFileOperationW, ShellExecuteW};

const FOF_SILENT: u16 = 0x0004;
const FOF_NOCONFIRMATION: u16 = 0x0010;
const FOF_ALLOWUNDO: u16 = 0x0040;
const FOF_NOERRORUI: u16 = 0x0400;
const SW_SHOWNORMAL: i32 = 1;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

pub fn extended(path: &Path) -> Vec<u16> {
    let text = path.to_string_lossy();
    if text.starts_with("\\\\?\\") {
        wide_path(path)
    } else if let Some(share) = text.strip_prefix("\\\\") {
        wide(&format!("\\\\?\\UNC\\{share}"))
    } else {
        wide(&format!("\\\\?\\{text}"))
    }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut returned = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

pub fn relaunch_elevated(arguments: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = wide_path(&exe);
    let verb = wide("runas");
    let arguments = wide(arguments);
    let result = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), exe.as_ptr(), arguments.as_ptr(), std::ptr::null(), SW_SHOWNORMAL) };
    result as usize > 32
}

pub fn recycle(path: &Path) -> Result<(), String> {
    let mut from = wide_path(path);
    from.push(0);
    let mut operation: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    operation.wFunc = FO_DELETE as u32;
    operation.pFrom = from.as_ptr();
    operation.fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI;
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code != 0 {
        return Err(format!("Recycle Bin refused it (code {code:#x})"));
    }
    if operation.fAnyOperationsAborted != 0 {
        return Err("the operation was aborted".to_string());
    }
    if path.symlink_metadata().is_ok() {
        return Err("it is still on disk".to_string());
    }
    Ok(())
}

pub fn erase(path: &Path) -> Result<(), String> {
    let metadata = path.symlink_metadata().map_err(|e| e.to_string())?;
    let result = if metadata.is_dir() && !metadata.file_type().is_symlink() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    result.map_err(|e| e.to_string())
}

fn same(a: &Path, b: &Path) -> bool {
    let trim = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_ascii_lowercase();
    trim(a) == trim(b)
}

pub fn is_protected(path: &Path) -> bool {
    if path.parent().is_none() || crate::drives::root_of(path).is_some() {
        return true;
    }
    let mut guarded: Vec<PathBuf> = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "USERPROFILE"]
        .iter()
        .filter_map(|name| std::env::var_os(name).map(PathBuf::from))
        .collect();
    if let Some(users) = guarded.last().and_then(|profile| profile.parent()).map(Path::to_path_buf) {
        guarded.push(users);
    }
    let drive = path.components().next().map(|c| PathBuf::from(c.as_os_str())).unwrap_or_default();
    for name in ["Windows", "Program Files", "Program Files (x86)", "ProgramData", "Users"] {
        guarded.push(PathBuf::from(format!("{}\\{name}", drive.display())));
    }
    guarded.iter().any(|guard| same(guard, path))
}
