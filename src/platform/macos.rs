use super::DirEntry;
use crate::drives::Drive;
use crate::model::{Tree, Volume};
use crate::scan::Progress;
use std::ffi::{CStr, CString};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

pub const FILE_MANAGER: &str = "Finder";
pub const TRASH_NAME: &str = "Trash";
pub const TRASH_PHRASE: &str = "the Trash";

pub struct WalkScope {
    root_is_slash: bool,
    root_dev: u64,
}

pub fn configure_app_icon() {}

pub fn is_elevated() -> bool {
    false
}

pub fn relaunch_elevated(_arguments: &str) -> bool {
    false
}

pub fn recycle(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| e.to_string())
}

fn normalized(path: &Path) -> String {
    let text = path.to_string_lossy();
    let trimmed = text.trim_end_matches('/');
    if trimmed.is_empty() { "/".to_string() } else { trimmed.to_string() }
}

pub fn is_protected(path: &Path) -> bool {
    if path.parent().is_none() || root_of(path).is_some() {
        return true;
    }
    let current = normalized(path);
    let mut guarded = vec![
        "/".to_string(),
        "/System".to_string(),
        "/Library".to_string(),
        "/Applications".to_string(),
        "/Users".to_string(),
        "/Volumes".to_string(),
        "/bin".to_string(),
        "/sbin".to_string(),
        "/usr".to_string(),
        "/private".to_string(),
        "/private/etc".to_string(),
        "/private/var".to_string(),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        guarded.push(normalized(&PathBuf::from(home)));
    }
    guarded.iter().any(|guard| guard == &current)
}

fn cstr_text(bytes: &[libc::c_char]) -> String {
    unsafe { CStr::from_ptr(bytes.as_ptr()) }.to_string_lossy().into_owned()
}

fn boot_volume_label() -> String {
    if let Ok(entries) = std::fs::read_dir("/Volumes") {
        for entry in entries.flatten() {
            if let Ok(target) = std::fs::read_link(entry.path())
                && target == Path::new("/")
                && let Some(name) = entry.file_name().to_str()
            {
                return name.to_string();
            }
        }
    }
    "Macintosh HD".to_string()
}

fn format_filesystem(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "apfs" => "APFS".to_string(),
        "hfs" => "HFS+".to_string(),
        "exfat" => "exFAT".to_string(),
        "msdos" => "FAT".to_string(),
        "ntfs" => "NTFS".to_string(),
        other => other.to_ascii_uppercase(),
    }
}

pub fn volume(root: &str) -> Option<Volume> {
    let path = CString::new(root).ok()?;
    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::statfs(path.as_ptr(), &mut stat) };
    if ok != 0 {
        return None;
    }
    let block = stat.f_bsize as u64;
    Some(Volume { total: stat.f_blocks.saturating_mul(block), free: stat.f_bavail.saturating_mul(block) })
}

pub fn list_drives() -> Vec<Drive> {
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if count <= 0 {
        return Vec::new();
    }
    let mut stats: Vec<libc::statfs> = vec![unsafe { std::mem::zeroed() }; count as usize];
    let size = (stats.len() * std::mem::size_of::<libc::statfs>()) as libc::c_int;
    let filled = unsafe { libc::getfsstat(stats.as_mut_ptr(), size, libc::MNT_NOWAIT) };
    if filled <= 0 {
        return Vec::new();
    }
    let mut drives = Vec::new();
    for entry in &stats[..filled as usize] {
        let flags = entry.f_flags as i32;
        if flags & libc::MNT_DONTBROWSE != 0 || flags & libc::MNT_LOCAL == 0 {
            continue;
        }
        let mount = cstr_text(&entry.f_mntonname);
        if mount != "/" && !mount.starts_with("/Volumes/") {
            continue;
        }
        let label = if mount == "/" {
            boot_volume_label()
        } else {
            Path::new(&mount).file_name().and_then(|n| n.to_str()).unwrap_or(&mount).to_string()
        };
        let block = entry.f_bsize as u64;
        drives.push(Drive {
            root: mount,
            label,
            filesystem: format_filesystem(&cstr_text(&entry.f_fstypename)),
            total: entry.f_blocks.saturating_mul(block),
            free: entry.f_bavail.saturating_mul(block),
        });
    }
    drives.sort_by(|a, b| (a.root != "/").cmp(&(b.root != "/")).then_with(|| a.label.cmp(&b.label)));
    drives
}

pub fn root_of(path: &Path) -> Option<String> {
    let current = normalized(path);
    if current == "/" {
        return Some("/".to_string());
    }
    list_drives().into_iter().find(|drive| drive.root == current).map(|drive| drive.root)
}

pub fn supports_fast_scan(_drive: &Drive) -> bool {
    false
}

pub fn fast_scan(_root: &str, _progress: &Arc<Progress>) -> Result<Tree, String> {
    Err("Fast scan is not available on macOS".to_string())
}

pub fn walk_scope(root: &Path) -> WalkScope {
    let root_is_slash = normalized(root) == "/";
    let root_dev = std::fs::symlink_metadata(root).map(|meta| meta.dev()).unwrap_or(0);
    WalkScope { root_is_slash, root_dev }
}

fn is_virtual_root_dir(path: &Path) -> bool {
    matches!(path.to_str(), Some("/dev" | "/Volumes" | "/System/Volumes"))
}

fn unique_file_id(dev: u64, ino: u64) -> u64 {
    let mixed = dev.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ ino.rotate_left(17);
    if mixed == 0 { 1 } else { mixed }
}

pub fn read_entries(scope: &WalkScope, path: &Path) -> Option<Vec<DirEntry>> {
    let reader = std::fs::read_dir(path).ok()?;
    let mut entries = Vec::new();
    for item in reader.flatten() {
        let entry_path = item.path();
        let Ok(meta) = std::fs::symlink_metadata(&entry_path) else { continue };
        let file_type = meta.file_type();
        let directory = file_type.is_dir();
        let skip = file_type.is_symlink()
            || (directory && scope.root_dev != 0 && meta.dev() != scope.root_dev)
            || (directory && scope.root_is_slash && is_virtual_root_dir(&entry_path));
        let allocated = if directory { 0 } else { meta.blocks().saturating_mul(512) };
        let file_id = if !directory && meta.nlink() > 1 { unique_file_id(meta.dev(), meta.ino()) } else { 0 };
        entries.push(DirEntry {
            name: item.file_name().to_string_lossy().into_owned(),
            directory,
            skip,
            allocated,
            file_id,
        });
    }
    Some(entries)
}

pub fn crash_log_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library").join("Logs").join("Disker").join("crash.log"))
}

pub fn local_timestamp() -> String {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&now, &mut tm) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

pub fn show_crash_dialog(detail: &str) {
    let _ = Command::new("/usr/bin/osascript")
        .args(["-e", "on run argv\ndisplay alert \"Disker\" message (item 1 of argv) as critical\nend run", "--", detail])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn fetch_url(url: &str) -> Option<String> {
    let output = Command::new("/usr/bin/curl")
        .args(["--silent", "--max-time", "8", "--header", "User-Agent: disker-update-check", "--header", "Accept: application/vnd.github+json"])
        .arg(url)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8(output.stdout).ok()
}

pub fn needs_disk_permission() -> bool {
    std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_err()
}

pub fn open_disk_permission_settings() {
    let _ = Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
