use crate::model::Tree;
use rune::Waker;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
pub mod mft;
pub mod walk;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    Walk,
    Mft,
}

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub cancel: AtomicBool,
    pub current: Mutex<String>,
}

impl Progress {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn note(&self, files: u64, bytes: u64) {
        self.files.fetch_add(files, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn visiting(&self, path: &str) {
        if let Ok(mut current) = self.current.try_lock() {
            current.clear();
            current.push_str(path);
        }
    }
}

pub struct Job {
    pub path: PathBuf,
    pub engine: Engine,
    pub progress: Arc<Progress>,
    pub result: Receiver<Result<Tree, String>>,
}

fn plausible(tree: &Tree, root: &str) -> bool {
    let Some(volume) = crate::drives::volume(root) else { return false };
    let used = volume.total.saturating_sub(volume.free);
    let measured = tree.node(0).size;
    measured <= used + used / 50 && measured >= used / 2
}

pub fn run(path: &PathBuf, engine: Engine, progress: &Arc<Progress>) -> Result<Tree, String> {
    let drive = crate::drives::root_of(path);
    let fast = match (engine, &drive) {
        (Engine::Mft, Some(root)) => crate::platform::fast_scan(root, progress).ok().and_then(|mut tree| {
            tree.finalize();
            plausible(&tree, root).then_some(tree)
        }),
        _ => None,
    };
    let mut tree = match fast {
        Some(tree) => tree,
        None => {
            let mut tree = walk::scan(path, progress)?;
            tree.finalize();
            tree
        }
    };
    if progress.cancelled() {
        return Err("Scan cancelled".to_string());
    }
    if let Some(root) = drive {
        tree.volume = crate::drives::volume(&root);
        tree.add_hidden_space();
    }
    Ok(tree)
}

pub fn start(path: PathBuf, engine: Engine, waker: Option<Waker>) -> Job {
    let progress = Arc::new(Progress::default());
    let (sender, result) = channel();
    let (worker_path, worker_progress) = (path.clone(), progress.clone());
    std::thread::spawn(move || {
        let outcome = run(&worker_path, engine, &worker_progress);
        let _ = sender.send(outcome);
        if let Some(wake) = waker {
            wake();
        }
    });
    Job { path, engine, progress, result }
}
