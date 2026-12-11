use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::canvas::stroke::point_to_segment_distance;
use crate::config::palette::RgbaColor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Line,
    Arrow,
    Rect,
    Ellipse,
}

#[derive(Debug, Clone)]
pub struct Shape {
    pub id: u64,
    pub kind: ShapeKind,
    pub start: Vec2,
    pub end: Vec2,
    pub color: RgbaColor,
    pub width: f32,
}

impl Shape {
    /// Returns the end point constrained when Shift is held:
    /// - Line / Arrow: snaps to nearest 45-degree angle
    /// - Rect / Ellipse: forces equal width and height (square / circle)
    pub fn constrain_end(kind: ShapeKind, start: Vec2, end: Vec2, constrain: bool) -> Vec2 {
        if !constrain {
            return end;
        }
        let delta = end - start;
        match kind {
            ShapeKind::Line | ShapeKind::Arrow => {
                let len = delta.length();
                if len <= f32::EPSILON {
                    return end;
                }
                let angle = delta.y.atan2(delta.x);
                let step = std::f32::consts::FRAC_PI_4;
                let snapped = (angle / step).round() * step;
                start + Vec2::new(snapped.cos(), snapped.sin()) * len
            }
            ShapeKind::Rect | ShapeKind::Ellipse => {
                let side = delta.x.abs().max(delta.y.abs());
                let sx = if delta.x < 0.0 { -1.0 } else { 1.0 };
                let sy = if delta.y < 0.0 { -1.0 } else { 1.0 };
                start + Vec2::new(sx * side, sy * side)
            }
        }
    }

    pub fn hit_test(&self, cursor: Vec2, threshold: f32) -> bool {
        let radius = threshold + self.width * 0.5;
        match self.kind {
            ShapeKind::Line | ShapeKind::Arrow => {
                point_to_segment_distance(cursor, self.start, self.end) <= radius
            }
            ShapeKind::Rect => {
                let min = self.start.min(self.end);
                let max = self.start.max(self.end);
                let tl = min;
                let tr = Vec2::new(max.x, min.y);
                let br = max;
                let bl = Vec2::new(min.x, max.y);
                point_to_segment_distance(cursor, tl, tr) <= radius
                    || point_to_segment_distance(cursor, tr, br) <= radius
                    || point_to_segment_distance(cursor, br, bl) <= radius
                    || point_to_segment_distance(cursor, bl, tl) <= radius
            }
            ShapeKind::Ellipse => {
                let min = self.start.min(self.end);
                let max = self.start.max(self.end);
                let center = (min + max) * 0.5;
                let radii = ((max - min) * 0.5).max(Vec2::splat(1.0));
                let rel = (cursor - center) / radii;
                let norm = rel.length();
                let approx_dist = (norm - 1.0).abs() * radii.x.min(radii.y);
                approx_dist <= radius
            }
        }
    }
}
