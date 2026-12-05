use super::Frame;
use crate::look;
use crate::model::Kind;
use crate::state::{Hover, Menu, SIDEBAR, State};
use crate::sunburst::{self, Petal, Target};
use crate::format;
use rune::{Color, Drag, El, Phase, ScrollSpec, Tx, col, el, row, text};
use std::collections::HashMap;

const LEADING: usize = 8;
const LISTED: usize = 60;
const EXPANDED: usize = 400;

pub fn large_count(s: &State, parent: u32) -> usize {
    let node = s.tree.node(parent);
    node.children
        .iter()
        .enumerate()
        .take_while(|&(index, &child)| index < LEADING || (index < LISTED && s.tree.node(child).size.saturating_mul(300) >= node.size))
        .count()
}

fn on_drag(node: u32) -> impl Fn(&mut State, &mut Drag, &mut Tx) {
    move |s, drag, tx| match drag.phase {
        Phase::Down => {}
        Phase::Move => s.drag_moved(node, (drag.dx, drag.dy), drag.window_point()),
        Phase::Up => {
            if !s.drag_released(drag.cancelled()) && !drag.cancelled() {
                s.activate(Target::Node(node));
            }
            tx.request_poll();
        }
    }
}

fn swatch(color: Color) -> El {
    el().size(10.0, 10.0).radius(3.0).fill(color)
}

fn item_row(s: &State, frame: &Frame, node: u32, placed: &HashMap<Target, Petal>) -> El {
    let look = &frame.look;
    let entry = s.tree.node(node);
    let target = Target::Node(node);
    let staged_here = s.staged.contains(&node);
    let staged = s.staged_root(node).is_some();
    let color = match placed.get(&target) {
        Some(petal) => look.petal(&s.tree, target, petal.slot, petal.depth),
        None if entry.kind == Kind::Dir => look.faint,
        None => look.petal(&s.tree, target, 0, 1),
    };
    let hovered = s.hover.is_some_and(|h| h.target == target);
    let ink = if staged { look.danger } else { look.text };
    let suffix = match entry.kind {
        Kind::Dir => "",
        Kind::File => "",
        Kind::Restricted => "  (restricted)",
        Kind::Hidden => "",
    };
    let toggle = el()
        .key(format!("row/{node}/stage"))
        .size(24.0, 24.0)
        .radius(6.0)
        .center()
        .fill(if staged_here { look.danger } else { look.raised })
        .border(1.0, if staged_here { look.danger } else { look.border })
        .hover_fill(look.danger)
        .group_opacity(if staged_here { 1.0 } else { 0.0 }, 1.0)
        .child(text(if staged_here { "−" } else { "+" }).font(look::STRONG).color(if staged_here { look.on_accent } else { look.text }))
        .on_press_tx(move |s: &mut State, tx| {
            let from = tx.press_point().map(|p| [p.window_x, p.window_y]);
            s.toggle_stage(node, from);
            tx.request_poll();
        });
    let mut line = row()
        .key(format!("row/{node}"))
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(9.0)
        .items_center()
        .radius(7.0)
        .hover_group()
        .hover_fill(look.hover)
        .child(swatch(if staged { look.danger } else { color }))
        .child(text(format!("{}{suffix}", entry.name)).font(look::BODY).color(ink).truncate().grow(1.0))
        .child(text(format::bytes(entry.size)).font(look::SMALL).color(if staged { look.danger } else { look.dim }))
        .child(toggle)
        .on_hover_change(move |s: &mut State, inside, _| {
            if inside {
                s.hover = Some(Hover { target, on_map: false });
            } else if s.hover == Some(Hover { target, on_map: false }) {
                s.hover = None;
            }
        })
        .on_drag(on_drag(node))
        .on_secondary_press(move |s: &mut State, point, _| s.menu = Some(Menu { node, x: point.x, y: point.y }));
    if hovered || staged {
        line = line.fill(if staged { look.danger.alpha(0.12) } else { look.hover });
    }
    line
}

fn group_row(s: &State, frame: &Frame, parent: u32, count: usize, size: u64) -> El {
    let look = &frame.look;
    let hovered = s.hover.is_some_and(|h| h.target == Target::Group(parent));
    row().key(format!("row/group/{parent}"))
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(9.0)
        .items_center()
        .radius(7.0)
        .fill(if hovered { look.hover } else { look.panel })
        .hover_fill(look.hover)
        .child(swatch(look.faint.alpha(0.5)))
        .child(text(format!("{} smaller objects", format::count(count as u64))).font(look::BODY).color(look.dim).truncate().grow(1.0))
        .child(text(format::bytes(size)).font(look::SMALL).color(look.dim))
        .child(text("›").font(look::STRONG).color(look.faint))
        .on_press_tx(move |s: &mut State, tx| {
            s.expanded_group = Some(parent);
            tx.request_poll();
        })
}

fn header(s: &State, frame: &Frame, node: u32, expanded: bool) -> El {
    let look = &frame.look;
    let entry = s.tree.node(node);
    let name = s.tree.label(node);
    let title = if expanded { format!("Smaller objects in {name}") } else { name };
    let mut head = col().w_full().padding(16.0).gap(4.0);
    if expanded {
        head = head.child(
            el().key("group-back")
                .h(26.0)
                .px(8.0)
                .radius(6.0)
                .center()
                .self_start()
                .fill(look.raised)
                .hover_fill(look.hover)
                .child(text("‹ Back").font(look::SMALL).color(look.text))
                .on_press_tx(|s: &mut State, tx| {
                    s.expanded_group = None;
                    tx.request_poll();
                }),
        );
    }
    head.child(el().w_full().child(text(title).font(look::TITLE).color(look.text).truncate_middle()))
        .child(text(format!("{}  ·  {}", format::bytes(entry.size), format::files(u64::from(entry.files)))).font(look::SMALL).color(look.dim))
        .child(el().w_full().child(text(s.tree.path(node).display().to_string()).font(look::TINY).color(look.faint).truncate_middle()))
}

pub fn sidebar(s: &State, frame: &Frame) -> El {
    let look = &frame.look;
    let placed = sunburst::index(&s.petals);
    let expanded = s.expanded_group.filter(|&parent| s.tree.is_attached(parent));
    let node = expanded.unwrap_or_else(|| s.list_node());
    let children = &s.tree.node(node).children;
    let large = large_count(s, node);
    let mut list = col().key(format!("list/{node}/{}", expanded.is_some())).w_full().grow(1.0).min_h(0.0).px(8.0).pb(8.0).gap(1.0).scroll(ScrollSpec::default());
    if expanded.is_some() {
        for &child in children.iter().skip(large).take(EXPANDED) {
            list = list.child(item_row(s, frame, child, &placed));
        }
        let hidden = children.len().saturating_sub(large + EXPANDED);
        if hidden > 0 {
            list = list.child(el().h(30.0).px(10.0).items_center().child(text(format!("…and {} more", format::count(hidden as u64))).font(look::SMALL).color(look.faint)));
        }
    } else {
        for &child in children.iter().take(large) {
            list = list.child(item_row(s, frame, child, &placed));
        }
        if children.len() > large {
            let size = children.iter().skip(large).map(|&c| s.tree.node(c).size).sum();
            list = list.child(group_row(s, frame, node, children.len() - large, size));
        }
        if children.is_empty() {
            list = list.child(el().h(40.0).px(10.0).items_center().child(text("This folder is empty.").font(look::SMALL).color(look.faint)));
        }
    }
    col().key("sidebar")
        .w(SIDEBAR - 1.0)
        .h_full()
        .min_h(0.0)
        .fill(look.panel)
        .child(header(s, frame, node, expanded.is_some()))
        .child(el().w_full().h(1.0).fill(look.border).mb(6.0))
        .child(list)
}
