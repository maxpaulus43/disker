use rune::{Color, El, Shape, canvas};
use std::f32::consts::TAU;

const TILE: (f32, f32, f32) = (0.2, 0.012, 265.0);
const CORE: (f32, f32, f32) = (0.96, 0.005, 265.0);
const INNER: [(f32, f32, f32); 5] = [(0.0, 0.4, 255.0), (0.4, 0.62, 300.0), (0.62, 0.78, 340.0), (0.78, 0.9, 60.0), (0.9, 1.0, 150.0)];
const OUTER: [(f32, f32, f32); 6] = [(0.0, 0.2, 255.0), (0.2, 0.34, 255.0), (0.4, 0.54, 300.0), (0.62, 0.71, 340.0), (0.78, 0.83, 60.0), (0.9, 0.95, 150.0)];

fn arc(size: f32, from: f32, to: f32, inner: f32, outer: f32) -> Vec<[f32; 2]> {
    let centre = size / 2.0;
    let gap = size * 0.011;
    let mut points = Vec::new();
    let mut trace = |radius: f32, reverse: bool| {
        let inset = (gap / radius).min((to - from) * TAU / 2.2);
        let (a0, a1) = (from * TAU + inset, to * TAU - inset);
        let steps = (((a1 - a0) / 0.06).ceil() as usize).max(2);
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            let angle = if reverse { a1 + (a0 - a1) * t } else { a0 + (a1 - a0) * t };
            points.push([centre + radius * angle.sin(), centre - radius * angle.cos()]);
        }
    };
    trace(outer * size, false);
    trace(inner * size, true);
    points
}

fn disc(size: f32, radius: f32) -> Vec<[f32; 2]> {
    (0..64)
        .map(|step| {
            let angle = step as f32 / 64.0 * TAU;
            [size / 2.0 + radius * size * angle.sin(), size / 2.0 - radius * size * angle.cos()]
        })
        .collect()
}

pub fn logo(size: f32) -> El {
    let tile: Color = rune::oklch(TILE.0, TILE.1, TILE.2);
    let mut shape = Shape::new().rounded_rect([0.0, 0.0, size, size], size * 0.225, tile).fill(disc(size, 0.135), rune::oklch(CORE.0, CORE.1, CORE.2));
    for (from, to, hue) in INNER {
        shape = shape.fill(arc(size, from, to, 0.165, 0.3), rune::oklch(0.64, 0.17, hue));
    }
    for (index, (from, to, hue)) in OUTER.into_iter().enumerate() {
        let lightness = if index % 2 == 0 { 0.76 } else { 0.83 };
        shape = shape.fill(arc(size, from, to, 0.315, 0.425), rune::oklch(lightness, 0.11, hue));
    }
    canvas(shape).key("logo").size(size, size)
}
