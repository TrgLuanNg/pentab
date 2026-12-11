pub mod widgets;

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Ui, Vec2};
use winit::window::Window;

use crate::app::actions::AppAction;
use crate::canvas::tools::{BoardMode, EraserMode, ToolKind};
use crate::config::palette::{PRESET_COLORS, PRESET_SIZES, RgbaColor};
use self::widgets::{IconKind, icon_button};

pub const TOOLBAR_EXPANDED_WIDTH: f32 = 166.0;
pub const TOOLBAR_EXPANDED_HEIGHT: f32 = 496.0;
pub const TOOLBAR_PICKER_EXTRA_HEIGHT: f32 = 180.0;
pub const TOOLBAR_COLLAPSED_WIDTH: f32 = 166.0;
pub const TOOLBAR_COLLAPSED_HEIGHT: f32 = 44.0;

#[derive(Default)]
pub struct ToolbarUiState {
    pub show_color_picker: bool,
    pub collapsed: bool,
    pub status_toast: Option<(String, std::time::Instant)>,
}

impl ToolbarUiState {
    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), std::time::Instant::now()));
    }

    pub fn desired_logical_size(&self) -> (f32, f32) {
        if self.collapsed {
            (TOOLBAR_COLLAPSED_WIDTH, TOOLBAR_COLLAPSED_HEIGHT)
        } else {
            let extra = if self.show_color_picker {
                TOOLBAR_PICKER_EXTRA_HEIGHT
            } else {
                0.0
            };
            (TOOLBAR_EXPANDED_WIDTH, TOOLBAR_EXPANDED_HEIGHT + extra)
        }
    }
}

pub struct ToolbarSnapshot<'a> {
    pub active_tool: ToolKind,
    pub active_color: RgbaColor,
    pub brush_size: f32,
    pub eraser_mode: EraserMode,
    pub board_mode: BoardMode,
    pub overlay_visible: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub monitor_count: usize,
    pub active_monitor_index: usize,
    pub hotkey_note: &'a str,
}

pub fn draw_toolbar(
    ui: &mut Ui,
    toolbar_window: &Window,
    state: &mut ToolbarUiState,
    snap: &ToolbarSnapshot<'_>,
) -> Vec<AppAction> {
    let mut actions = Vec::new();

    let panel_frame = Frame::new()
        .fill(Color32::from_rgba_unmultiplied(15, 23, 42, 238))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(71, 85, 105, 180)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(8));

    panel_frame.show(ui, |ui| {
        ui.set_width(TOOLBAR_EXPANDED_WIDTH - 16.0);

        // Top drag bar + mode indicator + collapse/close
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            let drag_res = ui.allocate_response(Vec2::new(16.0, 22.0), Sense::click_and_drag());
            if drag_res.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            if drag_res.drag_started() {
                let _ = toolbar_window.drag_window();
            }
            let r = drag_res.rect;
            for row in 0..3 {
                let y = r.top() + 5.0 + row as f32 * 5.0;
                ui.painter().circle_filled(
                    egui::pos2(r.center().x - 2.5, y),
                    1.2,
                    Color32::from_rgb(148, 163, 184),
                );
                ui.painter().circle_filled(
                    egui::pos2(r.center().x + 2.5, y),
                    1.2,
                    Color32::from_rgb(148, 163, 184),
                );
            }

            let is_draw = snap.active_tool.is_draw_mode();
            let pill_bg = if is_draw {
                Color32::from_rgb(22, 163, 74)
            } else {
                Color32::from_rgb(71, 85, 105)
            };
            let pill_text = if is_draw { "DRAW" } else { "PASS" };
            let pill_btn = egui::Button::new(
                RichText::new(pill_text)
                    .size(10.5)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(pill_bg)
            .corner_radius(CornerRadius::same(6))
            .min_size(Vec2::new(48.0, 22.0));
            if ui
                .add(pill_btn)
                .on_hover_text("Toggle Draw / Cursor Passthrough (Ctrl+Shift+D)")
                .clicked()
            {
                actions.push(AppAction::ToggleDrawMode);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(
                    ui,
                    IconKind::Close,
                    false,
                    true,
                    "Quit Pentab",
                    Vec2::splat(22.0),
                )
                .clicked()
                {
                    actions.push(AppAction::Quit);
                }

                let collapse_icon = if state.collapsed {
                    IconKind::Expand
                } else {
                    IconKind::Collapse
                };
                if icon_button(
                    ui,
                    collapse_icon,
                    false,
                    true,
                    if state.collapsed {
                        "Expand toolbar"
                    } else {
                        "Collapse toolbar"
                    },
                    Vec2::splat(22.0),
                )
                .clicked()
                {
                    state.collapsed = !state.collapsed;
                    actions.push(AppAction::ToggleToolbarCollapsed);
                }
            });
        });

        if state.collapsed {
            return;
        }

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);

        // Tools grid (3 columns x 3 rows)
        let tools = [
            (ToolKind::Cursor, IconKind::Cursor, "1: Cursor (Passthrough)"),
            (ToolKind::Pen, IconKind::Pen, "2: Pen"),
            (ToolKind::Highlighter, IconKind::Highlighter, "3: Highlighter"),
            (ToolKind::Eraser, IconKind::Eraser, "4: Eraser"),
            (ToolKind::Line, IconKind::Line, "5: Line (Shift = 45 deg)"),
            (ToolKind::Arrow, IconKind::Arrow, "6: Arrow (Shift = 45 deg)"),
            (ToolKind::Rect, IconKind::Rect, "7: Rectangle (Shift = Square)"),
            (ToolKind::Ellipse, IconKind::Ellipse, "8: Ellipse (Shift = Circle)"),
            (ToolKind::Text, IconKind::Text, "9: Text Annotation"),
        ];

        for row in tools.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for &(tool, icon, tip) in row {
                    if icon_button(
                        ui,
                        icon,
                        snap.active_tool == tool,
                        true,
                        tip,
                        Vec2::new(46.0, 32.0),
                    )
                    .clicked()
                    {
                        actions.push(AppAction::SetTool(tool));
                    }
                }
            });
            ui.add_space(4.0);
        }

        if snap.active_tool == ToolKind::Eraser {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let partial = ui.selectable_label(
                    snap.eraser_mode == EraserMode::Partial,
                    RichText::new("Partial").size(11.0),
                );
                if partial.clicked() {
                    actions.push(AppAction::SetEraserMode(EraserMode::Partial));
                }
                let stroke = ui.selectable_label(
                    snap.eraser_mode == EraserMode::WholeStroke,
                    RichText::new("Stroke").size(11.0),
                );
                if stroke.clicked() {
                    actions.push(AppAction::SetEraserMode(EraserMode::WholeStroke));
                }
            });
            ui.add_space(2.0);
        }

        ui.separator();
        ui.add_space(4.0);

        // Color swatches (2 rows of 5)
        for row in PRESET_COLORS.chunks(5) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for &(name, color) in row {
                    let is_sel = (color.r - snap.active_color.r).abs() < 0.02
                        && (color.g - snap.active_color.g).abs() < 0.02
                        && (color.b - snap.active_color.b).abs() < 0.02;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    let painter = ui.painter();
                    painter.circle_filled(rect.center(), 9.5, color.to_egui_color32());
                    if is_sel {
                        painter.circle_stroke(rect.center(), 11.5, Stroke::new(2.0, Color32::WHITE));
                    } else if resp.hovered() {
                        painter.circle_stroke(
                            rect.center(),
                            11.0,
                            Stroke::new(1.2, Color32::from_rgb(203, 213, 225)),
                        );
                    }
                    if resp.on_hover_text(name).clicked() {
                        actions.push(AppAction::SetColor(color));
                    }
                }
            });
            ui.add_space(4.0);
        }

        ui.horizontal(|ui| {
            let label = if state.show_color_picker {
                "Hide custom color"
            } else {
                "Custom color..."
            };
            if ui
                .small_button(RichText::new(label).size(11.0))
                .clicked()
            {
                state.show_color_picker = !state.show_color_picker;
            }
        });

        if state.show_color_picker {
            let mut c = snap.active_color.to_egui_color32();
            if egui::color_picker::color_picker_color32(
                ui,
                &mut c,
                egui::color_picker::Alpha::Opaque,
            ) {
                actions.push(AppAction::SetColor(RgbaColor::from_egui_color32(c)));
            }
        }

        ui.add_space(2.0);
        ui.separator();
        ui.add_space(4.0);

        // Brush size dots + slider
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for &sz in PRESET_SIZES {
                let is_sel = (snap.brush_size - sz).abs() < 0.75;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(32.0, 24.0), Sense::click());
                let bg = if is_sel {
                    Color32::from_rgb(79, 70, 229)
                } else if resp.hovered() {
                    Color32::from_rgb(51, 65, 85)
                } else {
                    Color32::from_rgb(30, 41, 59)
                };
                ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
                let dot_r = (sz * 0.38).clamp(2.0, 8.5);
                ui.painter()
                    .circle_filled(rect.center(), dot_r, Color32::WHITE);
                if resp.on_hover_text(format!("{sz:.0} px")).clicked() {
                    actions.push(AppAction::SetBrushSize(sz));
                }
            }
        });

        let mut size_val = snap.brush_size;
        ui.horizontal(|ui| {
            let slider = egui::Slider::new(&mut size_val, 2.0..=48.0)
                .show_value(false)
                .trailing_fill(true);
            if ui.add_sized([104.0, 18.0], slider).changed() {
                actions.push(AppAction::SetBrushSize(size_val));
            }
            ui.label(
                RichText::new(format!("{:.0}px", snap.brush_size))
                    .size(11.0)
                    .color(Color32::from_rgb(203, 213, 225)),
            );
        });

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);

        // Actions row 1: Undo / Redo / Clear
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if icon_button(
                ui,
                IconKind::Undo,
                false,
                snap.can_undo,
                "Undo (Ctrl+Z)",
                Vec2::new(46.0, 30.0),
            )
            .clicked()
            {
                actions.push(AppAction::Undo);
            }
            if icon_button(
                ui,
                IconKind::Redo,
                false,
                snap.can_redo,
                "Redo (Ctrl+Y)",
                Vec2::new(46.0, 30.0),
            )
            .clicked()
            {
                actions.push(AppAction::Redo);
            }
            if icon_button(
                ui,
                IconKind::Clear,
                false,
                true,
                "Clear Canvas (Ctrl+Shift+C)",
                Vec2::new(46.0, 30.0),
            )
            .clicked()
            {
                actions.push(AppAction::ClearCanvas);
            }
        });

        ui.add_space(4.0);

        // Actions row 2: Board Mode / Show-Hide / Screenshot Copy / Save PNG
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if icon_button(
                ui,
                IconKind::Board,
                snap.board_mode != BoardMode::Transparent,
                true,
                &format!("Board Mode: {} (click to cycle)", snap.board_mode.label()),
                Vec2::new(34.0, 28.0),
            )
            .clicked()
            {
                actions.push(AppAction::CycleBoardMode);
            }
            if icon_button(
                ui,
                if snap.overlay_visible {
                    IconKind::Eye
                } else {
                    IconKind::EyeOff
                },
                !snap.overlay_visible,
                true,
                "Show / Hide Annotations (Ctrl+Shift+H)",
                Vec2::new(34.0, 28.0),
            )
            .clicked()
            {
                actions.push(AppAction::ToggleOverlayVisibility);
            }
            if icon_button(
                ui,
                IconKind::Camera,
                false,
                true,
                "Copy Annotated Screenshot to Clipboard",
                Vec2::new(34.0, 28.0),
            )
            .clicked()
            {
                actions.push(AppAction::CaptureToClipboard);
            }
            if icon_button(
                ui,
                IconKind::Save,
                false,
                true,
                "Save Annotated Screenshot as PNG",
                Vec2::new(34.0, 28.0),
            )
            .clicked()
            {
                actions.push(AppAction::CaptureToFile);
            }
        });

        if snap.monitor_count > 1 {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if icon_button(
                    ui,
                    IconKind::Monitor,
                    false,
                    true,
                    "Switch Active Monitor",
                    Vec2::new(28.0, 24.0),
                )
                .clicked()
                {
                    actions.push(AppAction::NextMonitor);
                }
                ui.label(
                    RichText::new(format!(
                        "Monitor {} / {}",
                        snap.active_monitor_index + 1,
                        snap.monitor_count
                    ))
                    .size(11.0)
                    .color(Color32::from_rgb(148, 163, 184)),
                );
            });
        }

        ui.add_space(4.0);
        let footer = if let Some((toast, when)) = &state.status_toast {
            if when.elapsed().as_secs_f32() < 3.5 {
                toast.as_str()
            } else {
                snap.hotkey_note
            }
        } else {
            snap.hotkey_note
        };
        ui.label(
            RichText::new(footer)
                .size(9.5)
                .color(Color32::from_rgb(148, 163, 184)),
        );
    });

    actions
}
