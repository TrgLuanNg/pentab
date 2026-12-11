pub mod palette;

use std::fs;
use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use self::palette::{PRESET_COLORS, RgbaColor};
use crate::canvas::tools::{BoardMode, EraserMode};

/// Persistent user configuration stored under the OS config directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    pub active_color: RgbaColor,
    pub pen_size: f32,
    pub highlighter_size: f32,
    pub highlighter_alpha: f32,
    pub eraser_size: f32,
    pub eraser_mode: EraserMode,
    pub board_mode: BoardMode,
    pub toolbar_position: Option<[i32; 2]>,
    pub toolbar_collapsed: bool,
    pub active_monitor_index: usize,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            active_color: PRESET_COLORS[0].1,
            pen_size: 5.0,
            highlighter_size: 22.0,
            highlighter_alpha: 0.38,
            eraser_size: 26.0,
            eraser_mode: EraserMode::Partial,
            board_mode: BoardMode::Transparent,
            toolbar_position: None,
            toolbar_collapsed: false,
            active_monitor_index: 0,
        }
    }
}

impl AppConfig {
    pub fn config_file_path() -> Option<PathBuf> {
        ProjectDirs::from("io", "pentab", "pentab")
            .map(|dirs| dirs.config_dir().join("config.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_file_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        toml::from_str(&raw).unwrap_or_else(|err| {
            log::warn!("Failed to parse config at {}: {err}", path.display());
            Self::default()
        })
    }

    pub fn save(&self) {
        let Some(path) = Self::config_file_path() else {
            return;
        };
        if let Some(parent) = path.parent()
            && let Err(err) = fs::create_dir_all(parent)
        {
            log::warn!("Failed to create config dir {}: {err}", parent.display());
            return;
        }
        match toml::to_string_pretty(self) {
            Ok(serialized) => {
                if let Err(err) = fs::write(&path, serialized) {
                    log::warn!("Failed to write config {}: {err}", path.display());
                }
            }
            Err(err) => log::warn!("Failed to serialize config: {err}"),
        }
    }
}
