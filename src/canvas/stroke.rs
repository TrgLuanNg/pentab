use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::config::palette::RgbaColor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrokeStyle {
    Pen,
    Highlighter,
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokePoint {
    pub pos: Vec2,
    /// Normalized pressure in `[0.25, 1.35]` (1.0 is nominal mouse width).
    pub pressure: f32,
    pub time_secs: f64,
}

#[derive(Debug, Clone)]
pub struct Stroke {
    pub id: u64,
    pub style: StrokeStyle,
    pub color: RgbaColor,
    pub base_width: f32,
    pub points: Vec<StrokePoint>,
    /// Cached smoothed sample points for fast GPU tessellation & hit-testing.
    pub smoothed: Vec<StrokePoint>,
}

impl Stroke {
    pub fn new(id: u64, style: StrokeStyle, color: RgbaColor, base_width: f32) -> Self {
        Self {
            id,
            style,
            color,
            base_width: base_width.max(1.0),
            points: Vec::with_capacity(32),
            smoothed: Vec::with_capacity(64),
        }
    }

    /// Appends a raw sample if it moves far enough from the previous point,
    /// computing velocity-based tapering when hardware pressure is absent.
    pub fn push_point(&mut self, pos: Vec2, raw_pressure: Option<f32>, time_secs: f64) -> bool {
        if let Some(&last) = self.points.last() {
            let dist = pos.distance(last.pos);
            if dist < 1.5 {
                return false;
            }
            let pressure = match raw_pressure {
                Some(p) => p.clamp(0.25, 1.35),
                None if self.style == StrokeStyle::Pen => {
                    let dt = (time_secs - last.time_secs).max(0.001) as f32;
                    let speed = (dist / dt).clamp(0.0, 2200.0);
                    // Faster movement narrows slightly; slow deliberate movement stays full width.
                    let target = 1.08 - (speed / 2200.0) * 0.36;
                    (last.pressure * 0.65 + target * 0.35).clamp(0.60, 1.15)
                }
                None => 1.0,
            };
            self.points.push(StrokePoint {
                pos,
                pressure,
                time_secs,
            });
        } else {
            self.points.push(StrokePoint {
                pos,
                pressure: raw_pressure.unwrap_or(1.0).clamp(0.25, 1.35),
                time_secs,
            });
        }
        self.rebuild_smoothed();
        true
    }

    pub fn rebuild_smoothed(&mut self) {
        self.smoothed = smooth_catmull_rom(&self.points);
    }

    pub fn hit_test(&self, cursor: Vec2, threshold: f32) -> bool {
        let pts = if self.smoothed.is_empty() {
            &self.points
        } else {
            &self.smoothed
        };
        if pts.is_empty() {
            return false;
        }
        let radius = threshold + self.base_width * 0.5;
        if pts.len() == 1 {
            return pts[0].pos.distance(cursor) <= radius;
        }
        pts.windows(2)
            .any(|w| point_to_segment_distance(cursor, w[0].pos, w[1].pos) <= radius)
    }
}

/// Evaluates Catmull-Rom spline subdivisions between consecutive raw samples.
pub fn smooth_catmull_rom(points: &[StrokePoint]) -> Vec<StrokePoint> {
    if points.len() <= 2 {
        return points.to_vec();
    }

    let mut out = Vec::with_capacity(points.len() * 4);
    out.push(points[0]);

    for i in 0..points.len() - 1 {
        let p0 = if i == 0 { points[0] } else { points[i - 1] };
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = if i + 2 < points.len() {
            points[i + 2]
        } else {
            points[points.len() - 1]
        };

        let seg_len = p1.pos.distance(p2.pos);
        let steps = ((seg_len / 5.0).ceil() as usize).clamp(1, 8);

        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            let pos = catmull_rom_vec2(p0.pos, p1.pos, p2.pos, p3.pos, t);
            let pressure = p1.pressure + (p2.pressure - p1.pressure) * t;
            let time_secs = p1.time_secs + (p2.time_secs - p1.time_secs) * t as f64;
            out.push(StrokePoint {
                pos,
                pressure,
                time_secs,
            });
        }
    }

    out
}

fn catmull_rom_vec2(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

pub fn point_to_segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq <= f32::EPSILON {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a + ab * t;
    p.distance(proj)
}
