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

#[derive(Clone, Debug)]
pub enum ArenaEvent {
    PulseStrikes {
        zones: Vec<StrikeZone>,
        waves_left: u8,
        spawn_timer: f32,
    },
    HunterDrone(HunterDrone),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArenaEventKind {
    PulseStrikes,
    HunterDrone,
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

    pub fn is_lethal(&self, p: Point) -> bool {
        p.in_bounds() && self.lethal_mask[p.to_index()]
    }

    /// Запускает мини-ивент на каждой 3-й волне Roguelite (волны 3, 6, 9...).
    pub fn trigger_wave_event(
        &mut self,
        wave: u32,
        map: &GameMap,
        player_body: &VecDeque<Point>,
        wall_mode: WallMode,
        rng: &mut DetRng,
    ) -> Option<ArenaEventKind> {
        let head = player_body.front().copied().unwrap_or(Point::new(10, 10));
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
            Some(ArenaEventKind::HunterDrone)
        } else {
            let zones = spawn_strike_batch(map, head, rng);
            self.current = Some(ArenaEvent::PulseStrikes {
                zones,
                waves_left: 2,
                spawn_timer: 2.8,
            });
            self.rebuild_masks(map, wall_mode);
            Some(ArenaEventKind::PulseStrikes)
        }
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

        match &mut self.current {
            Some(ArenaEvent::PulseStrikes {
                zones,
                waves_left,
                spawn_timer,
            }) => {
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

                if *waves_left > 0 {
                    *spawn_timer -= dt;
                    if *spawn_timer <= 0.0 {
                        *waves_left -= 1;
                        *spawn_timer = 2.6;
                        zones.extend(spawn_strike_batch(map, player_head, rng));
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
            None => return fb,
        }

        if finished {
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
                for z in zones {
                    if z.is_active() {
                        for &c in &z.cells {
                            if c.in_bounds() {
                                self.lethal_mask[c.to_index()] = true;
                            }
                        }
                    } else if z.is_warning() && z.warn_timer < z.max_warn * 0.72 {
                        for &c in &z.cells {
                            if c.in_bounds() {
                                self.warning_mask[c.to_index()] = true;
                            }
                        }
                    }
                }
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
            None => {}
        }
    }
}

/// Подсказывает, какую синергию активирует выбор данного перка (если пара уже собрана).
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

/// Проверяет и активирует новые синергии после выбора перка, возвращая список открытых синергий.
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
                    mods.combo_window_bonus += 1.5;
                }
                SynergyKind::PrismPhase => {
                    mods.buff_dur_mult *= 1.40;
                    mods.score_mult *= 1.25;
                    *phase_timer = (*phase_timer + 3.5).min(max_phase);
                }
                SynergyKind::Singularity => {
                    mods.powerup_spawn_mult *= 1.45;
                    mods.buff_dur_mult *= 1.25;
                    mods.score_mult *= 1.35;
                }
                SynergyKind::SpectralChain => {
                    mods.combo_score_mult *= 1.30;
                    *phase_timer = (*phase_timer + 2.5).min(max_phase);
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

fn spawn_strike_batch(map: &GameMap, head: Point, rng: &mut DetRng) -> Vec<StrikeZone> {
    let mut out = Vec::with_capacity(3);
    let min_x = 1 + map.shrink_rings;
    let max_x = GRID_WIDTH - 2 - map.shrink_rings;
    let min_y = 1 + map.shrink_rings;
    let max_y = GRID_HEIGHT - 2 - map.shrink_rings;
    if min_x >= max_x || min_y >= max_y {
        return out;
    }

    for _ in 0..3 {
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
