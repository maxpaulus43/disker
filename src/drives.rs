use crate::model::Volume;
use crate::platform;
use std::path::Path;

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

    pub fn supports_fast_scan(&self) -> bool {
        platform::supports_fast_scan(self)
    }

    pub fn badge(&self) -> String {
        if self.root.ends_with(":\\") {
            self.root.trim_end_matches('\\').to_string()
        } else if self.root == "/" {
            "/".to_string()
        } else {
            self.label.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "/".to_string())
        }
    }

    pub fn title(&self) -> String {
        if self.root.ends_with(":\\") {
            format!("{} ({})", self.label, self.badge())
        } else if self.root == "/" {
            format!("{} (/)", self.label)
        } else {
            self.label.clone()
        }
    }
}

pub fn volume(root: &str) -> Option<Volume> {
    platform::volume(root)
}

pub fn list() -> Vec<Drive> {
    platform::list_drives()
}

pub fn root_of(path: &Path) -> Option<String> {
    platform::root_of(path)
}
