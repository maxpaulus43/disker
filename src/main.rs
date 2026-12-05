#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod drives;
mod fixture;
mod format;
mod look;
mod model;
mod report;
mod scan;
mod scenes;
mod state;
mod sunburst;
mod ui;
mod win;

use rune::{AppSpec, Tx, Waker};
use state::State;

fn setup(s: &mut State, waker: Waker) {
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
    if report::handled() {
        return;
    }
    rune::run(AppSpec::<State> {
        min_size: Some((960.0, 620.0)),
        scenes: scenes::ALL,
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(ui::on_key),
        ..AppSpec::new("Disker", (1240.0, 800.0), State::new, ui::view)
    });
}
