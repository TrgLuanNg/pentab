use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::canvas::shapes::{Shape, ShapeKind};
use crate::canvas::stroke::{Stroke, StrokeStyle};
use crate::canvas::{CanvasItem, Document, TextAnnotation};
use crate::config::palette::RgbaColor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolKind {
    Cursor,
    Pen,
    Highlighter,
    Eraser,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Text,
}

impl ToolKind {
    pub fn is_draw_mode(self) -> bool {
        self != Self::Cursor
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cursor => "Cursor (Passthrough)",
            Self::Pen => "Pen",
            Self::Highlighter => "Highlighter",
            Self::Eraser => "Eraser",
            Self::Line => "Line",
            Self::Arrow => "Arrow",
            Self::Rect => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Text => "Text",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EraserMode {
    Partial,
    WholeStroke,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoardMode {
    Transparent,
    Whiteboard,
    Blackboard,
}

impl BoardMode {
    pub fn next(self) -> Self {
        match self {
            Self::Transparent => Self::Whiteboard,
            Self::Whiteboard => Self::Blackboard,
            Self::Blackboard => Self::Transparent,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Transparent => "Overlay",
            Self::Whiteboard => "Whiteboard",
            Self::Blackboard => "Blackboard",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TextDraft {
    pub pos: Vec2,
    pub content: String,
    pub color: RgbaColor,
    pub font_size: f32,
}

#[derive(Debug)]
pub struct ToolController {
    pub active_tool: ToolKind,
    pub last_draw_tool: ToolKind,
    pub active_color: RgbaColor,
    pub pen_size: f32,
    pub highlighter_size: f32,
    pub highlighter_alpha: f32,
    pub eraser_size: f32,
    pub eraser_mode: EraserMode,
    pub shift_held: bool,
    pub pointer_pos: Option<Vec2>,

    pub active_stroke: Option<Stroke>,
    pub active_shape: Option<Shape>,
    pub text_draft: Option<TextDraft>,
    stroke_erased_batch: Vec<(usize, CanvasItem)>,
}

impl ToolController {
    pub fn new(
        active_color: RgbaColor,
        pen_size: f32,
        highlighter_size: f32,
        highlighter_alpha: f32,
        eraser_size: f32,
        eraser_mode: EraserMode,
    ) -> Self {
        Self {
            active_tool: ToolKind::Pen,
            last_draw_tool: ToolKind::Pen,
            active_color,
            pen_size,
            highlighter_size,
            highlighter_alpha,
            eraser_size,
            eraser_mode,
            shift_held: false,
            pointer_pos: None,
            active_stroke: None,
            active_shape: None,
            text_draft: None,
            stroke_erased_batch: Vec::new(),
        }
    }

    pub fn set_tool(&mut self, tool: ToolKind, doc: &mut Document) {
        self.commit_text_draft(doc);
        self.cancel_in_progress();
        if tool != ToolKind::Cursor {
            self.last_draw_tool = tool;
        }
        self.active_tool = tool;
    }

    pub fn toggle_draw_mode(&mut self, doc: &mut Document) {
        if self.active_tool == ToolKind::Cursor {
            self.set_tool(self.last_draw_tool, doc);
        } else {
            self.set_tool(ToolKind::Cursor, doc);
        }
    }

    pub fn current_brush_size(&self) -> f32 {
        match self.active_tool {
            ToolKind::Highlighter => self.highlighter_size,
            ToolKind::Eraser => self.eraser_size,
            _ => self.pen_size,
        }
    }

    pub fn set_current_brush_size(&mut self, size: f32) {
        let clamped = size.clamp(1.0, 72.0);
        match self.active_tool {
            ToolKind::Highlighter => self.highlighter_size = clamped,
            ToolKind::Eraser => self.eraser_size = clamped,
            _ => self.pen_size = clamped,
        }
    }

    pub fn on_pointer_down(
        &mut self,
        pos: Vec2,
        pressure: Option<f32>,
        time_secs: f64,
        doc: &mut Document,
    ) -> bool {
        self.pointer_pos = Some(pos);
        match self.active_tool {
            ToolKind::Cursor => false,
            ToolKind::Pen => {
                let mut s = Stroke::new(
                    doc.allocate_id(),
                    StrokeStyle::Pen,
                    self.active_color,
                    self.pen_size,
                );
                s.push_point(pos, pressure, time_secs);
                self.active_stroke = Some(s);
                true
            }
            ToolKind::Highlighter => {
                let mut s = Stroke::new(
                    doc.allocate_id(),
                    StrokeStyle::Highlighter,
                    self.active_color.with_alpha(self.highlighter_alpha),
                    self.highlighter_size,
                );
                s.push_point(pos, Some(1.0), time_secs);
                self.active_stroke = Some(s);
                true
            }
            ToolKind::Eraser => match self.eraser_mode {
                EraserMode::Partial => {
                    let mut s = Stroke::new(
                        doc.allocate_id(),
                        StrokeStyle::Eraser,
                        RgbaColor::new(0.0, 0.0, 0.0, 1.0),
                        self.eraser_size,
                    );
                    s.push_point(pos, Some(1.0), time_secs);
                    self.active_stroke = Some(s);
                    true
                }
                EraserMode::WholeStroke => {
                    self.stroke_erased_batch.clear();
                    self.erase_hit_at(pos, doc)
                }
            },
            ToolKind::Line | ToolKind::Arrow | ToolKind::Rect | ToolKind::Ellipse => {
                let kind = self.shape_kind().expect("shape tool");
                self.active_shape = Some(Shape {
                    id: doc.allocate_id(),
                    kind,
                    start: pos,
                    end: pos,
                    color: self.active_color,
                    width: self.pen_size,
                });
                true
            }
            ToolKind::Text => {
                self.commit_text_draft(doc);
                self.text_draft = Some(TextDraft {
                    pos,
                    content: String::new(),
                    color: self.active_color,
                    font_size: (self.pen_size * 3.2 + 12.0).clamp(14.0, 72.0),
                });
                true
            }
        }
    }

    pub fn on_pointer_move(
        &mut self,
        pos: Vec2,
        pressure: Option<f32>,
        time_secs: f64,
        doc: &mut Document,
    ) -> bool {
        self.pointer_pos = Some(pos);
        if let Some(stroke) = &mut self.active_stroke {
            return stroke.push_point(pos, pressure, time_secs);
        }
        if let Some(shape) = &mut self.active_shape {
            shape.end = Shape::constrain_end(shape.kind, shape.start, pos, self.shift_held);
            return true;
        }
        if self.active_tool == ToolKind::Eraser
            && self.eraser_mode == EraserMode::WholeStroke
            && !self.stroke_erased_batch.is_empty()
        {
            return self.erase_hit_at(pos, doc);
        }
        false
    }

    pub fn on_pointer_up(&mut self, doc: &mut Document) -> bool {
        if let Some(stroke) = self.active_stroke.take() {
            if !stroke.points.is_empty() {
                doc.push_item(CanvasItem::Stroke(stroke));
            }
            return true;
        }
        if let Some(shape) = self.active_shape.take() {
            if shape.start.distance(shape.end) >= 2.0 {
                doc.push_item(CanvasItem::Shape(shape));
            }
            return true;
        }
        if !self.stroke_erased_batch.is_empty() {
            let batch = std::mem::take(&mut self.stroke_erased_batch);
            doc.record_removed_items(batch);
            return true;
        }
        false
    }

    pub fn commit_text_draft(&mut self, doc: &mut Document) -> bool {
        let Some(draft) = self.text_draft.take() else {
            return false;
        };
        let trimmed = draft.content.trim_end();
        if trimmed.is_empty() {
            return false;
        }
        let item = CanvasItem::Text(TextAnnotation {
            id: doc.allocate_id(),
            pos: draft.pos,
            content: trimmed.to_string(),
            color: draft.color,
            font_size: draft.font_size,
        });
        doc.push_item(item);
        true
    }

    pub fn cancel_in_progress(&mut self) {
        self.active_stroke = None;
        self.active_shape = None;
        self.text_draft = None;
        self.stroke_erased_batch.clear();
    }

    fn shape_kind(&self) -> Option<ShapeKind> {
        match self.active_tool {
            ToolKind::Line => Some(ShapeKind::Line),
            ToolKind::Arrow => Some(ShapeKind::Arrow),
            ToolKind::Rect => Some(ShapeKind::Rect),
            ToolKind::Ellipse => Some(ShapeKind::Ellipse),
            _ => None,
        }
    }

    fn erase_hit_at(&mut self, pos: Vec2, doc: &mut Document) -> bool {
        let radius = self.eraser_size * 0.5;
        if let Some((idx, removed)) = doc.remove_hit_item(pos, radius) {
            self.stroke_erased_batch.push((idx, removed));
            true
        } else {
            false
        }
    }
}
