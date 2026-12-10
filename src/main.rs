#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod crash;
mod drives;
mod fixture;
mod format;
mod look;
mod model;
mod platform;
mod report;
mod scan;
mod scenes;
mod state;
mod sunburst;
mod ui;
mod update;

use rune::{AppSpec, Tx, Waker};
use state::State;

pub const INSTANCE: &str = "io.github.maxpaulus43.disker";

pub fn plain_launch() -> bool {
    std::env::var_os("DISKER_SYNC").is_none() && !std::env::args().skip(1).any(|argument| argument.starts_with("--") && argument != "--fast-scan")
}

fn setup(s: &mut State, waker: Waker) {
    if plain_launch() {
        s.update_check = Some(update::start(Some(waker.clone())));
    }
    s.waker = Some(waker);
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let active = s.poll(now);
    if active {
        tx.wake_after(std::time::Duration::ZERO);
    }
    active
}

fn main() {
    crash::install(std::env::var_os("DISKER_SYNC").is_none());
    if report::handled() {
        return;
    }
    if plain_launch() && !rune::single_instance(INSTANCE) {
        return;
    }
    platform::configure_app_icon();
    rune::run(AppSpec::<State> {
        min_size: Some((960.0, 620.0)),
        scenes: scenes::ALL,
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(ui::on_key),
        ..AppSpec::new("Disker", (1240.0, 800.0), State::new, ui::view)
    });
}
