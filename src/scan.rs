use crate::model::Tree;
use rune::Waker;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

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

pub fn run(path: &PathBuf, engine: Engine, progress: &Arc<Progress>) -> Result<Tree, String> {
    let drive = crate::drives::root_of(path);
    let mut tree = match (engine, &drive) {
        (Engine::Mft, Some(root)) => mft::scan(root, progress).or_else(|_| walk::scan(path, progress))?,
        _ => walk::scan(path, progress)?,
    };
    if progress.cancelled() {
        return Err("Scan cancelled".to_string());
    }
    tree.finalize();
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
