use crate::drives::Drive;
use crate::model::{Kind, Tree, Volume};
use std::path::PathBuf;

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn range(&mut self, low: u64, high: u64) -> u64 {
        low + self.next() % (high - low + 1)
    }

    fn pick<'a>(&mut self, options: &[&'a str]) -> &'a str {
        options[(self.next() % options.len() as u64) as usize]
    }
}

const MB: u64 = 1024 * 1024;
const GB: u64 = 1024 * MB;

const TOP: [(&str, u64, &[&str]); 6] = [
    ("Users", 148 * GB, &["Max", "Public", "Default"]),
    ("Program Files", 74 * GB, &["Adobe", "Steam", "JetBrains", "Microsoft Office", "Docker", "NVIDIA Corporation", "Git"]),
    ("Windows", 31 * GB, &["System32", "WinSxS", "SoftwareDistribution", "Installer", "Fonts", "assembly"]),
    ("ProgramData", 22 * GB, &["Microsoft", "Package Cache", "Docker", "chocolatey"]),
    ("Program Files (x86)", 15 * GB, &["Microsoft Visual Studio", "Common Files", "Windows Kits", "Epic Games"]),
    ("Games", 46 * GB, &["Hollow Depths", "Starfall Tactics", "Rally Legends"]),
];

const FOLDERS: [&str; 16] = [
    "Documents", "Downloads", "Pictures", "Videos", "AppData", "Projects", "cache", "bin", "data", "assets", "logs", "backup", "node_modules",
    "target", "Library", "Archive",
];

const STEMS: [&str; 14] = [
    "report", "holiday", "render", "backup", "index", "setup", "dataset", "movie", "texture", "archive", "snapshot", "export", "package", "level",
];

const EXTENSIONS: [&str; 10] = ["mp4", "zip", "iso", "psd", "dll", "pak", "bin", "mkv", "db", "log"];

fn fill(tree: &mut Tree, dice: &mut Dice, parent: u32, budget: u64, depth: u32) {
    let folder_count = if depth >= 5 { 0 } else { dice.range(1, 5) };
    let file_count = dice.range(2, 9);
    let mut weights: Vec<u64> = (0..folder_count + file_count).map(|_| dice.range(1, 100).pow(2)).collect();
    let total: u64 = weights.iter().sum();
    for weight in &mut weights {
        *weight = budget / 100 * (*weight * 100 / total.max(1));
    }
    for (i, share) in weights.into_iter().enumerate() {
        if (i as u64) < folder_count {
            let name = format!("{} {}", dice.pick(&FOLDERS), i + 1);
            let id = tree.add(parent, &name, Kind::Dir, 0);
            if share > 40 * MB {
                fill(tree, dice, id, share, depth + 1);
            } else {
                tree.add(id, "notes.txt", Kind::File, share.max(4096));
            }
        } else {
            let name = format!("{}-{:03}.{}", dice.pick(&STEMS), dice.range(1, 999), dice.pick(&EXTENSIONS));
            tree.add(parent, &name, Kind::File, share.max(4096));
        }
    }
    for i in 0..dice.range(4, 14) {
        tree.add(parent, &format!("thumb_{i:04}.dat"), Kind::File, dice.range(4, 900) * 1024);
    }
}

pub fn tree() -> Tree {
    let mut tree = Tree::new(PathBuf::from("C:\\"));
    let mut dice = Dice(0x5eed_d15c);
    for (name, size, children) in TOP {
        let top = tree.add(0, name, Kind::Dir, 0);
        let mut left = size;
        for (i, child) in children.iter().enumerate() {
            let share = if i + 1 == children.len() { left } else { left * dice.range(30, 60) / 100 };
            left -= share;
            let id = tree.add(top, child, Kind::Dir, 0);
            fill(&mut tree, &mut dice, id, share, 2);
        }
    }
    tree.add(0, "pagefile.sys", Kind::File, 12 * GB);
    tree.add(0, "hiberfil.sys", Kind::File, 6 * GB);
    tree.add(0, "swapfile.sys", Kind::File, 256 * MB);
    tree.add(0, "System Volume Information", Kind::Restricted, 0);
    tree.finalize();
    tree.volume = Some(Volume { total: 512 * GB, free: 512 * GB - tree.node(0).size - 21 * GB });
    tree.add_hidden_space();
    tree
}

pub fn drives() -> Vec<Drive> {
    vec![
        Drive { root: "C:\\".into(), label: "Windows".into(), filesystem: "NTFS".into(), total: 512 * GB, free: 137 * GB },
        Drive { root: "D:\\".into(), label: "Data".into(), filesystem: "NTFS".into(), total: 2000 * GB, free: 1310 * GB },
        Drive { root: "E:\\".into(), label: "Backup".into(), filesystem: "exFAT".into(), total: 256 * GB, free: 18 * GB },
    ]
}
