use crate::model::{Kind, Tree};
use crate::sunburst::Target;
use rune::Color;
use rune::tok::TextStyle;

pub const HEADLINE: TextStyle = TextStyle::new(28.0, 650.0);
pub const TITLE: TextStyle = TextStyle::new(17.0, 600.0);
pub const STRONG: TextStyle = TextStyle::new(13.5, 600.0);
pub const BODY: TextStyle = TextStyle::new(13.5, 420.0);
pub const SMALL: TextStyle = TextStyle::new(12.0, 450.0);
pub const TINY: TextStyle = TextStyle::new(11.0, 550.0);
pub const NUMBER: TextStyle = TextStyle::new(22.0, 650.0);

const HUES: [f32; 8] = [255.0, 300.0, 340.0, 60.0, 95.0, 150.0, 195.0, 225.0];

fn decode(channel: u32) -> f32 {
    let value = (channel & 0xFF) as f32 / 255.0;
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn rgb(hex: u32) -> Color {
    Color { r: decode(hex >> 16), g: decode(hex >> 8), b: decode(hex), a: 1.0 }
}

#[derive(Clone, Copy)]
pub struct Look {
    pub dark: bool,
    pub background: Color,
    pub panel: Color,
    pub raised: Color,
    pub border: Color,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub hover: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub good: Color,
    pub warn: Color,
    pub shadow: Color,
}

impl Look {
    pub fn new(dark: bool) -> Look {
        if dark {
            Look {
                dark,
                background: rgb(0x12141A),
                panel: rgb(0x191C24),
                raised: rgb(0x232733),
                border: rgb(0x2D3240),
                text: rgb(0xECEEF4),
                dim: rgb(0x9BA2B2),
                faint: rgb(0x646B7B),
                hover: rgb(0x2A2F3D),
                accent: rune::oklch(0.72, 0.15, 255.0),
                on_accent: rgb(0x0B1020),
                danger: rune::oklch(0.66, 0.2, 25.0),
                good: rune::oklch(0.74, 0.15, 150.0),
                warn: rune::oklch(0.8, 0.14, 80.0),
                shadow: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.5 },
            }
        } else {
            Look {
                dark,
                background: rgb(0xF3F4F7),
                panel: rgb(0xFFFFFF),
                raised: rgb(0xECEEF3),
                border: rgb(0xD9DCE4),
                text: rgb(0x1A1D25),
                dim: rgb(0x5E6573),
                faint: rgb(0x9097A5),
                hover: rgb(0xE4E7EE),
                accent: rune::oklch(0.56, 0.18, 258.0),
                on_accent: rgb(0xFFFFFF),
                danger: rune::oklch(0.56, 0.21, 27.0),
                good: rune::oklch(0.6, 0.15, 150.0),
                warn: rune::oklch(0.7, 0.15, 75.0),
                shadow: Color { r: 0.1, g: 0.12, b: 0.2, a: 0.18 },
            }
        }
    }

    pub fn folder(&self, slot: u32, depth: u32, variant: u32) -> Color {
        let step = depth.saturating_sub(1) as f32;
        let wobble = if variant % 2 == 0 { 0.0 } else { 0.022 };
        let base = if self.dark { 0.6 } else { 0.64 };
        let lightness = (base + step * 0.045 + wobble).min(0.9);
        let chroma = (0.165 - step * 0.02).max(0.06);
        rune::oklch(lightness, chroma, HUES[slot as usize % HUES.len()] + step * 4.0)
    }

    pub fn file(&self, depth: u32, variant: u32) -> Color {
        let step = depth.saturating_sub(1) as f32;
        let wobble = if variant % 2 == 0 { 0.0 } else { 0.025 };
        let base = if self.dark { 0.44 } else { 0.7 };
        rune::oklch(base + step * 0.035 + wobble, 0.012, 260.0)
    }

    pub fn petal(&self, tree: &Tree, target: Target, slot: u32, depth: u32) -> Color {
        match target {
            Target::Group(_) => self.folder(slot, depth, 0).alpha(0.38),
            Target::Node(id) => match tree.node(id).kind {
                Kind::Dir => self.folder(slot, depth, id),
                Kind::File => self.file(depth, id),
                Kind::Restricted => rune::oklch(0.5, 0.11, 320.0),
                Kind::Hidden => rune::oklch(if self.dark { 0.33 } else { 0.84 }, 0.02, 290.0),
            },
        }
    }

    pub fn usage(&self, fraction: f32) -> Color {
        if fraction < 0.6 {
            self.good
        } else if fraction < 0.85 {
            self.warn
        } else {
            self.danger
        }
    }
}
