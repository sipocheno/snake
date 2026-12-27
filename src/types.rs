use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

use crate::rng::DetRng;

pub const GRID_WIDTH: i32 = 20;
pub const GRID_HEIGHT: i32 = 20;
pub const TOTAL_CELLS: usize = (GRID_WIDTH * GRID_HEIGHT) as usize;

pub const HUD_HEIGHT: f32 = 82.0;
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

    pub const fn is_opposite(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Up, Self::Down)
                | (Self::Down, Self::Up)
                | (Self::Left, Self::Right)
                | (Self::Right, Self::Left)
        )
    }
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
            Self::Chill => 0.165,
            Self::Classic => 0.130,
            Self::Turbo => 0.095,
        }
    }

    pub const fn min_tick(self) -> f32 {
        match self {
            Self::Chill => 0.080,
            Self::Classic => 0.055,
            Self::Turbo => 0.042,
        }
    }

    pub const fn speed_step(self) -> f32 {
        match self {
            Self::Chill => 0.0020,
            Self::Classic => 0.0026,
            Self::Turbo => 0.0022,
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

    pub const fn label(self) -> &'static str {
        match self {
            Self::Portal => "PORTAL (WRAP)",
            Self::Solid => "SOLID WALLS",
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
    VsAi,
    Local2P,
    Roguelite,
}

impl GameMode {
    pub const fn next(self) -> Self {
        match self {
            Self::Solo => Self::VsAi,
            Self::VsAi => Self::Local2P,
            Self::Local2P => Self::Roguelite,
            Self::Roguelite => Self::Solo,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Solo => "SOLO",
            Self::VsAi => "PLAYER VS AI",
            Self::Local2P => "2P LOCAL",
            Self::Roguelite => "ROGUELITE",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Solo => "SOLO",
            Self::VsAi => "VS AI",
            Self::Local2P => "2P",
            Self::Roguelite => "ROGUE",
        }
    }

    pub const fn has_second_snake(self) -> bool {
        matches!(self, Self::VsAi | Self::Local2P)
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

    pub const fn label(self) -> &'static str {
        match self {
            Self::Open => "OPEN GRID",
            Self::Obstacles => "PROCEDURAL WALLS",
            Self::WarpArena => "WALLS + PORTALS",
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum PostFxMode {
    #[default]
    Bloom,
    CrtBloom,
    Off,
}

impl PostFxMode {
    pub const fn next(self) -> Self {
        match self {
            Self::Bloom => Self::CrtBloom,
            Self::CrtBloom => Self::Off,
            Self::Off => Self::Bloom,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Bloom => "BLOOM",
            Self::CrtBloom => "CRT+BLOOM",
            Self::Off => "OFF",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum ThemeId {
    #[default]
    CyberNeon,
    Synthwave,
    Matrix,
    Gruvbox,
    GameBoy,
}

impl ThemeId {
    pub const fn next(self) -> Self {
        match self {
            Self::CyberNeon => Self::Synthwave,
            Self::Synthwave => Self::Matrix,
            Self::Matrix => Self::Gruvbox,
            Self::Gruvbox => Self::GameBoy,
            Self::GameBoy => Self::CyberNeon,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::CyberNeon => "CYBER NEON",
            Self::Synthwave => "SYNTHWAVE",
            Self::Matrix => "MATRIX",
            Self::Gruvbox => "GRUVBOX",
            Self::GameBoy => "GAMEBOY",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum AiStrategy {
    #[default]
    Hamiltonian,
    AStarTailSafe,
    Voronoi,
}

impl AiStrategy {
    pub const fn next(self) -> Self {
        match self {
            Self::Hamiltonian => Self::AStarTailSafe,
            Self::AStarTailSafe => Self::Voronoi,
            Self::Voronoi => Self::Hamiltonian,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Hamiltonian => "HAMILTONIAN+",
            Self::AStarTailSafe => "A* TAIL-SAFE",
            Self::Voronoi => "VORONOI CTRL",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Hamiltonian => "HAMIL",
            Self::AStarTailSafe => "A*SAFE",
            Self::Voronoi => "VORONOI",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameState {
    Menu,
    Playing,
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
            Self::SlowMo => Color::from_rgba(56, 189, 248, 255),
            Self::Phase => Color::from_rgba(165, 243, 252, 255),
            Self::Scissors => Color::from_rgba(163, 230, 53, 255),
            Self::Magnet => Color::from_rgba(244, 114, 182, 255),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::SlowMo => "SLOW-MO",
            Self::Phase => "PHASE",
            Self::Scissors => "SCISSORS",
            Self::Magnet => "MAGNET",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PerkKind {
    ComboExtender,
    OverclockScore,
    PowerSurge,
    LaserGrid,
    ArenaCompression,
    PhaseMaster,
}

impl PerkKind {
    pub const ALL: [Self; 6] = [
        Self::ComboExtender,
        Self::OverclockScore,
        Self::PowerSurge,
        Self::LaserGrid,
        Self::ArenaCompression,
        Self::PhaseMaster,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::ComboExtender => "HYPER FLOW",
            Self::OverclockScore => "OVERCLOCK",
            Self::PowerSurge => "POWER SURGE",
            Self::LaserGrid => "LASER HAZARD",
            Self::ArenaCompression => "SHRINK ZONE",
            Self::PhaseMaster => "GHOST CORE",
        }
    }

    pub const fn reward_text(self) -> &'static str {
        match self {
            Self::ComboExtender => "+2.2S COMBO  +15% PTS",
            Self::OverclockScore => "+45% COMBO POINTS",
            Self::PowerSurge => "+45% BUFFS  +30% DUR",
            Self::LaserGrid => "+30% PTS  +120 BONUS",
            Self::ArenaCompression => "+50% PTS  TRIM -3",
            Self::PhaseMaster => "+25% BUFFS  +3S PHASE",
        }
    }

    pub const fn risk_text(self) -> &'static str {
        match self {
            Self::ComboExtender => "RISK: +8% SPEED",
            Self::OverclockScore => "RISK: +14% SPEED",
            Self::PowerSurge => "RISK: +2 WALL BLOCKS",
            Self::LaserGrid => "RISK: +LASER BARRIER",
            Self::ArenaCompression => "RISK: ARENA SHRINKS",
            Self::PhaseMaster => "RISK: +6% SPD  -TTL",
        }
    }

    pub const fn color(self) -> Color {
        match self {
            Self::ComboExtender => Color::from_rgba(52, 211, 153, 255),
            Self::OverclockScore => Color::from_rgba(251, 191, 36, 255),
            Self::PowerSurge => Color::from_rgba(244, 114, 182, 255),
            Self::LaserGrid => Color::from_rgba(248, 113, 113, 255),
            Self::ArenaCompression => Color::from_rgba(192, 132, 252, 255),
            Self::PhaseMaster => Color::from_rgba(56, 189, 248, 255),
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
    pub picked_perks: Vec<PerkKind>,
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
            picked_perks: Vec::new(),
            offered_perks: [
                PerkKind::ComboExtender,
                PerkKind::OverclockScore,
                PerkKind::PowerSurge,
            ],
            selected_offer: 0,
        }
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayInput {
    Dir(Direction),
    Boost(bool),
    PickPerk(u8),
    ToggleAi(bool),
    SetAiStrategy(AiStrategy),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ReplayEvent {
    pub tick: u64,
    pub actor: u8, // 0 = P1, 1 = P2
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReplayData {
    pub seed: u64,
    pub game_mode: GameMode,
    pub map_mode: MapMode,
    pub wall_mode: WallMode,
    pub speed_preset: SpeedPreset,
    pub lasers_enabled: bool,
    pub ai_enabled: bool,
    pub ai_strategy: AiStrategy,
    pub final_score: u32,
    pub total_ticks: u64,
    pub events: Vec<ReplayEvent>,
    pub ghost_steps: Vec<GhostStep>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DebugOverlay {
    pub enabled: bool,
    /// 0 = none, 1 = Hamiltonian cycle, 2 = flood-fill heatmap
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
}

pub struct BoardLayout {
    pub origin_x: f32,
    pub origin_y: f32,
    pub cell: f32,
    pub board_w: f32,
    pub board_h: f32,
}

impl BoardLayout {
    pub fn compute(shake_offset: Vec2) -> Self {
        let sw = screen_width();
        let sh = screen_height();
        let avail_w = (sw - BOARD_PADDING * 2.0).max(160.0);
        let avail_h = (sh - HUD_HEIGHT - FOOTER_HEIGHT - BOARD_PADDING * 2.0).max(160.0);

        let cell = (avail_w / GRID_WIDTH as f32)
            .min(avail_h / GRID_HEIGHT as f32)
            .floor()
            .max(8.0);

        let board_w = cell * GRID_WIDTH as f32;
        let board_h = cell * GRID_HEIGHT as f32;
        let origin_x = ((sw - board_w) / 2.0).floor() + shake_offset.x;
        let origin_y = (HUD_HEIGHT + (sh - HUD_HEIGHT - FOOTER_HEIGHT - board_h) / 2.0).floor()
            + shake_offset.y;

        Self {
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
    Color::new(c.r, c.g, c.b, alpha.clamp(0.0, 1.0))
}
