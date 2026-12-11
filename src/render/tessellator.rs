use bytemuck::{Pod, Zeroable};
use glam::Vec2;

use crate::canvas::shapes::{Shape, ShapeKind};
use crate::canvas::stroke::Stroke;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct CanvasVertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
    pub depth: f32,
}

#[derive(Debug, Default)]
pub struct MeshBatch {
    pub vertices: Vec<CanvasVertex>,
    pub indices: Vec<u32>,
}

impl MeshBatch {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    fn push_vertex(&mut self, pos: Vec2, color: [f32; 4], depth: f32) -> u32 {
        let idx = self.vertices.len() as u32;
        self.vertices.push(CanvasVertex {
            pos: [pos.x, pos.y],
            color,
            depth,
        });
        idx
    }

    fn push_disc(&mut self, center: Vec2, radius: f32, color: [f32; 4], depth: f32, segments: usize) {
        let r = radius.max(0.5);
        let center_idx = self.push_vertex(center, color, depth);
        let first_ring = self.vertices.len() as u32;

        for i in 0..segments {
            let angle = (i as f32 / segments as f32) * std::f32::consts::TAU;
            let offset = Vec2::new(angle.cos(), angle.sin()) * r;
            self.push_vertex(center + offset, color, depth);
        }

        for i in 0..segments {
            let next = (i + 1) % segments;
            self.indices.push(center_idx);
            self.indices.push(first_ring + i as u32);
            self.indices.push(first_ring + next as u32);
        }
    }

    fn push_polyline_ribbon(
        &mut self,
        points: &[(Vec2, f32)],
        color: [f32; 4],
        depth: f32,
        closed: bool,
    ) {
        if points.is_empty() {
            return;
        }
        if points.len() == 1 {
            self.push_disc(points[0].0, points[0].1, color, depth, 14);
            return;
        }

        let n = points.len();
        let mut prev_left = 0u32;
        let mut prev_right = 0u32;
        let mut first_left = 0u32;
        let mut first_right = 0u32;

        // Start cap for open strokes
        if !closed {
            self.push_disc(points[0].0, points[0].1, color, depth, 12);
        }

        for i in 0..n {
            let (p, half_w) = points[i];
            let dir = if closed {
                let prev = points[(i + n - 1) % n].0;
                let next = points[(i + 1) % n].0;
                let d1 = (p - prev).normalize_or_zero();
                let d2 = (next - p).normalize_or_zero();
                (d1 + d2).normalize_or_zero()
            } else if i == 0 {
                (points[1].0 - p).normalize_or_zero()
            } else if i + 1 == n {
                (p - points[i - 1].0).normalize_or_zero()
            } else {
                let d1 = (p - points[i - 1].0).normalize_or_zero();
                let d2 = (points[i + 1].0 - p).normalize_or_zero();
                let sum = d1 + d2;
                if sum.length_squared() < 1e-4 {
                    d1
                } else {
                    sum.normalize()
                }
            };

            let normal = if dir.length_squared() < 1e-5 {
                Vec2::Y
            } else {
                Vec2::new(-dir.y, dir.x)
            };

            // Clamp miter expansion on sharp corners to avoid spikes.
            let seg_dir = if i + 1 < n {
                (points[i + 1].0 - p).normalize_or_zero()
            } else if i > 0 {
                (p - points[i - 1].0).normalize_or_zero()
            } else {
                dir
            };
            let seg_normal = if seg_dir.length_squared() < 1e-5 {
                normal
            } else {
                Vec2::new(-seg_dir.y, seg_dir.x)
            };
            let miter_dot = normal.dot(seg_normal).abs().max(0.45);
            let miter_len = (half_w / miter_dot).min(half_w * 2.0);

            let left_idx = self.push_vertex(p + normal * miter_len, color, depth);
            let right_idx = self.push_vertex(p - normal * miter_len, color, depth);

            if i == 0 {
                first_left = left_idx;
                first_right = right_idx;
            } else {
                self.indices.extend_from_slice(&[
                    prev_left, prev_right, left_idx,
                    prev_right, right_idx, left_idx,
                ]);
            }

            prev_left = left_idx;
            prev_right = right_idx;
        }

        if closed {
            self.indices.extend_from_slice(&[
                prev_left, prev_right, first_left,
                prev_right, first_right, first_left,
            ]);
        } else {
            self.push_disc(points[n - 1].0, points[n - 1].1, color, depth, 12);
        }
    }
}

pub fn tessellate_stroke(stroke: &Stroke, depth: f32, out: &mut MeshBatch) {
    let source = if stroke.smoothed.is_empty() {
        &stroke.points
    } else {
        &stroke.smoothed
    };
    if source.is_empty() {
        return;
    }

    let color = stroke.color.to_array();
    let samples: Vec<(Vec2, f32)> = source
        .iter()
        .map(|pt| (pt.pos, (stroke.base_width * pt.pressure * 0.5).max(0.5)))
        .collect();

    out.push_polyline_ribbon(&samples, color, depth, false);
}

pub fn tessellate_shape(shape: &Shape, depth: f32, out: &mut MeshBatch) {
    let color = shape.color.to_array();
    let half_w = (shape.width * 0.5).max(0.75);

    match shape.kind {
        ShapeKind::Line => {
            out.push_polyline_ribbon(&[(shape.start, half_w), (shape.end, half_w)], color, depth, false);
        }
        ShapeKind::Arrow => {
            let delta = shape.end - shape.start;
            let len = delta.length();
            if len < 1.0 {
                return;
            }
            let dir = delta / len;
            let perp = Vec2::new(-dir.y, dir.x);
            let head_len = (shape.width * 3.2 + 10.0).min(len * 0.45);
            let head_half_w = head_len * 0.55;
            let shaft_end = shape.end - dir * (head_len * 0.72);

            out.push_polyline_ribbon(
                &[(shape.start, half_w), (shaft_end, half_w)],
                color,
                depth,
                false,
            );

            let tip = out.push_vertex(shape.end, color, depth);
            let base_l = out.push_vertex(shape.end - dir * head_len + perp * head_half_w, color, depth);
            let base_r = out.push_vertex(shape.end - dir * head_len - perp * head_half_w, color, depth);
            out.indices.extend_from_slice(&[tip, base_l, base_r]);
        }
        ShapeKind::Rect => {
            let min = shape.start.min(shape.end);
            let max = shape.start.max(shape.end);
            let corners = [
                (min, half_w),
                (Vec2::new(max.x, min.y), half_w),
                (max, half_w),
                (Vec2::new(min.x, max.y), half_w),
            ];
            out.push_polyline_ribbon(&corners, color, depth, true);
        }
        ShapeKind::Ellipse => {
            let min = shape.start.min(shape.end);
            let max = shape.start.max(shape.end);
            let center = (min + max) * 0.5;
            let radii = ((max - min) * 0.5).max(Vec2::splat(1.0));
            let circumference = std::f32::consts::TAU * ((radii.x + radii.y) * 0.5);
            let segments = ((circumference / 6.0).ceil() as usize).clamp(24, 96);

            let mut pts = Vec::with_capacity(segments);
            for i in 0..segments {
                let angle = (i as f32 / segments as f32) * std::f32::consts::TAU;
                let p = center + Vec2::new(angle.cos() * radii.x, angle.sin() * radii.y);
                pts.push((p, half_w));
            }
            out.push_polyline_ribbon(&pts, color, depth, true);
        }
    }
}
