use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

use crate::map::GameMap;
use crate::rng::DetRng;
use crate::roguelite::synergy_hint_for_perk;
use crate::types::{
    AiStrategy, Direction, GRID_HEIGHT, GRID_WIDTH, PerkKind, Point, RogueliteMods, TOTAL_CELLS,
    WallMode, is_cardinal_adjacent, manhattan_dist,
};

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
    pub strategy: AiStrategy,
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

pub struct Autopilot {
    pub cycle_order: [Point; TOTAL_CELLS],
    pub cycle_index: [usize; TOTAL_CELLS],
    pub last_heatmap: [u16; TOTAL_CELLS],
    pub telemetry: AiTelemetry,
}

impl Autopilot {
    pub fn new(rng: &mut DetRng) -> Self {
        let (cycle_order, cycle_index) = build_hamiltonian_cycle();
        let mut ap = Self {
            cycle_order,
            cycle_index,
            last_heatmap: [0; TOTAL_CELLS],
            telemetry: AiTelemetry::default(),
        };
        ap.mutate_cycle_safe(None, rng, 18);
        ap
    }

    /// Детерминированная оценка перков для автопилота в Roguelite (с учётом синергий и рисков).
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
                PerkKind::ComboExtender => 38 - if roguelite.speed_mult > 1.4 { 12 } else { 0 },
                PerkKind::OverclockScore => 34 - if roguelite.speed_mult > 1.3 { 16 } else { 0 },
                PerkKind::PhaseMaster => {
                    32 + if map.has_features() { 14 } else { 0 }
                        + if map.lasers.is_empty() { 0 } else { 10 }
                }
                PerkKind::PowerSurge => 24 - if open < 300 { 18 } else { 0 },
                PerkKind::LaserGrid => 18 - (map.lasers.len() as i32) * 14,
                PerkKind::ArenaCompression => {
                    let trim_bonus = if snake_len > 22 { 22 } else { 0 };
                    let shrink_pen = map.shrink_rings * 24 + if open < 260 { 25 } else { 0 };
                    14 + trim_bonus - shrink_pen
                }
            };
            if synergy_hint_for_perk(roguelite, perk).is_some() {
                score += 28;
            }
            if score > best_score {
                best_score = score;
                best_idx = i;
            }
        }
        best_idx
    }

    pub fn mutate_cycle_safe(
        &mut self,
        snake: Option<&VecDeque<Point>>,
        rng: &mut DetRng,
        attempts: usize,
    ) -> bool {
        let mut mutated = false;
        for _ in 0..attempts {
            let a = rng.usize(0..TOTAL_CELLS);
            let a_next = (a + 1) % TOTAL_CELLS;
            let u = self.cycle_order[a];
            let u_next = self.cycle_order[a_next];

            for dir in Direction::ALL {
                let (dx, dy) = dir.delta();
                let v = Point::new(u.x + dx, u.y + dy);
                if !v.in_bounds() {
                    continue;
                }
                let b = self.cycle_index[v.to_index()];
                if b == a || b == a_next || (b + 1) % TOTAL_CELLS == a {
                    continue;
                }
                let b_next = (b + 1) % TOTAL_CELLS;
                let v_next = self.cycle_order[b_next];
                if !is_cardinal_adjacent(u_next, v_next) {
                    continue;
                }

                let mut cand_order = self.cycle_order;
                reverse_cyclic_arc(&mut cand_order, a_next, b);
                let mut cand_index = [0usize; TOTAL_CELLS];
                for (i, &p) in cand_order.iter().enumerate() {
                    cand_index[p.to_index()] = i;
                }

                let ok = match snake {
                    Some(body) => is_cycle_ordered_with(&cand_index, body),
                    None => true,
                };
                if ok {
                    self.cycle_order = cand_order;
                    self.cycle_index = cand_index;
                    self.telemetry.cycle_mutations =
                        self.telemetry.cycle_mutations.saturating_add(1);
                    mutated = true;
                    break;
                }
            }
        }
        mutated
    }

    pub fn choose_direction(&mut self, q: &AiQuery<'_>) -> Option<Direction> {
        let t0 = macroquad::miniquad::date::now();
        let chosen = self.choose_direction_inner(q);
        let elapsed_us = ((macroquad::miniquad::date::now() - t0).max(0.0) * 1_000_000.0) as u64;
        self.telemetry.last_calc_us = elapsed_us;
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

    fn choose_direction_inner(&self, q: &AiQuery<'_>) -> Option<Direction> {
        let primary_target = q.bonus.or(q.food);
        let no_events = q.event_lethal.is_none() && q.event_warning.is_none();

        match q.strategy {
            AiStrategy::Hamiltonian => {
                if let Some(target) = primary_target
                    && no_events
                    && q.other_snake.is_none()
                    && !q.map.has_features()
                    && q.phase_timer <= 0.0
                    && is_cycle_ordered_with(&self.cycle_index, q.snake)
                    && let Some(dir) = self.hamiltonian_shortcut(q, target)
                {
                    return Some(dir);
                }
                self.tactical_search(q, false)
            }
            AiStrategy::AStarTailSafe => self.tactical_search(q, false),
            AiStrategy::Voronoi => self.tactical_search(q, true),
        }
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

        for _ in 0..max_steps {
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
                other_phase_timer: (q.other_phase_timer - path.len() as f32 * q.tick_duration)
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
                strategy: q.strategy,
                last_portal_id: last_portal,
            };
            let Some(next_dir) = self.choose_direction_inner(&step_query) else {
                break;
            };
            let eff_wall = effective_wall_mode(q.wall_mode, phase_left);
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

    fn hamiltonian_shortcut(&self, q: &AiQuery<'_>, target: Point) -> Option<Direction> {
        let head = *q.snake.front()?;
        let tail = *q.snake.back()?;

        let head_idx = self.cycle_index[head.to_index()];
        let tail_idx = self.cycle_index[tail.to_index()];
        let free_arc = cyclic_dist(head_idx, tail_idx);
        let target_dist = cyclic_dist(head_idx, self.cycle_index[target.to_index()]);
        let empty_cells = TOTAL_CELLS.saturating_sub(q.snake.len());

        let mut best_dir: Option<Direction> = None;
        let mut best_score: (u8, usize) = (0, 0);

        for dir in Direction::ALL {
            if dir.is_opposite(q.current_dir) {
                continue;
            }
            let Some((next, _)) = q.map.step(head, dir, q.wall_mode) else {
                continue;
            };
            let will_eat = q.food == Some(next) || q.bonus == Some(next);
            if collides_with_self(q.snake, next, will_eat) {
                continue;
            }

            if will_eat && q.snake.len() + 1 == TOTAL_CELLS {
                return Some(dir);
            }

            let d = cyclic_dist(head_idx, self.cycle_index[next.to_index()]);
            if d == 0 {
                continue;
            }

            let safe = if d == 1 {
                !will_eat || free_arc >= 2
            } else {
                let mut max_allowed = if will_eat {
                    free_arc.saturating_sub(2)
                } else {
                    free_arc.saturating_sub(1)
                };
                if q.snake.len() > TOTAL_CELLS * 2 / 3 && next != target {
                    max_allowed = max_allowed.min((empty_cells / 2).max(1));
                }
                d <= max_allowed
            };

            if !safe {
                continue;
            }

            let score = if d <= target_dist {
                (2u8, d)
            } else {
                (1u8, TOTAL_CELLS - d)
            };

            if score > best_score {
                best_score = score;
                best_dir = Some(dir);
            }
        }

        best_dir
    }

    fn tactical_search(&self, q: &AiQuery<'_>, voronoi_mode: bool) -> Option<Direction> {
        let head = *q.snake.front()?;
        let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
        let can_phase_walls = q.phase_timer > (q.tick_duration * 8.0).max(1.1);

        let mut targets: Vec<Point> = Vec::with_capacity(3);
        if let Some(b) = q.bonus {
            targets.push(b);
        }
        if let Some(p) = q.powerup {
            let d_pow = portal_aware_dist(head, p, q.map, eff_wall);
            let d_food = q
                .food
                .map(|f| portal_aware_dist(head, f, q.map, eff_wall))
                .unwrap_or(99);
            if d_pow <= 6 || d_pow + 2 < d_food {
                targets.push(p);
            }
        }
        if let Some(f) = q.food {
            targets.push(f);
        }
        if let Some(p) = q.powerup
            && !targets.contains(&p)
        {
            targets.push(p);
        }

        if voronoi_mode
            && q.other_snake.is_some()
            && let Some(dir) = self.voronoi_move(q, targets.first().copied())
        {
            return Some(dir);
        }

        for target in &targets {
            if let Some(path) = astar_path_map(head, *target, q, true, can_phase_walls, true)
                && let Some(&first_step) = path.first()
                && let Some(dir) =
                    direction_to_map(head, first_step, q.current_dir, q.map, eff_wall)
            {
                let portal_pingpong = q.last_portal_id.is_some()
                    && q.map
                        .step(head, dir, eff_wall)
                        .is_some_and(|(_, pid)| pid == q.last_portal_id);
                if !portal_pingpong && !is_risky_head_on(first_step, q) && is_path_safe(&path, q) {
                    return Some(dir);
                }
            }
        }

        let fallback_target = targets.first().copied().unwrap_or(head);
        let mut best_dir: Option<Direction> = None;
        let mut best_rank: (u8, u8, u8, u8, u8, i32, i32) = (0, 0, 0, 0, 0, i32::MIN, i32::MIN);

        for dir in Direction::ALL {
            if dir.is_opposite(q.current_dir) {
                continue;
            }
            let Some((next, used_portal)) = q.map.step(head, dir, eff_wall) else {
                continue;
            };
            let will_eat = q.food == Some(next) || q.bonus == Some(next);
            if is_fatal_move(next, will_eat, q) {
                continue;
            }

            let mut sim = q.snake.clone();
            sim.push_front(next);
            if !will_eat {
                sim.pop_back();
            }

            let sim_query = AiQuery {
                snake: &sim,
                current_dir: dir,
                other_snake: q.other_snake,
                other_dir: q.other_dir,
                other_phase_timer: (q.other_phase_timer - q.tick_duration).max(0.0),
                map: q.map,
                event_lethal: q.event_lethal,
                event_warning: q.event_warning,
                food: q.food,
                bonus: q.bonus,
                powerup: q.powerup,
                wall_mode: q.wall_mode,
                phase_timer: (q.phase_timer - q.tick_duration).max(0.0),
                tick_duration: q.tick_duration,
                strategy: q.strategy,
                last_portal_id: used_portal,
            };

            let avoid_head_on = u8::from(!is_risky_head_on(next, q));
            let avoid_hazard = u8::from(!is_any_warning_or_solid(next, q));
            let avoid_pingpong =
                u8::from(!(used_portal.is_some() && used_portal == q.last_portal_id));
            let tail_ok = u8::from(can_reach_tail_map(&sim_query));
            let space = flood_fill_map(&sim_query) as i32;
            let voronoi_bonus = if voronoi_mode {
                voronoi_advantage(&sim_query)
            } else {
                0
            };
            let boost_bonus = boost_tile_bonus(next, dir, q, space, sim.len() as i32);
            let dist_bias = -portal_aware_dist(next, fallback_target, q.map, eff_wall);

            let rank = (
                avoid_head_on,
                avoid_hazard,
                avoid_pingpong,
                tail_ok,
                u8::from(space >= sim.len() as i32),
                space + voronoi_bonus * 2 + boost_bonus,
                dist_bias,
            );
            if best_dir.is_none() || rank > best_rank {
                best_rank = rank;
                best_dir = Some(dir);
            }
        }

        best_dir
    }

    fn voronoi_move(&self, q: &AiQuery<'_>, target: Option<Point>) -> Option<Direction> {
        let head = *q.snake.front()?;
        let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
        let mut best_dir: Option<Direction> = None;
        let mut best_score = i32::MIN;

        for dir in Direction::ALL {
            if dir.is_opposite(q.current_dir) {
                continue;
            }
            let Some((next, used_portal)) = q.map.step(head, dir, eff_wall) else {
                continue;
            };
            let will_eat = q.food == Some(next) || q.bonus == Some(next);
            if is_fatal_move(next, will_eat, q) || is_risky_head_on(next, q) {
                continue;
            }

            let mut sim = q.snake.clone();
            sim.push_front(next);
            if !will_eat {
                sim.pop_back();
            }

            let sim_q = AiQuery {
                snake: &sim,
                current_dir: dir,
                other_snake: q.other_snake,
                other_dir: q.other_dir,
                other_phase_timer: (q.other_phase_timer - q.tick_duration).max(0.0),
                map: q.map,
                event_lethal: q.event_lethal,
                event_warning: q.event_warning,
                food: q.food,
                bonus: q.bonus,
                powerup: q.powerup,
                wall_mode: q.wall_mode,
                phase_timer: (q.phase_timer - q.tick_duration).max(0.0),
                tick_duration: q.tick_duration,
                strategy: q.strategy,
                last_portal_id: used_portal,
            };

            let space = flood_fill_map(&sim_q) as i32;
            let tail_ok = can_reach_tail_map(&sim_q);
            if !tail_ok && space < sim.len() as i32 + 6 {
                continue;
            }

            let territory = voronoi_advantage(&sim_q);
            let target_score = target.map_or(0, |t| {
                if next == t {
                    90
                } else {
                    -portal_aware_dist(next, t, q.map, eff_wall) * 5
                }
            });
            let hazard_pen = if is_any_warning_or_solid(next, q) {
                -85
            } else {
                0
            };
            let pingpong_pen = if used_portal.is_some() && used_portal == q.last_portal_id {
                -60
            } else {
                0
            };
            let boost_bonus = boost_tile_bonus(next, dir, q, space, sim.len() as i32) * 3;

            let score = territory * 3
                + target_score
                + if tail_ok { 25 } else { -20 }
                + hazard_pen
                + pingpong_pen
                + boost_bonus;
            if score > best_score {
                best_score = score;
                best_dir = Some(dir);
            }
        }

        best_dir
    }
}

fn boost_tile_bonus(next: Point, dir: Direction, q: &AiQuery<'_>, space: i32, len: i32) -> i32 {
    if let Some(tile) = q.map.boost_tile_at(next)
        && tile.dir == dir
        && space >= len + 12
    {
        return 4;
    }
    0
}

fn is_event_lethal(p: Point, q: &AiQuery<'_>) -> bool {
    p.in_bounds() && q.event_lethal.is_some_and(|m| m[p.to_index()])
}

fn is_any_warning_or_solid(p: Point, q: &AiQuery<'_>) -> bool {
    q.map.is_solid(p)
        || q.map.is_warning_laser(p)
        || is_event_lethal(p, q)
        || (p.in_bounds() && q.event_warning.is_some_and(|m| m[p.to_index()]))
}

const fn dir_to_bit(dir: Direction) -> u8 {
    match dir {
        Direction::Up => 0,
        Direction::Down => 1,
        Direction::Left => 2,
        Direction::Right => 3,
    }
}

fn effective_wall_mode(wall_mode: WallMode, phase_timer: f32) -> WallMode {
    if phase_timer > 0.0 {
        WallMode::Portal
    } else {
        wall_mode
    }
}

fn is_fatal_move(next: Point, will_eat: bool, q: &AiQuery<'_>) -> bool {
    let phasing = q.phase_timer > 0.0;
    if !phasing && (q.map.is_solid(next) || is_event_lethal(next, q)) {
        return true;
    }
    if !phasing && collides_with_self(q.snake, next, will_eat) {
        return true;
    }
    if !phasing
        && q.other_phase_timer <= 0.0
        && let Some(other) = q.other_snake
        && other.contains(&next)
    {
        let winning_head_on = other.front() == Some(&next) && q.snake.len() > other.len();
        if !winning_head_on {
            return true;
        }
    }
    false
}

fn is_risky_head_on(next: Point, q: &AiQuery<'_>) -> bool {
    if q.phase_timer > 0.0 || q.other_phase_timer > 0.0 {
        return false;
    }
    let Some(other) = q.other_snake else {
        return false;
    };
    let Some(&other_head) = other.front() else {
        return false;
    };
    if q.snake.len() > other.len() {
        return false;
    }
    Direction::ALL.into_iter().any(|d| {
        if q.other_dir.is_some_and(|od| d.is_opposite(od)) {
            return false;
        }
        q.map.step(other_head, d, q.wall_mode).map(|(p, _)| p) == Some(next)
    })
}

fn is_path_safe(path: &[Point], q: &AiQuery<'_>) -> bool {
    let mut sim = q.snake.clone();
    let mut dir = q.current_dir;
    let mut phase_left = q.phase_timer;

    for &p in path {
        if let Some(&prev) = sim.front()
            && let Some(d) = direction_to_map(
                prev,
                p,
                dir,
                q.map,
                effective_wall_mode(q.wall_mode, phase_left),
            )
        {
            dir = d;
        }
        let grows = q.food == Some(p) || q.bonus == Some(p);
        sim.push_front(p);
        if !grows {
            sim.pop_back();
        }
        phase_left = (phase_left - q.tick_duration).max(0.0);
    }

    if phase_left <= q.tick_duration * 2.0
        && sim
            .iter()
            .any(|&seg| q.map.is_solid(seg) || is_event_lethal(seg, q))
    {
        return false;
    }

    if sim.len() >= q.map.open_cells_total() {
        return true;
    }

    let sim_query = AiQuery {
        snake: &sim,
        current_dir: dir,
        other_snake: q.other_snake,
        other_dir: q.other_dir,
        other_phase_timer: (q.other_phase_timer - path.len() as f32 * q.tick_duration).max(0.0),
        map: q.map,
        event_lethal: q.event_lethal,
        event_warning: q.event_warning,
        food: q.food,
        bonus: q.bonus,
        powerup: q.powerup,
        wall_mode: q.wall_mode,
        phase_timer: phase_left,
        tick_duration: q.tick_duration,
        strategy: q.strategy,
        last_portal_id: None,
    };

    if can_reach_tail_map(&sim_query) {
        return true;
    }

    let space = flood_fill_map(&sim_query);
    space >= (sim.len() + 8).min(q.map.open_cells_total() / 2)
}

fn build_blocked_mask(
    q: &AiQuery<'_>,
    tail_passable: bool,
    allow_phase_walls: bool,
    avoid_warning_hazards: bool,
) -> [bool; TOTAL_CELLS] {
    let mut blocked = [false; TOTAL_CELLS];

    if !allow_phase_walls {
        for (i, slot) in blocked.iter_mut().enumerate() {
            let ev_lethal = q.event_lethal.is_some_and(|m| m[i]);
            let ev_warn = avoid_warning_hazards && q.event_warning.is_some_and(|m| m[i]);
            if q.map.obstacles[i]
                || q.map.active_lasers[i]
                || ev_lethal
                || ev_warn
                || (avoid_warning_hazards && q.map.warning_lasers[i])
            {
                *slot = true;
            }
        }
    }

    let limit = if tail_passable {
        q.snake.len().saturating_sub(1)
    } else {
        q.snake.len()
    };
    for seg in q.snake.iter().take(limit) {
        blocked[seg.to_index()] = true;
    }

    if q.phase_timer <= 0.0
        && q.other_phase_timer <= 0.0
        && let Some(other) = q.other_snake
    {
        for seg in other {
            blocked[seg.to_index()] = true;
        }
    }

    blocked
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct AStarNode {
    f: i32,
    g: i32,
    pos: Point,
}

impl Ord for AStarNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.cmp(&self.f).then_with(|| other.g.cmp(&self.g))
    }
}

impl PartialOrd for AStarNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn astar_path_map(
    start: Point,
    goal: Point,
    q: &AiQuery<'_>,
    tail_passable: bool,
    allow_phase_walls: bool,
    avoid_warning_hazards: bool,
) -> Option<Vec<Point>> {
    let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    let mut blocked =
        build_blocked_mask(q, tail_passable, allow_phase_walls, avoid_warning_hazards);
    blocked[goal.to_index()] = false;

    let mut g_score = [i32::MAX; TOTAL_CELLS];
    let mut parent: [Option<Point>; TOTAL_CELLS] = [None; TOTAL_CELLS];
    let mut heap = BinaryHeap::with_capacity(TOTAL_CELLS);

    g_score[start.to_index()] = 0;
    heap.push(AStarNode {
        f: portal_aware_dist(start, goal, q.map, eff_wall),
        g: 0,
        pos: start,
    });

    while let Some(AStarNode { g, pos: curr, .. }) = heap.pop() {
        if g > g_score[curr.to_index()] {
            continue;
        }
        if curr == goal {
            let mut path = Vec::new();
            let mut node = goal;
            while node != start {
                path.push(node);
                node = parent[node.to_index()]?;
            }
            path.reverse();
            return Some(path);
        }

        for dir in Direction::ALL {
            if curr == start && dir.is_opposite(q.current_dir) {
                continue;
            }
            let Some((next, used_portal)) = q.map.step(curr, dir, eff_wall) else {
                continue;
            };
            let ni = next.to_index();
            if blocked[ni] {
                continue;
            }
            let step_cost =
                if curr == start && used_portal.is_some() && used_portal == q.last_portal_id {
                    4
                } else {
                    1
                };
            let ng = g + step_cost;
            if ng < g_score[ni] {
                g_score[ni] = ng;
                parent[ni] = Some(curr);
                let h = portal_aware_dist(next, goal, q.map, eff_wall);
                heap.push(AStarNode {
                    f: ng + h,
                    g: ng,
                    pos: next,
                });
            }
        }
    }

    None
}

fn portal_aware_dist(a: Point, b: Point, map: &GameMap, wall_mode: WallMode) -> i32 {
    let mut best = manhattan_dist(a, b, wall_mode);
    for pair in &map.portals {
        let d1 = manhattan_dist(a, pair.a, wall_mode) + manhattan_dist(pair.b, b, wall_mode);
        let d2 = manhattan_dist(a, pair.b, wall_mode) + manhattan_dist(pair.a, b, wall_mode);
        best = best.min(d1).min(d2);
    }
    if map.portals.len() == 2 {
        let p0 = map.portals[0];
        let p1 = map.portals[1];
        for (e0, x0) in [(p0.a, p0.b), (p0.b, p0.a)] {
            for (e1, x1) in [(p1.a, p1.b), (p1.b, p1.a)] {
                let d01 = manhattan_dist(a, e0, wall_mode)
                    + manhattan_dist(x0, e1, wall_mode)
                    + manhattan_dist(x1, b, wall_mode);
                let d10 = manhattan_dist(a, e1, wall_mode)
                    + manhattan_dist(x1, e0, wall_mode)
                    + manhattan_dist(x0, b, wall_mode);
                best = best.min(d01).min(d10);
            }
        }
    }
    best
}

fn can_reach_tail_map(q: &AiQuery<'_>) -> bool {
    let Some(&head) = q.snake.front() else {
        return false;
    };
    let Some(&tail) = q.snake.back() else {
        return false;
    };
    astar_path_map(head, tail, q, true, false, false).is_some()
}

fn flood_fill_map(q: &AiQuery<'_>) -> usize {
    let Some(&head) = q.snake.front() else {
        return 0;
    };
    let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    let blocked = build_blocked_mask(q, true, false, false);
    let mut visited = [false; TOTAL_CELLS];
    let mut queue = VecDeque::with_capacity(TOTAL_CELLS);

    visited[head.to_index()] = true;
    queue.push_back(head);

    let mut count = 0usize;
    while let Some(curr) = queue.pop_front() {
        count += 1;
        for dir in Direction::ALL {
            if curr == head && dir.is_opposite(q.current_dir) {
                continue;
            }
            let Some((next, _)) = q.map.step(curr, dir, eff_wall) else {
                continue;
            };
            let ni = next.to_index();
            if !visited[ni] && !blocked[ni] {
                visited[ni] = true;
                queue.push_back(next);
            }
        }
    }
    count
}

fn voronoi_advantage(q: &AiQuery<'_>) -> i32 {
    let Some(&my_head) = q.snake.front() else {
        return 0;
    };
    let Some(other) = q.other_snake else {
        return 0;
    };
    let Some(&other_head) = other.front() else {
        return 0;
    };

    let my_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    let other_wall = effective_wall_mode(q.wall_mode, q.other_phase_timer);

    let my_blocked = build_blocked_mask(q, true, q.phase_timer > 0.0, false);

    let mut other_blocked = [false; TOTAL_CELLS];
    if q.other_phase_timer <= 0.0 {
        for (i, slot) in other_blocked.iter_mut().enumerate() {
            if q.map.obstacles[i] || q.map.active_lasers[i] || q.event_lethal.is_some_and(|m| m[i])
            {
                *slot = true;
            }
        }
    }
    for seg in other.iter().take(other.len().saturating_sub(1)) {
        other_blocked[seg.to_index()] = true;
    }
    if q.other_phase_timer <= 0.0 && q.phase_timer <= 0.0 {
        for seg in q.snake {
            other_blocked[seg.to_index()] = true;
        }
    }

    let my_dist = bfs_distances(my_head, Some(q.current_dir), q.map, my_wall, &my_blocked);
    let other_dist = bfs_distances(other_head, q.other_dir, q.map, other_wall, &other_blocked);

    let mut advantage = 0i32;
    for (&dm, &do_) in my_dist.iter().zip(other_dist.iter()) {
        if dm == u16::MAX && do_ == u16::MAX {
            continue;
        }
        if dm < do_ {
            advantage += 1;
        } else if do_ < dm {
            advantage -= 1;
        }
    }
    advantage
}

fn bfs_distances(
    start: Point,
    initial_dir: Option<Direction>,
    map: &GameMap,
    wall_mode: WallMode,
    blocked: &[bool; TOTAL_CELLS],
) -> [u16; TOTAL_CELLS] {
    let mut dist = [u16::MAX; TOTAL_CELLS];
    let mut queue = VecDeque::with_capacity(TOTAL_CELLS);
    dist[start.to_index()] = 0;
    queue.push_back(start);

    while let Some(curr) = queue.pop_front() {
        let d = dist[curr.to_index()];
        for dir in Direction::ALL {
            if curr == start && initial_dir.is_some_and(|id| dir.is_opposite(id)) {
                continue;
            }
            let Some((next, _)) = map.step(curr, dir, wall_mode) else {
                continue;
            };
            let ni = next.to_index();
            if dist[ni] == u16::MAX && !blocked[ni] {
                dist[ni] = d.saturating_add(1);
                queue.push_back(next);
            }
        }
    }
    dist
}

fn direction_to_map(
    from: Point,
    to: Point,
    current_dir: Direction,
    map: &GameMap,
    wall_mode: WallMode,
) -> Option<Direction> {
    Direction::ALL.into_iter().find(|&d| {
        !d.is_opposite(current_dir) && map.step(from, d, wall_mode).map(|(p, _)| p) == Some(to)
    })
}

fn collides_with_self(snake: &VecDeque<Point>, next: Point, will_eat: bool) -> bool {
    let check_len = if will_eat {
        snake.len()
    } else {
        snake.len().saturating_sub(1)
    };
    snake.iter().take(check_len).any(|&seg| seg == next)
}

fn is_cycle_ordered_with(cycle_index: &[usize; TOTAL_CELLS], snake: &VecDeque<Point>) -> bool {
    if snake.len() <= 1 {
        return true;
    }
    let head_idx = cycle_index[snake[0].to_index()];
    let neck_idx = cycle_index[snake[1].to_index()];
    if (head_idx + 1) % TOTAL_CELLS == neck_idx {
        return false;
    }
    if snake.len() == 2 {
        return true;
    }

    let mut span = 0usize;
    for (closer_to_head, closer_to_tail) in snake.iter().zip(snake.iter().skip(1)) {
        let h_i = cycle_index[closer_to_head.to_index()];
        let t_i = cycle_index[closer_to_tail.to_index()];
        span += cyclic_dist(t_i, h_i);
        if span >= TOTAL_CELLS {
            return false;
        }
    }
    true
}

fn reverse_cyclic_arc(order: &mut [Point; TOTAL_CELLS], start: usize, end: usize) {
    let len = cyclic_dist(start, end) + 1;
    let half = len / 2;
    for k in 0..half {
        let i = (start + k) % TOTAL_CELLS;
        let j = (end + TOTAL_CELLS - k) % TOTAL_CELLS;
        order.swap(i, j);
    }
}

fn build_hamiltonian_cycle() -> ([Point; TOTAL_CELLS], [usize; TOTAL_CELLS]) {
    let mut order = [Point::new(0, 0); TOTAL_CELLS];
    let mut table = [0usize; TOTAL_CELLS];
    let mut idx = 0usize;

    let mut push = |p: Point| {
        order[idx] = p;
        table[p.to_index()] = idx;
        idx += 1;
    };

    for x in 0..GRID_WIDTH {
        push(Point::new(x, 0));
    }
    for y in 1..GRID_HEIGHT - 1 {
        if y % 2 == 1 {
            for x in (1..GRID_WIDTH).rev() {
                push(Point::new(x, y));
            }
        } else {
            for x in 1..GRID_WIDTH {
                push(Point::new(x, y));
            }
        }
    }
    for x in (0..GRID_WIDTH).rev() {
        push(Point::new(x, GRID_HEIGHT - 1));
    }
    for y in (1..GRID_HEIGHT - 1).rev() {
        push(Point::new(0, y));
    }

    debug_assert_eq!(idx, TOTAL_CELLS);
    (order, table)
}

const fn cyclic_dist(from: usize, to: usize) -> usize {
    (to + TOTAL_CELLS - from) % TOTAL_CELLS
}
