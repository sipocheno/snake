use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

pub const GRID_WIDTH: i32 = 20;
pub const GRID_HEIGHT: i32 = 20;
pub const TOTAL_CELLS: usize = (GRID_WIDTH * GRID_HEIGHT) as usize;

pub const HUD_HEIGHT: f32 = 72.0;
pub const FOOTER_HEIGHT: f32 = 30.0;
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

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
}

impl GameMode {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Solo => Self::VsAi,
            Self::VsAi => Self::Solo,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Solo => "SOLO",
            Self::VsAi => "PLAYER VS AI",
        }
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
            Self::CrtBloom => "CRT + BLOOM",
            Self::Off => "OFF",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameState {
    Menu,
    Playing,
    Paused,
    GameOver,
    Won,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MatchOutcome {
    SoloCrash,
    SoloWin,
    PlayerWinRivalCrash,
    AiWinPlayerCrash,
    DrawHeadOn,
    ScoreWinPlayer,
    ScoreWinAi,
    ScoreDraw,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PowerUpKind {
    SlowMo,
    Phase,
    Scissors,
    Magnet,
}

impl PowerUpKind {
    pub fn random() -> Self {
        match rand::gen_range(0, 4) {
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

pub struct PowerUpItem {
    pub pos: Point,
    pub kind: PowerUpKind,
    pub ttl: f32,
    pub max_ttl: f32,
}

pub struct BonusFood {
    pub pos: Point,
    pub ttl: f32,
    pub max_ttl: f32,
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
        let avail_w = sw - BOARD_PADDING * 2.0;
        let avail_h = sh - HUD_HEIGHT - FOOTER_HEIGHT - BOARD_PADDING * 2.0;

        let cell = (avail_w / GRID_WIDTH as f32)
            .min(avail_h / GRID_HEIGHT as f32)
            .floor()
            .max(10.0);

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
