use crate::platform;
use rune::Waker;
use std::sync::mpsc::{Receiver, channel};

pub const REPOSITORY: &str = "maxpaulus43/disker";

pub fn download_page() -> String {
    format!("https://github.com/{REPOSITORY}/releases/latest")
}

fn fetch(repository: &str) -> Option<String> {
    platform::fetch_url(&format!("https://api.github.com/repos/{repository}/releases/latest"))
}

fn tag(body: &str) -> Option<String> {
    let after = &body[body.find("\"tag_name\"")? + 10..];
    let opened = &after[after.find('"')? + 1..];
    Some(opened[..opened.find('"')?].trim_start_matches('v').to_string())
}

fn numbers(version: &str) -> Vec<u64> {
    version.split(['.', '-', '+']).map_while(|part| part.parse().ok()).collect()
}

fn newer(candidate: &str, current: &str) -> bool {
    let candidate = numbers(candidate);
    !candidate.is_empty() && candidate > numbers(current)
}

pub fn latest(repository: &str) -> Option<String> {
    tag(&fetch(repository)?)
}

pub fn start(waker: Option<Waker>) -> Receiver<String> {
    let (sender, found) = channel();
    std::thread::spawn(move || {
        if let Some(version) = latest(REPOSITORY).filter(|version| newer(version, env!("CARGO_PKG_VERSION")))
            && sender.send(version).is_ok()
            && let Some(wake) = waker
        {
            wake();
        }
    });
    found
}

pub fn report(repository: Option<&String>) -> String {
    let repository = repository.map_or(REPOSITORY, |name| name.as_str());
    let current = env!("CARGO_PKG_VERSION");
    match latest(repository) {
        Some(version) if newer(&version, current) => format!("{repository}: latest {version}, running {current}, update available"),
        Some(version) => format!("{repository}: latest {version}, running {current}, up to date"),
        None => format!("{repository}: no published release found"),
    }
}
