use std::collections::VecDeque;

use crate::map::GameMap;
use crate::types::{
    Direction, GRID_HEIGHT, GRID_WIDTH, Point, TOTAL_CELLS, WallMode, manhattan_dist,
};

pub struct AiQuery<'a> {
    pub snake: &'a VecDeque<Point>,
    pub other_snake: Option<&'a VecDeque<Point>>,
    pub map: &'a GameMap,
    pub food: Option<Point>,
    pub bonus: Option<Point>,
    pub powerup: Option<Point>,
    pub wall_mode: WallMode,
    pub phase_timer: f32,
}

pub struct Autopilot {
    cycle_index: [usize; TOTAL_CELLS],
}

impl Autopilot {
    pub fn new() -> Self {
        Self {
            cycle_index: build_hamiltonian_cycle(),
        }
    }

    pub fn choose_direction(&self, q: &AiQuery<'_>) -> Option<Direction> {
        let primary_target = q.bonus.or(q.food)?;

        // На открытой Solo-карте без Phase используем безошибочный гамильтонов цикл со срезами
        if q.other_snake.is_none()
            && !q.map.has_features()
            && q.phase_timer <= 0.0
            && self.is_cycle_ordered(q.snake)
        {
            if let Some(dir) = self.hamiltonian_shortcut(q, primary_target) {
                return Some(dir);
            }
        }

        self.tactical_search(q)
    }

    pub fn plan_path(&self, q: &AiQuery<'_>, max_steps: usize) -> Vec<Point> {
        let Some(goal) = q.bonus.or(q.food) else {
            return Vec::new();
        };

        let mut sim = q.snake.clone();
        let mut path = Vec::with_capacity(max_steps);

        for _ in 0..max_steps {
            let step_query = AiQuery {
                snake: &sim,
                other_snake: q.other_snake,
                map: q.map,
                food: q.food,
                bonus: q.bonus,
                powerup: q.powerup,
                wall_mode: q.wall_mode,
                phase_timer: q.phase_timer,
            };
            let Some(dir) = self.choose_direction(&step_query) else {
                break;
            };
            let head = *sim.front().expect("snake non-empty");
            let Some((next, _)) = q.map.step(head, dir, q.wall_mode) else {
                break;
            };

            path.push(next);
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

    fn is_cycle_ordered(&self, snake: &VecDeque<Point>) -> bool {
        if snake.len() <= 2 {
            return true;
        }
        let mut span = 0usize;
        for i in 0..snake.len() - 1 {
            let closer_to_head = self.cycle_index[snake[i].to_index()];
            let closer_to_tail = self.cycle_index[snake[i + 1].to_index()];
            span += cyclic_dist(closer_to_tail, closer_to_head);
            if span >= TOTAL_CELLS {
                return false;
            }
        }
        true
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

    fn tactical_search(&self, q: &AiQuery<'_>) -> Option<Direction> {
        let head = *q.snake.front()?;
        let can_phase_walls = q.phase_timer > 1.2;

        // Формируем список целей по приоритету (бонус / близкий баф / обычное яблоко)
        let mut targets: Vec<Point> = Vec::with_capacity(3);
        if let Some(b) = q.bonus {
            targets.push(b);
        }
        if let Some(p) = q.powerup {
            let d_pow = manhattan_dist(head, p, q.wall_mode);
            let d_food = q
                .food
                .map(|f| manhattan_dist(head, f, q.wall_mode))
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

        // 1. Ищем безопасный кратчайший путь (через стены-препятствия, порталы и мимо соперника)
        for target in &targets {
            if let Some(path) = bfs_path_map(head, *target, q, true, can_phase_walls) {
                if let Some(&first_step) = path.first() {
                    if !is_risky_head_on(first_step, q) && is_path_safe(&path, q) {
                        if let Some(dir) = direction_to_map(head, first_step, q.map, q.wall_mode) {
                            return Some(dir);
                        }
                    }
                }
            }
        }

        // 2. Резервное выживание: избегаем тупиков, держим открытое пространство и отрыв от головы врага
        let fallback_target = targets.first().copied().unwrap_or(head);
        let mut best_dir: Option<Direction> = None;
        let mut best_rank: (u8, u8, u8, usize, i32) = (0, 0, 0, 0, i32::MIN);

        for dir in Direction::ALL {
            let Some((next, _)) = q.map.step(head, dir, q.wall_mode) else {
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
                other_snake: q.other_snake,
                map: q.map,
                food: q.food,
                bonus: q.bonus,
                powerup: q.powerup,
                wall_mode: q.wall_mode,
                phase_timer: q.phase_timer,
            };

            let avoid_head_on = u8::from(!is_risky_head_on(next, q));
            let avoid_wall_tile = u8::from(!q.map.is_obstacle(next));
            let tail_ok = u8::from(can_reach_tail_map(&sim_query));
            let space = flood_fill_map(&sim_query);
            let dist_bias = -manhattan_dist(next, fallback_target, q.wall_mode);

            let rank = (avoid_head_on, avoid_wall_tile, tail_ok, space, dist_bias);
            if best_dir.is_none() || rank > best_rank {
                best_rank = rank;
                best_dir = Some(dir);
            }
        }

        best_dir
    }
}

fn is_fatal_move(next: Point, will_eat: bool, q: &AiQuery<'_>) -> bool {
    let phasing = q.phase_timer > 0.0;
    if !phasing && q.map.is_obstacle(next) {
        return true;
    }
    if !phasing && collides_with_self(q.snake, next, will_eat) {
        return true;
    }
    if !phasing {
        if let Some(other) = q.other_snake {
            if other.iter().any(|&seg| seg == next) {
                return true;
            }
        }
    }
    false
}

/// Проверяет, не подставляется ли змейка под лобовое столкновение с более длинным/равным соперником.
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
    Direction::ALL
        .into_iter()
        .any(|d| q.map.step(other_head, d, q.wall_mode).map(|(p, _)| p) == Some(next))
}

fn is_path_safe(path: &[Point], q: &AiQuery<'_>) -> bool {
    let mut sim = q.snake.clone();
    for &p in path {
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
        other_snake: q.other_snake,
        map: q.map,
        food: q.food,
        bonus: q.bonus,
        powerup: q.powerup,
        wall_mode: q.wall_mode,
        phase_timer: (q.phase_timer - path.len() as f32 * 0.13).max(0.0),
    };

    if can_reach_tail_map(&sim_query) {
        return true;
    }

    // В режиме VsAi или на картах с препятствиями допускаем ход, если после него остаётся много пространства
    let space = flood_fill_map(&sim_query);
    space >= (sim.len() + 8).min(q.map.open_cells_total() / 2)
}

fn build_blocked_mask(
    q: &AiQuery<'_>,
    tail_passable: bool,
    allow_phase_walls: bool,
) -> [bool; TOTAL_CELLS] {
    let mut blocked = [false; TOTAL_CELLS];

    if !allow_phase_walls {
        blocked.copy_from_slice(&q.map.obstacles);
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

fn bfs_path_map(
    start: Point,
    goal: Point,
    q: &AiQuery<'_>,
    tail_passable: bool,
    allow_phase_walls: bool,
) -> Option<Vec<Point>> {
    let mut blocked = build_blocked_mask(q, tail_passable, allow_phase_walls);
    blocked[goal.to_index()] = false;

    let mut visited = [false; TOTAL_CELLS];
    let mut parent: [Option<Point>; TOTAL_CELLS] = [None; TOTAL_CELLS];
    let mut queue = VecDeque::with_capacity(TOTAL_CELLS);

    visited[start.to_index()] = true;
    queue.push_back(start);

    while let Some(curr) = queue.pop_front() {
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
            let Some((next, _)) = q.map.step(curr, dir, q.wall_mode) else {
                continue;
            };
            let ni = next.to_index();
            if !visited[ni] && !blocked[ni] {
                visited[ni] = true;
                parent[ni] = Some(curr);
                queue.push_back(next);
            }
        }
    }

    None
}

fn can_reach_tail_map(q: &AiQuery<'_>) -> bool {
    let Some(&head) = q.snake.front() else {
        return false;
    };
    let Some(&tail) = q.snake.back() else {
        return false;
    };
    bfs_path_map(head, tail, q, true, false).is_some()
}

fn flood_fill_map(q: &AiQuery<'_>) -> usize {
    let Some(&head) = q.snake.front() else {
        return 0;
    };
    let blocked = build_blocked_mask(q, true, false);
    let mut visited = [false; TOTAL_CELLS];
    let mut queue = VecDeque::with_capacity(TOTAL_CELLS);

    visited[head.to_index()] = true;
    queue.push_back(head);

    let mut count = 0usize;
    while let Some(curr) = queue.pop_front() {
        count += 1;
        for dir in Direction::ALL {
            let Some((next, _)) = q.map.step(curr, dir, q.wall_mode) else {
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

fn direction_to_map(
    from: Point,
    to: Point,
    map: &GameMap,
    wall_mode: WallMode,
) -> Option<Direction> {
    Direction::ALL
        .into_iter()
        .find(|&d| map.step(from, d, wall_mode).map(|(p, _)| p) == Some(to))
}

fn collides_with_self(snake: &VecDeque<Point>, next: Point, will_eat: bool) -> bool {
    let check_len = if will_eat {
        snake.len()
    } else {
        snake.len().saturating_sub(1)
    };
    snake.iter().take(check_len).any(|&seg| seg == next)
}

fn build_hamiltonian_cycle() -> [usize; TOTAL_CELLS] {
    let mut table = [0usize; TOTAL_CELLS];
    let mut idx = 0usize;

    for x in 0..GRID_WIDTH {
        table[Point::new(x, 0).to_index()] = idx;
        idx += 1;
    }

    for y in 1..GRID_HEIGHT - 1 {
        if y % 2 == 1 {
            for x in (1..GRID_WIDTH).rev() {
                table[Point::new(x, y).to_index()] = idx;
                idx += 1;
            }
        } else {
            for x in 1..GRID_WIDTH {
                table[Point::new(x, y).to_index()] = idx;
                idx += 1;
            }
        }
    }

    for x in (0..GRID_WIDTH).rev() {
        table[Point::new(x, GRID_HEIGHT - 1).to_index()] = idx;
        idx += 1;
    }

    for y in (1..GRID_HEIGHT - 1).rev() {
        table[Point::new(0, y).to_index()] = idx;
        idx += 1;
    }

    debug_assert_eq!(idx, TOTAL_CELLS);
    table
}

const fn cyclic_dist(from: usize, to: usize) -> usize {
    (to + TOTAL_CELLS - from) % TOTAL_CELLS
}
