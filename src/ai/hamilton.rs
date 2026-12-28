use std::collections::VecDeque;

use crate::ai::AiQuery;
use crate::ai::tactical::collides_with_self;
use crate::map::GameMap;
use crate::rng::DetRng;
use crate::types::{
    Direction, MACRO_HEIGHT, MACRO_WIDTH, Point, TOTAL_CELLS, TOTAL_MACRO_CELLS, WallMode,
    is_cardinal_adjacent,
};

/// Математически гарантированный гамильтонов цикл через 100% свободных клеток
/// как на открытом поле (`Open`), так и на любой связной `2×2` макро-карте (`Obstacles`).
#[derive(Clone, Debug)]
pub struct HamiltonianCycle {
    pub order: Vec<Point>,
    pub index: [usize; TOTAL_CELLS],
}

impl HamiltonianCycle {
    /// Строит гамильтонов цикл по остовному дереву открытых макро-клеток `2×2` за микросекунды.
    pub fn build_for_map(
        map: &GameMap,
        initial_snake: Option<&VecDeque<Point>>,
        rng: &mut DetRng,
    ) -> Option<Self> {
        if !map.is_macro_aligned_and_connected() {
            return None;
        }

        let mut macro_open = [false; TOTAL_MACRO_CELLS];
        let mut open_macros = 0usize;
        for my in 0..MACRO_HEIGHT {
            for mx in 0..MACRO_WIDTH {
                let p = Point::new(mx * 2, my * 2);
                if !map.is_obstacle(p) {
                    macro_open[macro_idx(mx, my)] = true;
                    open_macros += 1;
                }
            }
        }
        if open_macros == 0 {
            return None;
        }

        // Определяем желаемую направленную пару макро-клеток для стартового тела змейки
        let constraint = initial_snake.and_then(|body| detect_spawn_constraint(body, &macro_open));

        let tree_edges = build_macro_spanning_tree(&macro_open, open_macros, constraint, rng)
            .or_else(|| build_macro_spanning_tree(&macro_open, open_macros, None, rng))?;

        let mut order = trace_euler_cycle(&macro_open, &tree_edges, open_macros * 4)?;
        let mut index = build_index_table(&order);

        if let Some(body) = initial_snake
            && !is_cycle_ordered_with(&index, order.len(), body)
        {
            order.reverse();
            index = build_index_table(&order);
        }

        let mut cycle = Self { order, index };
        cycle.mutate_safe(initial_snake, rng, 20);
        Some(cycle)
    }

    pub fn is_valid_for_map(&self, map: &GameMap) -> bool {
        if self.order.len() != map.open_cells_total() || self.order.is_empty() {
            return false;
        }
        self.order.iter().all(|&p| !map.is_obstacle(p))
    }

    pub fn is_ordered_with(&self, snake: &VecDeque<Point>) -> bool {
        is_cycle_ordered_with(&self.index, self.order.len(), snake)
    }

    pub fn try_reverse_for(&mut self, body: &VecDeque<Point>) -> bool {
        let mut rev_order = self.order.clone();
        rev_order.reverse();
        let rev_index = build_index_table(&rev_order);
        if is_cycle_ordered_with(&rev_index, rev_order.len(), body) {
            self.order = rev_order;
            self.index = rev_index;
            true
        } else {
            false
        }
    }

    /// Безопасные 2-opt мутации цикла, строго сохраняющие порядок текущего тела змейки.
    pub fn mutate_safe(
        &mut self,
        snake: Option<&VecDeque<Point>>,
        rng: &mut DetRng,
        attempts: usize,
    ) -> u32 {
        let n = self.order.len();
        if n < 8 {
            return 0;
        }
        let mut count = 0u32;

        for _ in 0..attempts {
            let a = rng.usize(0..n);
            let a_next = (a + 1) % n;
            let u = self.order[a];
            let u_next = self.order[a_next];

            for dir in Direction::ALL {
                let (dx, dy) = dir.delta();
                let v = Point::new(u.x + dx, u.y + dy);
                if !v.in_bounds() {
                    continue;
                }
                let b = self.index[v.to_index()];
                if b == usize::MAX || b == a || b == a_next || (b + 1) % n == a {
                    continue;
                }
                let b_next = (b + 1) % n;
                let v_next = self.order[b_next];
                if !is_cardinal_adjacent(u_next, v_next) {
                    continue;
                }

                let mut cand_order = self.order.clone();
                reverse_cyclic_arc(&mut cand_order, a_next, b);
                let cand_index = build_index_table(&cand_order);

                let ok = match snake {
                    Some(body) => is_cycle_ordered_with(&cand_index, n, body),
                    None => true,
                };
                if ok {
                    self.order = cand_order;
                    self.index = cand_index;
                    count = count.saturating_add(1);
                    break;
                }
            }
        }
        count
    }

    /// Умное сокращение пути по гамильтонову циклу (устойчиво к буст-плитам и не сбрасывается при Phase).
    pub fn choose_shortcut(&self, q: &AiQuery<'_>, target: Option<Point>) -> Option<Direction> {
        let n = self.order.len();
        if n < 4 {
            return None;
        }
        let head = *q.snake.front()?;
        let tail = *q.snake.back()?;

        let head_idx = self.index[head.to_index()];
        let tail_idx = self.index[tail.to_index()];
        if head_idx == usize::MAX || tail_idx == usize::MAX {
            return None;
        }

        let free_arc = cyclic_dist(head_idx, tail_idx, n);
        let target_dist = target
            .and_then(|t| {
                let ti = self.index[t.to_index()];
                (ti != usize::MAX).then_some(cyclic_dist(head_idx, ti, n))
            })
            .unwrap_or(1);
        let empty_cells = n.saturating_sub(q.snake.len());

        let mut best_dir: Option<Direction> = None;
        let mut best_score: (u8, usize) = (0, 0);

        // Всегда используем твёрдые границы для гамильтонова шага — цикл целиком лежит внутри поля
        // и никогда не ломается ни на Solid, ни на Portal, ни при активном Phase.
        for dir in Direction::ALL {
            if dir.is_opposite(q.current_dir) {
                continue;
            }
            let Some((next, _)) = q.map.step(head, dir, WallMode::Solid) else {
                continue;
            };
            let next_idx = self.index[next.to_index()];
            if next_idx == usize::MAX || q.map.is_solid(next) {
                continue;
            }
            let will_eat = q.food == Some(next) || q.bonus == Some(next);
            if collides_with_self(q.snake, next, will_eat) {
                continue;
            }

            if will_eat && q.snake.len() + 1 == n {
                return Some(dir);
            }

            let d = cyclic_dist(head_idx, next_idx, n);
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
                if q.snake.len() > n * 2 / 3 && Some(next) != target {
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
                (1u8, n - d)
            };

            if score > best_score {
                best_score = score;
                best_dir = Some(dir);
            }
        }

        best_dir
    }
}

#[derive(Clone, Copy)]
struct SpawnTreeConstraint {
    left: (i32, i32),
    right: (i32, i32),
    forbid_dir: Direction,
}

fn detect_spawn_constraint(
    body: &VecDeque<Point>,
    macro_open: &[bool; TOTAL_MACRO_CELLS],
) -> Option<SpawnTreeConstraint> {
    if body.len() < 4 {
        return None;
    }
    let head = *body.front()?;
    let tail = *body.back()?;
    if head.y != tail.y || (head.x - tail.x).abs() != 3 {
        return None;
    }
    let min_x = head.x.min(tail.x);
    let max_x = head.x.max(tail.x);
    if min_x % 2 != 0 || max_x != min_x + 3 {
        return None;
    }
    let my = head.y / 2;
    let mx_l = min_x / 2;
    let mx_r = mx_l + 1;
    if mx_r >= MACRO_WIDTH || !macro_open[macro_idx(mx_l, my)] || !macro_open[macro_idx(mx_r, my)] {
        return None;
    }

    // Если тело лежит на чётной строке (верхняя грань макро-клеток) — запрещаем северные рёбра;
    // если на нечётной строке (нижняя грань) — запрещаем южные рёбра.
    let forbid_dir = if head.y % 2 == 0 {
        Direction::Up
    } else {
        Direction::Down
    };
    Some(SpawnTreeConstraint {
        left: (mx_l, my),
        right: (mx_r, my),
        forbid_dir,
    })
}

/// Битовая маска рёбер остовного дерева макро-клеток: 0=Up, 1=Right, 2=Down, 3=Left.
const fn dir_bit(d: Direction) -> u8 {
    match d {
        Direction::Up => 1 << 0,
        Direction::Right => 1 << 1,
        Direction::Down => 1 << 2,
        Direction::Left => 1 << 3,
    }
}

fn build_macro_spanning_tree(
    macro_open: &[bool; TOTAL_MACRO_CELLS],
    expected_open: usize,
    constraint: Option<SpawnTreeConstraint>,
    rng: &mut DetRng,
) -> Option<[u8; TOTAL_MACRO_CELLS]> {
    let mut edges = [0u8; TOTAL_MACRO_CELLS];
    let mut visited = [false; TOTAL_MACRO_CELLS];
    let mut frontier: Vec<(i32, i32)> = Vec::with_capacity(expected_open);
    let mut visited_count = if let Some(c) = constraint {
        let li = macro_idx(c.left.0, c.left.1);
        let ri = macro_idx(c.right.0, c.right.1);
        visited[li] = true;
        visited[ri] = true;
        edges[li] |= dir_bit(Direction::Right);
        edges[ri] |= dir_bit(Direction::Left);
        frontier.push(c.left);
        frontier.push(c.right);
        2usize
    } else {
        let start = (0..TOTAL_MACRO_CELLS).find(|&i| macro_open[i])?;
        let sx = (start as i32) % MACRO_WIDTH;
        let sy = (start as i32) / MACRO_WIDTH;
        visited[start] = true;
        frontier.push((sx, sy));
        1usize
    };

    let is_forbidden = |from: (i32, i32), dir: Direction| -> bool {
        let Some(c) = constraint else {
            return false;
        };
        let (dx, dy) = dir.delta();
        let to = (from.0 + dx, from.1 + dy);
        (from == c.left && dir == c.forbid_dir)
            || (from == c.right && dir == c.forbid_dir)
            || (to == c.left && dir.opposite() == c.forbid_dir)
            || (to == c.right && dir.opposite() == c.forbid_dir)
    };

    // Рандомизированный Prim/DFS: даёт разнообразные, но компактные остовные деревья
    while !frontier.is_empty() {
        let pick_idx = if rng.usize(0..4) == 0 {
            rng.usize(0..frontier.len())
        } else {
            frontier.len() - 1
        };
        let curr = frontier[pick_idx];

        let mut dirs = Direction::ALL;
        rng.shuffle(&mut dirs);

        let mut expanded = false;
        for dir in dirs {
            if is_forbidden(curr, dir) {
                continue;
            }
            let (dx, dy) = dir.delta();
            let nx = curr.0 + dx;
            let ny = curr.1 + dy;
            if !(0..MACRO_WIDTH).contains(&nx) || !(0..MACRO_HEIGHT).contains(&ny) {
                continue;
            }
            let ni = macro_idx(nx, ny);
            if macro_open[ni] && !visited[ni] {
                let ci = macro_idx(curr.0, curr.1);
                visited[ni] = true;
                edges[ci] |= dir_bit(dir);
                edges[ni] |= dir_bit(dir.opposite());
                frontier.push((nx, ny));
                visited_count += 1;
                expanded = true;
                break;
            }
        }

        if !expanded {
            frontier.swap_remove(pick_idx);
        }
    }

    (visited_count == expected_open).then_some(edges)
}

/// Строит замкнутый гамильтонов цикл по периметру остовного дерева макро-клеток `2×2`.
fn trace_euler_cycle(
    macro_open: &[bool; TOTAL_MACRO_CELLS],
    tree_edges: &[u8; TOTAL_MACRO_CELLS],
    expected_len: usize,
) -> Option<Vec<Point>> {
    let first_m = (0..TOTAL_MACRO_CELLS).find(|&i| macro_open[i])?;
    let start = Point::new(
        ((first_m as i32) % MACRO_WIDTH) * 2,
        ((first_m as i32) / MACRO_WIDTH) * 2,
    );

    let mut order = Vec::with_capacity(expected_len);
    let mut curr = start;

    for _ in 0..expected_len {
        order.push(curr);
        let mx = curr.x / 2;
        let my = curr.y / 2;
        let mask = tree_edges[macro_idx(mx, my)];
        let lx = curr.x % 2;
        let ly = curr.y % 2;

        let next = match (lx, ly) {
            // Top-Left: если есть северное ребро дерева — идём вверх, иначе вправо к TR
            (0, 0) => {
                if (mask & dir_bit(Direction::Up)) != 0 {
                    Point::new(curr.x, curr.y - 1)
                } else {
                    Point::new(curr.x + 1, curr.y)
                }
            }
            // Top-Right: если есть восточное ребро — идём вправо, иначе вниз к BR
            (1, 0) => {
                if (mask & dir_bit(Direction::Right)) != 0 {
                    Point::new(curr.x + 1, curr.y)
                } else {
                    Point::new(curr.x, curr.y + 1)
                }
            }
            // Bottom-Right: если есть южное ребро — идём вниз, иначе влево к BL
            (1, 1) => {
                if (mask & dir_bit(Direction::Down)) != 0 {
                    Point::new(curr.x, curr.y + 1)
                } else {
                    Point::new(curr.x - 1, curr.y)
                }
            }
            // Bottom-Left: если есть западное ребро — идём влево, иначе вверх к TL
            _ => {
                if (mask & dir_bit(Direction::Left)) != 0 {
                    Point::new(curr.x - 1, curr.y)
                } else {
                    Point::new(curr.x, curr.y - 1)
                }
            }
        };
        curr = next;
    }

    if curr == start && order.len() == expected_len {
        Some(order)
    } else {
        None
    }
}

fn build_index_table(order: &[Point]) -> [usize; TOTAL_CELLS] {
    let mut index = [usize::MAX; TOTAL_CELLS];
    for (i, &p) in order.iter().enumerate() {
        index[p.to_index()] = i;
    }
    index
}

pub(super) fn is_cycle_ordered_with(
    cycle_index: &[usize; TOTAL_CELLS],
    cycle_len: usize,
    snake: &VecDeque<Point>,
) -> bool {
    if snake.len() <= 1 || cycle_len == 0 {
        return true;
    }
    let head_idx = cycle_index[snake[0].to_index()];
    let neck_idx = cycle_index[snake[1].to_index()];
    if head_idx == usize::MAX || neck_idx == usize::MAX {
        return false;
    }
    if (head_idx + 1) % cycle_len == neck_idx {
        return false;
    }
    if snake.len() == 2 {
        return true;
    }

    let mut span = 0usize;
    for (closer_to_head, closer_to_tail) in snake.iter().zip(snake.iter().skip(1)) {
        let h_i = cycle_index[closer_to_head.to_index()];
        let t_i = cycle_index[closer_to_tail.to_index()];
        if h_i == usize::MAX || t_i == usize::MAX {
            return false;
        }
        span += cyclic_dist(t_i, h_i, cycle_len);
        if span >= cycle_len {
            return false;
        }
    }
    true
}

fn reverse_cyclic_arc(order: &mut [Point], start: usize, end: usize) {
    let n = order.len();
    let len = cyclic_dist(start, end, n) + 1;
    let half = len / 2;
    for k in 0..half {
        let i = (start + k) % n;
        let j = (end + n - k) % n;
        order.swap(i, j);
    }
}

const fn cyclic_dist(from: usize, to: usize, n: usize) -> usize {
    (to + n - from) % n
}

const fn macro_idx(mx: i32, my: i32) -> usize {
    (my * MACRO_WIDTH + mx) as usize
}
