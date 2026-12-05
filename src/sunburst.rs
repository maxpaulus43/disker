use crate::model::{Kind, Tree};
use std::collections::HashMap;
use std::f32::consts::TAU;

pub const LEVELS: u32 = 5;
const MIN_PETAL: f32 = 0.014;
const MIN_GROUP: f32 = 0.004;
const RING_DECAY: f32 = 0.8;
const GAP: f32 = 0.8;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Target {
    Node(u32),
    Group(u32),
}

impl Target {
}

#[derive(Clone, Copy, Debug)]
pub struct Petal {
    pub target: Target,
    pub depth: u32,
    pub a0: f32,
    pub a1: f32,
    pub slot: u32,
    pub focus_slot: Option<u32>,
    pub size: u64,
}

#[derive(Clone, Copy)]
pub struct Focus {
    pub node: u32,
    pub a0: f32,
    pub a1: f32,
    pub depth: u32,
}

#[derive(Default)]
pub struct Layout {
    pub petals: Vec<Petal>,
    pub focus: Option<Focus>,
}

struct Placer<'a> {
    tree: &'a Tree,
    chain: Vec<u32>,
    focus: Option<u32>,
    out: Layout,
}

#[derive(Clone, Copy)]
struct Frame {
    a0: f32,
    a1: f32,
    depth: u32,
    slot: u32,
    focus_slot: Option<u32>,
    scale: f32,
    limit: u32,
}

impl Placer<'_> {
    fn place(&mut self, node: u32, frame: Frame) {
        let parent = self.tree.node(node);
        if parent.size == 0 || frame.depth >= frame.limit {
            return;
        }
        let span = frame.a1 - frame.a0;
        let mut cursor = frame.a0;
        let mut rest = 0u64;
        let is_focus = self.focus == Some(node);
        for (index, &child) in parent.children.iter().enumerate() {
            let entry = self.tree.node(child);
            let angle = span * (entry.size as f64 / parent.size as f64) as f32;
            let on_chain = self.chain.contains(&child);
            if angle * frame.scale < MIN_PETAL && !on_chain {
                rest += entry.size;
                continue;
            }
            let mut inner = Frame { a0: cursor, a1: cursor + angle, depth: frame.depth + 1, ..frame };
            if frame.depth == 0 {
                inner.slot = index as u32;
            }
            if is_focus {
                inner.focus_slot = Some(index as u32);
            }
            if self.focus == Some(child) {
                inner.scale = TAU / angle.max(1e-6);
                inner.limit = inner.depth + LEVELS;
                self.out.focus = Some(Focus { node: child, a0: inner.a0, a1: inner.a1, depth: inner.depth });
            }
            self.out.petals.push(Petal {
                target: Target::Node(child),
                depth: inner.depth,
                a0: inner.a0,
                a1: inner.a1,
                slot: inner.slot,
                focus_slot: inner.focus_slot,
                size: entry.size,
            });
            if entry.kind == Kind::Dir {
                self.place(child, inner);
            }
            cursor += angle;
        }
        let angle = span * (rest as f64 / parent.size as f64) as f32;
        if rest > 0 && angle * frame.scale >= MIN_GROUP {
            self.out.petals.push(Petal {
                target: Target::Group(node),
                depth: frame.depth + 1,
                a0: cursor,
                a1: cursor + angle,
                slot: if frame.depth == 0 { parent.children.len() as u32 } else { frame.slot },
                focus_slot: if is_focus { Some(parent.children.len() as u32) } else { frame.focus_slot },
                size: rest,
            });
        }
    }
}

pub fn layout(tree: &Tree, root: u32, focus: Option<u32>) -> Layout {
    let chain = focus.map(|f| tree.ancestors(f)).unwrap_or_default();
    let mut placer = Placer { tree, chain, focus, out: Layout::default() };
    placer.place(root, Frame { a0: 0.0, a1: TAU, depth: 0, slot: 0, focus_slot: None, scale: 1.0, limit: LEVELS });
    placer.out
}

#[derive(Clone, Copy)]
pub struct Geometry {
    pub cx: f32,
    pub cy: f32,
    pub core: f32,
    pub rim: f32,
}

impl Geometry {
    pub fn fit(width: f32, height: f32) -> Geometry {
        let rim = (width.min(height) / 2.0 - 28.0).max(60.0);
        Geometry { cx: width / 2.0, cy: height / 2.0, core: rim * 0.25, rim }
    }

    pub fn radius(&self, level: f32) -> f32 {
        if level <= -1.0 {
            0.0
        } else if level <= 0.0 {
            self.core * (1.0 + level)
        } else {
            let full = 1.0 - RING_DECAY.powi(LEVELS as i32);
            self.core + (self.rim - self.core) * (1.0 - RING_DECAY.powf(level)) / full
        }
    }

    fn level_at(&self, radius: f32) -> Option<u32> {
        (0..=LEVELS).find(|&level| radius < self.radius(level as f32))
    }

    pub fn point(&self, radius: f32, angle: f32) -> [f32; 2] {
        [self.cx + radius * angle.sin(), self.cy - radius * angle.cos()]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Center,
    Petal(Target),
}

pub fn hit(petals: &[Petal], geometry: &Geometry, x: f32, y: f32) -> Option<Hit> {
    let (dx, dy) = (x - geometry.cx, y - geometry.cy);
    let level = geometry.level_at((dx * dx + dy * dy).sqrt())?;
    if level == 0 {
        return Some(Hit::Center);
    }
    let angle = dx.atan2(-dy).rem_euclid(TAU);
    petals.iter().find(|p| p.depth == level && p.a0 <= angle && angle < p.a1).map(|p| Hit::Petal(p.target))
}

#[derive(Clone, Copy)]
pub struct Sector {
    pub a0: f32,
    pub a1: f32,
    pub inner: f32,
    pub outer: f32,
}

impl Sector {
    pub fn middle(&self, geometry: &Geometry) -> [f32; 2] {
        geometry.point((self.inner + self.outer) / 2.0, (self.a0 + self.a1) / 2.0)
    }

    pub fn outline(&self, geometry: &Geometry) -> Option<Vec<[f32; 2]>> {
        let span = self.a1 - self.a0;
        if self.outer - self.inner < 0.6 || span <= 0.0 {
            return None;
        }
        let full = span >= TAU - 1e-3;
        let arc = |radius: f32, reverse: bool, points: &mut Vec<[f32; 2]>| {
            let inset = if full || radius < 1.0 { 0.0 } else { (GAP / radius).min(span / 2.0) };
            let (from, to) = (self.a0 + inset, self.a1 - inset);
            let steps = (((to - from) / 0.045).ceil() as usize).max(1);
            for step in 0..=steps {
                let t = step as f32 / steps as f32;
                let angle = if reverse { to + (from - to) * t } else { from + (to - from) * t };
                points.push(geometry.point(radius, angle));
            }
        };
        let mut points = Vec::new();
        arc((self.outer - GAP).max(0.0), false, &mut points);
        if self.inner > 0.5 {
            arc(self.inner + GAP, true, &mut points);
        } else if !full {
            points.push([geometry.cx, geometry.cy]);
        }
        Some(points)
    }
}

#[derive(Clone, Copy)]
pub struct Zoom {
    pub focus: Focus,
    pub amount: f32,
}

impl Zoom {
    pub fn angle(&self, angle: f32) -> f32 {
        let from = self.focus.a0 * self.amount;
        let to = TAU + (self.focus.a1 - TAU) * self.amount;
        ((angle - from) / (to - from).max(1e-6) * TAU).clamp(0.0, TAU)
    }

    pub fn level(&self, depth: u32) -> f32 {
        depth as f32 - self.focus.depth as f32 * self.amount
    }
}

pub fn sector(petal: &Petal, geometry: &Geometry, zoom: Option<&Zoom>) -> (Sector, f32) {
    let (a0, a1, level) = match zoom {
        Some(zoom) => (zoom.angle(petal.a0), zoom.angle(petal.a1), zoom.level(petal.depth)),
        None => (petal.a0, petal.a1, petal.depth as f32),
    };
    let fade = (LEVELS as f32 + 1.0 - level).clamp(0.0, 1.0);
    (Sector { a0, a1, inner: geometry.radius(level - 1.0), outer: geometry.radius(level) }, fade)
}

pub fn index(petals: &[Petal]) -> HashMap<Target, Petal> {
    petals.iter().map(|p| (p.target, *p)).collect()
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
