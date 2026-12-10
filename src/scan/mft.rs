use super::Progress;
use crate::model::{Kind, Tree};
use crate::platform::wide;
use std::path::PathBuf;
use std::sync::Arc;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_BEGIN, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, SetFilePointerEx};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{FSCTL_GET_NTFS_VOLUME_DATA, NTFS_VOLUME_DATA_BUFFER};

const ATTRIBUTE_FILE_NAME: u32 = 0x30;
const ATTRIBUTE_DATA: u32 = 0x80;
const ATTRIBUTE_INDEX_ALLOCATION: u32 = 0xA0;
const ATTRIBUTE_END: u32 = 0xFFFF_FFFF;
const FLAG_IN_USE: u16 = 0x0001;
const FLAG_DIRECTORY: u16 = 0x0002;
const FLAG_COMPRESSED_OR_SPARSE: u16 = 0x8001;
const NAMESPACE_DOS: u8 = 2;
const ROOT_RECORD: usize = 5;
const FIXUP_STRIDE: usize = 512;
const CHUNK_BYTES: usize = 4 * 1024 * 1024;
const RECORD_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

struct Volume(HANDLE);

impl Drop for Volume {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct Aligned {
    pointer: *mut u8,
    layout: std::alloc::Layout,
}

impl Aligned {
    fn new(bytes: usize) -> Aligned {
        let layout = std::alloc::Layout::from_size_align(bytes, 4096).expect("a valid buffer layout");
        let pointer = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!pointer.is_null(), "out of memory for the read buffer");
        Aligned { pointer, layout }
    }

    fn bytes(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.pointer, self.layout.size()) }
    }
}

impl Drop for Aligned {
    fn drop(&mut self) {
        unsafe { std::alloc::dealloc(self.pointer, self.layout) };
    }
}

#[derive(Default, Clone)]
struct Record {
    name: Option<Box<str>>,
    parent: u32,
    directory: bool,
}

struct Extent {
    offset: u64,
    bytes: u64,
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().expect("four bytes"))
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(data[at..at + 8].try_into().expect("eight bytes"))
}

fn open(root: &str) -> Result<Volume, String> {
    let device = wide(&format!("\\\\.\\{}", root.trim_end_matches('\\')));
    let handle = unsafe {
        CreateFileW(
            device.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE { Err(format!("Cannot open volume {root} for raw access")) } else { Ok(Volume(handle)) }
}

fn geometry(volume: &Volume) -> Result<NTFS_VOLUME_DATA_BUFFER, String> {
    let mut data: NTFS_VOLUME_DATA_BUFFER = unsafe { std::mem::zeroed() };
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            volume.0,
            FSCTL_GET_NTFS_VOLUME_DATA,
            std::ptr::null(),
            0,
            (&raw mut data).cast(),
            std::mem::size_of::<NTFS_VOLUME_DATA_BUFFER>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 { Err("The volume is not NTFS".to_string()) } else { Ok(data) }
}

fn read_at(volume: &Volume, offset: u64, into: &mut [u8]) -> Result<(), String> {
    let mut read = 0u32;
    let ok = unsafe {
        SetFilePointerEx(volume.0, offset as i64, std::ptr::null_mut(), FILE_BEGIN) != 0
            && ReadFile(volume.0, into.as_mut_ptr(), into.len() as u32, &mut read, std::ptr::null_mut()) != 0
    };
    if ok && read as usize == into.len() { Ok(()) } else { Err(format!("Raw read failed at offset {offset}")) }
}

fn apply_fixups(record: &mut [u8]) -> bool {
    if &record[0..4] != b"FILE" {
        return false;
    }
    let array = u16_at(record, 4) as usize;
    let count = u16_at(record, 6) as usize;
    if count == 0 || array + count * 2 > record.len() {
        return false;
    }
    for sector in 1..count {
        let end = sector * FIXUP_STRIDE;
        if end > record.len() {
            break;
        }
        record[end - 2] = record[array + sector * 2];
        record[end - 1] = record[array + sector * 2 + 1];
    }
    true
}

fn attributes(record: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut at = u16_at(record, 0x14) as usize;
    std::iter::from_fn(move || {
        if at + 16 > record.len() || u32_at(record, at) == ATTRIBUTE_END {
            return None;
        }
        let length = u32_at(record, at + 4) as usize;
        if length < 16 || at + length > record.len() {
            return None;
        }
        let attribute = &record[at..at + length];
        at += length;
        Some(attribute)
    })
}

fn allocated(attribute: &[u8]) -> u64 {
    let non_resident = attribute[8] != 0;
    if !non_resident || attribute.len() < 0x40 || u64_at(attribute, 0x10) != 0 {
        return 0;
    }
    let squeezed = u16_at(attribute, 0x0C) & FLAG_COMPRESSED_OR_SPARSE != 0 && u16_at(attribute, 0x22) != 0;
    if squeezed && attribute.len() >= 0x48 { u64_at(attribute, 0x40) } else { u64_at(attribute, 0x28) }
}

fn runs(attribute: &[u8], cluster: u64) -> Vec<Extent> {
    let mut extents = Vec::new();
    let mut at = u16_at(attribute, 0x20) as usize;
    let mut lcn = 0i64;
    while at < attribute.len() && attribute[at] != 0 {
        let length_size = (attribute[at] & 0x0F) as usize;
        let offset_size = (attribute[at] >> 4) as usize;
        at += 1;
        if at + length_size + offset_size > attribute.len() {
            break;
        }
        let mut clusters = 0u64;
        for i in 0..length_size {
            clusters |= u64::from(attribute[at + i]) << (8 * i);
        }
        at += length_size;
        let mut delta = 0i64;
        for i in 0..offset_size {
            delta |= i64::from(attribute[at + i]) << (8 * i);
        }
        if offset_size > 0 && offset_size < 8 && attribute[at + offset_size - 1] & 0x80 != 0 {
            delta |= -1i64 << (8 * offset_size);
        }
        at += offset_size;
        if offset_size > 0 {
            lcn += delta;
            extents.push(Extent { offset: lcn as u64 * cluster, bytes: clusters * cluster });
        }
    }
    extents
}

fn file_name(attribute: &[u8]) -> Option<(u32, Box<str>, u8)> {
    if attribute[8] != 0 || attribute.len() < 0x18 {
        return None;
    }
    let content = u16_at(attribute, 0x14) as usize;
    if content + 0x42 > attribute.len() {
        return None;
    }
    let body = &attribute[content..];
    let length = body[0x40] as usize;
    if 0x42 + length * 2 > body.len() {
        return None;
    }
    let units: Vec<u16> = (0..length).map(|i| u16_at(body, 0x42 + i * 2)).collect();
    let parent = (u64_at(body, 0) & RECORD_MASK) as u32;
    Some((parent, String::from_utf16_lossy(&units).into_boxed_str(), body[0x41]))
}

fn absorb(record: &[u8], index: usize, records: &mut [Record], sizes: &mut [u64]) -> u64 {
    let flags = u16_at(record, 0x16);
    if flags & FLAG_IN_USE == 0 {
        return 0;
    }
    let base = (u64_at(record, 0x20) & RECORD_MASK) as usize;
    let owner = if base == 0 { index } else { base };
    if owner >= records.len() {
        return 0;
    }
    let mut bytes = 0u64;
    for attribute in attributes(record) {
        match u32_at(attribute, 0) {
            ATTRIBUTE_FILE_NAME if base == 0 => {
                if let Some((parent, name, namespace)) = file_name(attribute) {
                    let slot = &mut records[index];
                    if slot.name.is_none() || namespace != NAMESPACE_DOS {
                        let keep_existing = slot.name.is_some() && namespace == NAMESPACE_DOS;
                        if !keep_existing {
                            slot.parent = parent;
                            slot.name = Some(name);
                        }
                    }
                }
            }
            ATTRIBUTE_DATA | ATTRIBUTE_INDEX_ALLOCATION => bytes += allocated(attribute),
            _ => {}
        }
    }
    if base == 0 {
        records[index].directory = flags & FLAG_DIRECTORY != 0;
    }
    sizes[owner] += bytes;
    bytes
}

fn assemble(root: &str, records: Vec<Record>, sizes: Vec<u64>) -> Tree {
    let mut children: Vec<Vec<u32>> = vec![Vec::new(); records.len()];
    for (index, record) in records.iter().enumerate() {
        let parent = record.parent as usize;
        if record.name.is_some() && index != ROOT_RECORD && parent < records.len() {
            children[parent].push(index as u32);
        }
    }
    let mut tree = Tree::new(PathBuf::from(root));
    let mut stack = vec![(ROOT_RECORD as u32, 0u32)];
    while let Some((record, node)) = stack.pop() {
        for &child in &children[record as usize] {
            let entry = &records[child as usize];
            let name = entry.name.as_deref().unwrap_or("");
            if entry.directory {
                let id = tree.add(node, name, Kind::Dir, 0);
                stack.push((child, id));
            } else {
                tree.add(node, name, Kind::File, sizes[child as usize]);
            }
        }
    }
    tree
}

pub fn scan(root: &str, progress: &Arc<Progress>) -> Result<Tree, String> {
    let volume = open(root)?;
    let data = geometry(&volume)?;
    let cluster = u64::from(data.BytesPerCluster);
    let record_size = data.BytesPerFileRecordSegment as usize;
    let valid = data.MftValidDataLength as u64;
    if record_size == 0 || record_size % FIXUP_STRIDE != 0 || cluster == 0 {
        return Err("Unexpected NTFS geometry".to_string());
    }
    progress.visiting(&format!("Reading the Master File Table of {root}"));

    let mut first = Aligned::new(record_size.max(4096));
    read_at(&volume, data.MftStartLcn as u64 * cluster, first.bytes())?;
    let head = &mut first.bytes()[..record_size];
    if !apply_fixups(head) {
        return Err("The Master File Table header is unreadable".to_string());
    }
    let extents = attributes(head)
        .find(|a| u32_at(a, 0) == ATTRIBUTE_DATA && a[8] != 0 && a[9] == 0)
        .map(|a| runs(a, cluster))
        .ok_or("The Master File Table has no data runs")?;
    if extents.iter().map(|e| e.bytes).sum::<u64>() < valid {
        return Err("The Master File Table is too fragmented for the fast scan".to_string());
    }

    let total = (valid / record_size as u64) as usize;
    let mut records = vec![Record::default(); total];
    let mut sizes = vec![0u64; total];
    let mut buffer = Aligned::new(CHUNK_BYTES);
    let mut index = 0usize;
    for extent in extents {
        let mut done = 0u64;
        while done < extent.bytes && index < total {
            if progress.cancelled() {
                return Err("Scan cancelled".to_string());
            }
            let want = ((extent.bytes - done) as usize).min(CHUNK_BYTES);
            let chunk = &mut buffer.bytes()[..want];
            read_at(&volume, extent.offset + done, chunk)?;
            let (mut files, mut bytes) = (0u64, 0u64);
            for record in chunk.chunks_exact_mut(record_size) {
                if index >= total {
                    break;
                }
                if apply_fixups(record) {
                    bytes += absorb(record, index, &mut records, &mut sizes);
                    files += 1;
                }
                index += 1;
            }
            progress.note(files, bytes);
            done += want as u64;
        }
    }
    Ok(assemble(root, records, sizes))
}
