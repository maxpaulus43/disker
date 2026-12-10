use super::DirEntry;
use crate::drives::Drive;
use crate::model::{Tree, Volume};
use crate::scan::Progress;
use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::os::unix::fs::{DirEntryExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

pub const FILE_MANAGER: &str = "File Manager";
pub const TRASH_NAME: &str = "Trash";
pub const TRASH_PHRASE: &str = "the Trash";

const ICON: &[u8] = include_bytes!("../../assets/linux/io.github.maxpaulus43.disker.png");

pub struct WalkScope {
    foreign_mounts: HashSet<PathBuf>,
}

struct Mount {
    device: String,
    point: String,
    filesystem: String,
    source: String,
}

pub fn configure_app_icon() {
    rune::set_app_id(crate::INSTANCE);
    let _ = rune::set_app_icon(ICON);
}

pub fn is_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}

pub fn relaunch_elevated(_arguments: &str) -> bool {
    false
}

pub fn recycle(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| e.to_string())?;
    if path.symlink_metadata().is_ok() {
        return Err("it is still on disk".to_string());
    }
    Ok(())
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
    let mut guarded: Vec<String> = [
        "/bin", "/boot", "/dev", "/etc", "/home", "/lib", "/lib64", "/mnt", "/media", "/opt", "/proc", "/root", "/run", "/sbin", "/srv",
        "/sys", "/tmp", "/usr", "/usr/bin", "/usr/lib", "/usr/share", "/var", "/var/lib",
    ]
    .iter()
    .map(|guard| guard.to_string())
    .collect();
    if let Some(home) = std::env::var_os("HOME") {
        guarded.push(normalized(&PathBuf::from(home)));
    }
    guarded.contains(&current)
}

fn unescape(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'\\'
            && at + 3 < bytes.len()
            && let Ok(code) = u8::from_str_radix(&field[at + 1..at + 4], 8)
        {
            out.push(code);
            at += 4;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn mounts() -> Vec<Mount> {
    let Ok(table) = std::fs::read_to_string("/proc/self/mountinfo") else { return Vec::new() };
    table
        .lines()
        .filter_map(|line| {
            let (head, tail) = line.split_once(" - ")?;
            let head: Vec<&str> = head.split(' ').collect();
            let mut tail = tail.split(' ');
            Some(Mount {
                device: head.get(2)?.to_string(),
                point: unescape(head.get(4)?),
                filesystem: tail.next()?.to_string(),
                source: unescape(tail.next()?),
            })
        })
        .collect()
}

fn is_disk(mount: &Mount) -> bool {
    mount.source.starts_with("/dev/") && !matches!(mount.filesystem.as_str(), "squashfs" | "erofs" | "overlay")
}

fn readable(point: &str) -> bool {
    let Ok(path) = CString::new(point) else { return false };
    unsafe { libc::access(path.as_ptr(), libc::R_OK | libc::X_OK) == 0 }
}

fn format_filesystem(raw: &str) -> String {
    match raw {
        "btrfs" => "Btrfs".to_string(),
        "vfat" | "msdos" => "FAT".to_string(),
        "exfat" => "exFAT".to_string(),
        "ntfs" | "ntfs3" | "fuseblk" => "NTFS".to_string(),
        "xfs" | "zfs" | "jfs" => raw.to_ascii_uppercase(),
        "f2fs" => "F2FS".to_string(),
        other => other.to_string(),
    }
}

fn disk_label(source: &str) -> Option<String> {
    let device = std::fs::canonicalize(source).ok()?;
    std::fs::read_dir("/dev/disk/by-label").ok()?.flatten().find_map(|entry| {
        (std::fs::canonicalize(entry.path()).ok()? == device).then(|| unescape(&entry.file_name().to_string_lossy()))
    })
}

fn system_name() -> String {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    release
        .lines()
        .find_map(|line| line.strip_prefix("NAME="))
        .map(|name| name.trim_matches('"').to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Linux".to_string())
}

fn label_for(mount: &Mount) -> String {
    if let Some(label) = disk_label(&mount.source) {
        return label;
    }
    if mount.point == "/" {
        return system_name();
    }
    Path::new(&mount.point).file_name().and_then(|name| name.to_str()).unwrap_or(&mount.point).to_string()
}

pub fn volume(root: &str) -> Option<Volume> {
    let path = CString::new(root).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    let block = stat.f_frsize as u64;
    Some(Volume { total: (stat.f_blocks as u64).saturating_mul(block), free: (stat.f_bavail as u64).saturating_mul(block) })
}

pub fn list_drives() -> Vec<Drive> {
    let mut outermost: HashMap<String, Mount> = HashMap::new();
    for mount in mounts().into_iter().filter(is_disk) {
        let shallower = outermost.get(&mount.device).is_none_or(|kept| mount.point.len() < kept.point.len());
        if shallower {
            outermost.insert(mount.device.clone(), mount);
        }
    }
    let mut drives: Vec<Drive> = outermost
        .into_values()
        .filter(|mount| readable(&mount.point))
        .filter_map(|mount| {
            let space = volume(&mount.point)?;
            Some(Drive {
                label: label_for(&mount),
                filesystem: format_filesystem(&mount.filesystem),
                root: mount.point,
                total: space.total,
                free: space.free,
            })
        })
        .filter(|drive| drive.total > 0)
        .collect();
    drives.sort_by(|a, b| (a.root != "/").cmp(&(b.root != "/")).then_with(|| a.root.cmp(&b.root)));
    drives
}

pub fn root_of(path: &Path) -> Option<String> {
    let current = normalized(path);
    list_drives().into_iter().find(|drive| drive.root == current).map(|drive| drive.root)
}

pub fn supports_fast_scan(_drive: &Drive) -> bool {
    false
}

pub fn fast_scan(_root: &str, _progress: &Arc<Progress>) -> Result<Tree, String> {
    Err("Fast scan is not available on Linux".to_string())
}

pub fn walk_scope(root: &Path) -> WalkScope {
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let table = mounts();
    let home_device = table
        .iter()
        .filter(|mount| root.starts_with(&mount.point))
        .max_by_key(|mount| mount.point.len())
        .map(|mount| mount.device.clone())
        .unwrap_or_default();
    let foreign_mounts = table
        .into_iter()
        .filter(|mount| mount.device != home_device && Path::new(&mount.point).starts_with(&root))
        .map(|mount| PathBuf::from(mount.point))
        .collect();
    WalkScope { foreign_mounts }
}

fn unique_file_id(dev: u64, ino: u64) -> u64 {
    let mixed = dev.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ ino.rotate_left(17);
    if mixed == 0 { 1 } else { mixed }
}

pub fn read_entries(scope: &WalkScope, path: &Path) -> Option<Vec<DirEntry>> {
    let reader = std::fs::read_dir(path).ok()?;
    let mut entries = Vec::new();
    for item in reader.flatten() {
        let Ok(meta) = item.metadata() else { continue };
        let file_type = meta.file_type();
        let directory = file_type.is_dir();
        let skip = file_type.is_symlink() || (directory && scope.foreign_mounts.contains(&item.path()));
        let allocated = if directory { 0 } else { meta.blocks().saturating_mul(512) };
        let file_id = if !directory && meta.nlink() > 1 { unique_file_id(meta.dev(), item.ino()) } else { 0 };
        entries.push(DirEntry { name: item.file_name().to_string_lossy().into_owned(), directory, skip, allocated, file_id });
    }
    Some(entries)
}

pub fn crash_log_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("state")))?;
    Some(state.join("disker").join("crash.log"))
}

pub fn local_timestamp() -> String {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&now, &mut tm) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
}

fn quiet(command: &mut Command) -> bool {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

pub fn show_crash_dialog(detail: &str) {
    let _ = quiet(Command::new("zenity").args(["--error", "--no-markup", "--title", "Disker", "--text", detail]))
        || quiet(Command::new("kdialog").args(["--title", "Disker", "--error", detail]));
}

pub fn fetch_url(url: &str) -> Option<String> {
    let output = Command::new("curl")
        .args(["--silent", "--max-time", "8", "--header", "User-Agent: disker-update-check", "--header", "Accept: application/vnd.github+json"])
        .arg(url)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8(output.stdout).ok()
}

pub fn needs_disk_permission() -> bool {
    false
}

pub fn open_disk_permission_settings() {}
