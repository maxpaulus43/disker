use crate::win;
use std::backtrace::Backtrace;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

const KEEP_BYTES: u64 = 512 * 1024;

pub fn log_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Disker").join("crash.log"))
}

fn timestamp() -> String {
    let mut time: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut time) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond)
}

fn append(entry: &str) -> Option<PathBuf> {
    let path = log_path()?;
    std::fs::create_dir_all(path.parent()?).ok()?;
    let oversized = std::fs::metadata(&path).is_ok_and(|existing| existing.len() > KEEP_BYTES);
    let mut file = OpenOptions::new().create(true).write(true).append(!oversized).truncate(oversized).open(&path).ok()?;
    file.write_all(entry.as_bytes()).ok()?;
    Some(path)
}

fn entry(info: &std::panic::PanicHookInfo) -> String {
    let payload = info.payload();
    let message = payload.downcast_ref::<&str>().map(|text| text.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown panic".to_string());
    let place = info.location().map_or_else(|| "unknown location".to_string(), |at| format!("{}:{}:{}", at.file(), at.line(), at.column()));
    let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
    format!(
        "==== {} ====\nDisker {} ({}, {})\nthread {thread} panicked at {place}\n{message}\n\n{}\n\n",
        timestamp(),
        env!("CARGO_PKG_VERSION"),
        if cfg!(debug_assertions) { "debug" } else { "release" },
        if win::is_elevated() { "elevated" } else { "standard user" },
        Backtrace::force_capture()
    )
}

pub fn install(interactive: bool) {
    std::panic::set_hook(Box::new(move |info| {
        let entry = entry(info);
        let saved = append(&entry);
        eprintln!("{entry}");
        if interactive {
            let detail = match &saved {
                Some(path) => format!("Disker ran into a problem and has to close.\n\nA crash report was saved to:\n{}\n\nAttach that file when reporting the bug.", path.display()),
                None => "Disker ran into a problem and has to close. The crash report could not be saved.".to_string(),
            };
            let (detail, title) = (win::wide(&detail), win::wide("Disker"));
            unsafe { MessageBoxW(std::ptr::null_mut(), detail.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
        }
        std::process::exit(101);
    }));
}
