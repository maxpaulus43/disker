use crate::fixture;
use crate::state::{Anim, COUNTDOWN_SECONDS, Hover, Menu, Screen, State};
use crate::sunburst::Target;

fn base(s: &mut State) {
    s.drives = fixture::drives();
    s.elevated = false;
    s.needs_disk_permission = false;
    s.sync = true;
    s.pending_scan = None;
    s.update = None;
    s.update_check = None;
    s.screen = Screen::Start;
}

fn map(s: &mut State) {
    base(s);
    s.install(fixture::tree());
    s.reveal = None;
}

fn child(s: &State, parent: u32, index: usize) -> u32 {
    s.tree.node(parent).children[index]
}

fn reveal(s: &mut State) {
    base(s);
    s.install(fixture::tree());
}

fn scanning(s: &mut State) {
    base(s);
    s.screen = Screen::Scanning;
}

fn drilled(s: &mut State) {
    map(s);
    let users = child(s, 0, 0);
    let inner = child(s, users, 0);
    s.drill(users);
    s.zoom = None;
    s.drill(inner);
    s.zoom = None;
}

fn zoom(s: &mut State) {
    map(s);
    let target = child(s, 0, 1);
    s.drill(target);
}

fn zoom_out(s: &mut State) {
    drilled(s);
    s.drill(0);
}

fn hover(s: &mut State) {
    map(s);
    let target = child(s, child(s, 0, 0), 0);
    s.hover = Some(Hover { target: Target::Node(target), on_map: true });
}

fn smaller(s: &mut State) {
    map(s);
    let crowded = (1..s.tree.nodes.len() as u32).find(|&id| s.tree.is_container(id) && s.tree.node(id).children.len() > 14 && s.tree.depth_below(0, id) == 3);
    if let Some(folder) = crowded {
        s.drill(folder);
        s.zoom = None;
        s.expanded_group = Some(folder);
    }
}

fn stage_some(s: &mut State) {
    let users = child(s, 0, 0);
    let games = child(s, 0, 2);
    let picks = [child(s, child(s, users, 0), 1), child(s, games, 0), child(s, child(s, users, 1), 0)];
    for pick in picks {
        s.toggle_stage(pick, None);
    }
    s.flights.clear();
}

fn staged(s: &mut State) {
    map(s);
    stage_some(s);
}

fn collector(s: &mut State) {
    staged(s);
    s.collector_open = true;
}

fn flight(s: &mut State) {
    map(s);
    let pick = child(s, child(s, 0, 2), 0);
    let from = s.spot(pick);
    s.toggle_stage(pick, from);
}

fn countdown(s: &mut State) {
    staged(s);
    s.countdown = Some(Anim::new(COUNTDOWN_SECONDS));
}

fn deleted(s: &mut State) {
    staged(s);
    let before = s.petals.clone();
    let freed: u64 = s.staged_bytes();
    for id in std::mem::take(&mut s.staged) {
        s.tree.remove(id);
    }
    s.petals = crate::sunburst::layout(&s.tree, 0, None).petals;
    s.morph = Some(crate::state::Morph { from: before, anim: Anim::new(0.6) });
    s.notify(format!("{} moved to {}.", crate::format::bytes(freed), crate::platform::TRASH_PHRASE));
}

fn menu(s: &mut State) {
    map(s);
    let node = child(s, child(s, 0, 0), 0);
    s.hover = Some(Hover { target: Target::Node(node), on_map: true });
    s.menu = Some(Menu { node, x: 420.0, y: 300.0 });
}

fn protected(s: &mut State) {
    map(s);
    let windows = (0..s.tree.node(0).children.len()).map(|i| child(s, 0, i)).find(|&id| &*s.tree.node(id).name == "Windows");
    if let Some(windows) = windows {
        s.toggle_stage(windows, None);
    }
}

pub const ALL: &[(&str, fn(&mut State))] = &[
    ("start", base),
    ("scanning", scanning),
    ("map", map),
    ("reveal", reveal),
    ("drilled", drilled),
    ("zoom", zoom),
    ("zoom-out", zoom_out),
    ("hover", hover),
    ("smaller", smaller),
    ("staged", staged),
    ("collector", collector),
    ("flight", flight),
    ("countdown", countdown),
    ("deleted", deleted),
    ("menu", menu),
    ("protected", protected),
    ("icon", icon),
    ("update", update),
];

fn update(s: &mut State) {
    base(s);
    s.update = Some("0.2.0".to_string());
}

fn icon(s: &mut State) {
    base(s);
    s.screen = Screen::Icon;
}
