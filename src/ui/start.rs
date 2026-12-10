use super::{Frame, primary_button, quiet_button};
use crate::drives::Drive;
use crate::look;
use crate::scan::Engine;
use crate::state::State;
use crate::sunburst::{Geometry, Sector};
use crate::format;
use rune::{El, FileDialogOptions, Shape, canvas, col, el, row, text};
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

fn drive_row(s: &State, frame: &Frame, index: usize, drive: &Drive) -> El {
    let look = &frame.look;
    let fraction = if drive.total == 0 { 0.0 } else { drive.used() as f32 / drive.total as f32 };
    let badge_text = drive.badge();
    let title_text = drive.title();
    let bar_width = 300.0;
    let bar = el()
        .w(bar_width)
        .h(8.0)
        .radius(4.0)
        .fill(look.raised)
        .child(el().w(bar_width * fraction).h(8.0).radius(4.0).fill(look.usage(fraction)));
    let badge = el().size(44.0, 44.0).radius(12.0).center().fill(look.raised).child(text(badge_text).font(look::TITLE).color(look.accent));
    let details = col()
        .gap(6.0)
        .grow(1.0)
        .child(
            row().gap(8.0).items_center().child(text(title_text).font(look::STRONG).color(look.text)).child(
                text(drive.filesystem.clone()).font(look::TINY).color(look.faint),
            ),
        )
        .child(bar)
        .child(
            text(format!("{} free of {}  ·  {} used", format::bytes(drive.free), format::bytes(drive.total), format::bytes(drive.used())))
                .font(look::SMALL)
                .color(look.dim),
        );
    let root = drive.root.clone();
    let fast_root = drive.root.clone();
    let direct = s.elevated && drive.supports_fast_scan();
    let mut actions = row().gap(8.0).items_center();
    if drive.supports_fast_scan() && !s.elevated {
        actions = actions.child(
            quiet_button(frame, "Fast scan (admin)").key(format!("drive/{index}/fast")).on_press_tx(move |s: &mut State, tx| {
                s.fast_scan(&fast_root);
                tx.request_poll();
            }),
        );
    }
    actions = actions.child(primary_button(frame, if direct { "Fast scan" } else { "Scan" }).key(format!("drive/{index}/scan")).on_press_tx(
        move |s: &mut State, tx| {
            s.begin_scan(PathBuf::from(&root), if direct { Engine::Mft } else { Engine::Walk });
            tx.request_poll();
        },
    ));
    row().key(format!("drive/{index}"))
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .items_center()
        .radius(14.0)
        .fill(look.panel)
        .border(1.0, look.border)
        .child(badge)
        .child(details)
        .child(actions)
}

fn update_banner(frame: &Frame, version: &str) -> El {
    let look = &frame.look;
    row().key("update")
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .items_center()
        .radius(14.0)
        .fill(look.raised)
        .border(1.0, look.accent)
        .child(col().gap(4.0).grow(1.0).child(text(format!("Disker {version} is available")).font(look::STRONG).color(look.text)).child(
            text(format!("You are running {}.", env!("CARGO_PKG_VERSION"))).font(look::SMALL).color(look.dim),
        ))
        .child(primary_button(frame, "Download").key("update/download").on_press_tx(|_: &mut State, tx| {
            let _ = tx.open_url(&crate::update::download_page());
        }))
}

fn permission_banner(frame: &Frame) -> El {
    let look = &frame.look;
    row().key("permission")
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .items_center()
        .radius(14.0)
        .fill(look.raised)
        .border(1.0, look.border)
        .child(col().gap(4.0).grow(1.0).child(text("Full Disk Access is off").font(look::STRONG).color(look.text)).child(
            text("Grant access in System Settings to scan protected folders.").font(look::SMALL).color(look.dim),
        ))
        .child(quiet_button(frame, "Open Settings").key("permission/settings").on_press(|_: &mut State| {
            crate::platform::open_disk_permission_settings();
        }))
}

pub fn start(s: &State, frame: &Frame) -> El {
    let look = &frame.look;
    let mut list = col().gap(12.0).w(720.0f32.min(frame.width - 48.0));
    list = list
        .child(row().gap(14.0).items_center().child(super::logo::logo(44.0)).child(text("Disker").font(look::HEADLINE).color(look.text)))
        .child(text("See what is filling your disks, then clear it out in one go.").font(look::BODY).color(look.dim).mb(12.0));
    if let Some(version) = &s.update {
        list = list.child(update_banner(frame, version));
    }
    if s.needs_disk_permission {
        list = list.child(permission_banner(frame));
    }
    for (index, drive) in s.drives.iter().enumerate() {
        list = list.child(drive_row(s, frame, index, drive));
    }
    let folder = row()
        .w_full()
        .mt(8.0)
        .padding(16.0)
        .gap(16.0)
        .items_center()
        .radius(14.0)
        .border(1.0, look.border)
        .border_dash(6.0, 5.0)
        .child(col().gap(4.0).grow(1.0).child(text("Scan a folder").font(look::STRONG).color(look.text)).child(
            text("Pick any folder, or drop one onto this window.").font(look::SMALL).color(look.dim),
        ))
        .child(quiet_button(frame, "Scan folder…").key("scan-folder").on_press_tx(|_: &mut State, tx| {
            tx.open_folder(FileDialogOptions::new(), |s: &mut State, answer, tx| {
                if let Ok(Some(folder)) = answer {
                    s.begin_scan(folder, Engine::Walk);
                    tx.request_poll();
                }
            });
        }));
    let version = text(format!("Version {}", env!("CARGO_PKG_VERSION"))).font(look::TINY).color(look.faint).mt(8.0);
    col().key("start").w_full().h_full().center().child(list.child(folder).child(version))
}

fn spinner(frame: &Frame, now: f64) -> El {
    let size = 180.0;
    let geometry = Geometry { cx: size / 2.0, cy: size / 2.0, core: 26.0, rim: 84.0 };
    let turn = now as f32;
    let rings = [(26.0, 44.0, 1.7, 4.2, 0), (46.0, 62.0, -1.1, 3.1, 2), (64.0, 78.0, 0.7, 2.2, 5), (80.0, 88.0, -0.45, 1.4, 3)];
    let mut shape = Shape::new();
    for (inner, outer, speed, span, slot) in rings {
        let from = (turn * speed).rem_euclid(TAU);
        let breath = span + (turn * 1.3 + inner).sin() * 0.5;
        let sector = Sector { a0: from, a1: from + breath, inner, outer };
        if let Some(points) = sector.outline(&geometry) {
            shape = shape.fill(points, frame.look.folder(slot, 1 + slot % 3, 0));
        }
    }
    canvas(shape).key("spinner").size(size, size)
}

pub fn scanning(s: &State, frame: &Frame) -> El {
    let look = &frame.look;
    let (files, bytes, current, path, engine) = match &s.job {
        Some(job) => (
            job.progress.files.load(Ordering::Relaxed),
            job.progress.bytes.load(Ordering::Relaxed),
            job.progress.current.lock().map(|c| c.clone()).unwrap_or_default(),
            job.path.display().to_string(),
            job.engine,
        ),
        None => (1_284_112, 187 * 1024 * 1024 * 1024, "C:\\Users\\Max\\AppData\\Local\\Packages".to_string(), "C:\\".to_string(), Engine::Walk),
    };
    let method = match engine {
        Engine::Walk => "Standard scan",
        Engine::Mft => "Fast scan · reading the Master File Table",
    };
    let stat = |value: String, label: &str| col().gap(2.0).items_center().w(180.0).child(text(value).font(look::NUMBER).color(look.text)).child(text(label).font(look::SMALL).color(look.dim));
    col().key("scanning")
        .w_full()
        .h_full()
        .center()
        .gap(18.0)
        .child(spinner(frame, s.now))
        .child(text(format!("Scanning {path}")).font(look::TITLE).color(look.text))
        .child(text(method).font(look::SMALL).color(look.dim))
        .child(row().gap(24.0).child(stat(format::count(files), "files found")).child(stat(format::bytes(bytes), "measured so far")))
        .child(el().w(560.0f32.min(frame.width - 48.0)).h(18.0).justify_center().child(text(current).font(look::SMALL).color(look.faint).truncate_middle()))
        .child(quiet_button(frame, "Cancel").key("scan-cancel").on_press_tx(|s: &mut State, tx| {
            s.cancel_scan();
            tx.request_poll();
        }))
}
