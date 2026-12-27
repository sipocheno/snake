use std::collections::VecDeque;

use crate::types::{Direction, GRID_HEIGHT, GRID_WIDTH, Point, TOTAL_CELLS, WallMode, step_point};

pub struct Autopilot {
    cycle_index: [usize; TOTAL_CELLS],
}

impl Autopilot {
    pub fn new() -> Self {
        Self {
            cycle_index: build_hamiltonian_cycle(),
        }
    }

    /// Выбирает оптимальное направление для текущего состояния поля.
    pub fn choose_direction(
        &self,
        snake: &VecDeque<Point>,
        food: Option<Point>,
        bonus: Option<Point>,
        wall_mode: WallMode,
    ) -> Option<Direction> {
        let target = bonus.or(food)?;

        if self.is_cycle_ordered(snake) {
            if let Some(dir) = self.hamiltonian_shortcut(snake, target, food, bonus, wall_mode) {
                return Some(dir);
            }
        }

        self.bfs_fallback(snake, target, food, bonus, wall_mode)
    }

    /// Строит предпросмотр ближайших шагов автопилота для отрисовки траектории.
    pub fn plan_path(
        &self,
        snake: &VecDeque<Point>,
        food: Option<Point>,
        bonus: Option<Point>,
        wall_mode: WallMode,
        max_steps: usize,
    ) -> Vec<Point> {
        let Some(target) = bonus.or(food) else {
            return Vec::new();
        };

        let mut sim = snake.clone();
        let mut path = Vec::with_capacity(max_steps);

        for _ in 0..max_steps {
            let Some(dir) = self.choose_direction(&sim, food, bonus, wall_mode) else {
                break;
            };
            let head = *sim.front().expect("snake non-empty");
            let Some(next) = step_point(head, dir, wall_mode) else {
                break;
            };

            path.push(next);
            if next == target {
                break;
            }

            let grows = food == Some(next) || bonus == Some(next);
            sim.push_front(next);
            if !grows {
                sim.pop_back();
            }
        }

        path
    }

    /// Проверяет, что сегменты змейки от хвоста к голове идут строго по возрастанию
    /// в гамильтоновом цикле без нахлёста (необходимое и достаточное условие инварианта).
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

    fn hamiltonian_shortcut(
        &self,
        snake: &VecDeque<Point>,
        target: Point,
        food: Option<Point>,
        bonus: Option<Point>,
        wall_mode: WallMode,
    ) -> Option<Direction> {
        let head = *snake.front()?;
        let tail = *snake.back()?;

        let head_idx = self.cycle_index[head.to_index()];
        let tail_idx = self.cycle_index[tail.to_index()];
        let free_arc = cyclic_dist(head_idx, tail_idx);
        let target_dist = cyclic_dist(head_idx, self.cycle_index[target.to_index()]);
        let empty_cells = TOTAL_CELLS.saturating_sub(snake.len());

        let mut best_dir: Option<Direction> = None;
        let mut best_score: (u8, usize) = (0, 0);

        for dir in Direction::ALL {
            let Some(next) = step_point(head, dir, wall_mode) else {
                continue;
            };

            let will_eat = food == Some(next) || bonus == Some(next);
            if collides_with_snake(snake, next, will_eat) {
                continue;
            }

            // Мгновенный победный ход в последнюю клетку поля
            if will_eat && snake.len() + 1 == TOTAL_CELLS {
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

                // В эндгейме аккуратно ограничиваем длину прыжка, чтобы не оставлять пустых карманов
                if snake.len() > TOTAL_CELLS * 2 / 3 && next != target {
                    max_allowed = max_allowed.min((empty_cells / 2).max(1));
                }

                d <= max_allowed
            };

            if !safe {
                continue;
            }

            // Не перепрыгиваем цель; среди ходов до цели выбираем максимальное приближение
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

    fn bfs_fallback(
        &self,
        snake: &VecDeque<Point>,
        target: Point,
        food: Option<Point>,
        bonus: Option<Point>,
        wall_mode: WallMode,
    ) -> Option<Direction> {
        let head = *snake.front()?;

        // 1. Пытаемся найти кратчайший путь до еды с проверкой, что после поедания хвост достижим
        if let Some(path) = bfs_path(head, target, snake, wall_mode, true) {
            let mut sim = snake.clone();
            for &p in &path {
                let grows = food == Some(p) || bonus == Some(p);
                sim.push_front(p);
                if !grows {
                    sim.pop_back();
                }
            }
            if sim.len() == TOTAL_CELLS || can_reach_tail(&sim, wall_mode) {
                if let Some(&first_step) = path.first() {
                    if let Some(dir) = direction_to(head, first_step, wall_mode) {
                        return Some(dir);
                    }
                }
            }
        }

        // 2. Иначе преследуем хвост и выбираем ход с максимальным свободным пространством
        let mut best_dir: Option<Direction> = None;
        let mut best_rank: (u8, usize, i32) = (0, 0, -1);

        for dir in Direction::ALL {
            let Some(next) = step_point(head, dir, wall_mode) else {
                continue;
            };
            let will_eat = food == Some(next) || bonus == Some(next);
            if collides_with_snake(snake, next, will_eat) {
                continue;
            }

            let mut sim = snake.clone();
            sim.push_front(next);
            if !will_eat {
                sim.pop_back();
            }

            let tail_ok = u8::from(can_reach_tail(&sim, wall_mode));
            let space = flood_fill(&sim, wall_mode);
            let dist = manhattan_dist(next, target, wall_mode);
            let rank = (tail_ok, space, dist);

            if best_dir.is_none() || rank > best_rank {
                best_rank = rank;
                best_dir = Some(dir);
            }
        }

        best_dir
    }
}

/// Строит замкнутый гамильтонов цикл для чётной сетки GRID_WIDTH x GRID_HEIGHT.
/// Чётные строки идут вправо, поэтому стартовая змейка в центре уже упорядочена по циклу.
fn build_hamiltonian_cycle() -> [usize; TOTAL_CELLS] {
    let mut table = [0usize; TOTAL_CELLS];
    let mut idx = 0usize;

    // Строка 0: слева направо от (0, 0) до (W-1, 0)
    for x in 0..GRID_WIDTH {
        table[Point::new(x, 0).to_index()] = idx;
        idx += 1;
    }

    // Строки 1..H-1: змейкой по столбцам 1..W-1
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

    // Нижняя строка H-1 (нечётная): справа налево до самого (0, H-1)
    for x in (0..GRID_WIDTH).rev() {
        table[Point::new(x, GRID_HEIGHT - 1).to_index()] = idx;
        idx += 1;
    }

    // Левый столбец x = 0: снизу вверх до (0, 1), замыкая цикл на (0, 0)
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

fn collides_with_snake(snake: &VecDeque<Point>, next: Point, will_eat: bool) -> bool {
    let check_len = if will_eat {
        snake.len()
    } else {
        snake.len().saturating_sub(1)
    };
    snake.iter().take(check_len).any(|&seg| seg == next)
}

fn direction_to(from: Point, to: Point, wall_mode: WallMode) -> Option<Direction> {
    Direction::ALL
        .into_iter()
        .find(|&d| step_point(from, d, wall_mode) == Some(to))
}

fn bfs_path(
    start: Point,
    goal: Point,
    snake: &VecDeque<Point>,
    wall_mode: WallMode,
    tail_passable: bool,
) -> Option<Vec<Point>> {
    let mut blocked = [false; TOTAL_CELLS];
    let limit = if tail_passable {
        snake.len().saturating_sub(1)
    } else {
        snake.len()
    };
    for seg in snake.iter().take(limit) {
        blocked[seg.to_index()] = true;
    }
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
            let Some(next) = step_point(curr, dir, wall_mode) else {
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

fn can_reach_tail(snake: &VecDeque<Point>, wall_mode: WallMode) -> bool {
    let Some(&head) = snake.front() else {
        return false;
    };
    let Some(&tail) = snake.back() else {
        return false;
    };
    bfs_path(head, tail, snake, wall_mode, true).is_some()
}

fn flood_fill(snake: &VecDeque<Point>, wall_mode: WallMode) -> usize {
    let Some(&head) = snake.front() else {
        return 0;
    };
    let mut blocked = [false; TOTAL_CELLS];
    for seg in snake.iter().take(snake.len().saturating_sub(1)) {
        blocked[seg.to_index()] = true;
    }

    let mut visited = [false; TOTAL_CELLS];
    let mut queue = VecDeque::with_capacity(TOTAL_CELLS);
    visited[head.to_index()] = true;
    queue.push_back(head);

    let mut count = 0usize;
    while let Some(curr) = queue.pop_front() {
        count += 1;
        for dir in Direction::ALL {
            let Some(next) = step_point(curr, dir, wall_mode) else {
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

fn manhattan_dist(a: Point, b: Point, wall_mode: WallMode) -> i32 {
    let mut dx = (a.x - b.x).abs();
    let mut dy = (a.y - b.y).abs();
    if wall_mode == WallMode::Portal {
        dx = dx.min(GRID_WIDTH - dx);
        dy = dy.min(GRID_HEIGHT - dy);
    }
    dx + dy
}
