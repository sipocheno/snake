use std::collections::VecDeque;

use crate::map::GameMap;
use crate::rng::DetRng;
use crate::types::{
    Direction, GRID_HEIGHT, GRID_WIDTH, PerkKind, Point, RogueliteMods, SynergyKind, TOTAL_CELLS,
    WallMode, manhattan_dist, step_point,
};

#[derive(Clone, Debug)]
pub struct StrikeZone {
    pub cells: Vec<Point>,
    pub warn_timer: f32,
    pub max_warn: f32,
    pub active_timer: f32,
}

impl StrikeZone {
    pub fn is_warning(&self) -> bool {
        self.warn_timer > 0.0
    }

    pub fn is_active(&self) -> bool {
        self.warn_timer <= 0.0 && self.active_timer > 0.0
    }
}

#[derive(Clone, Debug)]
pub struct HunterDrone {
    pub pos: Point,
    pub prev_pos: Point,
    pub move_accum: f32,
    pub move_interval: f32,
    pub ttl: f32,
    pub max_ttl: f32,
}

/// Босс-ивент 1: Бегущая лазерная «метла» с безопасным окном прохода шириной 3 клетки.
#[derive(Clone, Debug)]
pub struct LaserSweepBoss {
    pub horizontal: bool,
    pub line_idx: i32,
    pub dir: i32,
    pub gap_start: i32,
    pub gap_len: i32,
    pub warn_timer: f32,
    pub step_accum: f32,
    pub step_interval: f32,
    pub sweeps_left: u8,
    pub ttl: f32,
    pub max_ttl: f32,
}

impl LaserSweepBoss {
    pub fn beam_cells(&self) -> Vec<Point> {
        let mut out = Vec::with_capacity(GRID_WIDTH as usize);
        if self.horizontal {
            if (0..GRID_HEIGHT).contains(&self.line_idx) {
                for x in 0..GRID_WIDTH {
                    if x < self.gap_start || x >= self.gap_start + self.gap_len {
                        out.push(Point::new(x, self.line_idx));
                    }
                }
            }
        } else if (0..GRID_WIDTH).contains(&self.line_idx) {
            for y in 0..GRID_HEIGHT {
                if y < self.gap_start || y >= self.gap_start + self.gap_len {
                    out.push(Point::new(self.line_idx, y));
                }
            }
        }
        out
    }

    pub fn is_active(&self) -> bool {
        self.warn_timer <= 0.0
    }
}

/// Босс-ивент 2: Крупный Страж Арены (`2×2` ядро), патрулирующий поле и вызывающий ударные импульсы.
#[derive(Clone, Debug)]
pub struct ArenaGuardianBoss {
    pub pos: Point,
    pub prev_pos: Point,
    pub move_accum: f32,
    pub move_interval: f32,
    pub pulse_accum: f32,
    pub zones: Vec<StrikeZone>,
    pub ttl: f32,
    pub max_ttl: f32,
}

impl ArenaGuardianBoss {
    pub fn footprint(&self) -> [Point; 4] {
        [
            self.pos,
            Point::new((self.pos.x + 1).min(GRID_WIDTH - 1), self.pos.y),
            Point::new(self.pos.x, (self.pos.y + 1).min(GRID_HEIGHT - 1)),
            Point::new(
                (self.pos.x + 1).min(GRID_WIDTH - 1),
                (self.pos.y + 1).min(GRID_HEIGHT - 1),
            ),
        ]
    }
}

#[derive(Clone, Debug)]
pub enum ArenaEvent {
    PulseStrikes {
        zones: Vec<StrikeZone>,
        waves_left: u8,
        spawn_timer: f32,
    },
    HunterDrone(HunterDrone),
    BossLaserSweep(LaserSweepBoss),
    BossGuardian(ArenaGuardianBoss),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArenaEventKind {
    PulseStrikes,
    HunterDrone,
    BossLaserSweep,
    BossGuardian,
}

impl ArenaEventKind {
    pub const fn is_boss(self) -> bool {
        matches!(self, Self::BossLaserSweep | Self::BossGuardian)
    }
}

#[derive(Clone, Debug)]
pub struct ArenaEventController {
    pub current: Option<ArenaEvent>,
    pub lethal_mask: [bool; TOTAL_CELLS],
    pub warning_mask: [bool; TOTAL_CELLS],
}

impl Default for ArenaEventController {
    fn default() -> Self {
        Self {
            current: None,
            lethal_mask: [false; TOTAL_CELLS],
            warning_mask: [false; TOTAL_CELLS],
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EventTickFeedback {
    pub strike_detonated: Option<Point>,
    pub drone_stepped: Option<Point>,
    pub sweep_advanced: Option<Point>,
    pub boss_cleared: bool,
}

impl ArenaEventController {
    pub fn clear(&mut self) {
        self.current = None;
        self.lethal_mask.fill(false);
        self.warning_mask.fill(false);
    }

    pub fn is_active(&self) -> bool {
        self.current.is_some()
    }

    pub fn is_boss_active(&self) -> bool {
        matches!(
            self.current,
            Some(ArenaEvent::BossLaserSweep(_) | ArenaEvent::BossGuardian(_))
        )
    }

    /// Возвращает оставшуюся долю времени текущего босса (`0.0..=1.0`) и флаг типа.
    pub fn boss_hud_progress(&self) -> Option<(f32, bool)> {
        match &self.current {
            Some(ArenaEvent::BossLaserSweep(b)) => {
                Some(((b.ttl / b.max_ttl.max(0.01)).clamp(0.0, 1.0), true))
            }
            Some(ArenaEvent::BossGuardian(g)) => {
                Some(((g.ttl / g.max_ttl.max(0.01)).clamp(0.0, 1.0), false))
            }
            _ => None,
        }
    }

    pub fn is_lethal(&self, p: Point) -> bool {
        p.in_bounds() && self.lethal_mask[p.to_index()]
    }

    /// Каждая 5-я волна — Босс-ивент; каждая 3-я волна — мини-ивент арены.
    pub fn trigger_wave_event(
        &mut self,
        wave: u32,
        map: &GameMap,
        player_body: &VecDeque<Point>,
        wall_mode: WallMode,
        rng: &mut DetRng,
    ) -> Option<ArenaEventKind> {
        let head = player_body.front().copied().unwrap_or(Point::new(10, 10));

        if wave > 0 && wave.is_multiple_of(5) {
            if (wave / 5).is_multiple_of(2) {
                let spawn = find_far_2x2_cell(map, head, wall_mode, rng)
                    .unwrap_or(Point::new(GRID_WIDTH - 4, GRID_HEIGHT - 4));
                self.current = Some(ArenaEvent::BossGuardian(ArenaGuardianBoss {
                    pos: spawn,
                    prev_pos: spawn,
                    move_accum: 0.0,
                    move_interval: 0.36,
                    pulse_accum: 1.4,
                    zones: Vec::new(),
                    ttl: 14.0,
                    max_ttl: 14.0,
                }));
                self.rebuild_masks(map, wall_mode);
                return Some(ArenaEventKind::BossGuardian);
            } else {
                let horizontal = rng.bool();
                let from_start = rng.bool();
                let line_idx = if from_start {
                    1 + map.shrink_rings
                } else {
                    GRID_HEIGHT - 2 - map.shrink_rings
                };
                let dir = if from_start { 1 } else { -1 };
                let gap_start = rng.i32(4..(GRID_WIDTH - 7));
                self.current = Some(ArenaEvent::BossLaserSweep(LaserSweepBoss {
                    horizontal,
                    line_idx,
                    dir,
                    gap_start,
                    gap_len: 3,
                    warn_timer: 1.35,
                    step_accum: 0.0,
                    step_interval: 0.42,
                    sweeps_left: 2,
                    ttl: 15.0,
                    max_ttl: 15.0,
                }));
                self.rebuild_masks(map, wall_mode);
                return Some(ArenaEventKind::BossLaserSweep);
            }
        }

        if wave > 0 && wave.is_multiple_of(3) {
            if (wave / 3).is_multiple_of(2) {
                let spawn = find_far_free_cell(map, head, wall_mode, rng)?;
                self.current = Some(ArenaEvent::HunterDrone(HunterDrone {
                    pos: spawn,
                    prev_pos: spawn,
                    move_accum: 0.0,
                    move_interval: 0.27,
                    ttl: 10.5,
                    max_ttl: 10.5,
                }));
                self.rebuild_masks(map, wall_mode);
                return Some(ArenaEventKind::HunterDrone);
            } else {
                let zones = spawn_strike_batch(map, head, rng, 3);
                self.current = Some(ArenaEvent::PulseStrikes {
                    zones,
                    waves_left: 2,
                    spawn_timer: 2.8,
                });
                self.rebuild_masks(map, wall_mode);
                return Some(ArenaEventKind::PulseStrikes);
            }
        }

        None
    }

    pub fn update(
        &mut self,
        dt: f32,
        map: &GameMap,
        player_head: Point,
        wall_mode: WallMode,
        rng: &mut DetRng,
    ) -> EventTickFeedback {
        let mut fb = EventTickFeedback::default();
        let mut finished = false;
        let was_boss = self.is_boss_active();

        match &mut self.current {
            Some(ArenaEvent::PulseStrikes {
                zones,
                waves_left,
                spawn_timer,
            }) => {
                update_strike_zones(zones, dt, &mut fb);
                if *waves_left > 0 {
                    *spawn_timer -= dt;
                    if *spawn_timer <= 0.0 {
                        *waves_left -= 1;
                        *spawn_timer = 2.6;
                        zones.extend(spawn_strike_batch(map, player_head, rng, 3));
                    }
                } else if zones.is_empty() {
                    finished = true;
                }
            }
            Some(ArenaEvent::HunterDrone(drone)) => {
                drone.ttl -= dt;
                if drone.ttl <= 0.0 {
                    finished = true;
                } else {
                    drone.move_accum += dt;
                    if drone.move_accum >= drone.move_interval {
                        drone.move_accum -= drone.move_interval;
                        drone.prev_pos = drone.pos;
                        if let Some(next) =
                            step_drone_toward(drone.pos, player_head, map, wall_mode)
                        {
                            drone.pos = next;
                            fb.drone_stepped = Some(next);
                        }
                    }
                }
            }
            Some(ArenaEvent::BossLaserSweep(boss)) => {
                boss.ttl -= dt;
                if boss.ttl <= 0.0 {
                    finished = true;
                } else if boss.warn_timer > 0.0 {
                    boss.warn_timer = (boss.warn_timer - dt).max(0.0);
                } else {
                    boss.step_accum += dt;
                    if boss.step_accum >= boss.step_interval {
                        boss.step_accum -= boss.step_interval;
                        boss.line_idx += boss.dir;
                        let min_b = 1 + map.shrink_rings;
                        let max_b = GRID_HEIGHT - 2 - map.shrink_rings;
                        if boss.line_idx < min_b || boss.line_idx > max_b {
                            if boss.sweeps_left > 1 {
                                boss.sweeps_left -= 1;
                                boss.horizontal = !boss.horizontal;
                                boss.dir = if rng.bool() { 1 } else { -1 };
                                boss.line_idx = if boss.dir > 0 { min_b } else { max_b };
                                boss.gap_start = rng.i32(3..(GRID_WIDTH - 6));
                                boss.warn_timer = 1.25;
                            } else {
                                finished = true;
                            }
                        } else {
                            let pt = if boss.horizontal {
                                Point::new(GRID_WIDTH / 2, boss.line_idx)
                            } else {
                                Point::new(boss.line_idx, GRID_HEIGHT / 2)
                            };
                            fb.sweep_advanced = Some(pt);
                        }
                    }
                }
            }
            Some(ArenaEvent::BossGuardian(guard)) => {
                guard.ttl -= dt;
                update_strike_zones(&mut guard.zones, dt, &mut fb);
                if guard.ttl <= 0.0 {
                    finished = true;
                } else {
                    guard.move_accum += dt;
                    if guard.move_accum >= guard.move_interval {
                        guard.move_accum -= guard.move_interval;
                        guard.prev_pos = guard.pos;
                        if let Some(next) =
                            step_guardian_toward(guard.pos, player_head, map, wall_mode)
                        {
                            guard.pos = next;
                            fb.drone_stepped = Some(next);
                        }
                    }
                    guard.pulse_accum -= dt;
                    if guard.pulse_accum <= 0.0 {
                        guard.pulse_accum = 2.7;
                        guard
                            .zones
                            .extend(spawn_strike_batch(map, player_head, rng, 2));
                    }
                }
            }
            None => return fb,
        }

        if finished {
            if was_boss {
                fb.boss_cleared = true;
            }
            self.clear();
        } else {
            self.rebuild_masks(map, wall_mode);
        }
        fb
    }

    fn rebuild_masks(&mut self, map: &GameMap, wall_mode: WallMode) {
        self.lethal_mask.fill(false);
        self.warning_mask.fill(false);

        match &self.current {
            Some(ArenaEvent::PulseStrikes { zones, .. }) => {
                mark_strike_zones(zones, &mut self.lethal_mask, &mut self.warning_mask);
            }
            Some(ArenaEvent::HunterDrone(drone)) => {
                if drone.pos.in_bounds() {
                    self.lethal_mask[drone.pos.to_index()] = true;
                    for d in Direction::ALL {
                        if let Some(n) = step_point(drone.pos, d, wall_mode)
                            && !map.is_obstacle(n)
                        {
                            self.warning_mask[n.to_index()] = true;
                        }
                    }
                }
            }
            Some(ArenaEvent::BossLaserSweep(boss)) => {
                for c in boss.beam_cells() {
                    if c.in_bounds() {
                        if boss.is_active() {
                            self.lethal_mask[c.to_index()] = true;
                        } else {
                            self.warning_mask[c.to_index()] = true;
                        }
                    }
                }
                if boss.is_active() {
                    let next_idx = boss.line_idx + boss.dir;
                    if (0..GRID_HEIGHT).contains(&next_idx) {
                        for k in 0..GRID_WIDTH {
                            if k < boss.gap_start || k >= boss.gap_start + boss.gap_len {
                                let p = if boss.horizontal {
                                    Point::new(k, next_idx)
                                } else {
                                    Point::new(next_idx, k)
                                };
                                if p.in_bounds() {
                                    self.warning_mask[p.to_index()] = true;
                                }
                            }
                        }
                    }
                }
            }
            Some(ArenaEvent::BossGuardian(guard)) => {
                mark_strike_zones(&guard.zones, &mut self.lethal_mask, &mut self.warning_mask);
                for c in guard.footprint() {
                    if c.in_bounds() {
                        self.lethal_mask[c.to_index()] = true;
                        for d in Direction::ALL {
                            if let Some(n) = step_point(c, d, wall_mode)
                                && !map.is_obstacle(n)
                            {
                                self.warning_mask[n.to_index()] = true;
                            }
                        }
                    }
                }
            }
            None => {}
        }
    }
}

fn update_strike_zones(zones: &mut Vec<StrikeZone>, dt: f32, fb: &mut EventTickFeedback) {
    for z in zones.iter_mut() {
        if z.warn_timer > 0.0 {
            z.warn_timer -= dt;
            if z.warn_timer <= 0.0 {
                z.warn_timer = 0.0;
                if fb.strike_detonated.is_none() {
                    fb.strike_detonated = z.cells.first().copied();
                }
            }
        } else if z.active_timer > 0.0 {
            z.active_timer -= dt;
        }
    }
    zones.retain(|z| z.warn_timer > 0.0 || z.active_timer > 0.0);
}

fn mark_strike_zones(
    zones: &[StrikeZone],
    lethal: &mut [bool; TOTAL_CELLS],
    warning: &mut [bool; TOTAL_CELLS],
) {
    for z in zones {
        if z.is_active() {
            for &c in &z.cells {
                if c.in_bounds() {
                    lethal[c.to_index()] = true;
                }
            }
        } else if z.is_warning() && z.warn_timer < z.max_warn * 0.72 {
            for &c in &z.cells {
                if c.in_bounds() {
                    warning[c.to_index()] = true;
                }
            }
        }
    }
}

/// Подсказывает, какую синергию активирует выбор данного перка.
pub fn synergy_hint_for_perk(mods: &RogueliteMods, candidate: PerkKind) -> Option<SynergyKind> {
    for syn in SynergyKind::ALL {
        if mods.active_synergies.contains(&syn) {
            continue;
        }
        let (a, b) = syn.pair();
        if (candidate == a && mods.picked_perks.contains(&b))
            || (candidate == b && mods.picked_perks.contains(&a))
        {
            return Some(syn);
        }
    }
    None
}

/// Проверяет и активирует новые синергии после выбора перка (7 синергий).
pub fn unlock_new_synergies(
    mods: &mut RogueliteMods,
    phase_timer: &mut f32,
    max_phase: f32,
) -> Vec<SynergyKind> {
    let mut unlocked = Vec::new();
    for syn in SynergyKind::ALL {
        if mods.active_synergies.contains(&syn) {
            continue;
        }
        let (a, b) = syn.pair();
        if mods.picked_perks.contains(&a) && mods.picked_perks.contains(&b) {
            mods.active_synergies.push(syn);
            match syn {
                SynergyKind::Overdrive => {
                    mods.score_mult *= 1.35;
                    mods.combo_window_bonus += 1.6;
                }
                SynergyKind::PrismPhase => {
                    mods.buff_dur_mult *= 1.40;
                    mods.score_mult *= 1.25;
                    mods.laser_shield_charges = mods.laser_shield_charges.saturating_add(1);
                    *phase_timer = (*phase_timer + 3.5).min(max_phase);
                }
                SynergyKind::Singularity => {
                    mods.powerup_spawn_mult *= 1.45;
                    mods.buff_dur_mult *= 1.25;
                    mods.score_mult *= 1.35;
                }
                SynergyKind::SpectralChain => {
                    mods.combo_score_mult *= 1.32;
                    *phase_timer = (*phase_timer + 2.5).min(max_phase);
                }
                SynergyKind::VelocityVortex => {
                    mods.near_miss_mult *= 1.8;
                    mods.boost_pad_score_mult *= 1.6;
                    mods.score_mult *= 1.20;
                }
                SynergyKind::RazorHarvest => {
                    mods.scissors_bonus = mods.scissors_bonus.saturating_add(25);
                    mods.short_tail_bonus = true;
                    mods.score_mult *= 1.25;
                }
                SynergyKind::MagneticGreed => {
                    mods.magnet_range_bonus += 3;
                    mods.bonus_every_apples = mods.bonus_every_apples.min(3);
                    mods.score_mult *= 1.30;
                }
            }
            unlocked.push(syn);
        }
    }
    unlocked
}

fn find_far_free_cell(
    map: &GameMap,
    head: Point,
    wall_mode: WallMode,
    rng: &mut DetRng,
) -> Option<Point> {
    let mut best: Vec<Point> = Vec::new();
    let mut best_d = 0;
    for y in 1..(GRID_HEIGHT - 1) {
        for x in 1..(GRID_WIDTH - 1) {
            let p = Point::new(x, y);
            if map.is_obstacle(p) || map.is_portal(p) {
                continue;
            }
            let d = manhattan_dist(p, head, wall_mode);
            if d >= best_d {
                if d > best_d {
                    best.clear();
                    best_d = d;
                }
                best.push(p);
            }
        }
    }
    if best.is_empty() {
        None
    } else {
        Some(best[rng.usize(0..best.len())])
    }
}

fn find_far_2x2_cell(
    map: &GameMap,
    head: Point,
    wall_mode: WallMode,
    rng: &mut DetRng,
) -> Option<Point> {
    let mut best: Vec<Point> = Vec::new();
    let mut best_d = 0;
    for y in 1..(GRID_HEIGHT - 2) {
        for x in 1..(GRID_WIDTH - 2) {
            let cells = [
                Point::new(x, y),
                Point::new(x + 1, y),
                Point::new(x, y + 1),
                Point::new(x + 1, y + 1),
            ];
            if cells
                .iter()
                .any(|&p| map.is_obstacle(p) || map.is_portal(p))
            {
                continue;
            }
            let d = manhattan_dist(Point::new(x, y), head, wall_mode);
            if d >= best_d {
                if d > best_d {
                    best.clear();
                    best_d = d;
                }
                best.push(Point::new(x, y));
            }
        }
    }
    if best.is_empty() {
        None
    } else {
        Some(best[rng.usize(0..best.len())])
    }
}

fn spawn_strike_batch(
    map: &GameMap,
    head: Point,
    rng: &mut DetRng,
    count: usize,
) -> Vec<StrikeZone> {
    let mut out = Vec::with_capacity(count);
    let min_x = 1 + map.shrink_rings;
    let max_x = GRID_WIDTH - 2 - map.shrink_rings;
    let min_y = 1 + map.shrink_rings;
    let max_y = GRID_HEIGHT - 2 - map.shrink_rings;
    if min_x >= max_x || min_y >= max_y {
        return out;
    }

    for _ in 0..count {
        for _ in 0..24 {
            let cx = rng.i32(min_x..max_x);
            let cy = rng.i32(min_y..max_y);
            let c = Point::new(cx, cy);
            if (c.x - head.x).abs() + (c.y - head.y).abs() < 3 {
                continue;
            }
            let candidates = [
                c,
                Point::new(cx + 1, cy),
                Point::new(cx, cy + 1),
                Point::new(cx + 1, cy + 1),
            ];
            let cells: Vec<Point> = candidates
                .into_iter()
                .filter(|&p| p.in_bounds() && !map.is_obstacle(p) && !map.is_portal(p))
                .collect();
            if cells.len() >= 2 {
                out.push(StrikeZone {
                    cells,
                    warn_timer: 1.75,
                    max_warn: 1.75,
                    active_timer: 0.95,
                });
                break;
            }
        }
    }
    out
}

fn step_drone_toward(
    from: Point,
    target: Point,
    map: &GameMap,
    wall_mode: WallMode,
) -> Option<Point> {
    let mut best: Option<(i32, Point)> = None;
    for dir in Direction::ALL {
        let Some(next) = step_point(from, dir, wall_mode) else {
            continue;
        };
        if map.is_obstacle(next) || map.is_portal(next) {
            continue;
        }
        let d = manhattan_dist(next, target, wall_mode);
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, next));
        }
    }
    best.map(|(_, p)| p)
}

fn step_guardian_toward(
    from: Point,
    target: Point,
    map: &GameMap,
    wall_mode: WallMode,
) -> Option<Point> {
    let mut best: Option<(i32, Point)> = None;
    for dir in Direction::ALL {
        let (dx, dy) = dir.delta();
        let nx = from.x + dx;
        let ny = from.y + dy;
        if nx < 1 || nx > GRID_WIDTH - 3 || ny < 1 || ny > GRID_HEIGHT - 3 {
            continue;
        }
        let footprint = [
            Point::new(nx, ny),
            Point::new(nx + 1, ny),
            Point::new(nx, ny + 1),
            Point::new(nx + 1, ny + 1),
        ];
        if footprint
            .iter()
            .any(|&p| map.is_obstacle(p) || map.is_portal(p))
        {
            continue;
        }
        let d = manhattan_dist(Point::new(nx, ny), target, wall_mode);
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, Point::new(nx, ny)));
        }
    }
    best.map(|(_, p)| p)
}
