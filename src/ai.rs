use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

use crate::map::GameMap;
use crate::rng::DetRng;
use crate::types::{
    AiStrategy, Direction, GRID_HEIGHT, GRID_WIDTH, Point, TOTAL_CELLS, WallMode,
    is_cardinal_adjacent, manhattan_dist,
};

pub struct AiQuery<'a> {
    pub snake: &'a VecDeque<Point>,
    pub current_dir: Direction,
    pub other_snake: Option<&'a VecDeque<Point>>,
    pub other_dir: Option<Direction>,
    pub map: &'a GameMap,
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
        // Начальная мягкая мутация цикла для разнообразия траектории
        ap.mutate_cycle_safe(None, rng, 18);
        ap
    }

    /// Локальная 2-opt перестройка гамильтонова цикла (сохраняет единый цикл и порядок тела змейки).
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

            // Ищем смежную с u клетку v, чей преемник v_next смежен с u_next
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
        let blocked = build_blocked_mask(q, true, false, false);
        let mut queue = VecDeque::with_capacity(TOTAL_CELLS);
        self.last_heatmap[head.to_index()] = 1;
        queue.push_back(head);

        while let Some(curr) = queue.pop_front() {
            let d = self.last_heatmap[curr.to_index()];
            for dir in Direction::ALL {
                let Some((next, _)) = q.map.step(curr, dir, q.wall_mode) else {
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
        let primary_target = q.bonus.or(q.food)?;

        match q.strategy {
            AiStrategy::Hamiltonian => {
                if q.other_snake.is_none()
                    && !q.map.has_features()
                    && q.phase_timer <= 0.0
                    && is_cycle_ordered_with(&self.cycle_index, q.snake)
                {
                    if let Some(dir) = self.hamiltonian_shortcut(q, primary_target) {
                        return Some(dir);
                    }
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
        let mut path = Vec::with_capacity(max_steps);
        let mut seen_heads = [0u8; TOTAL_CELLS];

        for _ in 0..max_steps {
            let Some(&head) = sim.front() else {
                break;
            };
            seen_heads[head.to_index()] = seen_heads[head.to_index()].saturating_add(1);
            if seen_heads[head.to_index()] > 2 {
                break;
            }

            let step_query = AiQuery {
                snake: &sim,
                current_dir: dir,
                other_snake: q.other_snake,
                other_dir: q.other_dir,
                map: q.map,
                food: q.food,
                bonus: q.bonus,
                powerup: q.powerup,
                wall_mode: q.wall_mode,
                phase_timer: q.phase_timer,
                tick_duration: q.tick_duration,
                strategy: q.strategy,
                last_portal_id: last_portal,
            };
            let Some(next_dir) = self.choose_direction_inner(&step_query) else {
                break;
            };
            let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
            let Some((next, used_portal)) = q.map.step(head, next_dir, eff_wall) else {
                break;
            };

            path.push(next);
            dir = next_dir;
            last_portal = used_portal;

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
        if let Some(p) = q.powerup {
            if !targets.contains(&p) {
                targets.push(p);
            }
        }

        // В режиме Voronoi + VsAi оцениваем ходы через баланс территории и дистанции к цели
        if voronoi_mode && q.other_snake.is_some() {
            if let Some(dir) = self.voronoi_move(q, targets.first().copied()) {
                return Some(dir);
            }
        }

        // 1. Поиск кратчайшего безопасного пути A* (с учётом порталов, лазеров и запрета разворота на 180°)
        for target in &targets {
            if let Some(path) = astar_path_map(head, *target, q, true, can_phase_walls, true) {
                if let Some(&first_step) = path.first() {
                    if let Some(dir) =
                        direction_to_map(head, first_step, q.current_dir, q.map, eff_wall)
                    {
                        let portal_pingpong = q.last_portal_id.is_some()
                            && q.map
                                .step(head, dir, eff_wall)
                                .is_some_and(|(_, pid)| pid == q.last_portal_id);
                        if !portal_pingpong
                            && !is_risky_head_on(first_step, q)
                            && is_path_safe(&path, dir, q)
                        {
                            return Some(dir);
                        }
                    }
                }
            }
        }

        // 2. Резервное выживание: приоритет безопасности, выхода из стен/лазеров, доступности хвоста и пространства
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
                map: q.map,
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
            let avoid_hazard = u8::from(!q.map.is_solid(next) && !q.map.is_warning_laser(next));
            let avoid_pingpong =
                u8::from(!(used_portal.is_some() && used_portal == q.last_portal_id));
            let tail_ok = u8::from(can_reach_tail_map(&sim_query));
            let space = flood_fill_map(&sim_query) as i32;
            let voronoi_bonus = if voronoi_mode {
                voronoi_advantage(&sim_query)
            } else {
                0
            };
            let dist_bias = -portal_aware_dist(next, fallback_target, q.map, eff_wall);

            let rank = (
                avoid_head_on,
                avoid_hazard,
                avoid_pingpong,
                tail_ok,
                u8::from(space >= sim.len() as i32),
                space + voronoi_bonus * 2,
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
                map: q.map,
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
            let hazard_pen = if q.map.is_warning_laser(next) { -80 } else { 0 };
            let pingpong_pen = if used_portal.is_some() && used_portal == q.last_portal_id {
                -60
            } else {
                0
            };

            let score = territory * 3
                + target_score
                + if tail_ok { 25 } else { -20 }
                + hazard_pen
                + pingpong_pen;
            if score > best_score {
                best_score = score;
                best_dir = Some(dir);
            }
        }

        best_dir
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
    if !phasing && q.map.is_solid(next) {
        return true;
    }
    if !phasing && collides_with_self(q.snake, next, will_eat) {
        return true;
    }
    if !phasing {
        if let Some(other) = q.other_snake {
            // Хвост соперника освободится, если он не ест, но консервативно избегаем всех сегментов кроме самого кончика
            let check = other.len().saturating_sub(1).max(1);
            if other.iter().take(check).any(|&seg| seg == next) {
                return true;
            }
        }
    }
    false
}

/// Учитывает реальное направление соперника (он не может развернуться на 180°).
fn is_risky_head_on(next: Point, q: &AiQuery<'_>) -> bool {
    if q.phase_timer > 0.0 {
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

fn is_path_safe(path: &[Point], first_dir: Direction, q: &AiQuery<'_>) -> bool {
    let mut sim = q.snake.clone();
    let mut dir = first_dir;
    for &p in path {
        if let Some(&prev) = sim.front() {
            if let Some(d) = direction_to_map(
                prev,
                p,
                dir,
                q.map,
                effective_wall_mode(q.wall_mode, q.phase_timer),
            ) {
                dir = d;
            }
        }
        let grows = q.food == Some(p) || q.bonus == Some(p);
        sim.push_front(p);
        if !grows {
            sim.pop_back();
        }
    }

    if sim.len() >= q.map.open_cells_total() {
        return true;
    }

    let sim_query = AiQuery {
        snake: &sim,
        current_dir: dir,
        other_snake: q.other_snake,
        other_dir: q.other_dir,
        map: q.map,
        food: q.food,
        bonus: q.bonus,
        powerup: q.powerup,
        wall_mode: q.wall_mode,
        phase_timer: (q.phase_timer - path.len() as f32 * q.tick_duration).max(0.0),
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
    avoid_warning_lasers: bool,
) -> [bool; TOTAL_CELLS] {
    let mut blocked = [false; TOTAL_CELLS];

    if !allow_phase_walls {
        for i in 0..TOTAL_CELLS {
            if q.map.obstacles[i]
                || q.map.active_lasers[i]
                || (avoid_warning_lasers && q.map.warning_lasers[i])
            {
                blocked[i] = true;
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

    if q.phase_timer <= 0.0 {
        if let Some(other) = q.other_snake {
            for seg in other {
                blocked[seg.to_index()] = true;
            }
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
    avoid_warning_lasers: bool,
) -> Option<Vec<Point>> {
    let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    let mut blocked = build_blocked_mask(q, tail_passable, allow_phase_walls, avoid_warning_lasers);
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
            // Лёгкий штраф на вход в тот же портал на первом шаге (защита от пинг-понга)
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

/// Разница контролируемых клеток диаграммы Вороного (моя территория - территория соперника).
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

    let blocked = build_blocked_mask(q, true, false, false);
    let my_dist = bfs_distances(my_head, q.map, q.wall_mode, &blocked);
    let other_dist = bfs_distances(other_head, q.map, q.wall_mode, &blocked);

    let mut advantage = 0i32;
    for i in 0..TOTAL_CELLS {
        if blocked[i] {
            continue;
        }
        let dm = my_dist[i];
        let do_ = other_dist[i];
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
    if snake.len() <= 2 {
        return true;
    }
    let mut span = 0usize;
    for i in 0..snake.len() - 1 {
        let closer_to_head = cycle_index[snake[i].to_index()];
        let closer_to_tail = cycle_index[snake[i + 1].to_index()];
        span += cyclic_dist(closer_to_tail, closer_to_head);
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
