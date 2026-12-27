use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

use web_time::Instant;

use crate::map::{GameMap, LaserState};
use crate::rng::DetRng;
use crate::roguelite::synergy_hint_for_perk;
use crate::types::{
    AiStrategy, Direction, GRID_HEIGHT, GRID_WIDTH, PerkKind, Point, RogueliteMods, TOTAL_CELLS,
    WallMode, is_cardinal_adjacent, manhattan_dist, step_point,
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
    pub elapsed: f32,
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
    pub fn new(rng: &mut DetRng, initial_snake: Option<&VecDeque<Point>>) -> Self {
        let (mut cycle_order, mut cycle_index) = build_hamiltonian_cycle();
        if let Some(body) = initial_snake
            && !is_cycle_ordered_with(&cycle_index, body)
        {
            cycle_order.reverse();
            for (i, &p) in cycle_order.iter().enumerate() {
                cycle_index[p.to_index()] = i;
            }
        }
        let mut ap = Self {
            cycle_order,
            cycle_index,
            last_heatmap: [0; TOTAL_CELLS],
            telemetry: AiTelemetry::default(),
        };
        // Начальные 2-opt мутации строго сохраняют порядок стартового тела змейки
        ap.mutate_cycle_safe(initial_snake, rng, 18);
        ap
    }

    fn try_reverse_cycle_for(&mut self, body: &VecDeque<Point>) -> bool {
        let mut rev_order = self.cycle_order;
        rev_order.reverse();
        let mut rev_index = [0usize; TOTAL_CELLS];
        for (i, &p) in rev_order.iter().enumerate() {
            rev_index[p.to_index()] = i;
        }
        if is_cycle_ordered_with(&rev_index, body) {
            self.cycle_order = rev_order;
            self.cycle_index = rev_index;
            true
        } else {
            false
        }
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
        let t0 = Instant::now();

        // Если автопилот включили посреди ручного забега, пробуем развернуть цикл под текущее тело
        if q.strategy == AiStrategy::Hamiltonian
            && q.other_snake.is_none()
            && !q.map.has_features()
            && !is_cycle_ordered_with(&self.cycle_index, q.snake)
        {
            self.try_reverse_cycle_for(q.snake);
        }

        let chosen = self.choose_direction_inner(q);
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

    fn choose_direction_inner(&self, q: &AiQuery<'_>) -> Option<Direction> {
        let primary_target = q.bonus.or(q.food);
        let no_events = q.event_lethal.is_none() && q.event_warning.is_none();

        match q.strategy {
            AiStrategy::Hamiltonian => {
                // Не сбрасываемся из гамильтонова режима во время Phase:
                // цикл целиком лежит внутри поля и сохраняет порядок тела при любых бафах.
                if no_events
                    && q.other_snake.is_none()
                    && !q.map.has_features()
                    && is_cycle_ordered_with(&self.cycle_index, q.snake)
                    && let Some(dir) = self.hamiltonian_shortcut(q, primary_target)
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

    fn hamiltonian_shortcut(&self, q: &AiQuery<'_>, target: Option<Point>) -> Option<Direction> {
        let head = *q.snake.front()?;
        let tail = *q.snake.back()?;

        let head_idx = self.cycle_index[head.to_index()];
        let tail_idx = self.cycle_index[tail.to_index()];
        let free_arc = cyclic_dist(head_idx, tail_idx);
        let target_dist =
            target.map_or(1, |t| cyclic_dist(head_idx, self.cycle_index[t.to_index()]));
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
                if q.snake.len() > TOTAL_CELLS * 2 / 3 && Some(next) != target {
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
        let laser_map = build_laser_cell_map(q.map);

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
            && let Some(dir) = self.voronoi_move(q, targets.first().copied(), &laser_map)
        {
            return Some(dir);
        }

        // 1. Пространственно-временной A* с мягким прижиманием к стенам и строгой проверкой хвоста
        for target in &targets {
            if let Some(path) = astar_path_map(head, *target, q, can_phase_walls, true, &laser_map)
                && let Some(&first_step) = path.first()
                && let Some(dir) =
                    direction_to_map(head, first_step, q.current_dir, q.map, eff_wall)
            {
                let portal_pingpong = q.last_portal_id.is_some()
                    && q.map
                        .step(head, dir, eff_wall)
                        .is_some_and(|(_, pid)| pid == q.last_portal_id);
                if !portal_pingpong
                    && !is_risky_head_on(first_step, q)
                    && is_path_safe(&path, q, &laser_map)
                {
                    return Some(dir);
                }
            }
        }

        // 2. Умное выживание (stalling): сохраняем связность пространства, прижимаемся к стенам
        //    и идём по самому длинному безопасному пути к хвосту, избегая 1×1-дырок.
        let fallback_target = targets.first().copied().unwrap_or(head);
        let mut best_dir: Option<Direction> = None;
        let mut best_rank: (u8, u8, u8, u8, i32, i32, i32) =
            (0, 0, 0, 0, i32::MIN, i32::MIN, i32::MIN);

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
                elapsed: q.elapsed + q.tick_duration,
                strategy: q.strategy,
                last_portal_id: used_portal,
            };

            let avoid_head_on = u8::from(!is_risky_head_on(next, q));
            let laser_soon = is_laser_lethal_at(next.to_index(), 1, q, &laser_map, true);
            let avoid_hazard = u8::from(!is_any_warning_or_solid(next, q) && !laser_soon);
            let avoid_pingpong =
                u8::from(!(used_portal.is_some() && used_portal == q.last_portal_id));

            let tail_dist_opt = time_aware_tail_dist(&sim_query, &laser_map);
            let tail_ok = u8::from(tail_dist_opt.is_some());
            let space = flood_fill_map(&sim_query) as i32;
            let voronoi_bonus = if voronoi_mode {
                voronoi_advantage(&sim_query)
            } else {
                0
            };
            let boost_bonus = boost_tile_bonus(next, dir, q, space, sim.len() as i32);
            let hugging = adjacent_occupied_count(next, &sim, q.map, eff_wall);
            let dead_end_pen = dead_end_pocket_penalty(next, &sim, q.map, eff_wall);

            let stall_score = if let Some(td) = tail_dist_opt {
                dead_end_pen
                    + hugging * 6
                    + (td as i32).min(64) * 3
                    + voronoi_bonus * 2
                    + boost_bonus
            } else {
                dead_end_pen + hugging * 2 + voronoi_bonus * 2
            };
            let dist_bias = -portal_aware_dist(next, fallback_target, q.map, eff_wall);

            let rank = (
                avoid_head_on,
                avoid_hazard,
                avoid_pingpong,
                tail_ok,
                space,
                stall_score,
                dist_bias,
            );
            if best_dir.is_none() || rank > best_rank {
                best_rank = rank;
                best_dir = Some(dir);
            }
        }

        best_dir
    }

    fn voronoi_move(
        &self,
        q: &AiQuery<'_>,
        target: Option<Point>,
        laser_map: &[u8; TOTAL_CELLS],
    ) -> Option<Direction> {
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
                elapsed: q.elapsed + q.tick_duration,
                strategy: q.strategy,
                last_portal_id: used_portal,
            };

            let space = flood_fill_map(&sim_q) as i32;
            let tail_ok = time_aware_tail_dist(&sim_q, laser_map).is_some();
            if !tail_ok && space < sim.len() as i32 + 10 {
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
            let hazard_pen = if is_any_warning_or_solid(next, q)
                || is_laser_lethal_at(next.to_index(), 1, q, laser_map, true)
            {
                -90
            } else {
                0
            };
            let pingpong_pen = if used_portal.is_some() && used_portal == q.last_portal_id {
                -60
            } else {
                0
            };
            let boost_bonus = boost_tile_bonus(next, dir, q, space, sim.len() as i32) * 3;
            let dead_end_pen = dead_end_pocket_penalty(next, &sim, q.map, eff_wall);

            let score = territory * 3
                + target_score
                + if tail_ok { 30 } else { -35 }
                + hazard_pen
                + pingpong_pen
                + boost_bonus
                + dead_end_pen;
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

fn build_laser_cell_map(map: &GameMap) -> [u8; TOTAL_CELLS] {
    let mut table = [u8::MAX; TOTAL_CELLS];
    for (idx, barrier) in map.lasers.iter().enumerate() {
        let tag = idx.min(u8::MAX as usize - 1) as u8;
        for &c in &barrier.cells {
            if c.in_bounds() {
                table[c.to_index()] = tag;
            }
        }
    }
    table
}

fn is_laser_lethal_at(
    cell_idx: usize,
    step: i32,
    q: &AiQuery<'_>,
    laser_map: &[u8; TOTAL_CELLS],
    avoid_upcoming: bool,
) -> bool {
    let tag = laser_map[cell_idx];
    if tag == u8::MAX {
        return false;
    }
    let dt_ahead = step as f32 * q.tick_duration;
    if q.phase_timer > dt_ahead + q.tick_duration * 1.5 {
        return false;
    }
    let Some(barrier) = q.map.lasers.get(tag as usize) else {
        return false;
    };
    let t_now = q.elapsed + dt_ahead;
    if matches!(barrier.evaluate(t_now), LaserState::Active) {
        return true;
    }
    if avoid_upcoming {
        let lookahead = (q.tick_duration * 3.0).max(0.35);
        match barrier.evaluate(t_now + lookahead) {
            LaserState::Active => return true,
            LaserState::Warning { progress } if progress >= 0.55 => return true,
            _ => {}
        }
    }
    false
}

/// Для каждой клетки вычисляет минимальный номер шага `g`, с которого клетка гарантированно свободна.
/// `0` = свободна сразу; `u16::MAX` = стена/соперник; `1..=len` = освободится с уходом хвоста.
fn build_vacate_mask(q: &AiQuery<'_>, allow_phase_walls: bool) -> [u16; TOTAL_CELLS] {
    let mut vacate = [0u16; TOTAL_CELLS];

    if !allow_phase_walls {
        for (i, slot) in vacate.iter_mut().enumerate() {
            if q.map.obstacles[i] || q.event_lethal.is_some_and(|m| m[i]) {
                *slot = u16::MAX;
            }
        }
    }

    let len = q.snake.len();
    for (i, seg) in q.snake.iter().enumerate() {
        let t = (len - i) as u16;
        let idx = seg.to_index();
        vacate[idx] = vacate[idx].max(t);
    }

    if q.phase_timer <= 0.0
        && q.other_phase_timer <= 0.0
        && let Some(other) = q.other_snake
    {
        for seg in other {
            vacate[seg.to_index()] = u16::MAX;
        }
    }

    vacate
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

fn is_path_safe(path: &[Point], q: &AiQuery<'_>, laser_map: &[u8; TOTAL_CELLS]) -> bool {
    let mut sim = q.snake.clone();
    let mut dir = q.current_dir;
    let mut phase_left = q.phase_timer;
    let has_lasers = !q.map.lasers.is_empty();

    for (step_i, &p) in path.iter().enumerate() {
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

        if has_lasers && phase_left <= 0.0 {
            let sim_t = q.elapsed + (step_i + 1) as f32 * q.tick_duration;
            for barrier in &q.map.lasers {
                if matches!(barrier.evaluate(sim_t), LaserState::Active)
                    && barrier.cells.iter().any(|c| sim.contains(c))
                {
                    return false;
                }
            }
        }
    }

    if phase_left <= q.tick_duration * 2.0
        && sim
            .iter()
            .any(|&seg| q.map.is_obstacle(seg) || is_event_lethal(seg, q))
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
        elapsed: q.elapsed + path.len() as f32 * q.tick_duration,
        strategy: q.strategy,
        last_portal_id: None,
    };

    // Строго требуем путь к собственному хвосту (никаких суицидальных нырков в тупики)
    time_aware_tail_dist(&sim_query, laser_map).is_some()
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
    cost: i32,
    steps: u16,
    pos: Point,
}

impl Ord for AStarNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .cmp(&self.f)
            .then_with(|| other.cost.cmp(&self.cost))
    }
}

impl PartialOrd for AStarNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn open_neighbors_for_compactness(
    p: Point,
    vacate: &[u16; TOTAL_CELLS],
    wall_mode: WallMode,
) -> usize {
    let mut open = 0usize;
    for dir in Direction::ALL {
        if let Some(n) = step_point(p, dir, wall_mode)
            && vacate[n.to_index()] == 0
        {
            open += 1;
        }
    }
    open
}

fn astar_path_map(
    start: Point,
    goal: Point,
    q: &AiQuery<'_>,
    allow_phase_walls: bool,
    avoid_warning_hazards: bool,
    laser_map: &[u8; TOTAL_CELLS],
) -> Option<Vec<Point>> {
    let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    let vacate = build_vacate_mask(q, allow_phase_walls);

    let mut best_cost = [i32::MAX; TOTAL_CELLS];
    let mut parent: [Option<Point>; TOTAL_CELLS] = [None; TOTAL_CELLS];
    let mut heap = BinaryHeap::with_capacity(TOTAL_CELLS);

    best_cost[start.to_index()] = 0;
    heap.push(AStarNode {
        f: portal_aware_dist(start, goal, q.map, eff_wall) * 10,
        cost: 0,
        steps: 0,
        pos: start,
    });

    while let Some(AStarNode {
        cost,
        steps,
        pos: curr,
        ..
    }) = heap.pop()
    {
        if cost > best_cost[curr.to_index()] {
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

        let next_steps = steps.saturating_add(1);
        for dir in Direction::ALL {
            if curr == start && dir.is_opposite(q.current_dir) {
                continue;
            }
            let Some((next, used_portal)) = q.map.step(curr, dir, eff_wall) else {
                continue;
            };
            let ni = next.to_index();
            if next_steps < vacate[ni] {
                continue;
            }
            if avoid_warning_hazards && q.event_warning.is_some_and(|m| m[ni]) {
                continue;
            }
            if is_laser_lethal_at(ni, next_steps as i32, q, laser_map, avoid_warning_hazards) {
                continue;
            }

            // Мягкий тай-брейкер (0..=2 при цене шага 10): при равной длине пути
            // змейка прижимается к стенам и корпусу, не разрезая свободное поле пополам.
            let open_pen =
                open_neighbors_for_compactness(next, &vacate, eff_wall).saturating_sub(2) as i32;
            let pingpong_pen =
                if curr == start && used_portal.is_some() && used_portal == q.last_portal_id {
                    40
                } else {
                    0
                };
            let ng = cost + 10 + open_pen + pingpong_pen;
            if ng < best_cost[ni] {
                best_cost[ni] = ng;
                parent[ni] = Some(curr);
                let h = portal_aware_dist(next, goal, q.map, eff_wall) * 10;
                heap.push(AStarNode {
                    f: ng + h,
                    cost: ng,
                    steps: next_steps,
                    pos: next,
                });
            }
        }
    }

    None
}

/// Пространственно-временная BFS до кончика хвоста: учитывает освобождение клеток тела на шаге `g`.
fn time_aware_tail_dist(q: &AiQuery<'_>, laser_map: &[u8; TOTAL_CELLS]) -> Option<u16> {
    let &head = q.snake.front()?;
    let &tail = q.snake.back()?;
    let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    let vacate = build_vacate_mask(q, false);

    let mut dist = [u16::MAX; TOTAL_CELLS];
    let mut queue = VecDeque::with_capacity(TOTAL_CELLS);
    dist[head.to_index()] = 0;
    queue.push_back(head);

    while let Some(curr) = queue.pop_front() {
        let d = dist[curr.to_index()];
        let nd = d.saturating_add(1);
        for dir in Direction::ALL {
            if curr == head && dir.is_opposite(q.current_dir) {
                continue;
            }
            let Some((next, _)) = q.map.step(curr, dir, eff_wall) else {
                continue;
            };
            let ni = next.to_index();
            if dist[ni] != u16::MAX || nd < vacate[ni] {
                continue;
            }
            if is_laser_lethal_at(ni, nd as i32, q, laser_map, false) {
                continue;
            }
            if next == tail {
                return Some(nd);
            }
            dist[ni] = nd;
            queue.push_back(next);
        }
    }
    None
}

fn adjacent_occupied_count(
    p: Point,
    sim: &VecDeque<Point>,
    map: &GameMap,
    wall_mode: WallMode,
) -> i32 {
    let mut count = 0;
    let body_tail = sim.back().copied();
    for dir in Direction::ALL {
        let Some(n) = step_point(p, dir, wall_mode) else {
            count += 1;
            continue;
        };
        if map.is_solid(n) || (Some(n) != body_tail && sim.iter().skip(1).any(|&s| s == n)) {
            count += 1;
        }
    }
    count
}

/// Штрафует ходы, оставляющие рядом изолированные 1×1-дырки или тупики с 1 выходом.
fn dead_end_pocket_penalty(
    next: Point,
    sim: &VecDeque<Point>,
    map: &GameMap,
    wall_mode: WallMode,
) -> i32 {
    let mut occ = [false; TOTAL_CELLS];
    for (i, slot) in occ.iter_mut().enumerate() {
        if map.obstacles[i] || map.active_lasers[i] {
            *slot = true;
        }
    }
    for seg in sim.iter().take(sim.len().saturating_sub(1)) {
        occ[seg.to_index()] = true;
    }

    let mut penalty = 0i32;
    for dir in Direction::ALL {
        let Some(nb) = step_point(next, dir, wall_mode) else {
            continue;
        };
        if occ[nb.to_index()] {
            continue;
        }
        let mut free_exits = 0;
        for d2 in Direction::ALL {
            if let Some(nn) = step_point(nb, d2, wall_mode)
                && !occ[nn.to_index()]
            {
                free_exits += 1;
            }
        }
        if free_exits == 0 {
            penalty -= 32;
        } else if free_exits == 1 {
            penalty -= 6;
        }
    }
    penalty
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::player_spawn_head;
    use crate::types::{GameMode, MapMode};

    fn verify_cycle_integrity(ap: &Autopilot) {
        let mut seen = [false; TOTAL_CELLS];
        for i in 0..TOTAL_CELLS {
            let a = ap.cycle_order[i];
            let b = ap.cycle_order[(i + 1) % TOTAL_CELLS];
            assert!(a.in_bounds());
            assert!(!seen[a.to_index()], "duplicate vertex in cycle");
            seen[a.to_index()] = true;
            assert_eq!(ap.cycle_index[a.to_index()], i);
            assert!(
                is_cardinal_adjacent(a, b),
                "non-adjacent cycle edge: {a:?} -> {b:?}"
            );
        }
    }

    #[test]
    fn hamiltonian_mutations_preserve_cycle_and_spawn() {
        let mut rng = DetRng::from_seed(1337);
        let head = player_spawn_head(GameMode::Solo, MapMode::Open);
        let body = VecDeque::from([
            head,
            Point::new(head.x - 1, head.y),
            Point::new(head.x - 2, head.y),
            Point::new(head.x - 3, head.y),
        ]);
        let mut ap = Autopilot::new(&mut rng, Some(&body));
        verify_cycle_integrity(&ap);
        assert!(is_cycle_ordered_with(&ap.cycle_index, &body));

        for _ in 0..50 {
            ap.mutate_cycle_safe(Some(&body), &mut rng, 10);
            verify_cycle_integrity(&ap);
            assert!(is_cycle_ordered_with(&ap.cycle_index, &body));
        }
    }

    #[test]
    fn hamiltonian_completes_open_grid_100_percent() {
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
            let mut ap = Autopilot::new(&mut rng, Some(&body));

            let spawn_food = |b: &VecDeque<Point>, r: &mut DetRng| -> Option<Point> {
                let mut free = Vec::new();
                for i in 0..TOTAL_CELLS {
                    let p = Point::from_index(i);
                    if !b.contains(&p) {
                        free.push(p);
                    }
                }
                if free.is_empty() {
                    None
                } else {
                    Some(free[r.usize(0..free.len())])
                }
            };

            let mut food = spawn_food(&body, &mut rng);
            let mut steps = 0usize;
            let mut phase_timer = 0.0f32;

            while body.len() < TOTAL_CELLS && steps < 60_000 {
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
                    strategy: AiStrategy::Hamiltonian,
                    last_portal_id: None,
                };
                let next_dir = ap
                    .choose_direction(&q)
                    .expect("Hamiltonian+ must always find a safe move");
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
                    food = spawn_food(&body, &mut rng);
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
    fn astar_tail_safe_survives_warp_arena_with_lasers() {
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
        let mut ap = Autopilot::new(&mut rng, Some(&body));

        let mut food = Point::new(10, 10);
        if map.is_solid(food) || map.is_portal(food) || map.is_laser_cell(food) {
            for i in 0..TOTAL_CELLS {
                let p = Point::from_index(i);
                if !map.is_solid(p)
                    && !map.is_portal(p)
                    && !map.is_laser_cell(p)
                    && !body.contains(&p)
                {
                    food = p;
                    break;
                }
            }
        }

        let dt = 0.10f32;
        let mut last_portal = None;
        for step in 0..160 {
            let elapsed = step as f32 * dt;
            map.update_lasers(elapsed);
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
                strategy: AiStrategy::AStarTailSafe,
                last_portal_id: last_portal,
            };
            let next_dir = ap.choose_direction(&q).expect("A* should find safe move");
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
                for i in 0..TOTAL_CELLS {
                    let p = Point::from_index((i + step * 17) % TOTAL_CELLS);
                    if !map.is_solid(p)
                        && !map.is_portal(p)
                        && !map.is_laser_cell(p)
                        && !body.contains(&p)
                    {
                        food = p;
                        break;
                    }
                }
            }
        }
    }
}
