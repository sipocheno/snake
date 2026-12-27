use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::types::{GameMode, MapMode, PostFxMode, SpeedPreset, ThemeId, WallMode};

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveData {
    pub best_score: u32,
    pub vs_ai_wins: u32,
    pub speed_preset: SpeedPreset,
    pub wall_mode: WallMode,
    pub game_mode: GameMode,
    pub map_mode: MapMode,
    pub postfx_mode: PostFxMode,
    pub theme: ThemeId,
    #[serde(default = "default_true")]
    pub lighting_enabled: bool,
    pub muted: bool,
}

impl Default for SaveData {
    fn default() -> Self {
        Self {
            best_score: 0,
            vs_ai_wins: 0,
            speed_preset: SpeedPreset::default(),
            wall_mode: WallMode::default(),
            game_mode: GameMode::default(),
            map_mode: MapMode::default(),
            postfx_mode: PostFxMode::default(),
            theme: ThemeId::default(),
            lighting_enabled: true,
            muted: false,
        }
    }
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
