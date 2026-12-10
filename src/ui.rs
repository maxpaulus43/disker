use crate::look::{self, Look};
use crate::state::{Screen, State};
use crate::sunburst::{self, Target};
use crate::{format, scan};
use rune::{Color, Cx, El, Key, KeyEvent, Tx, col, el, row, text};

mod collector;
pub mod logo;
mod map;
mod sidebar;
mod start;

#[derive(Clone, Copy)]
pub struct Frame {
    pub look: Look,
    pub width: f32,
    pub height: f32,
}

pub fn button(label: &str, fill: Color, ink: Color, hover: Color) -> El {
    el().h(32.0).px(14.0).radius(8.0).center().fill(fill).hover_fill(hover).child(text(label).font(look::STRONG).color(ink))
}

pub fn quiet_button(frame: &Frame, label: &str) -> El {
    button(label, frame.look.raised, frame.look.text, frame.look.hover).border(1.0, frame.look.border)
}

pub fn primary_button(frame: &Frame, label: &str) -> El {
    button(label, frame.look.accent, frame.look.on_accent, frame.look.accent.brightness(1.1))
}

pub fn chip(frame: &Frame, label: &str) -> El {
    el().h(30.0).px(12.0).radius(15.0).center().fill(frame.look.raised).border(1.0, frame.look.accent).shadow(6.0, 18.0, frame.look.shadow).child(
        text(label).font(look::SMALL).color(frame.look.text),
    )
}

fn notice(s: &State, frame: &Frame) -> Option<El> {
    let (message, anim) = s.notice.as_ref()?;
    let progress = anim.progress(s.now);
    let opacity = (progress * 12.0).min(1.0).min((1.0 - progress) * 8.0);
    let width = 560.0f32.min(frame.width - 40.0);
    Some(
        el().key("notice")
            .absolute((frame.width - width) / 2.0, 64.0)
            .w(width)
            .padding(14.0)
            .radius(10.0)
            .fill(frame.look.raised)
            .border(1.0, frame.look.border)
            .shadow(8.0, 24.0, frame.look.shadow)
            .opacity(opacity)
            .child(text(message.as_str()).font(look::BODY).color(frame.look.text).wrap().grow(1.0).shrink()),
    )
}

fn flights(s: &State, frame: &Frame) -> Vec<El> {
    let to = s.collector_spot();
    s.flights
        .iter()
        .enumerate()
        .map(|(index, flight)| {
            let t = sunburst::ease(flight.anim.progress(s.now));
            let lift = (t * std::f32::consts::PI).sin() * 40.0;
            let x = flight.from[0] + (to[0] - flight.from[0]) * t;
            let y = flight.from[1] + (to[1] - flight.from[1]) * t - lift;
            chip(frame, &flight.label).key(format!("flight/{index}")).absolute(x - 20.0, y - 15.0).opacity(1.0 - t * t * 0.85).scale(1.0 - t * 0.35)
        })
        .collect()
}

fn ghost(s: &State, frame: &Frame) -> Option<El> {
    let drag = s.drag.as_ref().filter(|d| d.active)?;
    let node = s.tree.node(drag.node);
    let label = format!("{}  {}", node.name, format::bytes(node.size));
    Some(chip(frame, &label).key("ghost").absolute(drag.x + 14.0, drag.y + 10.0).max_w(320.0))
}

fn menu_item(frame: &Frame, key: &str, label: &str, ink: Color, action: impl Fn(&mut State, u32, &mut Tx) + 'static) -> El {
    row().key(format!("menu/{key}"))
        .h(32.0)
        .px(12.0)
        .items_center()
        .radius(6.0)
        .hover_fill(frame.look.hover)
        .child(text(label).font(look::BODY).color(ink))
        .on_press_tx(move |s: &mut State, tx| {
            if let Some(menu) = s.menu.take() {
                action(s, menu.node, tx);
            }
            tx.request_poll();
        })
}

fn menu(s: &State, frame: &Frame) -> Vec<El> {
    let Some(menu) = &s.menu else { return Vec::new() };
    let look = &frame.look;
    let node = menu.node;
    let entry = s.tree.node(node);
    let staged = s.staged.contains(&node);
    let mut items = col().key("menu").w(232.0).padding(6.0).radius(10.0).fill(look.raised).border(1.0, look.border).shadow(10.0, 30.0, look.shadow);
    items = items.child(
        row().h(28.0).px(12.0).items_center().child(text(format!("{}  ·  {}", entry.name, format::bytes(entry.size))).font(look::TINY).color(look.dim).truncate()),
    );
    let stage_label = if staged { "Remove from collector" } else { "Stage for deletion" };
    items = items.child(menu_item(frame, "stage", stage_label, look.danger, |s, node, _| {
        let from = s.spot(node);
        s.toggle_stage(node, from);
    }));
    if s.tree.is_container(node) && node != s.root {
        items = items.child(menu_item(frame, "drill", "Open in map", look.text, |s, node, _| s.drill(node)));
    }
    let reveal_label = format!("Show in {}", crate::platform::FILE_MANAGER);
    items = items.child(menu_item(frame, "reveal", &reveal_label, look.text, |s, node, tx| {
        if tx.reveal_path(s.tree.path(node)).is_err() {
            s.notify(format!("{} could not show that item.", crate::platform::FILE_MANAGER));
        }
    }));
    items = items.child(menu_item(frame, "open", "Open", look.text, |s, node, tx| {
        if tx.open_path(s.tree.path(node)).is_err() {
            s.notify("That item could not be opened.");
        }
    }));
    if s.tree.is_container(node) {
        items = items.child(menu_item(frame, "rescan", "Rescan folder", look.text, |s, node, _| s.rescan(node)));
    }
    let rows = 2.0 + f32::from(u8::from(s.tree.is_container(node) && node != s.root)) + f32::from(u8::from(s.tree.is_container(node))) + 1.0;
    let height = 28.0 + rows * 32.0 + 12.0;
    let x = menu.x.min(frame.width - 240.0).max(4.0);
    let y = menu.y.min(frame.height - height - 4.0).max(4.0);
    let backdrop = el()
        .key("menu/backdrop")
        .absolute(0.0, 0.0)
        .size(frame.width, frame.height)
        .on_press(|s: &mut State| s.menu = None)
        .on_secondary_press(|s: &mut State, _, _| s.menu = None);
    vec![backdrop, items.absolute(x, y)]
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (width, height) = cx.window_size();
    let frame = Frame { look: Look::new(cx.system_dark()), width, height };
    let body = match s.screen {
        Screen::Start => start::start(s, &frame),
        Screen::Icon => return logo::logo(width.min(height)),
        Screen::Scanning => start::scanning(s, &frame),
        Screen::Map => map::screen(s, &frame),
    };
    let mut root = el()
        .key("root")
        .w_full()
        .h_full()
        .fill(frame.look.background)
        .on_layout(|s: &mut State, rect| s.window = (rect[2], rect[3]))
        .on_drop_files(|s: &mut State, paths, tx| {
            if let Some(folder) = paths.iter().find(|p| p.is_dir())
                && s.job.is_none()
            {
                s.begin_scan(folder.clone(), scan::Engine::Walk);
                tx.request_poll();
            }
        })
        .child(body);
    let panel = if s.screen == Screen::Map { collector::panel(s, &frame) } else { None };
    for overlay in panel.into_iter().chain(flights(s, &frame)).chain(ghost(s, &frame)).chain(menu(s, &frame)).chain(notice(s, &frame)) {
        root = root.child(overlay);
    }
    root
}

pub fn on_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.screen != Screen::Map {
        return false;
    }
    tx.request_poll();
    let hovered = s.hover.map(|h| h.target);
    match &event.key {
        Key::Delete => {
            if let Some(Target::Node(node)) = hovered {
                let from = s.spot(node);
                s.toggle_stage(node, from);
            }
            true
        }
        Key::Enter => {
            if let Some(target) = hovered {
                s.activate(target);
            }
            true
        }
        Key::Escape | Key::Backspace => {
            if s.menu.take().is_some() {
            } else if s.countdown.take().is_some() {
            } else if s.expanded_group.take().is_some() {
            } else if s.collector_open {
                s.collector_open = false;
            } else {
                s.go_up();
            }
            true
        }
        _ if event.is_command('r') => {
            s.rescan(s.root);
            true
        }
        _ => false,
    }
}
