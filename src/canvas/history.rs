use crate::canvas::CanvasItem;

#[derive(Debug, Clone)]
pub enum HistoryCommand {
    AddItem(CanvasItem),
    RemoveItems(Vec<(usize, CanvasItem)>),
    ClearAll(Vec<CanvasItem>),
}

#[derive(Debug, Default)]
pub struct HistoryStack {
    undo: Vec<HistoryCommand>,
    redo: Vec<HistoryCommand>,
}

impl HistoryStack {
    pub fn push(&mut self, cmd: HistoryCommand) {
        self.undo.push(cmd);
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub fn undo(&mut self, items: &mut Vec<CanvasItem>) -> bool {
        let Some(cmd) = self.undo.pop() else {
            return false;
        };
        match &cmd {
            HistoryCommand::AddItem(item) => {
                if let Some(pos) = items.iter().rposition(|x| x.id() == item.id()) {
                    items.remove(pos);
                }
            }
            HistoryCommand::RemoveItems(removed) => {
                for (idx, item) in removed {
                    let insert_at = (*idx).min(items.len());
                    items.insert(insert_at, item.clone());
                }
            }
            HistoryCommand::ClearAll(previous) => {
                *items = previous.clone();
            }
        }
        self.redo.push(cmd);
        true
    }

    pub fn redo(&mut self, items: &mut Vec<CanvasItem>) -> bool {
        let Some(cmd) = self.redo.pop() else {
            return false;
        };
        match &cmd {
            HistoryCommand::AddItem(item) => {
                items.push(item.clone());
            }
            HistoryCommand::RemoveItems(removed) => {
                let ids: Vec<u64> = removed.iter().map(|(_, item)| item.id()).collect();
                items.retain(|item| !ids.contains(&item.id()));
            }
            HistoryCommand::ClearAll(_) => {
                items.clear();
            }
        }
        self.undo.push(cmd);
        true
    }
}
