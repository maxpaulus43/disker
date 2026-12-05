use crate::model::Volume;
use crate::win::wide;
use std::path::Path;
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

#[derive(Clone)]
pub struct Drive {
    pub root: String,
    pub label: String,
    pub filesystem: String,
    pub total: u64,
    pub free: u64,
}

impl Drive {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }

    pub fn is_ntfs(&self) -> bool {
        self.filesystem.eq_ignore_ascii_case("NTFS")
    }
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

pub fn list() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|bit| mask & (1 << bit) != 0).filter_map(|bit| describe(&format!("{}:\\", (b'A' + bit) as char))).collect()
}

pub fn root_of(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    let is_root = bytes.len() <= 3 && bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    is_root.then(|| format!("{}:\\", (bytes[0] as char).to_ascii_uppercase()))
}
