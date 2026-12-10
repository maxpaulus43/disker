use super::{Frame, button, quiet_button};
use crate::look;
use crate::state::{COLLECTOR, COUNTDOWN_SECONDS, State};
use crate::format;
use rune::{El, ScrollSpec, col, el, row, text};

const PANEL_WIDTH: f32 = 460.0;
const PANEL_ROW: f32 = 40.0;

fn mode_switch(s: &State, frame: &Frame) -> El {
    let look = &frame.look;
    let option = |label: &str, key: &str, active: bool, permanent: bool| {
        el().key(format!("mode/{key}"))
            .h(26.0)
            .px(10.0)
            .radius(6.0)
            .center()
            .fill(if active { look.panel } else { look.raised })
            .child(text(label).font(look::SMALL).color(if active { look.text } else { look.dim }))
            .on_press_tx(move |s: &mut State, tx| {
                s.permanent = permanent;
                tx.request_poll();
            })
    };
    row().key("mode")
        .padding(3.0)
        .gap(2.0)
        .radius(9.0)
        .fill(look.raised)
        .border(1.0, look.border)
        .child(option(crate::platform::TRASH_NAME, "recycle", !s.permanent, false))
        .child(option("Permanent", "permanent", s.permanent, true))
}

fn summary(s: &State, frame: &Frame) -> El {
    let look = &frame.look;
    let dragging = s.drag.as_ref().is_some_and(|d| d.active);
    let count = s.staged.len() as u64;
    let (title, detail) = if dragging {
        ("Drop here to stage for deletion".to_string(), "Nothing is deleted until you press Delete.".to_string())
    } else if count == 0 {
        ("Collector is empty".to_string(), "Drag items here, or press Delete on anything you point at.".to_string())
    } else {
        (format!("{}  ·  {}", format::items(count), format::bytes(s.staged_bytes())), "Staged for deletion. Click to review.".to_string())
    };
    let badge = el()
        .size(36.0, 36.0)
        .radius(10.0)
        .center()
        .fill(if count > 0 || dragging { look.danger } else { look.raised })
        .child(text(count.to_string()).font(look::STRONG).color(if count > 0 || dragging { look.on_accent } else { look.dim }));
    row().key("collector/summary")
        .h(48.0)
        .px(8.0)
        .gap(12.0)
        .items_center()
        .radius(10.0)
        .grow(1.0)
        .shrink()
        .hover_fill(look.hover)
        .child(badge)
        .child(col().gap(2.0).grow(1.0).shrink().child(text(title).font(look::STRONG).color(look.text).truncate()).child(text(detail).font(look::SMALL).color(look.dim).truncate()))
        .on_press_tx(|s: &mut State, tx| {
            s.collector_open = !s.collector_open && !s.staged.is_empty();
            tx.request_poll();
        })
}

fn counting(s: &State, frame: &Frame, progress: f32) -> El {
    let look = &frame.look;
    let remaining = (COUNTDOWN_SECONDS as f32 * (1.0 - progress)).ceil().max(1.0) as u32;
    let destination = if s.permanent { "Deleting permanently".to_string() } else { format!("Moving to {}", crate::platform::TRASH_PHRASE) };
    let label = format!("{destination} in {remaining}…   {}  ·  {}", format::items(s.staged.len() as u64), format::bytes(s.staged_bytes()));
    row().key("collector/countdown")
        .w_full()
        .h_full()
        .px(16.0)
        .gap(12.0)
        .items_center()
        .child(el().size(36.0, 36.0).radius(18.0).center().fill(look.danger).child(text(remaining.to_string()).font(look::TITLE).color(look.on_accent)))
        .child(text(label).font(look::STRONG).color(look.text).truncate().grow(1.0))
        .child(quiet_button(frame, "Cancel").key("collector/cancel").on_press_tx(|s: &mut State, tx| {
            s.countdown = None;
            tx.request_poll();
        }))
}

pub fn bar(s: &State, frame: &Frame) -> El {
    let look = &frame.look;
    let dragging = s.drag.as_ref().is_some_and(|d| d.active);
    let over = dragging && s.drag.as_ref().is_some_and(|d| s.over_collector(d.y));
    let mut bar = el().key("collector").w_full().h(COLLECTOR).fill(if over { look.danger.alpha(0.22) } else { look.panel });
    bar = bar.child(el().absolute(0.0, 0.0).w(frame.width).h(if dragging { 2.0 } else { 1.0 }).fill(if dragging { look.danger } else { look.border }));
    if let Some(countdown) = &s.countdown {
        let progress = countdown.progress(s.now);
        bar = bar.child(el().absolute(0.0, 0.0).w(frame.width * progress).h(COLLECTOR).fill(look.danger.alpha(0.2)));
        return bar.child(counting(s, frame, progress));
    }
    if s.deletion.is_some() {
        return bar.child(row().w_full().h_full().px(16.0).items_center().child(text("Deleting…").font(look::STRONG).color(look.text)));
    }
    let delete = if s.staged.is_empty() {
        button("Delete", look.raised, look.faint, look.raised).border(1.0, look.border)
    } else {
        button("Delete", look.danger, look.on_accent, look.danger.brightness(1.1)).on_press_tx(|s: &mut State, tx| {
            s.request_delete();
            tx.request_poll();
        })
    };
    let content = row().w_full().h_full().px(10.0).gap(12.0).items_center().child(summary(s, frame)).child(mode_switch(s, frame)).child(delete.key("collector/delete"));
    bar.child(content)
}

pub fn panel(s: &State, frame: &Frame) -> Option<El> {
    if !s.collector_open || s.staged.is_empty() || s.countdown.is_some() {
        return None;
    }
    let look = &frame.look;
    let height = (s.staged.len() as f32 * PANEL_ROW).min(280.0) + 54.0;
    let mut list = col().w_full().grow(1.0).min_h(0.0).px(6.0).pb(6.0).scroll(ScrollSpec::default());
    for &node in &s.staged {
        let entry = s.tree.node(node);
        list = list.child(
            row().key(format!("staged/{node}"))
                .w_full()
                .h(PANEL_ROW)
                .px(8.0)
                .gap(10.0)
                .items_center()
                .radius(7.0)
                .hover_fill(look.hover)
                .child(
                    col().grow(1.0).shrink().gap(1.0).child(text(entry.name.to_string()).font(look::BODY).color(look.text).truncate()).child(
                        el().w_full().child(text(s.tree.path(node).display().to_string()).font(look::TINY).color(look.faint).truncate_middle()),
                    ),
                )
                .child(text(format::bytes(entry.size)).font(look::SMALL).color(look.dim))
                .child(
                    el().key(format!("staged/{node}/remove"))
                        .size(24.0, 24.0)
                        .radius(6.0)
                        .center()
                        .hover_fill(look.raised)
                        .child(text("×").font(look::TITLE).color(look.dim))
                        .on_press_tx(move |s: &mut State, tx| {
                            s.staged.retain(|&id| id != node);
                            tx.request_poll();
                        }),
                ),
        );
    }
    let title = row().w_full().h(46.0).px(14.0).items_center().child(text("Staged for deletion").font(look::STRONG).color(look.text).grow(1.0)).child(
        el().key("staged/clear")
            .h(26.0)
            .px(8.0)
            .radius(6.0)
            .center()
            .hover_fill(look.hover)
            .child(text("Clear all").font(look::SMALL).color(look.dim))
            .on_press_tx(|s: &mut State, tx| {
                s.staged.clear();
                s.collector_open = false;
                tx.request_poll();
            }),
    );
    Some(
        col().key("collector/panel")
            .absolute(10.0, frame.height - COLLECTOR - height - 8.0)
            .w(PANEL_WIDTH.min(frame.width - 20.0))
            .h(height)
            .radius(12.0)
            .fill(look.raised)
            .border(1.0, look.border)
            .shadow(10.0, 30.0, look.shadow)
            .child(title)
            .child(list),
    )
}
