use egui::{Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Cursor,
    Pen,
    Highlighter,
    Eraser,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Text,
    Undo,
    Redo,
    Clear,
    Board,
    Eye,
    EyeOff,
    Camera,
    Save,
    Monitor,
    Collapse,
    Expand,
    Close,
}

pub fn icon_button(
    ui: &mut Ui,
    kind: IconKind,
    active: bool,
    enabled: bool,
    tooltip: &str,
    size: Vec2,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });

    if ui.is_rect_visible(rect) {
        let bg = if !enabled {
            Color32::from_rgba_unmultiplied(30, 41, 59, 110)
        } else if active {
            Color32::from_rgb(79, 70, 229)
        } else if response.hovered() {
            Color32::from_rgb(51, 65, 85)
        } else {
            Color32::from_rgb(30, 41, 59)
        };

        let fg = if !enabled {
            Color32::from_rgb(100, 116, 139)
        } else if active || response.hovered() {
            Color32::from_rgb(248, 250, 252)
        } else {
            Color32::from_rgb(203, 213, 225)
        };

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(7), bg);
        if active {
            painter.rect_stroke(
                rect,
                CornerRadius::same(7),
                Stroke::new(1.2, Color32::from_rgb(165, 180, 252)),
                egui::StrokeKind::Inside,
            );
        }

        paint_icon(painter, rect.shrink(6.0), kind, fg);
    }

    response.on_hover_text(tooltip)
}

fn paint_icon(painter: &egui::Painter, r: Rect, kind: IconKind, color: Color32) {
    let c = r.center();
    let w = r.width();
    let h = r.height();
    let s = Stroke::new(1.8, color);

    match kind {
        IconKind::Cursor => {
            let pts = vec![
                Pos2::new(r.left() + w * 0.22, r.top() + h * 0.14),
                Pos2::new(r.left() + w * 0.22, r.top() + h * 0.84),
                Pos2::new(r.left() + w * 0.44, r.top() + h * 0.64),
                Pos2::new(r.left() + w * 0.62, r.top() + h * 0.90),
                Pos2::new(r.left() + w * 0.74, r.top() + h * 0.84),
                Pos2::new(r.left() + w * 0.56, r.top() + h * 0.58),
                Pos2::new(r.left() + w * 0.82, r.top() + h * 0.54),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Pen => {
            let tip = Pos2::new(r.left() + w * 0.18, r.bottom() - h * 0.16);
            let top = Pos2::new(r.right() - w * 0.18, r.top() + h * 0.16);
            painter.line_segment([tip, top], Stroke::new(2.4, color));
            painter.circle_filled(tip, 1.5, color);
        }
        IconKind::Highlighter => {
            let a = Pos2::new(r.left() + w * 0.22, r.bottom() - h * 0.20);
            let b = Pos2::new(r.right() - w * 0.20, r.top() + h * 0.20);
            painter.line_segment([a, b], Stroke::new(4.2, color.gamma_multiply(0.75)));
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.16, r.bottom() - h * 0.12),
                    Pos2::new(r.right() - w * 0.16, r.bottom() - h * 0.12),
                ],
                Stroke::new(2.0, color),
            );
        }
        IconKind::Eraser => {
            let box_rect = Rect::from_center_size(c, Vec2::new(w * 0.72, h * 0.50));
            painter.rect_stroke(box_rect, CornerRadius::same(3), s, egui::StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(c.x, box_rect.top()),
                    Pos2::new(c.x, box_rect.bottom()),
                ],
                s,
            );
        }
        IconKind::Line => {
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.15, r.bottom() - h * 0.15),
                    Pos2::new(r.right() - w * 0.15, r.top() + h * 0.15),
                ],
                s,
            );
        }
        IconKind::Arrow => {
            let a = Pos2::new(r.left() + w * 0.15, r.bottom() - h * 0.18);
            let b = Pos2::new(r.right() - w * 0.15, r.top() + h * 0.18);
            painter.line_segment([a, b], s);
            painter.line_segment([b, Pos2::new(b.x - w * 0.30, b.y + h * 0.04)], s);
            painter.line_segment([b, Pos2::new(b.x - w * 0.04, b.y + h * 0.30)], s);
        }
        IconKind::Rect => {
            painter.rect_stroke(r.shrink(1.5), CornerRadius::same(2), s, egui::StrokeKind::Middle);
        }
        IconKind::Ellipse => {
            painter.circle_stroke(c, w.min(h) * 0.42, s);
        }
        IconKind::Text => {
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "T",
                egui::FontId::proportional(h * 0.92),
                color,
            );
        }
        IconKind::Undo => {
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.22, c.y),
                    Pos2::new(r.right() - w * 0.20, c.y),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.20, c.y),
                    Pos2::new(r.left() + w * 0.44, c.y - h * 0.24),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.20, c.y),
                    Pos2::new(r.left() + w * 0.44, c.y + h * 0.24),
                ],
                s,
            );
        }
        IconKind::Redo => {
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.20, c.y),
                    Pos2::new(r.right() - w * 0.22, c.y),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(r.right() - w * 0.20, c.y),
                    Pos2::new(r.right() - w * 0.44, c.y - h * 0.24),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(r.right() - w * 0.20, c.y),
                    Pos2::new(r.right() - w * 0.44, c.y + h * 0.24),
                ],
                s,
            );
        }
        IconKind::Clear => {
            let top_y = r.top() + h * 0.24;
            painter.line_segment([Pos2::new(r.left() + w * 0.18, top_y), Pos2::new(r.right() - w * 0.18, top_y)], s);
            let body = Rect::from_min_max(
                Pos2::new(r.left() + w * 0.26, top_y),
                Pos2::new(r.right() - w * 0.26, r.bottom() - h * 0.12),
            );
            painter.rect_stroke(body, CornerRadius::same(2), s, egui::StrokeKind::Middle);
        }
        IconKind::Board => {
            let board = Rect::from_center_size(c, Vec2::new(w * 0.84, h * 0.66));
            painter.rect_stroke(board, CornerRadius::same(2), s, egui::StrokeKind::Middle);
        }
        IconKind::Eye => {
            painter.circle_stroke(c, w.min(h) * 0.22, s);
            painter.line_segment(
                [Pos2::new(r.left() + w * 0.12, c.y), Pos2::new(c.x, r.top() + h * 0.20)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x, r.top() + h * 0.20), Pos2::new(r.right() - w * 0.12, c.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(r.left() + w * 0.12, c.y), Pos2::new(c.x, r.bottom() - h * 0.20)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x, r.bottom() - h * 0.20), Pos2::new(r.right() - w * 0.12, c.y)],
                s,
            );
        }
        IconKind::EyeOff => {
            painter.circle_stroke(c, w.min(h) * 0.22, s);
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.14, r.bottom() - h * 0.14),
                    Pos2::new(r.right() - w * 0.14, r.top() + h * 0.14),
                ],
                s,
            );
        }
        IconKind::Camera => {
            let body = Rect::from_center_size(
                Pos2::new(c.x, c.y + h * 0.06),
                Vec2::new(w * 0.82, h * 0.56),
            );
            painter.rect_stroke(body, CornerRadius::same(3), s, egui::StrokeKind::Middle);
            painter.circle_stroke(body.center(), w.min(h) * 0.16, s);
        }
        IconKind::Save => {
            let body = r.shrink(1.5);
            painter.rect_stroke(body, CornerRadius::same(2), s, egui::StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(c.x, r.top() + h * 0.22), Pos2::new(c.x, r.bottom() - h * 0.24)],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, r.bottom() - h * 0.22),
                    Pos2::new(c.x - w * 0.20, r.bottom() - h * 0.42),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, r.bottom() - h * 0.22),
                    Pos2::new(c.x + w * 0.20, r.bottom() - h * 0.42),
                ],
                s,
            );
        }
        IconKind::Monitor => {
            let screen = Rect::from_min_max(
                Pos2::new(r.left() + w * 0.10, r.top() + h * 0.14),
                Pos2::new(r.right() - w * 0.10, r.bottom() - h * 0.30),
            );
            painter.rect_stroke(screen, CornerRadius::same(2), s, egui::StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.22, r.bottom() - h * 0.14),
                    Pos2::new(c.x + w * 0.22, r.bottom() - h * 0.14),
                ],
                s,
            );
        }
        IconKind::Collapse => {
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.20, r.bottom() - h * 0.32),
                    Pos2::new(c.x, r.top() + h * 0.28),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, r.top() + h * 0.28),
                    Pos2::new(r.right() - w * 0.20, r.bottom() - h * 0.32),
                ],
                s,
            );
        }
        IconKind::Expand => {
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.20, r.top() + h * 0.32),
                    Pos2::new(c.x, r.bottom() - h * 0.28),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, r.bottom() - h * 0.28),
                    Pos2::new(r.right() - w * 0.20, r.top() + h * 0.32),
                ],
                s,
            );
        }
        IconKind::Close => {
            painter.line_segment(
                [
                    Pos2::new(r.left() + w * 0.20, r.top() + h * 0.20),
                    Pos2::new(r.right() - w * 0.20, r.bottom() - h * 0.20),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(r.right() - w * 0.20, r.top() + h * 0.20),
                    Pos2::new(r.left() + w * 0.20, r.bottom() - h * 0.20),
                ],
                s,
            );
        }
    }
}
