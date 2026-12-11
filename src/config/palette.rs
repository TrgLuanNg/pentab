use serde::{Deserialize, Serialize};

/// RGBA color represented as normalized floats in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RgbaColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl RgbaColor {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn from_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    pub const fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    pub fn to_u8_array(self) -> [u8; 4] {
        [
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }

    pub fn to_egui_color32(self) -> egui::Color32 {
        let [r, g, b, a] = self.to_u8_array();
        egui::Color32::from_rgba_unmultiplied(r, g, b, a)
    }

    pub fn from_egui_color32(color: egui::Color32) -> Self {
        Self::from_u8(color.r(), color.g(), color.b(), color.a())
    }
}

/// Curated Epic Pen-style preset color palette.
pub const PRESET_COLORS: &[(&str, RgbaColor)] = &[
    ("Crimson", RgbaColor::from_u8(239, 68, 68, 255)),
    ("Orange", RgbaColor::from_u8(249, 115, 22, 255)),
    ("Amber", RgbaColor::from_u8(250, 204, 21, 255)),
    ("Emerald", RgbaColor::from_u8(34, 197, 94, 255)),
    ("Sky", RgbaColor::from_u8(56, 189, 248, 255)),
    ("Indigo", RgbaColor::from_u8(99, 102, 241, 255)),
    ("Magenta", RgbaColor::from_u8(236, 72, 153, 255)),
    ("White", RgbaColor::from_u8(248, 250, 252, 255)),
    ("Slate", RgbaColor::from_u8(100, 116, 139, 255)),
    ("Black", RgbaColor::from_u8(15, 23, 42, 255)),
];

/// Quick-pick brush diameters in logical pixels.
pub const PRESET_SIZES: &[f32] = &[3.0, 6.0, 12.0, 22.0];
