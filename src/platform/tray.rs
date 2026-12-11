use std::collections::HashMap;

use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ToggleDrawMode,
    ToggleOverlay,
    ClearCanvas,
    CaptureClipboard,
    Quit,
}

pub struct TrayService {
    _tray: Option<TrayIcon>,
    pub active: bool,
}

impl TrayService {
    pub fn new<F>(on_command: F) -> Self
    where
        F: Fn(TrayCommand) + Clone + Send + Sync + 'static,
    {
        let menu = Menu::new();
        let toggle_draw = MenuItem::new("Toggle Draw / Cursor (Ctrl+Shift+D)", true, None);
        let toggle_overlay = MenuItem::new("Show / Hide Overlay (Ctrl+Shift+H)", true, None);
        let clear_canvas = MenuItem::new("Clear Canvas (Ctrl+Shift+C)", true, None);
        let capture_clip = MenuItem::new("Copy Annotated Screenshot", true, None);
        let quit_item = MenuItem::new("Quit Pentab", true, None);

        let mut id_map: HashMap<MenuId, TrayCommand> = HashMap::new();
        id_map.insert(toggle_draw.id().clone(), TrayCommand::ToggleDrawMode);
        id_map.insert(toggle_overlay.id().clone(), TrayCommand::ToggleOverlay);
        id_map.insert(clear_canvas.id().clone(), TrayCommand::ClearCanvas);
        id_map.insert(capture_clip.id().clone(), TrayCommand::CaptureClipboard);
        id_map.insert(quit_item.id().clone(), TrayCommand::Quit);

        if let Err(err) = menu.append_items(&[
            &toggle_draw,
            &toggle_overlay,
            &clear_canvas,
            &capture_clip,
            &PredefinedMenuItem::separator(),
            &quit_item,
        ]) {
            log::warn!("Failed to build tray menu: {err}");
        }

        let icon = build_pen_icon();
        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Pentab — Screen Annotation Overlay")
            .with_icon(icon);

        let tray = match builder.build() {
            Ok(tray) => Some(tray),
            Err(err) => {
                log::warn!("System tray unavailable: {err}");
                None
            }
        };

        let active = tray.is_some();
        if active {
            let on_click = on_command.clone();
            TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    on_click(TrayCommand::ToggleDrawMode);
                }
            }));

            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                if let Some(&cmd) = id_map.get(&event.id) {
                    on_command(cmd);
                }
            }));
        }

        Self { _tray: tray, active }
    }
}

/// Generates a crisp 32x32 RGBA pen-nib icon without requiring external files.
fn build_pen_icon() -> Icon {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = fx - 16.0;
            let dy = fy - 16.0;
            let dist = (dx * dx + dy * dy).sqrt();

            let idx = (y * SIZE + x) * 4;
            if dist <= 14.5 {
                // Dark indigo circular badge
                rgba[idx] = 30;
                rgba[idx + 1] = 41;
                rgba[idx + 2] = 59;
                rgba[idx + 3] = 255;

                // Diagonal coral-red pen stroke + nib
                let u = (fx - fy).abs();
                let along = fx + fy;
                if u < 3.0 && (14.0..=44.0).contains(&along) {
                    rgba[idx] = 244;
                    rgba[idx + 1] = 63;
                    rgba[idx + 2] = 94;
                    rgba[idx + 3] = 255;
                } else if dist > 13.0 {
                    rgba[idx] = 99;
                    rgba[idx + 1] = 102;
                    rgba[idx + 2] = 241;
                    rgba[idx + 3] = 255;
                }
            }
        }
    }

    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).expect("valid 32x32 RGBA icon")
}
