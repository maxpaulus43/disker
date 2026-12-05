use super::{Frame, collector, quiet_button, sidebar};
use crate::look;
use crate::model::NONE;
use crate::state::{COLLECTOR, SIDEBAR, State, TOP_BAR};
use crate::sunburst::{self, Geometry, Hit, LEVELS, Sector, Target, Zoom};
use crate::format;
use rune::{Color, Drag, El, Phase, Shape, Tx, canvas, col, el, row, text};
use std::f32::consts::TAU;

fn tinted(s: &State, frame: &Frame, target: Target, color: Color) -> Color {
    let staged = matches!(target, Target::Node(node) if s.staged_root(node).is_some());
    let color = if staged { color.mix(frame.look.danger, 0.78) } else { color };
    if s.hover.is_some_and(|h| h.target == target) {
        let lifted = Color { a: 1.0, ..color };
        lifted.mix(if frame.look.dark { Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } } else { Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 } }, 0.28)
    } else {
        color
    }
}

fn faded(color: Color, alpha: f32) -> Color {
    Color { a: color.a * alpha.clamp(0.0, 1.0), ..color }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn zooming(s: &State, frame: &Frame, geometry: &Geometry, out: &mut Vec<(Sector, Color)>) -> bool {
    let Some(zoom) = &s.zoom else { return false };
    let Some(focus) = zoom.layout.focus else { return false };
    let eased = sunburst::ease(zoom.anim.progress(s.now));
    let amount = if zoom.inward { eased } else { 1.0 - eased };
    let lens = Zoom { focus, amount };
    let level = lens.level(0);
    out.push((Sector { a0: 0.0, a1: TAU, inner: geometry.radius(level - 1.0), outer: geometry.radius(level) }, frame.look.raised));
    let mut chain = Vec::new();
    for petal in &zoom.layout.petals {
        let (sector, fade) = sunburst::sector(petal, geometry, Some(&lens));
        if fade <= 0.0 || sector.a1 - sector.a0 < 0.003 {
            continue;
        }
        let outer = frame.look.petal(&s.tree, petal.target, petal.slot, petal.depth);
        let on_chain = matches!(petal.target, Target::Node(node) if s.tree.contains(node, focus.node));
        let color = match petal.focus_slot {
            Some(slot) => outer.mix(frame.look.petal(&s.tree, petal.target, slot, petal.depth.saturating_sub(focus.depth)), amount),
            None if on_chain => outer.mix(frame.look.raised, amount),
            None => outer,
        };
        let entry = (sector, faded(tinted(s, frame, petal.target, color), fade));
        if on_chain { chain.push(entry) } else { out.push(entry) }
    }
    out.extend(chain);
    true
}

fn morphing(s: &State, frame: &Frame, geometry: &Geometry, out: &mut Vec<(Sector, Color)>) -> bool {
    let Some(morph) = &s.morph else { return false };
    let t = sunburst::ease(morph.anim.progress(s.now));
    let before = sunburst::index(&morph.from);
    let after = sunburst::index(&s.petals);
    for old in morph.from.iter().filter(|p| !after.contains_key(&p.target)) {
        let (mut sector, _) = sunburst::sector(old, geometry, None);
        sector.a1 = lerp(sector.a1, sector.a0, t);
        let color = frame.look.petal(&s.tree, old.target, old.slot, old.depth).mix(frame.look.danger, 0.6);
        out.push((sector, faded(color, 1.0 - t)));
    }
    for petal in &s.petals {
        let (mut sector, _) = sunburst::sector(petal, geometry, None);
        let mut alpha = 1.0;
        match before.get(&petal.target) {
            Some(old) => {
                sector.a0 = lerp(old.a0, petal.a0, t);
                sector.a1 = lerp(old.a1, petal.a1, t);
            }
            None => {
                sector.a1 = lerp(sector.a0, sector.a1, t);
                alpha = t;
            }
        }
        let color = frame.look.petal(&s.tree, petal.target, petal.slot, petal.depth);
        out.push((sector, faded(tinted(s, frame, petal.target, color), alpha)));
    }
    true
}

fn resting(s: &State, frame: &Frame, geometry: &Geometry, out: &mut Vec<(Sector, Color)>) {
    let reveal = s.reveal.map(|anim| anim.progress(s.now));
    for petal in &s.petals {
        let (mut sector, _) = sunburst::sector(petal, geometry, None);
        if let Some(progress) = reveal {
            let sweep = sunburst::ease_out((progress * 1.5).min(1.0));
            let rise = sunburst::ease_out((progress * 2.4 - (petal.depth - 1) as f32 * 0.32).clamp(0.0, 1.0));
            sector.a0 *= sweep;
            sector.a1 *= sweep;
            sector.outer = lerp(sector.inner, sector.outer, rise);
        }
        let color = frame.look.petal(&s.tree, petal.target, petal.slot, petal.depth);
        out.push((sector, tinted(s, frame, petal.target, color)));
    }
}

fn shape(s: &State, frame: &Frame, geometry: &Geometry) -> Shape {
    let mut sectors = Vec::new();
    if !zooming(s, frame, geometry, &mut sectors) {
        sectors.push((Sector { a0: 0.0, a1: TAU, inner: 0.0, outer: geometry.core }, frame.look.raised));
        if !morphing(s, frame, geometry, &mut sectors) {
            resting(s, frame, geometry, &mut sectors);
        }
    }
    let mut shape = Shape::new();
    for (sector, color) in sectors {
        if color.a > 0.01
            && let Some(points) = sector.outline(geometry)
        {
            shape = shape.fill(points, color);
        }
    }
    if s.zoom.is_none() && s.morph.is_none() && s.reveal.is_none() {
        for petal in s.petals.iter().filter(|p| matches!(p.target, Target::Node(node) if s.staged.contains(&node))) {
            let (sector, _) = sunburst::sector(petal, geometry, None);
            if let Some(mut points) = sector.outline(geometry) {
                points.push(points[0]);
                shape = shape.stroke(points, 2.0, frame.look.text);
            }
        }
    }
    shape
}

fn on_drag(s: &mut State, drag: &mut Drag, tx: &mut Tx) {
    let point = drag.window_point();
    match drag.phase {
        Phase::Down => {
            s.map_offset = [point[0] - drag.x, point[1] - drag.y];
            s.pressed = s.hit_on_map(drag.x, drag.y);
        }
        Phase::Move => {
            if let Some(Hit::Petal(Target::Node(node))) = s.pressed {
                s.drag_moved(node, (drag.dx, drag.dy), point);
            }
        }
        Phase::Up => {
            let pressed = s.pressed.take();
            if !s.drag_released(drag.cancelled()) && !drag.cancelled() {
                match pressed {
                    Some(Hit::Center) => s.go_up(),
                    Some(Hit::Petal(target)) => s.activate(target),
                    None => {}
                }
            }
            tx.request_poll();
        }
    }
}

fn center_label(s: &State, frame: &Frame, geometry: &Geometry) -> El {
    let look = &frame.look;
    let root = s.tree.node(s.root);
    let width = geometry.core * 2.0 - 20.0;
    let name = s.tree.label(s.root);
    let mut label = col()
        .key("map/center")
        .absolute(geometry.cx - width / 2.0, geometry.cy - 34.0)
        .w(width)
        .items_center()
        .gap(2.0)
        .child(el().w(width).justify_center().child(text(name).font(look::STRONG).color(look.text).truncate_middle()))
        .child(text(format::bytes(root.size)).font(look::NUMBER).color(look.text))
        .child(text(format::files(u64::from(root.files))).font(look::TINY).color(look.dim));
    if root.parent != NONE {
        label = label.child(text("Click to go up").font(look::TINY).color(look.faint));
    }
    label
}

fn hover_card(s: &State, frame: &Frame) -> Option<El> {
    let look = &frame.look;
    let hover = s.hover?;
    let (title, size, detail) = match hover.target {
        Target::Node(node) => {
            let entry = s.tree.node(node);
            (entry.name.to_string(), entry.size, s.tree.path(node).display().to_string())
        }
        Target::Group(parent) => {
            let size = s.petals.iter().find(|p| p.target == hover.target).map_or(0, |p| p.size);
            ("Smaller objects".to_string(), size, format!("in {}", s.tree.path(parent).display()))
        }
    };
    let share = if s.tree.node(s.root).size == 0 { 0.0 } else { size as f64 / s.tree.node(s.root).size as f64 * 100.0 };
    Some(
        col().key("map/hover")
            .absolute(16.0, 14.0)
            .max_w(420.0)
            .gap(3.0)
            .child(text(title).font(look::STRONG).color(look.text).truncate())
            .child(text(format!("{}  ·  {share:.1}% of this view", format::bytes(size))).font(look::SMALL).color(look.dim))
            .child(text(detail).font(look::TINY).color(look.faint).truncate_middle()),
    )
}

fn top_bar(s: &State, frame: &Frame) -> El {
    let look = &frame.look;
    let mut bar = row().key("topbar").w_full().h(TOP_BAR - 1.0).px(12.0).gap(6.0).items_center().fill(look.panel);
    bar = bar.child(quiet_button(frame, "‹ Drives").key("home").on_press_tx(|s: &mut State, tx| {
        s.go_home();
        tx.request_poll();
    }));
    let chain = s.tree.ancestors(s.root);
    let skipped = chain.len().saturating_sub(4);
    let mut crumbs = row().gap(2.0).items_center().grow(1.0).shrink().ml(8.0);
    if skipped > 0 {
        crumbs = crumbs.child(text("…  ›").font(look::BODY).color(look.faint));
    }
    for (index, &node) in chain.iter().enumerate().skip(skipped) {
        let last = index + 1 == chain.len();
        let name = s.tree.label(node);
        let ink = if last { look.text } else { look.dim };
        crumbs = crumbs.child(
            el().key(format!("crumb/{node}"))
                .h(28.0)
                .px(8.0)
                .radius(6.0)
                .center()
                .hover_fill(look.hover)
                .max_w(220.0)
                .child(text(name).font(if last { look::STRONG } else { look::BODY }).color(ink).truncate())
                .on_press_tx(move |s: &mut State, tx| {
                    s.drill(node);
                    tx.request_poll();
                }),
        );
        if !last {
            crumbs = crumbs.child(text("›").font(look::BODY).color(look.faint));
        }
    }
    bar = bar.child(crumbs);
    if let Some(volume) = s.tree.volume {
        bar = bar.child(text(format!("{} free of {}", format::bytes(volume.free), format::bytes(volume.total))).font(look::SMALL).color(look.dim).mr(8.0));
    }
    let label = if s.rescan.is_some() { "Rescanning…" } else { "Rescan" };
    bar.child(quiet_button(frame, label).key("rescan").on_press_tx(|s: &mut State, tx| {
        s.rescan(s.root);
        tx.request_poll();
    }))
}

fn map_area(s: &State, frame: &Frame) -> El {
    let (width, height) = (frame.width - SIDEBAR, frame.height - TOP_BAR - COLLECTOR);
    let geometry = Geometry::fit(width, height);
    let surface = canvas(shape(s, frame, &geometry))
        .key("map/canvas")
        .absolute(0.0, 0.0)
        .size(width, height)
        .on_pointer_move_local(|s: &mut State, event, tx| {
            let before = s.hover;
            s.map_offset = [event.window_x - event.x, event.window_y - event.y];
            s.pointer_on_map(event.x, event.y);
            if before == s.hover {
                tx.local_only();
            }
        })
        .on_hover_change(|s: &mut State, inside, _| {
            if !inside && s.hover.is_some_and(|h| h.on_map) && s.menu.is_none() {
                s.hover = None;
            }
        })
        .on_drag(on_drag)
        .on_secondary_press_local(|s: &mut State, event, _| {
            if let Some(Hit::Petal(Target::Node(node))) = s.hit_on_map(event.x, event.y) {
                s.menu = Some(crate::state::Menu { node, x: event.window_x, y: event.window_y });
            }
        });
    let mut area = el().key("map").size(width, height).child(surface).child(center_label(s, frame, &geometry));
    if let Some(card) = hover_card(s, frame) {
        area = area.child(card);
    }
    let legend = text(format!("{LEVELS} levels shown  ·  Delete key stages the item under the pointer")).font(look::TINY).color(frame.look.faint);
    area.child(el().absolute(16.0, height - 26.0).child(legend))
}

pub fn screen(s: &State, frame: &Frame) -> El {
    let look = &frame.look;
    col().key("map-screen")
        .w_full()
        .h_full()
        .child(top_bar(s, frame))
        .child(el().w_full().h(1.0).fill(look.border))
        .child(
            row().w_full().grow(1.0).min_h(0.0).child(map_area(s, frame)).child(el().w(1.0).h_full().fill(look.border)).child(sidebar::sidebar(s, frame)),
        )
        .child(collector::bar(s, frame))
}
