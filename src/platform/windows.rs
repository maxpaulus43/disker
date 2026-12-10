use super::DirEntry;
use crate::drives::Drive;
use crate::model::{Tree, Volume};
use crate::scan::Progress;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, SYSTEMTIME};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo, GetDiskFreeSpaceExW,
    GetDriveTypeW, GetFileInformationByHandleEx, GetLogicalDrives, GetVolumeInformationW, OPEN_EXISTING,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::{FO_DELETE, SHFILEOPSTRUCTW, SHFileOperationW, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

pub const FILE_MANAGER: &str = "Explorer";
pub const TRASH_NAME: &str = "Recycle Bin";
pub const TRASH_PHRASE: &str = "the Recycle Bin";

const FOF_SILENT: u16 = 0x0004;
const FOF_NOCONFIRMATION: u16 = 0x0010;
const FOF_ALLOWUNDO: u16 = 0x0040;
const FOF_NOERRORUI: u16 = 0x0400;
const SW_SHOWNORMAL: i32 = 1;
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const BUFFER_WORDS: usize = 16 * 1024;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct WalkScope;

pub fn configure_app_icon() {
    rune::set_app_icon_resource(1);
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

fn extended(path: &Path) -> Vec<u16> {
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

fn same(a: &Path, b: &Path) -> bool {
    let trim = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_ascii_lowercase();
    trim(a) == trim(b)
}

pub fn is_protected(path: &Path) -> bool {
    if path.parent().is_none() || root_of(path).is_some() {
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

pub fn volume(root: &str) -> Option<Volume> {
    let path = wide(root);
    let (mut total, mut free) = (0u64, 0u64);
    let ok = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) };
    (ok != 0).then_some(Volume { total, free })
}

fn describe(root: &str) -> Option<Drive> {
    let path = wide(root);
    let kind = unsafe { GetDriveTypeW(path.as_ptr()) };
    if kind != DRIVE_FIXED && kind != DRIVE_REMOVABLE {
        return None;
    }
    let mut label = [0u16; 261];
    let mut filesystem = [0u16; 261];
    let ok = unsafe {
        GetVolumeInformationW(
            path.as_ptr(),
            label.as_mut_ptr(),
            label.len() as u32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            filesystem.as_mut_ptr(),
            filesystem.len() as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    let volume = volume(root)?;
    let text = |buffer: &[u16]| String::from_utf16_lossy(&buffer[..buffer.iter().position(|&c| c == 0).unwrap_or(0)]);
    let label = text(&label);
    Some(Drive {
        root: root.to_string(),
        label: if label.is_empty() { "Local Disk".to_string() } else { label },
        filesystem: text(&filesystem),
        total: volume.total,
        free: volume.free,
    })
}

pub fn list_drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|bit| mask & (1 << bit) != 0).filter_map(|bit| describe(&format!("{}:\\", (b'A' + bit) as char))).collect()
}

pub fn root_of(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    let is_root = bytes.len() <= 3 && bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    is_root.then(|| format!("{}:\\", (bytes[0] as char).to_ascii_uppercase()))
}

pub fn supports_fast_scan(drive: &Drive) -> bool {
    drive.filesystem.eq_ignore_ascii_case("NTFS")
}

pub fn fast_scan(root: &str, progress: &Arc<Progress>) -> Result<Tree, String> {
    crate::scan::mft::scan(root, progress)
}

pub fn walk_scope(_root: &Path) -> WalkScope {
    WalkScope
}

pub fn read_entries(_scope: &WalkScope, path: &Path) -> Option<Vec<DirEntry>> {
    let wide = extended(path);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut buffer = vec![0u64; BUFFER_WORDS];
    let mut entries = Vec::new();
    let mut class = FileIdBothDirectoryRestartInfo;
    loop {
        let ok = unsafe { GetFileInformationByHandleEx(handle, class, buffer.as_mut_ptr().cast(), (buffer.len() * 8) as u32) };
        if ok == 0 {
            break;
        }
        class = FileIdBothDirectoryInfo;
        let base = buffer.as_ptr().cast::<u8>();
        let mut offset = 0usize;
        loop {
            let info = unsafe { &*base.add(offset).cast::<FILE_ID_BOTH_DIR_INFO>() };
            let length = info.FileNameLength as usize / 2;
            let name = unsafe { std::slice::from_raw_parts(info.FileName.as_ptr(), length) };
            let dots = name == [46] || name == [46, 46];
            if !dots {
                entries.push(DirEntry {
                    name: String::from_utf16_lossy(name),
                    directory: info.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
                    skip: info.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0,
                    allocated: info.AllocationSize.max(0) as u64,
                    file_id: info.FileId as u64,
                });
            }
            if info.NextEntryOffset == 0 {
                break;
            }
            offset += info.NextEntryOffset as usize;
        }
    }
    unsafe { CloseHandle(handle) };
    Some(entries)
}

pub fn crash_log_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Disker").join("crash.log"))
}

pub fn local_timestamp() -> String {
    let mut time: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut time) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond)
}

pub fn show_crash_dialog(detail: &str) {
    let (detail, title) = (wide(detail), wide("Disker"));
    unsafe { MessageBoxW(std::ptr::null_mut(), detail.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

pub fn fetch_url(url: &str) -> Option<String> {
    let curl = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join("curl.exe");
    let output = Command::new(curl)
        .args(["--silent", "--max-time", "8", "--header", "User-Agent: disker-update-check", "--header", "Accept: application/vnd.github+json"])
        .arg(url)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    String::from_utf8(output.stdout).ok()
}

pub fn needs_disk_permission() -> bool {
    false
}

pub fn open_disk_permission_settings() {}
