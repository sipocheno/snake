use glam::{vec2, Vec2};
use serde::{Deserialize, Serialize};
use web_time::{SystemTime, UNIX_EPOCH};

use crate::rng::DetRng;

pub const GRID_WIDTH: i32 = 20;
pub const GRID_HEIGHT: i32 = 20;
pub const MACRO_WIDTH: i32 = GRID_WIDTH / 2;
pub const MACRO_HEIGHT: i32 = GRID_HEIGHT / 2;
pub const TOTAL_CELLS: usize = (GRID_WIDTH * GRID_HEIGHT) as usize;
pub const TOTAL_MACRO_CELLS: usize = (MACRO_WIDTH * MACRO_HEIGHT) as usize;

pub const HUD_HEIGHT: f32 = 88.0;
pub const FOOTER_HEIGHT: f32 = 34.0;
pub const BOARD_PADDING: f32 = 20.0;

pub const COMBO_WINDOW: f32 = 4.6;
pub const MAX_COMBO: u32 = 8;
pub const BOOST_MULTIPLIER: f32 = 1.65;
pub const AI_BOOST_MULTIPLIER: f32 = 3.5;
pub const BONUS_EVERY: u32 = 5;
pub const BONUS_LIFETIME: f32 = 7.5;

pub const POWERUP_LIFETIME: f32 = 10.5;
pub const POWERUP_SPAWN_MIN: f32 = 7.5;
pub const POWERUP_SPAWN_MAX: f32 = 12.0;
pub const SLOWMO_DURATION: f32 = 6.0;
pub const PHASE_DURATION: f32 = 5.0;
pub const MAGNET_DURATION: f32 = 7.0;
pub const MAGNET_RANGE: i32 = 5;

pub const ROGUELITE_WAVE_APPLES: u32 = 6;

pub const NEAR_MISS_SCORE: u32 = 6;
pub const NEAR_MISS_COMBO_BONUS: f32 = 0.85;
pub const NEAR_MISS_COOLDOWN: f32 = 0.42;

pub const BOOST_PAD_DURATION: f32 = 1.15;
pub const BOOST_PAD_MULT: f32 = 1.48;
pub const BOOST_PAD_SCORE: u32 = 10;

pub const COUNTDOWN_DURATION: f32 = 0.80;
pub const DEATH_SEQ_DURATION: f32 = 0.62;

pub const HITSTOP_BONUS: f32 = 0.036;
pub const HITSTOP_SYNERGY: f32 = 0.048;
pub const HITSTOP_SEVER: f32 = 0.042;
pub const HITSTOP_CRASH: f32 = 0.065;

pub const SAVE_SCHEMA_VERSION: u32 = 4;

/// Линейно-совместимый RGBA-цвет с поддержкой HDR-эмиссии (компоненты > 1.0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);
pub const BLACK: Color = Color::new(0.0, 0.0, 0.0, 1.0);

impl Color {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub const fn hdr(self, emission: f32) -> Self {
        Self {
            r: self.r * emission,
            g: self.g * emission,
            b: self.b * emission,
            a: self.a,
        }
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            a: alpha.clamp(0.0, 1.0),
            ..self
        }
    }
}

pub fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

pub fn with_alpha(c: Color, alpha: f32) -> Color {
    c.with_alpha(alpha)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Lang {
    #[default]
    En,
    Ru,
}

impl Lang {
    pub const fn toggle(self) -> Self {
        match self {
            Self::En => Self::Ru,
            Self::Ru => Self::En,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Ru => "RU",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum BiomeId {
    #[default]
    JadeSanctuary,
    KintsugiInk,
    ObsidianForge,
    AbyssalBiolume,
    AstralClockwork,
}

impl BiomeId {
    pub const ALL: [Self; 5] = [
        Self::JadeSanctuary,
        Self::KintsugiInk,
        Self::ObsidianForge,
        Self::AbyssalBiolume,
        Self::AstralClockwork,
    ];

    pub const fn next(self) -> Self {
        match self {
            Self::JadeSanctuary => Self::KintsugiInk,
            Self::KintsugiInk => Self::ObsidianForge,
            Self::ObsidianForge => Self::AbyssalBiolume,
            Self::AbyssalBiolume => Self::AstralClockwork,
            Self::AstralClockwork => Self::JadeSanctuary,
        }
    }

    pub const fn index(self) -> u32 {
        match self {
            Self::JadeSanctuary => 0,
            Self::KintsugiInk => 1,
            Self::ObsidianForge => 2,
            Self::AbyssalBiolume => 3,
            Self::AstralClockwork => 4,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, Default)]
pub enum SnakeSkin {
    #[default]
    BiomeNative,
    CinnabarKintsugi,
    CrystalGlass,
    ForgedEmber,
    HolographicPrism,
}

impl SnakeSkin {
    pub const ALL: [Self; 5] = [
        Self::BiomeNative,
        Self::CinnabarKintsugi,
        Self::CrystalGlass,
        Self::ForgedEmber,
        Self::HolographicPrism,
    ];

    /// Возвращает идентификатор процедурного материала в WGSL (0..=5).
    pub const fn material_for_biome(self, biome: BiomeId) -> u32 {
        match self {
            Self::BiomeNative => biome.index(),
            Self::CinnabarKintsugi => 1,
            Self::CrystalGlass => 3,
            Self::ForgedEmber => 2,
            Self::HolographicPrism => 5,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum PostFxMode {
    #[default]
    FilmicBloom,
    BloomOnly,
    Off,
}

impl PostFxMode {
    pub const fn next(self) -> Self {
        match self {
            Self::FilmicBloom => Self::BloomOnly,
            Self::BloomOnly => Self::Off,
            Self::Off => Self::FilmicBloom,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FilmicBloom => "FILMIC+BLOOM",
            Self::BloomOnly => "BLOOM",
            Self::Off => "OFF",
        }
    }
}

fn default_sfx_vol() -> f32 {
    0.85
}
fn default_music_vol() -> f32 {
    0.72
}
fn default_one() -> f32 {
    1.0
}
fn default_true() -> bool {
    true
}
fn default_grid_opacity() -> f32 {
    0.72
}
fn default_win_w() -> u32 {
    920
}
fn default_win_h() -> u32 {
    960
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct UserSettings {
    #[serde(default = "default_sfx_vol")]
    pub sfx_volume: f32,
    #[serde(default = "default_music_vol")]
    pub music_volume: f32,
    #[serde(default = "default_one")]
    pub bloom_intensity: f32,
    #[serde(default = "default_one")]
    pub shake_intensity: f32,
    #[serde(default = "default_one")]
    pub backdrop_brightness: f32,
    #[serde(default = "default_grid_opacity")]
    pub grid_opacity: f32,
    pub reduced_motion: bool,
    #[serde(default = "default_true")]
    pub lighting_enabled: bool,
    pub postfx_mode: PostFxMode,
    #[serde(default = "default_true")]
    pub ghost_enabled: bool,
    pub ghost_same_seed: bool,
    pub lang: Lang,
    #[serde(default = "default_win_w")]
    pub window_width: u32,
    #[serde(default = "default_win_h")]
    pub window_height: u32,
    pub fullscreen: bool,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            sfx_volume: default_sfx_vol(),
            music_volume: default_music_vol(),
            bloom_intensity: 1.0,
            shake_intensity: 1.0,
            backdrop_brightness: 1.0,
            grid_opacity: default_grid_opacity(),
            reduced_motion: false,
            lighting_enabled: true,
            postfx_mode: PostFxMode::FilmicBloom,
            ghost_enabled: true,
            ghost_same_seed: false,
            lang: Lang::En,
            window_width: default_win_w(),
            window_height: default_win_h(),
            fullscreen: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn to_index(self) -> usize {
        (self.y * GRID_WIDTH + self.x) as usize
    }

    pub const fn from_index(idx: usize) -> Self {
        let i = idx as i32;
        Self {
            x: i % GRID_WIDTH,
            y: i / GRID_WIDTH,
        }
    }

    pub const fn in_bounds(self) -> bool {
        self.x >= 0 && self.x < GRID_WIDTH && self.y >= 0 && self.y < GRID_HEIGHT
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    pub const fn delta(self) -> (i32, i32) {
        match self {
            Self::Up => (0, -1),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
        }
    }

    pub const fn vec2(self) -> Vec2 {
        match self {
            Self::Up => vec2(0.0, -1.0),
            Self::Down => vec2(0.0, 1.0),
            Self::Left => vec2(-1.0, 0.0),
            Self::Right => vec2(1.0, 0.0),
        }
    }

    pub const fn is_opposite(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Up, Self::Down)
                | (Self::Down, Self::Up)
                | (Self::Left, Self::Right)
                | (Self::Right, Self::Left)
        )
    }

    pub const fn opposite(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BoostTile {
    pub pos: Point,
    pub dir: Direction,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum SpeedPreset {
    Chill,
    #[default]
    Classic,
    Turbo,
}

impl SpeedPreset {
    pub const fn next(self) -> Self {
        match self {
            Self::Chill => Self::Classic,
            Self::Classic => Self::Turbo,
            Self::Turbo => Self::Chill,
        }
    }

    pub const fn initial_tick(self) -> f32 {
        match self {
            Self::Chill => 0.162,
            Self::Classic => 0.128,
            Self::Turbo => 0.094,
        }
    }

    pub const fn min_tick(self) -> f32 {
        match self {
            Self::Chill => 0.078,
            Self::Classic => 0.055,
            Self::Turbo => 0.042,
        }
    }

    pub const fn speed_step(self) -> f32 {
        match self {
            Self::Chill => 0.0020,
            Self::Classic => 0.0025,
            Self::Turbo => 0.0021,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Chill => "CHILL",
            Self::Classic => "CLASSIC",
            Self::Turbo => "TURBO",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum WallMode {
    #[default]
    Portal,
    Solid,
}

impl WallMode {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Portal => Self::Solid,
            Self::Solid => Self::Portal,
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Portal => "PORTAL",
            Self::Solid => "SOLID",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum GameMode {
    #[default]
    Solo,
    Roguelite,
    VsAi,
    Local2P,
    Daily,
    Challenge,
    AiSpectator,
}

impl GameMode {
    pub const fn next_custom(self) -> Self {
        match self {
            Self::Solo => Self::Roguelite,
            Self::Roguelite => Self::VsAi,
            Self::VsAi => Self::Local2P,
            Self::Local2P => Self::AiSpectator,
            Self::AiSpectator | Self::Daily | Self::Challenge => Self::Solo,
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Solo => "SOLO",
            Self::Roguelite => "ROGUE",
            Self::VsAi => "VS AI",
            Self::Local2P => "2P",
            Self::Daily => "DAILY",
            Self::Challenge => "CHAL",
            Self::AiSpectator => "AI-VS-AI",
        }
    }

    pub const fn has_second_snake(self) -> bool {
        matches!(self, Self::VsAi | Self::Local2P | Self::AiSpectator)
    }

    pub const fn is_ai_spectator(self) -> bool {
        matches!(self, Self::AiSpectator)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum MapMode {
    #[default]
    Open,
    Obstacles,
    WarpArena,
}

impl MapMode {
    pub const fn next(self) -> Self {
        match self {
            Self::Open => Self::Obstacles,
            Self::Obstacles => Self::WarpArena,
            Self::WarpArena => Self::Open,
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Open => "OPEN",
            Self::Obstacles => "WALLS",
            Self::WarpArena => "WARP",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecordsTab {
    Scores,
    Achievements,
    Skins,
}

impl RecordsTab {
    pub const fn next(self) -> Self {
        match self {
            Self::Scores => Self::Achievements,
            Self::Achievements => Self::Skins,
            Self::Skins => Self::Scores,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameState {
    Menu,
    CustomRun,
    Challenges,
    Records,
    Settings,
    HowToPlay,
    Playing,
    Dying,
    Paused,
    PerkSelect,
    Replay,
    GameOver,
    Won,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MatchOutcome {
    SoloCrash,
    SoloWin,
    ChallengeWin,
    ChallengeFail,
    PlayerWinRivalCrash,
    AiWinPlayerCrash,
    P1WinP2Crash,
    P2WinP1Crash,
    DrawHeadOn,
    ScoreWinPlayer,
    ScoreWinAi,
    ScoreWinP1,
    ScoreWinP2,
    ScoreDraw,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PowerUpKind {
    SlowMo,
    Phase,
    Scissors,
    Magnet,
}

impl PowerUpKind {
    pub fn random(rng: &mut DetRng) -> Self {
        match rng.usize(0..4) {
            0 => Self::SlowMo,
            1 => Self::Phase,
            2 => Self::Scissors,
            _ => Self::Magnet,
        }
    }

    pub const fn color(self) -> Color {
        match self {
            Self::SlowMo => Color::from_rgba(94, 198, 242, 255),
            Self::Phase => Color::from_rgba(186, 240, 245, 255),
            Self::Scissors => Color::from_rgba(168, 224, 99, 255),
            Self::Magnet => Color::from_rgba(238, 130, 174, 255),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PerkRarity {
    Common,
    Rare,
    Corrupted,
}

impl PerkRarity {
    pub const fn color(self) -> Color {
        match self {
            Self::Common => Color::from_rgba(176, 188, 200, 255),
            Self::Rare => Color::from_rgba(92, 194, 240, 255),
            Self::Corrupted => Color::from_rgba(236, 94, 108, 255),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PerkKind {
    // Near-Miss & Boost
    Slipstream,
    AdrenalineDrift,
    TurboPads,
    RazorEdge,
    // Scissors & Short-Tail
    SurgicalBlade,
    CompactCoil,
    TailBounty,
    // Phase & Laser
    GhostCore,
    LaserGrid,
    PhaseReflex,
    PrismShield,
    // Magnet & Combo
    HyperFlow,
    Overclock,
    MagnetPulse,
    GoldenHarvest,
    // Risk & Greed
    ArenaCompression,
    PowerSurge,
    BloodContract,
}

impl PerkKind {
    pub const ALL: [Self; 18] = [
        Self::Slipstream,
        Self::AdrenalineDrift,
        Self::TurboPads,
        Self::RazorEdge,
        Self::SurgicalBlade,
        Self::CompactCoil,
        Self::TailBounty,
        Self::GhostCore,
        Self::LaserGrid,
        Self::PhaseReflex,
        Self::PrismShield,
        Self::HyperFlow,
        Self::Overclock,
        Self::MagnetPulse,
        Self::GoldenHarvest,
        Self::ArenaCompression,
        Self::PowerSurge,
        Self::BloodContract,
    ];

    pub const fn rarity(self) -> PerkRarity {
        match self {
            Self::Slipstream
            | Self::AdrenalineDrift
            | Self::SurgicalBlade
            | Self::HyperFlow
            | Self::Overclock
            | Self::GoldenHarvest => PerkRarity::Common,
            Self::TurboPads
            | Self::RazorEdge
            | Self::CompactCoil
            | Self::TailBounty
            | Self::GhostCore
            | Self::PhaseReflex
            | Self::MagnetPulse
            | Self::PowerSurge => PerkRarity::Rare,
            Self::LaserGrid | Self::PrismShield | Self::ArenaCompression | Self::BloodContract => {
                PerkRarity::Corrupted
            }
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::Slipstream => "SLP",
            Self::AdrenalineDrift => "DRF",
            Self::TurboPads => "PAD",
            Self::RazorEdge => "RZR",
            Self::SurgicalBlade => "BLD",
            Self::CompactCoil => "CIL",
            Self::TailBounty => "BNT",
            Self::GhostCore => "PHS",
            Self::LaserGrid => "LSR",
            Self::PhaseReflex => "RFX",
            Self::PrismShield => "SHD",
            Self::HyperFlow => "FLW",
            Self::Overclock => "OVC",
            Self::MagnetPulse => "MAG",
            Self::GoldenHarvest => "GLD",
            Self::ArenaCompression => "SHK",
            Self::PowerSurge => "SRG",
            Self::BloodContract => "BLD!",
        }
    }

    pub const fn color(self) -> Color {
        match self {
            Self::Slipstream | Self::TurboPads => Color::from_rgba(88, 214, 210, 255),
            Self::AdrenalineDrift | Self::RazorEdge => Color::from_rgba(246, 173, 85, 255),
            Self::SurgicalBlade | Self::CompactCoil | Self::TailBounty => {
                Color::from_rgba(164, 224, 108, 255)
            }
            Self::GhostCore | Self::PhaseReflex | Self::PrismShield => {
                Color::from_rgba(128, 210, 248, 255)
            }
            Self::LaserGrid | Self::BloodContract => Color::from_rgba(238, 86, 102, 255),
            Self::HyperFlow | Self::Overclock | Self::GoldenHarvest => {
                Color::from_rgba(244, 196, 84, 255)
            }
            Self::MagnetPulse | Self::PowerSurge => Color::from_rgba(232, 128, 186, 255),
            Self::ArenaCompression => Color::from_rgba(192, 138, 246, 255),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SynergyKind {
    Overdrive,
    PrismPhase,
    Singularity,
    SpectralChain,
    VelocityVortex,
    RazorHarvest,
    MagneticGreed,
}

impl SynergyKind {
    pub const ALL: [Self; 7] = [
        Self::Overdrive,
        Self::PrismPhase,
        Self::Singularity,
        Self::SpectralChain,
        Self::VelocityVortex,
        Self::RazorHarvest,
        Self::MagneticGreed,
    ];

    pub const fn pair(self) -> (PerkKind, PerkKind) {
        match self {
            Self::Overdrive => (PerkKind::HyperFlow, PerkKind::Overclock),
            Self::PrismPhase => (PerkKind::LaserGrid, PerkKind::GhostCore),
            Self::Singularity => (PerkKind::PowerSurge, PerkKind::ArenaCompression),
            Self::SpectralChain => (PerkKind::HyperFlow, PerkKind::GhostCore),
            Self::VelocityVortex => (PerkKind::Slipstream, PerkKind::TurboPads),
            Self::RazorHarvest => (PerkKind::SurgicalBlade, PerkKind::RazorEdge),
            Self::MagneticGreed => (PerkKind::MagnetPulse, PerkKind::BloodContract),
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::Overdrive => "SYN:OVD",
            Self::PrismPhase => "SYN:PRM",
            Self::Singularity => "SYN:SNG",
            Self::SpectralChain => "SYN:SPC",
            Self::VelocityVortex => "SYN:VEL",
            Self::RazorHarvest => "SYN:RZR",
            Self::MagneticGreed => "SYN:MAG",
        }
    }

    pub const fn color(self) -> Color {
        match self {
            Self::Overdrive => Color::from_rgba(248, 214, 96, 255),
            Self::PrismPhase => Color::from_rgba(92, 206, 248, 255),
            Self::Singularity => Color::from_rgba(224, 126, 246, 255),
            Self::SpectralChain => Color::from_rgba(96, 224, 174, 255),
            Self::VelocityVortex => Color::from_rgba(74, 234, 224, 255),
            Self::RazorHarvest => Color::from_rgba(250, 152, 86, 255),
            Self::MagneticGreed => Color::from_rgba(246, 108, 146, 255),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RogueliteMods {
    pub wave: u32,
    pub combo_window_bonus: f32,
    pub score_mult: f32,
    pub combo_score_mult: f32,
    pub speed_mult: f32,
    pub powerup_spawn_mult: f32,
    pub buff_dur_mult: f32,
    pub bonus_ttl_mult: f32,
    pub near_miss_mult: f32,
    pub boost_pad_score_mult: f32,
    pub scissors_bonus: u32,
    pub magnet_range_bonus: i32,
    pub bonus_every_apples: u32,
    pub phase_on_near_miss: f32,
    pub laser_shield_charges: u8,
    pub short_tail_bonus: bool,
    pub reroll_used_this_wave: bool,
    pub relics_earned: u32,
    pub picked_perks: Vec<PerkKind>,
    pub active_synergies: Vec<SynergyKind>,
    pub offered_perks: [PerkKind; 3],
    pub selected_offer: usize,
}

impl Default for RogueliteMods {
    fn default() -> Self {
        Self {
            wave: 1,
            combo_window_bonus: 0.0,
            score_mult: 1.0,
            combo_score_mult: 1.0,
            speed_mult: 1.0,
            powerup_spawn_mult: 1.0,
            buff_dur_mult: 1.0,
            bonus_ttl_mult: 1.0,
            near_miss_mult: 1.0,
            boost_pad_score_mult: 1.0,
            scissors_bonus: 0,
            magnet_range_bonus: 0,
            bonus_every_apples: BONUS_EVERY,
            phase_on_near_miss: 0.0,
            laser_shield_charges: 0,
            short_tail_bonus: false,
            reroll_used_this_wave: false,
            relics_earned: 0,
            picked_perks: Vec::new(),
            active_synergies: Vec::new(),
            offered_perks: [
                PerkKind::HyperFlow,
                PerkKind::Overclock,
                PerkKind::Slipstream,
            ],
            selected_offer: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DailyChallengeInfo {
    pub date_key: String,
    pub seed: u64,
    pub biome: BiomeId,
    pub map_mode: MapMode,
    pub wall_mode: WallMode,
    pub speed_preset: SpeedPreset,
    pub lasers_enabled: bool,
}

impl DailyChallengeInfo {
    pub fn today() -> Self {
        let (y, m, d) = utc_today_ymd();
        Self::from_ymd(y, m, d)
    }

    pub fn from_ymd(y: i32, m: u32, d: u32) -> Self {
        let date_key = format!("{y:04}-{m:02}-{d:02}");
        let packed = ((y as u64) << 16) | ((m as u64) << 8) | (d as u64);
        let seed = daily_hash(packed ^ 0xD1B5_4A32_D192_ED03);
        let mut rng = DetRng::from_seed(seed ^ 0x517C_C1B7_2722_0A95);
        let biome = BiomeId::ALL[rng.usize(0..BiomeId::ALL.len())];
        let map_mode = match rng.usize(0..3) {
            0 => MapMode::Open,
            1 => MapMode::Obstacles,
            _ => MapMode::WarpArena,
        };
        let wall_mode = if rng.bool() {
            WallMode::Portal
        } else {
            WallMode::Solid
        };
        let speed_preset = match rng.usize(0..3) {
            0 => SpeedPreset::Chill,
            1 => SpeedPreset::Classic,
            _ => SpeedPreset::Turbo,
        };
        let lasers_enabled = rng.bool() || map_mode == MapMode::Open;
        Self {
            date_key,
            seed,
            biome,
            map_mode,
            wall_mode,
            speed_preset,
            lasers_enabled,
        }
    }
}

pub fn utc_today_ymd() -> (i32, u32, u32) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m as u32, d as u32)
}

const fn daily_hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[derive(Clone, Copy, Debug)]
pub struct PowerUpItem {
    pub pos: Point,
    pub kind: PowerUpKind,
    pub ttl: f32,
    pub max_ttl: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct BonusFood {
    pub pos: Point,
    pub ttl: f32,
    pub max_ttl: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RunSample {
    pub elapsed: f32,
    pub score: u32,
    pub speed_cps: f32,
}

#[derive(Clone, Debug, Default)]
pub struct RunStats {
    pub elapsed: f32,
    pub apples_eaten: u32,
    pub max_combo: u32,
    pub max_length: usize,
    pub peak_fill_pct: f32,
    pub powerups_collected: u32,
    pub bonuses_collected: u32,
    pub near_misses: u32,
    pub laser_severs: u32,
    pub segments_severed: u32,
    pub last_sever_elapsed: Option<f32>,
    pub bosses_cleared: u32,
    pub portals_used: u32,
    pub boost_pads_used: u32,
    pub sample_accum: f32,
    pub samples: Vec<RunSample>,
}

impl RunStats {
    pub fn avg_sec_per_apple(&self) -> f32 {
        if self.apples_eaten == 0 {
            0.0
        } else {
            self.elapsed / self.apples_eaten as f32
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DeathSequence {
    pub impact_pos: Point,
    pub timer: f32,
    pub duration: f32,
    pub shattered_count: usize,
    pub player_died: bool,
    pub pending_outcome: MatchOutcome,
    pub pending_won: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayInput {
    Dir(Direction),
    Boost(bool),
    PickPerk(u8),
    RerollPerks,
    ToggleAi(bool),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ReplayEvent {
    pub tick: u64,
    pub actor: u8,
    pub input: ReplayInput,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct GhostStep {
    pub head: Point,
    pub grew: bool,
    #[serde(default)]
    pub trim: u8,
    #[serde(default)]
    pub tick: u64,
}

fn default_schema_version() -> u32 {
    SAVE_SCHEMA_VERSION
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplayData {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub seed: u64,
    pub game_mode: GameMode,
    pub map_mode: MapMode,
    pub wall_mode: WallMode,
    pub speed_preset: SpeedPreset,
    pub biome: BiomeId,
    pub lasers_enabled: bool,
    pub ai_enabled: bool,
    pub challenge_id: Option<u8>,
    pub daily_date: Option<String>,
    pub final_score: u32,
    pub total_ticks: u64,
    pub events: Vec<ReplayEvent>,
    pub ghost_steps: Vec<GhostStep>,
}

impl Default for ReplayData {
    fn default() -> Self {
        Self {
            schema_version: SAVE_SCHEMA_VERSION,
            seed: 1,
            game_mode: GameMode::Solo,
            map_mode: MapMode::Open,
            wall_mode: WallMode::Portal,
            speed_preset: SpeedPreset::Classic,
            biome: BiomeId::JadeSanctuary,
            lasers_enabled: false,
            ai_enabled: false,
            challenge_id: None,
            daily_date: None,
            final_score: 0,
            total_ticks: 0,
            events: Vec::new(),
            ghost_steps: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DebugOverlay {
    pub enabled: bool,
    /// 0 = нет, 1 = макро-гамильтонов цикл, 2 = тепловая карта flood-fill
    pub board_layer: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UiRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }

    pub fn center(&self) -> Vec2 {
        vec2(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn expanded(&self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x - dx,
            y: self.y - dy,
            w: (self.w + dx * 2.0).max(1.0),
            h: (self.h + dy * 2.0).max(1.0),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BoardLayout {
    pub screen_w: f32,
    pub screen_h: f32,
    pub origin_x: f32,
    pub origin_y: f32,
    pub cell: f32,
    pub board_w: f32,
    pub board_h: f32,
}

impl BoardLayout {
    pub fn compute(screen_w: f32, screen_h: f32, shake_offset: Vec2) -> Self {
        let sw = screen_w.max(320.0);
        let sh = screen_h.max(360.0);
        let avail_w = (sw - BOARD_PADDING * 2.0).max(160.0);
        let avail_h = (sh - HUD_HEIGHT - FOOTER_HEIGHT - BOARD_PADDING * 2.0).max(160.0);

        let cell = (avail_w / GRID_WIDTH as f32)
            .min(avail_h / GRID_HEIGHT as f32)
            .floor()
            .max(8.0);

        let board_w = cell * GRID_WIDTH as f32;
        let board_h = cell * GRID_HEIGHT as f32;
        let origin_x = ((sw - board_w) * 0.5).floor() + shake_offset.x;
        let origin_y = (HUD_HEIGHT + (sh - HUD_HEIGHT - FOOTER_HEIGHT - board_h) * 0.5).floor()
            + shake_offset.y;

        Self {
            screen_w: sw,
            screen_h: sh,
            origin_x,
            origin_y,
            cell,
            board_w,
            board_h,
        }
    }

    pub fn grid_center(&self, gx: f32, gy: f32) -> Vec2 {
        vec2(
            self.origin_x + (gx + 0.5) * self.cell,
            self.origin_y + (gy + 0.5) * self.cell,
        )
    }
}

pub fn step_point(from: Point, dir: Direction, wall_mode: WallMode) -> Option<Point> {
    let (dx, dy) = dir.delta();
    let nx = from.x + dx;
    let ny = from.y + dy;
    match wall_mode {
        WallMode::Portal => Some(Point::new(
            nx.rem_euclid(GRID_WIDTH),
            ny.rem_euclid(GRID_HEIGHT),
        )),
        WallMode::Solid => {
            if (0..GRID_WIDTH).contains(&nx) && (0..GRID_HEIGHT).contains(&ny) {
                Some(Point::new(nx, ny))
            } else {
                None
            }
        }
    }
}

pub fn is_cardinal_adjacent(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() + (a.y - b.y).abs() == 1
}

pub fn torus_step(from: Point, to: Point) -> (i32, i32) {
    let mut dx = to.x - from.x;
    let mut dy = to.y - from.y;
    if dx > 1 {
        dx -= GRID_WIDTH;
    } else if dx < -1 {
        dx += GRID_WIDTH;
    }
    if dy > 1 {
        dy -= GRID_HEIGHT;
    } else if dy < -1 {
        dy += GRID_HEIGHT;
    }
    (dx, dy)
}

pub fn manhattan_dist(a: Point, b: Point, wall_mode: WallMode) -> i32 {
    let mut dx = (a.x - b.x).abs();
    let mut dy = (a.y - b.y).abs();
    if wall_mode == WallMode::Portal {
        dx = dx.min(GRID_WIDTH - dx);
        dy = dy.min(GRID_HEIGHT - dy);
    }
    dx + dy
}
