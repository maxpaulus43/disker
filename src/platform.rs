#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as imp;
#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(windows)]
use windows as imp;

use crate::drives::Drive;
use crate::model::{Tree, Volume};
use crate::scan::Progress;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const FILE_MANAGER: &str = imp::FILE_MANAGER;
pub const TRASH_NAME: &str = imp::TRASH_NAME;
pub const TRASH_PHRASE: &str = imp::TRASH_PHRASE;

pub struct DirEntry {
    pub name: String,
    pub directory: bool,
    pub skip: bool,
    pub allocated: u64,
    pub file_id: u64,
}

pub struct WalkScope(imp::WalkScope);

pub fn configure_app_icon() {
    imp::configure_app_icon();
}

pub fn is_elevated() -> bool {
    imp::is_elevated()
}

pub fn relaunch_elevated(arguments: &str) -> bool {
    imp::relaunch_elevated(arguments)
}

pub fn recycle(path: &Path) -> Result<(), String> {
    imp::recycle(path)
}

pub fn erase(path: &Path) -> Result<(), String> {
    let metadata = path.symlink_metadata().map_err(|e| e.to_string())?;
    let result = if metadata.is_dir() && !metadata.file_type().is_symlink() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    result.map_err(|e| e.to_string())
}

pub fn is_protected(path: &Path) -> bool {
    imp::is_protected(path)
}

pub fn list_drives() -> Vec<Drive> {
    imp::list_drives()
}

pub fn volume(root: &str) -> Option<Volume> {
    imp::volume(root)
}

pub fn root_of(path: &Path) -> Option<String> {
    imp::root_of(path)
}

pub fn supports_fast_scan(drive: &Drive) -> bool {
    imp::supports_fast_scan(drive)
}

pub fn fast_scan(root: &str, progress: &Arc<Progress>) -> Result<Tree, String> {
    imp::fast_scan(root, progress)
}

pub fn walk_scope(root: &Path) -> WalkScope {
    WalkScope(imp::walk_scope(root))
}

pub fn read_entries(scope: &WalkScope, path: &Path) -> Option<Vec<DirEntry>> {
    imp::read_entries(&scope.0, path)
}

pub fn crash_log_path() -> Option<PathBuf> {
    imp::crash_log_path()
}

pub fn local_timestamp() -> String {
    imp::local_timestamp()
}

pub fn show_crash_dialog(detail: &str) {
    imp::show_crash_dialog(detail);
}

pub fn fetch_url(url: &str) -> Option<String> {
    imp::fetch_url(url)
}

pub fn needs_disk_permission() -> bool {
    imp::needs_disk_permission()
}

pub fn open_disk_permission_settings() {
    imp::open_disk_permission_settings();
}

#[cfg(windows)]
pub fn wide(text: &str) -> Vec<u16> {
    windows::wide(text)
}
