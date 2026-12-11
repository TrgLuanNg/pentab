use crate::canvas::tools::{BoardMode, EraserMode, ToolKind};
use crate::config::palette::RgbaColor;

#[derive(Debug, Clone)]
pub enum AppAction {
    SetTool(ToolKind),
    ToggleDrawMode,
    SetColor(RgbaColor),
    SetBrushSize(f32),
    SetEraserMode(EraserMode),
    CycleBoardMode,
    SetBoardMode(BoardMode),
    Undo,
    Redo,
    ClearCanvas,
    ToggleOverlayVisibility,
    ToggleToolbarCollapsed,
    NextMonitor,
    CaptureToClipboard,
    CaptureToFile,
    Quit,
}
