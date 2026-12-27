use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::types::{PostFxMode, SpeedPreset, WallMode};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SaveData {
    pub best_score: u32,
    pub speed_preset: SpeedPreset,
    pub wall_mode: WallMode,
    pub postfx_mode: PostFxMode,
    pub muted: bool,
}

impl SaveData {
    fn path() -> PathBuf {
        if let Some(home) = std::env::var_os("HOME") {
            PathBuf::from(home)
                .join(".config")
                .join("neon_snake")
                .join("save.json")
        } else {
            std::env::temp_dir().join("neon_snake_save.json")
        }
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}
