pub mod hamilton;
pub mod tactical;

use std::collections::VecDeque;

use web_time::Instant;

use crate::ai::hamilton::HamiltonianCycle;
use crate::ai::tactical::{build_blocked_mask, effective_wall_mode, tactical_choose_direction};
use crate::map::GameMap;
use crate::rng::DetRng;
use crate::roguelite::synergy_hint_for_perk;
use crate::types::{Direction, PerkKind, Point, RogueliteMods, TOTAL_CELLS, WallMode};

pub struct AiQuery<'a> {
    pub snake: &'a VecDeque<Point>,
    pub current_dir: Direction,
    pub other_snake: Option<&'a VecDeque<Point>>,
    pub other_dir: Option<Direction>,
    pub other_phase_timer: f32,
    pub map: &'a GameMap,
    pub event_lethal: Option<&'a [bool; TOTAL_CELLS]>,
    pub event_warning: Option<&'a [bool; TOTAL_CELLS]>,
    pub food: Option<Point>,
    pub bonus: Option<Point>,
    pub powerup: Option<Point>,
    pub wall_mode: WallMode,
    pub phase_timer: f32,
    pub tick_duration: f32,
    pub elapsed: f32,
    pub last_portal_id: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AiTelemetry {
    pub last_calc_us: u64,
    pub path_len: usize,
    pub steps_since_apple: u32,
    pub total_steps_on_apples: u64,
    pub apples_recorded: u32,
    pub cycle_mutations: u32,
    pub using_hamiltonian: bool,
}

impl AiTelemetry {
    pub fn avg_steps_per_apple(&self) -> f32 {
        if self.apples_recorded == 0 {
            0.0
        } else {
            self.total_steps_on_apples as f32 / self.apples_recorded as f32
        }
    }

    pub fn record_step(&mut self, ate_apple: bool) {
        self.steps_since_apple = self.steps_since_apple.saturating_add(1);
        if ate_apple {
            self.total_steps_on_apples = self
                .total_steps_on_apples
                .saturating_add(self.steps_since_apple as u64);
            self.apples_recorded = self.apples_recorded.saturating_add(1);
            self.steps_since_apple = 0;
        }
    }
}

/// Единый сильнейший адаптивный ИИ:
/// - На `Open` и `Obstacles` (`2×2` макро-сетка) строит математически гарантированный
///   гамильтонов цикл через 100% свободных клеток с безопасными 2-opt мутациями и шорткатами;
/// - На `WarpArena`, `Roguelite`, лазерах и PvP (`VS AI` / `AI vs AI`) использует
///   пространственно-временной A*, Path Stretching, расчёт транзита через лазеры,
///   Dual-BFS гонку и 1-шаговый Trap-Kill.
pub struct Autopilot {
    pub cycle: Option<HamiltonianCycle>,
    pub last_heatmap: [u16; TOTAL_CELLS],
    pub telemetry: AiTelemetry,
}

impl Autopilot {
    pub fn new(map: &GameMap, rng: &mut DetRng, initial_snake: Option<&VecDeque<Point>>) -> Self {
        let cycle = if map.supports_hamiltonian() {
            HamiltonianCycle::build_for_map(map, initial_snake, rng)
        } else {
            None
        };
        Self {
            cycle,
            last_heatmap: [0; TOTAL_CELLS],
            telemetry: AiTelemetry::default(),
        }
    }

    pub fn rebuild_for_map(
        &mut self,
        map: &GameMap,
        snake: Option<&VecDeque<Point>>,
        rng: &mut DetRng,
    ) {
        self.cycle = if map.supports_hamiltonian() {
            HamiltonianCycle::build_for_map(map, snake, rng)
        } else {
            None
        };
    }

    pub fn mutate_cycle_safe(
        &mut self,
        snake: Option<&VecDeque<Point>>,
        rng: &mut DetRng,
        attempts: usize,
    ) -> bool {
        if let Some(cycle) = &mut self.cycle {
            let added = cycle.mutate_safe(snake, rng, attempts);
            self.telemetry.cycle_mutations = self.telemetry.cycle_mutations.saturating_add(added);
            added > 0
        } else {
            false
        }
    }

    /// Детерминированная оценка перков Roguelite для автопилота (18 перков + 7 синергий).
    pub fn choose_roguelite_perk(
        offered: &[PerkKind; 3],
        snake_len: usize,
        map: &GameMap,
        roguelite: &RogueliteMods,
    ) -> usize {
        let open = map.open_cells_total();
        let mut best_idx = 0usize;
        let mut best_score = i32::MIN;

        for (i, &perk) in offered.iter().enumerate() {
            let mut score = match perk {
                PerkKind::HyperFlow => 42 - if roguelite.speed_mult > 1.4 { 10 } else { 0 },
                PerkKind::Overclock => 36 - if roguelite.speed_mult > 1.35 { 14 } else { 0 },
                PerkKind::GhostCore => {
                    38 + if map.lasers.is_empty() { 0 } else { 14 }
                        + if map.portals.is_empty() { 0 } else { 8 }
                }
                PerkKind::PhaseReflex => 34 + if map.lasers.is_empty() { 0 } else { 16 },
                PerkKind::PrismShield => 32 + (map.lasers.len() as i32) * 10,
                PerkKind::SurgicalBlade => 28 + if snake_len > 20 { 24 } else { 0 },
                PerkKind::CompactCoil => 24 + if snake_len <= 16 { 18 } else { -10 },
                PerkKind::TailBounty => 22 - if open < 280 { 16 } else { 0 },
                PerkKind::Slipstream => 30,
                PerkKind::AdrenalineDrift => 26 - if roguelite.speed_mult > 1.3 { 12 } else { 0 },
                PerkKind::TurboPads => 24,
                PerkKind::RazorEdge => 20 - (map.lasers.len() as i32) * 10,
                PerkKind::MagnetPulse => 30 - if open < 280 { 12 } else { 0 },
                PerkKind::GoldenHarvest => 34,
                PerkKind::PowerSurge => 26 - if open < 290 { 16 } else { 0 },
                PerkKind::LaserGrid => 18 - (map.lasers.len() as i32) * 14,
                PerkKind::BloodContract => {
                    24 - if roguelite.speed_mult > 1.3 { 20 } else { 0 }
                        - (map.lasers.len() as i32) * 12
                }
                PerkKind::ArenaCompression => {
                    let trim_bonus = if snake_len > 22 { 22 } else { 0 };
                    let shrink_pen = map.shrink_rings * 24 + if open < 260 { 26 } else { 0 };
                    14 + trim_bonus - shrink_pen
                }
            };

            if synergy_hint_for_perk(roguelite, perk).is_some() {
                score += 34;
            }
            if score > best_score {
                best_score = score;
                best_idx = i;
            }
        }
        best_idx
    }

    pub fn choose_direction(&mut self, q: &AiQuery<'_>) -> Option<Direction> {
        let t0 = Instant::now();

        let no_events = q.event_lethal.is_none() && q.event_warning.is_none();
        let can_try_hamil = no_events && q.other_snake.is_none() && q.map.supports_hamiltonian();

        if can_try_hamil
            && let Some(cycle) = &mut self.cycle
            && cycle.is_valid_for_map(q.map)
            && !cycle.is_ordered_with(q.snake)
        {
            cycle.try_reverse_for(q.snake);
        }

        let (chosen, used_hamil) = self.choose_direction_inner(q);
        self.telemetry.using_hamiltonian = used_hamil;
        self.telemetry.last_calc_us = t0.elapsed().as_micros() as u64;
        chosen
    }

    pub fn update_debug_heatmap(&mut self, q: &AiQuery<'_>) {
        self.last_heatmap.fill(0);
        let Some(&head) = q.snake.front() else {
            return;
        };
        let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
        let blocked = build_blocked_mask(q, true, q.phase_timer > 0.0, false);
        let mut queue = VecDeque::with_capacity(TOTAL_CELLS);
        self.last_heatmap[head.to_index()] = 1;
        queue.push_back(head);

        while let Some(curr) = queue.pop_front() {
            let d = self.last_heatmap[curr.to_index()];
            for dir in Direction::ALL {
                if curr == head && dir.is_opposite(q.current_dir) {
                    continue;
                }
                let Some((next, _)) = q.map.step(curr, dir, eff_wall) else {
                    continue;
                };
                let ni = next.to_index();
                if self.last_heatmap[ni] == 0 && !blocked[ni] {
                    self.last_heatmap[ni] = d.saturating_add(1);
                    queue.push_back(next);
                }
            }
        }
    }

    fn choose_direction_inner(&self, q: &AiQuery<'_>) -> (Option<Direction>, bool) {
        let primary_target = q.bonus.or(q.food);
        let no_events = q.event_lethal.is_none() && q.event_warning.is_none();

        // Гарантированный гамильтонов режим для Open и 2x2 Obstacles (не сбрасывается при Phase и буст-плитках)
        if no_events
            && q.other_snake.is_none()
            && q.map.supports_hamiltonian()
            && let Some(cycle) = &self.cycle
            && cycle.is_valid_for_map(q.map)
            && cycle.is_ordered_with(q.snake)
            && let Some(dir) = cycle.choose_shortcut(q, primary_target)
        {
            return (Some(dir), true);
        }

        (tactical_choose_direction(q), false)
    }

    pub fn plan_path(&self, q: &AiQuery<'_>, max_steps: usize) -> Vec<Point> {
        let Some(goal) = q.bonus.or(q.food) else {
            return Vec::new();
        };

        let mut sim = q.snake.clone();
        let mut dir = q.current_dir;
        let mut last_portal = q.last_portal_id;
        let mut phase_left = q.phase_timer;
        let mut path = Vec::with_capacity(max_steps);
        let mut seen_dir_mask = [0u8; TOTAL_CELLS];

        for step_idx in 0..max_steps {
            let Some(&head) = sim.front() else {
                break;
            };
            let dir_bit = 1u8 << dir_to_bit(dir);
            let h_idx = head.to_index();
            if (seen_dir_mask[h_idx] & dir_bit) != 0 {
                break;
            }
            seen_dir_mask[h_idx] |= dir_bit;

            let step_query = AiQuery {
                snake: &sim,
                current_dir: dir,
                other_snake: q.other_snake,
                other_dir: q.other_dir,
                other_phase_timer: (q.other_phase_timer - step_idx as f32 * q.tick_duration)
                    .max(0.0),
                map: q.map,
                event_lethal: q.event_lethal,
                event_warning: q.event_warning,
                food: q.food,
                bonus: q.bonus,
                powerup: q.powerup,
                wall_mode: q.wall_mode,
                phase_timer: phase_left,
                tick_duration: q.tick_duration,
                elapsed: q.elapsed + step_idx as f32 * q.tick_duration,
                last_portal_id: last_portal,
            };
            let (Some(next_dir), used_hamil) = self.choose_direction_inner(&step_query) else {
                break;
            };
            let eff_wall = if used_hamil {
                WallMode::Solid
            } else {
                effective_wall_mode(q.wall_mode, phase_left)
            };
            let Some((next, used_portal)) = q.map.step(head, next_dir, eff_wall) else {
                break;
            };

            path.push(next);
            dir = next_dir;
            last_portal = used_portal;
            phase_left = (phase_left - q.tick_duration).max(0.0);

            if next == goal || q.powerup == Some(next) {
                break;
            }

            let grows = q.food == Some(next) || q.bonus == Some(next);
            sim.push_front(next);
            if !grows {
                sim.pop_back();
            }
        }

        path
    }
}

const fn dir_to_bit(dir: Direction) -> u8 {
    match dir {
        Direction::Up => 0,
        Direction::Down => 1,
        Direction::Left => 2,
        Direction::Right => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::tactical::collides_with_self;
    use crate::map::{player_spawn_head, rival_spawn_head};
    use crate::types::{GameMode, MapMode, is_cardinal_adjacent};

    fn verify_cycle_integrity(cycle: &HamiltonianCycle, map: &GameMap) {
        let n = cycle.order.len();
        assert_eq!(n, map.open_cells_total());
        let mut seen = [false; TOTAL_CELLS];
        for i in 0..n {
            let a = cycle.order[i];
            let b = cycle.order[(i + 1) % n];
            assert!(a.in_bounds());
            assert!(!map.is_obstacle(a), "cycle visits obstacle {a:?}");
            assert!(!seen[a.to_index()], "duplicate vertex in cycle");
            seen[a.to_index()] = true;
            assert_eq!(cycle.index[a.to_index()], i);
            assert!(
                is_cardinal_adjacent(a, b),
                "non-adjacent cycle edge: {a:?} -> {b:?}"
            );
        }
    }

    fn spawn_free_food(
        map: &GameMap,
        b1: &VecDeque<Point>,
        b2: Option<&VecDeque<Point>>,
        rng: &mut DetRng,
    ) -> Option<Point> {
        let mut free = Vec::new();
        for i in 0..TOTAL_CELLS {
            let p = Point::from_index(i);
            if !map.is_obstacle(p)
                && !map.is_portal(p)
                && !map.is_laser_cell(p)
                && !b1.contains(&p)
                && b2.is_none_or(|o| !o.contains(&p))
            {
                free.push(p);
            }
        }
        if free.is_empty() {
            None
        } else {
            Some(free[rng.usize(0..free.len())])
        }
    }

    #[test]
    fn adaptive_ai_completes_open_grid_100_percent_with_phase() {
        for (seed, wall_mode) in [
            (42u64, WallMode::Solid),
            (999u64, WallMode::Portal),
            (2026u64, WallMode::Portal),
        ] {
            let mut rng = DetRng::from_seed(seed);
            let map = GameMap::generate(MapMode::Open, wall_mode, GameMode::Solo, false, &mut rng);
            let head = player_spawn_head(GameMode::Solo, MapMode::Open);
            let mut body = VecDeque::from([
                head,
                Point::new(head.x - 1, head.y),
                Point::new(head.x - 2, head.y),
                Point::new(head.x - 3, head.y),
            ]);
            let mut dir = Direction::Right;
            let mut ap = Autopilot::new(&map, &mut rng, Some(&body));
            verify_cycle_integrity(ap.cycle.as_ref().expect("cycle"), &map);

            let mut food = spawn_free_food(&map, &body, None, &mut rng);
            let mut steps = 0usize;
            let mut phase_timer = 0.0f32;

            while body.len() < TOTAL_CELLS && steps < 65_000 {
                if steps % 500 == 250 {
                    phase_timer = 4.0;
                }
                let q = AiQuery {
                    snake: &body,
                    current_dir: dir,
                    other_snake: None,
                    other_dir: None,
                    other_phase_timer: 0.0,
                    map: &map,
                    event_lethal: None,
                    event_warning: None,
                    food,
                    bonus: None,
                    powerup: None,
                    wall_mode,
                    phase_timer,
                    tick_duration: 0.08,
                    elapsed: steps as f32 * 0.08,
                    last_portal_id: None,
                };
                let next_dir = ap.choose_direction(&q).expect("safe move on Open Grid");
                assert!(!next_dir.is_opposite(dir));
                dir = next_dir;

                let eff_wall = if phase_timer > 0.0 {
                    WallMode::Portal
                } else {
                    wall_mode
                };
                let (next_head, _) = map.step(body[0], dir, eff_wall).expect("valid step");
                let ate = food == Some(next_head);
                assert!(
                    !collides_with_self(&body, next_head, ate),
                    "self collision at len {}",
                    body.len()
                );

                body.push_front(next_head);
                if ate {
                    ap.mutate_cycle_safe(Some(&body), &mut rng, 4);
                    food = spawn_free_food(&map, &body, None, &mut rng);
                } else {
                    body.pop_back();
                }
                phase_timer = (phase_timer - 0.08).max(0.0);
                steps += 1;
            }

            assert_eq!(
                body.len(),
                TOTAL_CELLS,
                "Failed to fill 100% of Open Grid for seed {seed}"
            );
        }
    }

    #[test]
    fn adaptive_ai_completes_procedural_2x2_obstacles_100_percent() {
        for (seed, wall_mode) in [
            (101u64, WallMode::Solid),
            (777u64, WallMode::Portal),
            (4096u64, WallMode::Solid),
            (9001u64, WallMode::Portal),
        ] {
            let mut rng = DetRng::from_seed(seed);
            let map = GameMap::generate(
                MapMode::Obstacles,
                wall_mode,
                GameMode::Solo,
                false,
                &mut rng,
            );
            assert!(map.supports_hamiltonian());
            let target_len = map.open_cells_total();
            assert!(target_len < TOTAL_CELLS, "obstacles must be placed");

            let head = player_spawn_head(GameMode::Solo, MapMode::Obstacles);
            let mut body = VecDeque::from([
                head,
                Point::new(head.x - 1, head.y),
                Point::new(head.x - 2, head.y),
                Point::new(head.x - 3, head.y),
            ]);
            let mut dir = Direction::Right;
            let mut ap = Autopilot::new(&map, &mut rng, Some(&body));
            verify_cycle_integrity(ap.cycle.as_ref().expect("2x2 obstacle cycle"), &map);

            let mut food = spawn_free_food(&map, &body, None, &mut rng);
            let mut steps = 0usize;

            while body.len() < target_len && steps < 70_000 {
                let q = AiQuery {
                    snake: &body,
                    current_dir: dir,
                    other_snake: None,
                    other_dir: None,
                    other_phase_timer: 0.0,
                    map: &map,
                    event_lethal: None,
                    event_warning: None,
                    food,
                    bonus: None,
                    powerup: None,
                    wall_mode,
                    phase_timer: 0.0,
                    tick_duration: 0.08,
                    elapsed: steps as f32 * 0.08,
                    last_portal_id: None,
                };
                let next_dir = ap
                    .choose_direction(&q)
                    .expect("AI must always find safe move on 2x2 obstacles");
                assert!(!next_dir.is_opposite(dir));
                dir = next_dir;

                let (next_head, _) = map.step(body[0], dir, wall_mode).expect("valid step");
                assert!(!map.is_obstacle(next_head), "hit obstacle");
                let ate = food == Some(next_head);
                assert!(!collides_with_self(&body, next_head, ate));

                body.push_front(next_head);
                if ate {
                    ap.mutate_cycle_safe(Some(&body), &mut rng, 4);
                    food = spawn_free_food(&map, &body, None, &mut rng);
                } else {
                    body.pop_back();
                }
                steps += 1;
            }

            assert_eq!(
                body.len(),
                target_len,
                "Failed to fill 100% of 2x2 Obstacles for seed {seed}"
            );
        }
    }

    #[test]
    fn adaptive_ai_survives_warp_arena_with_lasers_and_portals() {
        let mut rng = DetRng::from_seed(7777);
        let wall_mode = WallMode::Solid;
        let mut map = GameMap::generate(
            MapMode::WarpArena,
            wall_mode,
            GameMode::Solo,
            true,
            &mut rng,
        );
        let head = player_spawn_head(GameMode::Solo, MapMode::WarpArena);
        let mut body = VecDeque::from([
            head,
            Point::new(head.x - 1, head.y),
            Point::new(head.x - 2, head.y),
            Point::new(head.x - 3, head.y),
        ]);
        let mut dir = Direction::Right;
        let mut ap = Autopilot::new(&map, &mut rng, Some(&body));

        let mut food = spawn_free_food(&map, &body, None, &mut rng).expect("food");
        let dt = 0.10f32;
        let mut last_portal = None;
        let mut apples_eaten = 0u32;

        for step in 0..320 {
            let elapsed = step as f32 * dt;
            map.update_lasers(elapsed);
            // Вариант Б для лазеров: отсекаем хвост, если лазер включился по корпусу, но голова обязана выжить
            if let Some(hit_idx) = body
                .iter()
                .enumerate()
                .skip(1)
                .find_map(|(i, &s)| map.is_active_laser(s).then_some(i))
            {
                body.truncate(hit_idx.max(2));
            }
            assert!(
                !map.is_active_laser(body[0]),
                "head hit active laser at step {step}"
            );

            let q = AiQuery {
                snake: &body,
                current_dir: dir,
                other_snake: None,
                other_dir: None,
                other_phase_timer: 0.0,
                map: &map,
                event_lethal: None,
                event_warning: None,
                food: Some(food),
                bonus: None,
                powerup: None,
                wall_mode,
                phase_timer: 0.0,
                tick_duration: dt,
                elapsed,
                last_portal_id: last_portal,
            };
            let next_dir = ap.choose_direction(&q).expect("tactical move on WarpArena");
            dir = next_dir;
            let (next_head, used_portal) = map.step(body[0], dir, wall_mode).expect("valid step");
            assert!(!map.is_solid(next_head), "hit solid at step {step}");
            let ate = next_head == food;
            assert!(!collides_with_self(&body, next_head, ate));
            last_portal = used_portal;
            body.push_front(next_head);
            if !ate {
                body.pop_back();
            } else {
                apples_eaten += 1;
                food = spawn_free_food(&map, &body, None, &mut rng).expect("next food");
            }
        }

        assert!(
            apples_eaten >= 10,
            "AI should actively eat apples on WarpArena+Lasers, got {apples_eaten}"
        );
    }

    #[test]
    fn ai_vs_ai_both_actively_eat_and_compete() {
        let mut rng = DetRng::from_seed(2026_12);
        let wall_mode = WallMode::Portal;
        let map = GameMap::generate(
            MapMode::WarpArena,
            wall_mode,
            GameMode::AiSpectator,
            false,
            &mut rng,
        );

        let h1 = player_spawn_head(GameMode::AiSpectator, MapMode::WarpArena);
        let mut s1 = VecDeque::from([
            h1,
            Point::new(h1.x - 1, h1.y),
            Point::new(h1.x - 2, h1.y),
            Point::new(h1.x - 3, h1.y),
        ]);
        let mut d1 = Direction::Right;
        let mut lp1 = None;

        let h2 = rival_spawn_head();
        let mut s2 = VecDeque::from([
            h2,
            Point::new(h2.x + 1, h2.y),
            Point::new(h2.x + 2, h2.y),
            Point::new(h2.x + 3, h2.y),
        ]);
        let mut d2 = Direction::Left;
        let mut lp2 = None;

        let mut ai1 = Autopilot::new(&map, &mut rng, Some(&s1));
        let mut ai2 = Autopilot::new(&map, &mut rng, Some(&s2));

        let mut food = spawn_free_food(&map, &s1, Some(&s2), &mut rng).expect("food");
        let mut apples_1 = 0u32;
        let mut apples_2 = 0u32;

        for step in 0..350 {
            let elapsed = step as f32 * 0.1;

            // Ход AI-1
            let q1 = AiQuery {
                snake: &s1,
                current_dir: d1,
                other_snake: Some(&s2),
                other_dir: Some(d2),
                other_phase_timer: 0.0,
                map: &map,
                event_lethal: None,
                event_warning: None,
                food: Some(food),
                bonus: None,
                powerup: None,
                wall_mode,
                phase_timer: 0.0,
                tick_duration: 0.1,
                elapsed,
                last_portal_id: lp1,
            };
            let Some(nd1) = ai1.choose_direction(&q1) else {
                break;
            };
            d1 = nd1;
            let Some((nh1, p1)) = map.step(s1[0], d1, wall_mode) else {
                break;
            };
            if map.is_solid(nh1) || s2.contains(&nh1) || collides_with_self(&s1, nh1, nh1 == food) {
                break;
            }
            lp1 = p1;
            let ate1 = nh1 == food;
            s1.push_front(nh1);
            if ate1 {
                apples_1 += 1;
                if let Some(nf) = spawn_free_food(&map, &s1, Some(&s2), &mut rng) {
                    food = nf;
                } else {
                    break;
                }
            } else {
                s1.pop_back();
            }

            // Ход AI-2 (точная копия сильного адаптивного ИИ)
            let q2 = AiQuery {
                snake: &s2,
                current_dir: d2,
                other_snake: Some(&s1),
                other_dir: Some(d1),
                other_phase_timer: 0.0,
                map: &map,
                event_lethal: None,
                event_warning: None,
                food: Some(food),
                bonus: None,
                powerup: None,
                wall_mode,
                phase_timer: 0.0,
                tick_duration: 0.1,
                elapsed,
                last_portal_id: lp2,
            };
            let Some(nd2) = ai2.choose_direction(&q2) else {
                break;
            };
            d2 = nd2;
            let Some((nh2, p2)) = map.step(s2[0], d2, wall_mode) else {
                break;
            };
            if map.is_solid(nh2) || s1.contains(&nh2) || collides_with_self(&s2, nh2, nh2 == food) {
                break;
            }
            lp2 = p2;
            let ate2 = nh2 == food;
            s2.push_front(nh2);
            if ate2 {
                apples_2 += 1;
                if let Some(nf) = spawn_free_food(&map, &s1, Some(&s2), &mut rng) {
                    food = nf;
                } else {
                    break;
                }
            } else {
                s2.pop_back();
            }
        }

        assert!(
            apples_1 + apples_2 >= 10 && apples_1 >= 2 && apples_2 >= 2,
            "Both AIs must actively eat apples (AI1={apples_1}, AI2={apples_2})"
        );
    }
}
