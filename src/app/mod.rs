pub mod actions;

use std::sync::Arc;

use glam::Vec2;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowId, WindowLevel};

use self::actions::AppAction;
use crate::canvas::Document;
use crate::canvas::tools::{BoardMode, ToolController, ToolKind};
use crate::capture::{capture_annotated_image, copy_image_to_clipboard, save_image_with_dialog};
use crate::config::AppConfig;
use crate::platform::hotkeys::{HotkeyCommand, HotkeyService};
use crate::platform::tray::{TrayCommand, TrayService};
use crate::platform::{WindowKind, build_window_attributes, try_set_outer_position};
use crate::render::canvas_renderer::CanvasRenderer;
use crate::render::egui_renderer::EguiSurfaceRenderer;
use crate::render::{WgpuContext, WindowSurface};
use crate::ui::{TOOLBAR_EXPANDED_HEIGHT, TOOLBAR_EXPANDED_WIDTH, ToolbarSnapshot, ToolbarUiState, draw_toolbar};

#[derive(Debug, Clone)]
pub enum UserEvent {
    Hotkey(HotkeyCommand),
    Tray(TrayCommand),
}

struct GpuState {
    ctx: WgpuContext,
    canvas_window: Arc<Window>,
    canvas_surface: WindowSurface,
    canvas_renderer: CanvasRenderer,
    toolbar_window: Arc<Window>,
    toolbar_surface: WindowSurface,
    toolbar_egui: EguiSurfaceRenderer,
    last_toolbar_size: (f32, f32),
}

pub struct PentabApp {
    proxy: EventLoopProxy<UserEvent>,
    config: AppConfig,
    doc: Document,
    tools: ToolController,
    toolbar_ui: ToolbarUiState,
    gpu: Option<GpuState>,
    hotkeys: Option<HotkeyService>,
    tray: Option<TrayService>,

    start_time: std::time::Instant,
    modifiers: ModifiersState,
    left_button_down: bool,
    overlay_visible: bool,
    monitors: Vec<MonitorHandle>,
    active_monitor_origin: (i32, i32),
}

impl PentabApp {
    pub fn new(proxy: EventLoopProxy<UserEvent>, config: AppConfig) -> Self {
        let doc = Document::new(config.board_mode);
        let tools = ToolController::new(
            config.active_color,
            config.pen_size,
            config.highlighter_size,
            config.highlighter_alpha,
            config.eraser_size,
            config.eraser_mode,
        );
        let toolbar_ui = ToolbarUiState {
            collapsed: config.toolbar_collapsed,
            ..Default::default()
        };

        Self {
            proxy,
            config,
            doc,
            tools,
            toolbar_ui,
            gpu: None,
            hotkeys: None,
            tray: None,
            start_time: std::time::Instant::now(),
            modifiers: ModifiersState::empty(),
            left_button_down: false,
            overlay_visible: true,
            monitors: Vec::new(),
            active_monitor_origin: (0, 0),
        }
    }

    fn init_services(&mut self) {
        if self.hotkeys.is_none() {
            let p = self.proxy.clone();
            self.hotkeys = Some(HotkeyService::new(move |cmd| {
                let _ = p.send_event(UserEvent::Hotkey(cmd));
            }));
        }
        if self.tray.is_none() {
            let p = self.proxy.clone();
            self.tray = Some(TrayService::new(move |cmd| {
                let _ = p.send_event(UserEvent::Tray(cmd));
            }));
        }
    }

    fn sync_canvas_interactivity(&self) {
        let Some(gpu) = &self.gpu else {
            return;
        };
        let interactive = self.overlay_visible && self.tools.active_tool.is_draw_mode();
        if let Err(err) = gpu.canvas_window.set_cursor_hittest(interactive) {
            log::warn!("set_cursor_hittest({interactive}) failed: {err}");
        }
        // Keep floating toolbar above the canvas overlay.
        gpu.toolbar_window.set_window_level(WindowLevel::AlwaysOnTop);
    }

    fn request_both_redraws(&self) {
        if let Some(gpu) = &self.gpu {
            gpu.canvas_window.request_redraw();
            gpu.toolbar_window.request_redraw();
        }
    }

    fn apply_monitor_bounds(&mut self) {
        let Some(gpu) = &self.gpu else {
            return;
        };
        if self.monitors.is_empty() {
            return;
        }
        let idx = self.config.active_monitor_index % self.monitors.len();
        self.config.active_monitor_index = idx;
        let monitor = &self.monitors[idx];
        let pos = monitor.position();
        let size = monitor.size();
        self.active_monitor_origin = (pos.x, pos.y);
        try_set_outer_position(&gpu.canvas_window, pos.x, pos.y);
        let _ = gpu.canvas_window.request_inner_size(PhysicalSize::new(
            size.width.max(1),
            size.height.max(1),
        ));
    }

    fn handle_action(&mut self, event_loop: &ActiveEventLoop, action: AppAction) {
        match action {
            AppAction::SetTool(tool) => {
                self.tools.set_tool(tool, &mut self.doc);
                self.sync_canvas_interactivity();
                self.request_both_redraws();
            }
            AppAction::ToggleDrawMode => {
                self.tools.toggle_draw_mode(&mut self.doc);
                if self.tools.active_tool.is_draw_mode() && !self.overlay_visible {
                    self.overlay_visible = true;
                }
                self.sync_canvas_interactivity();
                self.request_both_redraws();
            }
            AppAction::SetColor(color) => {
                self.tools.active_color = color;
                self.config.active_color = color;
                self.request_both_redraws();
            }
            AppAction::SetBrushSize(size) => {
                self.tools.set_current_brush_size(size);
                self.config.pen_size = self.tools.pen_size;
                self.config.highlighter_size = self.tools.highlighter_size;
                self.config.eraser_size = self.tools.eraser_size;
                self.request_both_redraws();
            }
            AppAction::SetEraserMode(mode) => {
                self.tools.eraser_mode = mode;
                self.config.eraser_mode = mode;
                self.request_both_redraws();
            }
            AppAction::CycleBoardMode => {
                self.doc.board_mode = self.doc.board_mode.next();
                self.config.board_mode = self.doc.board_mode;
                self.toolbar_ui
                    .set_toast(format!("Mode: {}", self.doc.board_mode.label()));
                self.request_both_redraws();
            }
            AppAction::SetBoardMode(mode) => {
                self.doc.board_mode = mode;
                self.config.board_mode = mode;
                self.request_both_redraws();
            }
            AppAction::Undo => {
                if self.doc.undo() {
                    self.request_both_redraws();
                }
            }
            AppAction::Redo => {
                if self.doc.redo() {
                    self.request_both_redraws();
                }
            }
            AppAction::ClearCanvas => {
                self.tools.cancel_in_progress();
                if self.doc.clear() {
                    self.toolbar_ui.set_toast("Canvas cleared");
                    self.request_both_redraws();
                }
            }
            AppAction::ToggleOverlayVisibility => {
                self.overlay_visible = !self.overlay_visible;
                self.sync_canvas_interactivity();
                self.request_both_redraws();
            }
            AppAction::ToggleToolbarCollapsed => {
                self.config.toolbar_collapsed = self.toolbar_ui.collapsed;
                if let Some(gpu) = &mut self.gpu {
                    let desired = self.toolbar_ui.desired_logical_size();
                    gpu.last_toolbar_size = desired;
                    let _ = gpu
                        .toolbar_window
                        .request_inner_size(LogicalSize::new(desired.0, desired.1));
                    gpu.toolbar_window.request_redraw();
                }
            }
            AppAction::NextMonitor => {
                if self.monitors.len() > 1 {
                    self.config.active_monitor_index =
                        (self.config.active_monitor_index + 1) % self.monitors.len();
                    self.apply_monitor_bounds();
                    self.toolbar_ui.set_toast(format!(
                        "Monitor {} / {}",
                        self.config.active_monitor_index + 1,
                        self.monitors.len()
                    ));
                    self.request_both_redraws();
                }
            }
            AppAction::CaptureToClipboard => {
                self.run_capture(false);
            }
            AppAction::CaptureToFile => {
                self.run_capture(true);
            }
            AppAction::Quit => {
                self.persist_config();
                event_loop.exit();
            }
        }
    }

    fn run_capture(&mut self, save_to_disk: bool) {
        let Some(gpu) = &self.gpu else {
            return;
        };

        let hide_for_clean_desktop = self.doc.board_mode == BoardMode::Transparent;
        if hide_for_clean_desktop {
            gpu.canvas_window.set_visible(false);
            gpu.toolbar_window.set_visible(false);
            std::thread::sleep(std::time::Duration::from_millis(80));
        } else {
            gpu.toolbar_window.set_visible(false);
            std::thread::sleep(std::time::Duration::from_millis(40));
        }

        let (w, h) = gpu.canvas_renderer.size();
        let captured = capture_annotated_image(
            &gpu.ctx.device,
            &gpu.ctx.queue,
            gpu.canvas_renderer.canvas_texture(),
            (w, h),
            gpu.canvas_renderer.format(),
            self.doc.board_mode,
            self.active_monitor_origin,
        );

        gpu.canvas_window.set_visible(true);
        gpu.toolbar_window.set_visible(true);
        self.sync_canvas_interactivity();

        match captured {
            Ok(img) => {
                if save_to_disk {
                    match save_image_with_dialog(&img) {
                        Ok(Some(path)) => {
                            let name = path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("capture.png");
                            self.toolbar_ui.set_toast(format!("Saved {name}"));
                        }
                        Ok(None) => {}
                        Err(err) => self.toolbar_ui.set_toast(err),
                    }
                } else {
                    match copy_image_to_clipboard(&img) {
                        Ok(()) => self.toolbar_ui.set_toast("Copied screenshot to clipboard"),
                        Err(err) => self.toolbar_ui.set_toast(err),
                    }
                }
            }
            Err(err) => self.toolbar_ui.set_toast(err),
        }

        self.request_both_redraws();
    }

    fn persist_config(&mut self) {
        if let Some(gpu) = &self.gpu
            && let Ok(pos) = gpu.toolbar_window.outer_position()
        {
            self.config.toolbar_position = Some([pos.x, pos.y]);
        }
        self.config.save();
    }

    fn handle_canvas_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        let Some(gpu) = &mut self.gpu else {
            return;
        };

        let scale = gpu.canvas_window.scale_factor() as f32;
        let to_logical = |p: PhysicalPosition<f64>| Vec2::new(p.x as f32 / scale, p.y as f32 / scale);

        match event {
            WindowEvent::CloseRequested => {
                self.persist_config();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                gpu.canvas_surface
                    .resize(&gpu.ctx.device, size.width, size.height);
                gpu.canvas_renderer.resize(
                    &gpu.ctx.device,
                    &gpu.ctx.queue,
                    size.width,
                    size.height,
                    scale,
                );
                gpu.canvas_window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let size = gpu.canvas_window.inner_size();
                gpu.canvas_renderer.resize(
                    &gpu.ctx.device,
                    &gpu.ctx.queue,
                    size.width,
                    size.height,
                    scale_factor as f32,
                );
                gpu.canvas_window.request_redraw();
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                self.tools.shift_held = self.modifiers.shift_key();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let pos = to_logical(position);
                let elapsed = self.start_time.elapsed().as_secs_f64();
                let changed = self
                    .tools
                    .on_pointer_move(pos, None, elapsed, &mut self.doc);
                if changed || self.tools.active_tool.is_draw_mode() {
                    gpu.canvas_window.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.tools.pointer_pos = None;
                gpu.canvas_window.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let pos = self.tools.pointer_pos.unwrap_or(Vec2::ZERO);
                let elapsed = self.start_time.elapsed().as_secs_f64();
                match state {
                    ElementState::Pressed => {
                        self.left_button_down = true;
                        if self
                            .tools
                            .on_pointer_down(pos, None, elapsed, &mut self.doc)
                        {
                            self.request_both_redraws();
                        }
                    }
                    ElementState::Released => {
                        if self.left_button_down {
                            self.left_button_down = false;
                            if self.tools.on_pointer_up(&mut self.doc) {
                                self.request_both_redraws();
                            }
                        }
                    }
                }
            }
            WindowEvent::Touch(touch) => {
                let pos = to_logical(touch.location);
                let pressure = touch.force.map(|f| (f.normalized() as f32) * 1.35);
                let elapsed = self.start_time.elapsed().as_secs_f64();
                match touch.phase {
                    TouchPhase::Started => {
                        if self
                            .tools
                            .on_pointer_down(pos, pressure, elapsed, &mut self.doc)
                        {
                            self.request_both_redraws();
                        }
                    }
                    TouchPhase::Moved => {
                        if self
                            .tools
                            .on_pointer_move(pos, pressure, elapsed, &mut self.doc)
                        {
                            gpu.canvas_window.request_redraw();
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        if self.tools.on_pointer_up(&mut self.doc) {
                            self.request_both_redraws();
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if self.handle_canvas_key_input(event_loop, &event) {
                    self.request_both_redraws();
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_canvas_frame();
            }
            _ => {}
        }
    }

    fn handle_canvas_key_input(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &winit::event::KeyEvent,
    ) -> bool {
        if let Some(draft) = &mut self.tools.text_draft {
            match &event.logical_key {
                Key::Named(NamedKey::Escape) => {
                    self.tools.text_draft = None;
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    if self.modifiers.shift_key() {
                        draft.content.push('\n');
                    } else {
                        self.tools.commit_text_draft(&mut self.doc);
                    }
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    draft.content.pop();
                    return true;
                }
                _ => {
                    if let Some(txt) = &event.text {
                        let filtered: String =
                            txt.chars().filter(|c| !c.is_control()).collect();
                        if !filtered.is_empty() {
                            draft.content.push_str(&filtered);
                            return true;
                        }
                    }
                }
            }
            return false;
        }

        let ctrl = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();

        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.handle_action(event_loop, AppAction::SetTool(ToolKind::Cursor));
                return true;
            }
            Key::Character(ch) => {
                let c = ch.as_str();
                if ctrl && shift && c.eq_ignore_ascii_case("z") {
                    self.handle_action(event_loop, AppAction::Redo);
                    return true;
                }
                if ctrl && shift && c.eq_ignore_ascii_case("x") {
                    self.handle_action(event_loop, AppAction::ClearCanvas);
                    return true;
                }
                if ctrl && c.eq_ignore_ascii_case("z") {
                    self.handle_action(event_loop, AppAction::Undo);
                    return true;
                }
                if ctrl && c.eq_ignore_ascii_case("y") {
                    self.handle_action(event_loop, AppAction::Redo);
                    return true;
                }
                let mapped_tool = match c {
                    "1" => Some(ToolKind::Cursor),
                    "2" => Some(ToolKind::Pen),
                    "3" => Some(ToolKind::Highlighter),
                    "4" => Some(ToolKind::Eraser),
                    "5" => Some(ToolKind::Line),
                    "6" => Some(ToolKind::Arrow),
                    "7" => Some(ToolKind::Rect),
                    "8" => Some(ToolKind::Ellipse),
                    "9" => Some(ToolKind::Text),
                    "[" => {
                        let sz = (self.tools.current_brush_size() - 2.0).max(2.0);
                        self.handle_action(event_loop, AppAction::SetBrushSize(sz));
                        return true;
                    }
                    "]" => {
                        let sz = (self.tools.current_brush_size() + 2.0).min(48.0);
                        self.handle_action(event_loop, AppAction::SetBrushSize(sz));
                        return true;
                    }
                    _ => None,
                };
                if let Some(tool) = mapped_tool {
                    self.handle_action(event_loop, AppAction::SetTool(tool));
                    return true;
                }
            }
            _ => {}
        }

        false
    }

    fn handle_toolbar_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        let Some(gpu) = &mut self.gpu else {
            return;
        };

        let response = gpu.toolbar_egui.on_window_event(&gpu.toolbar_window, &event);
        if response.repaint {
            gpu.toolbar_window.request_redraw();
        }

        match event {
            WindowEvent::CloseRequested => {
                self.persist_config();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                gpu.toolbar_surface
                    .resize(&gpu.ctx.device, size.width, size.height);
                gpu.toolbar_window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let actions = self.render_toolbar_frame();
                for action in actions {
                    self.handle_action(event_loop, action);
                }
            }
            _ => {}
        }
    }

    fn render_canvas_frame(&mut self) {
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        let Some(frame) = gpu.canvas_surface.acquire_frame(&gpu.ctx.device) else {
            return;
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("canvas_frame_encoder"),
            });

        gpu.canvas_renderer.render(
            &gpu.ctx.device,
            &gpu.ctx.queue,
            &mut encoder,
            &view,
            &self.doc,
            &self.tools,
            self.overlay_visible,
        );

        gpu.ctx.queue.submit(Some(encoder.finish()));
        gpu.ctx.queue.present(frame);
    }

    fn render_toolbar_frame(&mut self) -> Vec<AppAction> {
        let Some(gpu) = &mut self.gpu else {
            return Vec::new();
        };
        let Some(frame) = gpu.toolbar_surface.acquire_frame(&gpu.ctx.device) else {
            return Vec::new();
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("toolbar_frame_encoder"),
            });

        let hotkey_note = self
            .hotkeys
            .as_ref()
            .map(|h| h.status_note.as_str())
            .unwrap_or("Ctrl+Shift+D toggle");

        let snap = ToolbarSnapshot {
            active_tool: self.tools.active_tool,
            active_color: self.tools.active_color,
            brush_size: self.tools.current_brush_size(),
            eraser_mode: self.tools.eraser_mode,
            board_mode: self.doc.board_mode,
            overlay_visible: self.overlay_visible,
            can_undo: self.doc.history.can_undo(),
            can_redo: self.doc.history.can_redo(),
            monitor_count: self.monitors.len().max(1),
            active_monitor_index: self.config.active_monitor_index,
            hotkey_note,
        };

        let mut collected_actions = Vec::new();
        let ui_state = &mut self.toolbar_ui;
        let toolbar_win = &gpu.toolbar_window;
        let width = gpu.toolbar_surface.width;
        let height = gpu.toolbar_surface.height;

        gpu.toolbar_egui.render(
            &gpu.ctx.device,
            &gpu.ctx.queue,
            &mut encoder,
            toolbar_win,
            &view,
            (width, height),
            |ui| {
                collected_actions = draw_toolbar(ui, toolbar_win, ui_state, &snap);
            },
        );

        gpu.ctx.queue.submit(Some(encoder.finish()));
        gpu.ctx.queue.present(frame);

        let desired = self.toolbar_ui.desired_logical_size();
        if (desired.0 - gpu.last_toolbar_size.0).abs() > 0.5
            || (desired.1 - gpu.last_toolbar_size.1).abs() > 0.5
        {
            gpu.last_toolbar_size = desired;
            let _ = gpu
                .toolbar_window
                .request_inner_size(LogicalSize::new(desired.0, desired.1));
        }

        collected_actions
    }
}

impl ApplicationHandler<UserEvent> for PentabApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }

        self.init_services();
        self.monitors = event_loop.available_monitors().collect();

        let monitor_idx = if self.monitors.is_empty() {
            0
        } else {
            self.config.active_monitor_index % self.monitors.len()
        };
        let (mon_pos, mon_size) = self
            .monitors
            .get(monitor_idx)
            .map(|m| (m.position(), m.size()))
            .unwrap_or((PhysicalPosition::new(0, 0), PhysicalSize::new(1280, 720)));
        self.active_monitor_origin = (mon_pos.x, mon_pos.y);

        let canvas_attrs = build_window_attributes(WindowKind::Canvas, "Pentab Overlay")
            .with_inner_size(mon_size);
        let canvas_window = Arc::new(
            event_loop
                .create_window(canvas_attrs)
                .expect("create canvas overlay window"),
        );
        try_set_outer_position(&canvas_window, mon_pos.x, mon_pos.y);

        let initial_toolbar_size = self.toolbar_ui.desired_logical_size();
        let toolbar_attrs = build_window_attributes(WindowKind::Toolbar, "Pentab Toolbar")
            .with_inner_size(LogicalSize::new(
                initial_toolbar_size.0.max(TOOLBAR_EXPANDED_WIDTH),
                initial_toolbar_size.1.min(TOOLBAR_EXPANDED_HEIGHT),
            ));
        let toolbar_window = Arc::new(
            event_loop
                .create_window(toolbar_attrs)
                .expect("create floating toolbar window"),
        );

        if let Some([tx, ty]) = self.config.toolbar_position {
            try_set_outer_position(&toolbar_window, tx, ty);
        } else {
            try_set_outer_position(&toolbar_window, mon_pos.x + 28, mon_pos.y + 84);
        }

        let (ctx, canvas_surface) = pollster::block_on(WgpuContext::new(
            event_loop.owned_display_handle(),
            canvas_window.clone(),
        ));
        let toolbar_surface = ctx.create_window_surface(toolbar_window.clone());

        let canvas_size = canvas_window.inner_size();
        let canvas_renderer = CanvasRenderer::new(
            &ctx.adapter,
            &ctx.device,
            canvas_surface.format,
            canvas_size.width,
            canvas_size.height,
            canvas_window.scale_factor() as f32,
        );

        let max_tex = ctx.device.limits().max_texture_dimension_2d as usize;
        let toolbar_egui = EguiSurfaceRenderer::new(
            &ctx.device,
            toolbar_surface.format,
            &toolbar_window,
            max_tex,
        );

        self.gpu = Some(GpuState {
            ctx,
            canvas_window,
            canvas_surface,
            canvas_renderer,
            toolbar_window,
            toolbar_surface,
            toolbar_egui,
            last_toolbar_size: initial_toolbar_size,
        });

        self.sync_canvas_interactivity();
        self.request_both_redraws();
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Hotkey(cmd) => match cmd {
                HotkeyCommand::ToggleDrawMode => {
                    self.handle_action(event_loop, AppAction::ToggleDrawMode);
                }
                HotkeyCommand::Undo => {
                    self.handle_action(event_loop, AppAction::Undo);
                }
                HotkeyCommand::ClearCanvas => {
                    self.handle_action(event_loop, AppAction::ClearCanvas);
                }
                HotkeyCommand::ToggleOverlay => {
                    self.handle_action(event_loop, AppAction::ToggleOverlayVisibility);
                }
            },
            UserEvent::Tray(cmd) => match cmd {
                TrayCommand::ToggleDrawMode => {
                    self.handle_action(event_loop, AppAction::ToggleDrawMode);
                }
                TrayCommand::ToggleOverlay => {
                    self.handle_action(event_loop, AppAction::ToggleOverlayVisibility);
                }
                TrayCommand::ClearCanvas => {
                    self.handle_action(event_loop, AppAction::ClearCanvas);
                }
                TrayCommand::CaptureClipboard => {
                    self.handle_action(event_loop, AppAction::CaptureToClipboard);
                }
                TrayCommand::Quit => {
                    self.handle_action(event_loop, AppAction::Quit);
                }
            },
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(gpu) = &self.gpu else {
            return;
        };

        if window_id == gpu.canvas_window.id() {
            self.handle_canvas_event(event_loop, event);
        } else if window_id == gpu.toolbar_window.id() {
            self.handle_toolbar_event(event_loop, event);
        }
    }
}
