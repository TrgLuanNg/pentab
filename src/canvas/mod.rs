pub mod history;
pub mod shapes;
pub mod stroke;
pub mod tools;

use glam::Vec2;

use self::history::{HistoryCommand, HistoryStack};
use self::shapes::Shape;
use self::stroke::{Stroke, StrokeStyle};
use self::tools::BoardMode;
use crate::config::palette::RgbaColor;

#[derive(Debug, Clone)]
pub struct TextAnnotation {
    pub id: u64,
    pub pos: Vec2,
    pub content: String,
    pub color: RgbaColor,
    pub font_size: f32,
}

impl TextAnnotation {
    pub fn hit_test(&self, cursor: Vec2, threshold: f32) -> bool {
        let lines = self.content.lines().count().max(1) as f32;
        let max_chars = self.content.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f32;
        let width = (max_chars * self.font_size * 0.56).max(self.font_size);
        let height = lines * self.font_size * 1.25;
        let min = self.pos - Vec2::splat(threshold);
        let max = self.pos + Vec2::new(width, height) + Vec2::splat(threshold);
        cursor.x >= min.x && cursor.x <= max.x && cursor.y >= min.y && cursor.y <= max.y
    }
}

#[derive(Debug, Clone)]
pub enum CanvasItem {
    Stroke(Stroke),
    Shape(Shape),
    Text(TextAnnotation),
}

impl CanvasItem {
    pub fn id(&self) -> u64 {
        match self {
            Self::Stroke(s) => s.id,
            Self::Shape(s) => s.id,
            Self::Text(t) => t.id,
        }
    }

    pub fn hit_test(&self, cursor: Vec2, threshold: f32) -> bool {
        match self {
            Self::Stroke(s) => {
                if s.style == StrokeStyle::Eraser {
                    return false;
                }
                s.hit_test(cursor, threshold)
            }
            Self::Shape(s) => s.hit_test(cursor, threshold),
            Self::Text(t) => t.hit_test(cursor, threshold),
        }
    }
}

#[derive(Debug)]
pub struct Document {
    pub items: Vec<CanvasItem>,
    pub history: HistoryStack,
    pub board_mode: BoardMode,
    pub revision: u64,
    next_id: u64,
}

impl Document {
    pub fn new(board_mode: BoardMode) -> Self {
        Self {
            items: Vec::new(),
            history: HistoryStack::default(),
            board_mode,
            revision: 1,
            next_id: 1,
        }
    }

    pub fn allocate_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn push_item(&mut self, item: CanvasItem) {
        self.items.push(item.clone());
        self.history.push(HistoryCommand::AddItem(item));
        self.revision += 1;
    }

    pub fn remove_hit_item(&mut self, cursor: Vec2, threshold: f32) -> Option<(usize, CanvasItem)> {
        let idx = self
            .items
            .iter()
            .rposition(|item| item.hit_test(cursor, threshold))?;
        let removed = self.items.remove(idx);
        self.revision += 1;
        Some((idx, removed))
    }

    pub fn record_removed_items(&mut self, removed: Vec<(usize, CanvasItem)>) {
        if !removed.is_empty() {
            self.history.push(HistoryCommand::RemoveItems(removed));
        }
    }

    pub fn clear(&mut self) -> bool {
        if self.items.is_empty() {
            return false;
        }
        let prev = std::mem::take(&mut self.items);
        self.history.push(HistoryCommand::ClearAll(prev));
        self.revision += 1;
        true
    }

    pub fn undo(&mut self) -> bool {
        if self.history.undo(&mut self.items) {
            self.revision += 1;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if self.history.redo(&mut self.items) {
            self.revision += 1;
            true
        } else {
            false
        }
    }
}
