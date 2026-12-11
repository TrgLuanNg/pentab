use std::collections::HashMap;

use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyCommand {
    ToggleDrawMode,
    Undo,
    ClearCanvas,
    ToggleOverlay,
}

pub struct HotkeyService {
    _manager: Option<GlobalHotKeyManager>,
    bindings: HashMap<u32, HotkeyCommand>,
    pub active: bool,
    pub status_note: String,
}

impl HotkeyService {
    pub fn new<F>(on_event: F) -> Self
    where
        F: Fn(HotkeyCommand) + Send + Sync + 'static,
    {
        #[cfg(target_os = "linux")]
        if super::linux::is_wayland_session() {
            return Self {
                _manager: None,
                bindings: HashMap::new(),
                active: false,
                status_note: "Wayland session: global hotkeys disabled by compositor; use toolbar"
                    .to_string(),
            };
        }

        let manager = match GlobalHotKeyManager::new() {
            Ok(mgr) => mgr,
            Err(err) => {
                log::warn!("Global hotkey manager unavailable: {err}");
                return Self {
                    _manager: None,
                    bindings: HashMap::new(),
                    active: false,
                    status_note: format!("Global hotkeys unavailable: {err}"),
                };
            }
        };

        let mods = Some(Modifiers::CONTROL | Modifiers::SHIFT);
        let defs = [
            (HotKey::new(mods, Code::KeyD), HotkeyCommand::ToggleDrawMode),
            (HotKey::new(mods, Code::KeyZ), HotkeyCommand::Undo),
            (HotKey::new(mods, Code::KeyC), HotkeyCommand::ClearCanvas),
            (HotKey::new(mods, Code::KeyH), HotkeyCommand::ToggleOverlay),
        ];

        let mut bindings = HashMap::new();
        let mut registered = 0usize;
        for (hotkey, cmd) in defs {
            if let Err(err) = manager.register(hotkey) {
                log::warn!("Failed to register global hotkey {:?}: {err}", cmd);
            } else {
                bindings.insert(hotkey.id(), cmd);
                registered += 1;
            }
        }

        let lookup = bindings.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed
                && let Some(&cmd) = lookup.get(&event.id)
            {
                on_event(cmd);
            }
        }));

        Self {
            _manager: Some(manager),
            bindings,
            active: registered > 0,
            status_note: if registered > 0 {
                "Global hotkeys: Ctrl+Shift+D/Z/C/H".to_string()
            } else {
                "No global hotkeys could be registered".to_string()
            },
        }
    }

    pub fn binding_count(&self) -> usize {
        self.bindings.len()
    }
}
