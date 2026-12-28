use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use serde::{Deserialize, Serialize};

use crate::achievements::{AchievementId, is_skin_unlocked};
use crate::types::{
    BiomeId, GameMode, MapMode, ReplayData, SAVE_SCHEMA_VERSION, SnakeSkin, SpeedPreset,
    UserSettings, WallMode,
};

const REPLAY_CODE_PREFIX: &str = "SNK4:";

fn default_true() -> bool {
    true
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
    pub biome: BiomeId,
    pub active_skin: SnakeSkin,
    pub lasers_enabled: bool,
    #[serde(default = "default_true")]
    pub music_enabled: bool,
    pub muted: bool,
    pub settings: UserSettings,
    pub records: BTreeMap<String, ModeRecord>,
    pub best_replays: BTreeMap<String, ReplayData>,
    pub daily_records: BTreeMap<String, ModeRecord>,
    pub daily_replays: BTreeMap<String, ReplayData>,
    pub completed_challenges: BTreeSet<u8>,
    pub challenge_best_secs: BTreeMap<u8, f32>,
    pub unlocked_achievements: BTreeSet<AchievementId>,
}

impl Default for SaveData {
    fn default() -> Self {
        Self {
            schema_version: SAVE_SCHEMA_VERSION,
            best_score: 0,
            vs_ai_wins: 0,
            speed_preset: SpeedPreset::default(),
            wall_mode: WallMode::default(),
            game_mode: GameMode::Solo,
            map_mode: MapMode::default(),
            biome: BiomeId::default(),
            active_skin: SnakeSkin::BiomeNative,
            lasers_enabled: false,
            music_enabled: true,
            muted: false,
            settings: UserSettings::default(),
            records: BTreeMap::new(),
            best_replays: BTreeMap::new(),
            daily_records: BTreeMap::new(),
            daily_replays: BTreeMap::new(),
            completed_challenges: BTreeSet::new(),
            challenge_best_secs: BTreeMap::new(),
            unlocked_achievements: BTreeSet::new(),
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

    pub fn mark_challenge_completed(&mut self, id: u8, elapsed_secs: f32) {
        self.completed_challenges.insert(id);
        let entry = self.challenge_best_secs.entry(id).or_insert(elapsed_secs);
        if elapsed_secs < *entry {
            *entry = elapsed_secs;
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
        self.settings.backdrop_brightness = self.settings.backdrop_brightness.clamp(0.3, 1.5);
        self.settings.grid_opacity = self.settings.grid_opacity.clamp(0.0, 1.0);
        self.settings.window_width = self.settings.window_width.clamp(520, 3840);
        self.settings.window_height = self.settings.window_height.clamp(560, 2160);
        if !is_skin_unlocked(self.active_skin, &self.unlocked_achievements) {
            self.active_skin = SnakeSkin::BiomeNative;
        }
        self
    }

    /// Сжимает реплей (zlib + URL-safe Base64) в компактный код для обмена.
    pub fn encode_replay_code(replay: &ReplayData) -> Option<String> {
        let json = serde_json::to_vec(replay).ok()?;
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
        enc.write_all(&json).ok()?;
        let compressed = enc.finish().ok()?;
        Some(format!(
            "{REPLAY_CODE_PREFIX}{}",
            URL_SAFE_NO_PAD.encode(compressed)
        ))
    }

    /// Декодирует компактный код реплея (`SNK4:...`) или сырой JSON.
    pub fn decode_replay_code(raw: &str) -> Option<ReplayData> {
        let trimmed = raw.trim();
        if let Some(payload) = trimmed.strip_prefix(REPLAY_CODE_PREFIX) {
            let bytes = URL_SAFE_NO_PAD.decode(payload.trim()).ok()?;
            let mut dec = ZlibDecoder::new(bytes.as_slice());
            let mut out = Vec::new();
            dec.read_to_end(&mut out).ok()?;
            let rep = serde_json::from_slice::<ReplayData>(&out).ok()?;
            return (rep.schema_version == SAVE_SCHEMA_VERSION).then_some(rep);
        }
        let rep = serde_json::from_str::<ReplayData>(trimmed).ok()?;
        (rep.schema_version == SAVE_SCHEMA_VERSION).then_some(rep)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn copy_replay_code_to_clipboard(replay: &ReplayData) -> bool {
        let Some(code) = Self::encode_replay_code(replay) else {
            return false;
        };
        let _ = Self::export_replay_json(replay);
        arboard::Clipboard::new()
            .and_then(|mut cb| cb.set_text(code))
            .is_ok()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn paste_replay_code_from_clipboard() -> Option<ReplayData> {
        if let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(text) = cb.get_text()
            && let Some(rep) = Self::decode_replay_code(&text)
        {
            return Some(rep);
        }
        Self::import_replay_json()
    }

    #[cfg(target_arch = "wasm32")]
    pub fn copy_replay_code_to_clipboard(replay: &ReplayData) -> bool {
        Self::export_replay_json(replay)
    }

    #[cfg(target_arch = "wasm32")]
    pub fn paste_replay_code_from_clipboard() -> Option<ReplayData> {
        Self::import_replay_json()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn config_dir() -> std::path::PathBuf {
        use std::path::PathBuf;

        #[cfg(target_os = "windows")]
        {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                return PathBuf::from(appdata).join("serpent_sanctuary");
            }
            if let Some(profile) = std::env::var_os("USERPROFILE") {
                return PathBuf::from(profile)
                    .join(".config")
                    .join("serpent_sanctuary");
            }
        }

        #[cfg(target_os = "macos")]
        {
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("serpent_sanctuary");
            }
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
                && !xdg.is_empty()
            {
                return PathBuf::from(xdg).join("serpent_sanctuary");
            }
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home)
                    .join(".config")
                    .join("serpent_sanctuary");
            }
        }

        std::env::temp_dir().join("serpent_sanctuary")
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn primary_path() -> std::path::PathBuf {
        Self::config_dir().join("save.json")
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn replay_export_path() -> std::path::PathBuf {
        Self::config_dir().join("replay_export.json")
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn atomic_write(path: &std::path::Path, content: &str) -> bool {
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
            && let Ok(Some(raw)) = storage.get_item("serpent_sanctuary_save_v4")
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
            let _ = storage.set_item("serpent_sanctuary_save_v4", &json);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn export_replay_json(replay: &ReplayData) -> bool {
        if let Some(storage) = Self::web_storage()
            && let Ok(json) = serde_json::to_string(replay)
        {
            return storage
                .set_item("serpent_sanctuary_replay_v4", &json)
                .is_ok();
        }
        false
    }

    #[cfg(target_arch = "wasm32")]
    pub fn import_replay_json() -> Option<ReplayData> {
        let storage = Self::web_storage()?;
        let raw = storage.get_item("serpent_sanctuary_replay_v4").ok()??;
        let rep = serde_json::from_str::<ReplayData>(&raw).ok()?;
        (rep.schema_version == SAVE_SCHEMA_VERSION).then_some(rep)
    }
}
