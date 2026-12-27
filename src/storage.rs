use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::types::{
    AiStrategy, GameMode, MapMode, PostFxMode, ReplayData, SAVE_SCHEMA_VERSION, SpeedPreset,
    ThemeId, UserSettings, WallMode,
};

fn default_true() -> bool {
    true
}

fn default_ai2() -> AiStrategy {
    AiStrategy::Voronoi
}

fn default_schema() -> u32 {
    SAVE_SCHEMA_VERSION
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeRecord {
    pub best_score: u32,
    pub best_length: usize,
    pub max_combo: u32,
    pub runs_played: u32,
    pub wins: u32,
}

#[derive(Clone, Debug)]
pub struct LeaderboardRow {
    pub key: String,
    pub is_daily: bool,
    pub record: ModeRecord,
    pub has_replay: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveData {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    pub best_score: u32,
    pub vs_ai_wins: u32,
    pub speed_preset: SpeedPreset,
    pub wall_mode: WallMode,
    pub game_mode: GameMode,
    pub map_mode: MapMode,
    pub postfx_mode: PostFxMode,
    pub theme: ThemeId,
    pub ai_strategy: AiStrategy,
    #[serde(default = "default_ai2")]
    pub ai2_strategy: AiStrategy,
    #[serde(default = "default_true")]
    pub lighting_enabled: bool,
    pub lasers_enabled: bool,
    #[serde(default = "default_true")]
    pub music_enabled: bool,
    pub muted: bool,
    pub settings: UserSettings,
    pub records: BTreeMap<String, ModeRecord>,
    pub best_replays: BTreeMap<String, ReplayData>,
    pub daily_records: BTreeMap<String, ModeRecord>,
    pub daily_replays: BTreeMap<String, ReplayData>,
}

impl Default for SaveData {
    fn default() -> Self {
        Self {
            schema_version: SAVE_SCHEMA_VERSION,
            best_score: 0,
            vs_ai_wins: 0,
            speed_preset: SpeedPreset::default(),
            wall_mode: WallMode::default(),
            game_mode: GameMode::default(),
            map_mode: MapMode::default(),
            postfx_mode: PostFxMode::default(),
            theme: ThemeId::default(),
            ai_strategy: AiStrategy::default(),
            ai2_strategy: AiStrategy::Voronoi,
            lighting_enabled: true,
            lasers_enabled: false,
            music_enabled: true,
            muted: false,
            settings: UserSettings::default(),
            records: BTreeMap::new(),
            best_replays: BTreeMap::new(),
            daily_records: BTreeMap::new(),
            daily_replays: BTreeMap::new(),
        }
    }
}

impl SaveData {
    pub fn mode_key(
        game_mode: GameMode,
        map_mode: MapMode,
        speed: SpeedPreset,
        wall_mode: WallMode,
        ai_enabled: bool,
        lasers_enabled: bool,
    ) -> String {
        let ctrl = if ai_enabled && game_mode != GameMode::Local2P {
            "AI"
        } else {
            "MAN"
        };
        let laser_suffix = if lasers_enabled { "|LAS" } else { "" };
        format!(
            "{}|{}|{}|{}|{}{}",
            game_mode.short_label(),
            map_mode.short_label(),
            speed.label(),
            wall_mode.short_label(),
            ctrl,
            laser_suffix
        )
    }

    pub fn record_for(&self, key: &str) -> ModeRecord {
        self.records.get(key).cloned().unwrap_or_default()
    }

    pub fn best_score_for(&self, key: &str) -> u32 {
        self.records.get(key).map_or(0, |r| r.best_score)
    }

    pub fn daily_record_for(&self, date_key: &str) -> ModeRecord {
        self.daily_records
            .get(date_key)
            .cloned()
            .unwrap_or_default()
    }

    pub fn daily_best_for(&self, date_key: &str) -> u32 {
        self.daily_records.get(date_key).map_or(0, |r| r.best_score)
    }

    pub fn replay_for_row(&self, key: &str, is_daily: bool) -> Option<ReplayData> {
        if is_daily {
            self.daily_replays.get(key).cloned()
        } else {
            self.best_replays.get(key).cloned()
        }
    }

    pub fn sorted_leaderboard(&self) -> Vec<LeaderboardRow> {
        let mut rows = Vec::with_capacity(self.records.len() + self.daily_records.len());
        for (k, rec) in &self.daily_records {
            rows.push(LeaderboardRow {
                key: k.clone(),
                is_daily: true,
                record: rec.clone(),
                has_replay: self.daily_replays.contains_key(k),
            });
        }
        for (k, rec) in &self.records {
            rows.push(LeaderboardRow {
                key: k.clone(),
                is_daily: false,
                record: rec.clone(),
                has_replay: self.best_replays.contains_key(k),
            });
        }
        rows.sort_by(|a, b| {
            b.record
                .best_score
                .cmp(&a.record.best_score)
                .then_with(|| a.key.cmp(&b.key))
        });
        rows
    }

    pub fn update_record(
        &mut self,
        key: &str,
        score: u32,
        length: usize,
        max_combo: u32,
        won: bool,
        replay: Option<ReplayData>,
    ) {
        let entry = self.records.entry(key.to_owned()).or_default();
        entry.runs_played = entry.runs_played.saturating_add(1);
        if won {
            entry.wins = entry.wins.saturating_add(1);
        }
        let is_new_best = score >= entry.best_score && score > 0;
        if score > entry.best_score {
            entry.best_score = score;
        }
        if length > entry.best_length {
            entry.best_length = length;
        }
        if max_combo > entry.max_combo {
            entry.max_combo = max_combo;
        }
        if score > self.best_score {
            self.best_score = score;
        }
        if is_new_best && let Some(rep) = replay {
            self.best_replays.insert(key.to_owned(), rep);
            while self.best_replays.len() > 16 {
                if let Some(oldest_key) = self
                    .best_replays
                    .keys()
                    .find(|k| k.as_str() != key)
                    .cloned()
                {
                    self.best_replays.remove(&oldest_key);
                } else {
                    break;
                }
            }
        }
    }

    pub fn update_daily_record(
        &mut self,
        date_key: &str,
        score: u32,
        length: usize,
        max_combo: u32,
        won: bool,
        replay: Option<ReplayData>,
    ) {
        let entry = self.daily_records.entry(date_key.to_owned()).or_default();
        entry.runs_played = entry.runs_played.saturating_add(1);
        if won {
            entry.wins = entry.wins.saturating_add(1);
        }
        let is_new_best = score >= entry.best_score && score > 0;
        if score > entry.best_score {
            entry.best_score = score;
        }
        if length > entry.best_length {
            entry.best_length = length;
        }
        if max_combo > entry.max_combo {
            entry.max_combo = max_combo;
        }
        if score > self.best_score {
            self.best_score = score;
        }
        if is_new_best && let Some(rep) = replay {
            self.daily_replays.insert(date_key.to_owned(), rep);
            while self.daily_replays.len() > 7 {
                if let Some(oldest_key) = self
                    .daily_replays
                    .keys()
                    .find(|k| k.as_str() != date_key)
                    .cloned()
                {
                    self.daily_replays.remove(&oldest_key);
                } else {
                    break;
                }
            }
        }
    }

    fn sanitize(mut self) -> Self {
        if self.schema_version != SAVE_SCHEMA_VERSION {
            return Self::default();
        }
        self.settings.sfx_volume = self.settings.sfx_volume.clamp(0.0, 1.0);
        self.settings.music_volume = self.settings.music_volume.clamp(0.0, 1.0);
        self.settings.bloom_intensity = self.settings.bloom_intensity.clamp(0.0, 1.5);
        self.settings.shake_intensity = self.settings.shake_intensity.clamp(0.0, 1.4);
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn config_dir() -> std::path::PathBuf {
        use std::path::PathBuf;

        #[cfg(target_os = "windows")]
        {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                return PathBuf::from(appdata).join("neon_snake_v2");
            }
            if let Some(profile) = std::env::var_os("USERPROFILE") {
                return PathBuf::from(profile).join(".config").join("neon_snake_v2");
            }
        }

        #[cfg(target_os = "macos")]
        {
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("neon_snake_v2");
            }
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
                && !xdg.is_empty()
            {
                return PathBuf::from(xdg).join("neon_snake_v2");
            }
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home).join(".config").join("neon_snake_v2");
            }
        }

        std::env::temp_dir().join("neon_snake_v2")
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn primary_path() -> std::path::PathBuf {
        Self::config_dir().join("save.json")
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn replay_export_path() -> std::path::PathBuf {
        Self::config_dir().join("replay_export.json")
    }

    /// Атомарная запись через временный файл + rename с fsync, защищающая от порчи JSON.
    #[cfg(not(target_arch = "wasm32"))]
    fn atomic_write(path: &std::path::Path, content: &str) -> bool {
        use std::io::Write;

        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {
            return false;
        }
        let tmp = path.with_extension("json.tmp");
        let Ok(mut file) = std::fs::File::create(&tmp) else {
            return false;
        };
        if file.write_all(content.as_bytes()).is_err() || file.sync_all().is_err() {
            let _ = std::fs::remove_file(&tmp);
            return false;
        }
        drop(file);

        if std::fs::rename(&tmp, path).is_ok() {
            return true;
        }
        // На Windows rename поверх существующего файла может вернуть ошибку
        let _ = std::fs::remove_file(path);
        if std::fs::rename(&tmp, path).is_ok() {
            true
        } else {
            let _ = std::fs::remove_file(&tmp);
            false
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load() -> Self {
        let primary = Self::primary_path();
        if let Ok(raw) = std::fs::read_to_string(&primary)
            && let Ok(data) = serde_json::from_str::<Self>(&raw)
        {
            return data.sanitize();
        }
        Self::default()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&self) {
        let path = Self::primary_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = Self::atomic_write(&path, &json);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_replay_json(replay: &ReplayData) -> bool {
        let path = Self::replay_export_path();
        serde_json::to_string(replay)
            .ok()
            .is_some_and(|json| Self::atomic_write(&path, &json))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn import_replay_json() -> Option<ReplayData> {
        let path = Self::replay_export_path();
        let raw = std::fs::read_to_string(path).ok()?;
        let rep = serde_json::from_str::<ReplayData>(&raw).ok()?;
        (rep.schema_version == SAVE_SCHEMA_VERSION).then_some(rep)
    }

    #[cfg(target_arch = "wasm32")]
    fn web_storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    #[cfg(target_arch = "wasm32")]
    pub fn load() -> Self {
        if let Some(storage) = Self::web_storage()
            && let Ok(Some(raw)) = storage.get_item("neon_snake_save_v3")
            && let Ok(data) = serde_json::from_str::<Self>(&raw)
        {
            return data.sanitize();
        }
        Self::default()
    }

    #[cfg(target_arch = "wasm32")]
    pub fn save(&self) {
        if let Some(storage) = Self::web_storage()
            && let Ok(json) = serde_json::to_string(self)
        {
            let _ = storage.set_item("neon_snake_save_v3", &json);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn export_replay_json(replay: &ReplayData) -> bool {
        if let Some(storage) = Self::web_storage()
            && let Ok(json) = serde_json::to_string(replay)
        {
            return storage
                .set_item("neon_snake_replay_export_v3", &json)
                .is_ok();
        }
        false
    }

    #[cfg(target_arch = "wasm32")]
    pub fn import_replay_json() -> Option<ReplayData> {
        let storage = Self::web_storage()?;
        let raw = storage.get_item("neon_snake_replay_export_v3").ok()??;
        let rep = serde_json::from_str::<ReplayData>(&raw).ok()?;
        (rep.schema_version == SAVE_SCHEMA_VERSION).then_some(rep)
    }
}
