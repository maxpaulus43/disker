use super::Progress;
use crate::model::{Kind, Tree};
use crate::win::extended;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo, GetFileInformationByHandleEx,
    OPEN_EXISTING,
};

const SHARDS: usize = 32;
const BUFFER_WORDS: usize = 16 * 1024;

struct Task {
    id: u32,
    path: PathBuf,
}

struct Listing {
    id: u32,
    parent: u32,
    name: Box<str>,
    files: Vec<(Box<str>, u64)>,
    restricted: bool,
}

struct Entry {
    name: String,
    directory: bool,
    reparse: bool,
    allocated: u64,
    file_id: u64,
}

struct Shared {
    queue: Mutex<Vec<(Task, u32, Box<str>)>>,
    wake: Condvar,
    pending: AtomicUsize,
    listings: Mutex<Vec<Listing>>,
    next_id: AtomicU32,
    seen: Vec<Mutex<HashSet<u64>>>,
    progress: Arc<Progress>,
}

fn read_entries(path: &Path) -> Option<Vec<Entry>> {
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
                entries.push(Entry {
                    name: String::from_utf16_lossy(name),
                    directory: info.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
                    reparse: info.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0,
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

fn first_sighting(shared: &Shared, file_id: u64) -> bool {
    if file_id == 0 {
        return true;
    }
    shared.seen[(file_id as usize) % SHARDS].lock().unwrap().insert(file_id)
}

fn visit(shared: &Shared, task: Task, parent: u32, name: Box<str>) {
    shared.progress.visiting(&task.path.to_string_lossy());
    let mut listing = Listing { id: task.id, parent, name, files: Vec::new(), restricted: false };
    match read_entries(&task.path) {
        None => listing.restricted = true,
        Some(entries) => {
            let mut bytes = 0u64;
            let mut subfolders = Vec::new();
            for entry in entries {
                if entry.directory {
                    if !entry.reparse {
                        let id = shared.next_id.fetch_add(1, Ordering::Relaxed);
                        subfolders.push((Task { id, path: task.path.join(&entry.name) }, task.id, entry.name.into_boxed_str()));
                    }
                } else {
                    let size = if first_sighting(shared, entry.file_id) { entry.allocated } else { 0 };
                    bytes += size;
                    listing.files.push((entry.name.into_boxed_str(), size));
                }
            }
            shared.progress.note(listing.files.len() as u64, bytes);
            if !subfolders.is_empty() {
                shared.pending.fetch_add(subfolders.len(), Ordering::SeqCst);
                shared.queue.lock().unwrap().extend(subfolders);
                shared.wake.notify_all();
            }
        }
    }
    shared.listings.lock().unwrap().push(listing);
}

fn work(shared: &Shared) {
    loop {
        let next = {
            let mut queue = shared.queue.lock().unwrap();
            loop {
                if let Some(task) = queue.pop() {
                    break Some(task);
                }
                if shared.pending.load(Ordering::SeqCst) == 0 {
                    break None;
                }
                queue = shared.wake.wait(queue).unwrap();
            }
        };
        let Some((task, parent, name)) = next else { break };
        if !shared.progress.cancelled() {
            visit(shared, task, parent, name);
        }
        if shared.pending.fetch_sub(1, Ordering::SeqCst) == 1 {
            let _guard = shared.queue.lock().unwrap();
            shared.wake.notify_all();
        }
    }
}

fn assemble(root: &Path, listings: Vec<Listing>) -> Tree {
    let mut tree = Tree::new(root.to_path_buf());
    let mut by_parent: HashMap<u32, Vec<Listing>> = HashMap::new();
    let mut root_listing = None;
    for listing in listings {
        if listing.id == 0 {
            root_listing = Some(listing);
        } else {
            by_parent.entry(listing.parent).or_default().push(listing);
        }
    }
    let mut stack: Vec<(Listing, u32)> = root_listing.into_iter().map(|listing| (listing, 0)).collect();
    while let Some((listing, node)) = stack.pop() {
        for (name, size) in &listing.files {
            tree.add(node, name, Kind::File, *size);
        }
        let mut folders = by_parent.remove(&listing.id).unwrap_or_default();
        folders.sort_by(|a, b| a.name.cmp(&b.name));
        for child in folders {
            let kind = if child.restricted { Kind::Restricted } else { Kind::Dir };
            let id = tree.add(node, &child.name, kind, 0);
            stack.push((child, id));
        }
    }
    tree
}

pub fn scan(root: &Path, progress: &Arc<Progress>) -> Result<Tree, String> {
    if read_entries(root).is_none() {
        return Err(format!("Cannot read {}", root.display()));
    }
    let shared = Shared {
        queue: Mutex::new(vec![(Task { id: 0, path: root.to_path_buf() }, 0, "".into())]),
        wake: Condvar::new(),
        pending: AtomicUsize::new(1),
        listings: Mutex::new(Vec::new()),
        next_id: AtomicU32::new(1),
        seen: (0..SHARDS).map(|_| Mutex::new(HashSet::new())).collect(),
        progress: progress.clone(),
    };
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 16);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| work(&shared));
        }
    });
    Ok(assemble(root, shared.listings.into_inner().unwrap()))
}
