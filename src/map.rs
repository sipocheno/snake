use std::collections::VecDeque;

use macroquad::prelude::*;

use crate::types::{
    Direction, GRID_HEIGHT, GRID_WIDTH, GameMode, MapMode, Point, TOTAL_CELLS, WallMode,
    is_cardinal_adjacent, step_point,
};

#[derive(Clone, Copy, Debug)]
pub struct PortalPair {
    pub a: Point,
    pub b: Point,
    pub color: Color,
}

pub struct GameMap {
    pub obstacles: [bool; TOTAL_CELLS],
    pub portals: Vec<PortalPair>,
    pub mode: MapMode,
}

impl GameMap {
    pub fn generate(mode: MapMode, wall_mode: WallMode, game_mode: GameMode) -> Self {
        if mode == MapMode::Open {
            return Self {
                obstacles: [false; TOTAL_CELLS],
                portals: Vec::new(),
                mode,
            };
        }

        let spawn_safe = build_spawn_safe_mask(game_mode);
        let seed_point = player_spawn_head(game_mode, mode);

        let mut obstacles = [false; TOTAL_CELLS];
        let mut generated = false;

        for _attempt in 0..24 {
            let mut grid = [false; TOTAL_CELLS];
            place_symmetric_obstacles(&mut grid, &spawn_safe);
            prune_dead_ends(&mut grid, wall_mode);

            if is_fully_connected(&grid, seed_point, wall_mode)
                && open_cell_count(&grid) >= TOTAL_CELLS - 64
            {
                obstacles = grid;
                generated = true;
                break;
            }
        }

        if !generated {
            obstacles = fallback_arena();
        }

        let portals = if mode == MapMode::WarpArena {
            place_portal_pairs(&obstacles, &spawn_safe)
        } else {
            Vec::new()
        };

        Self {
            obstacles,
            portals,
            mode,
        }
    }

    pub fn is_obstacle(&self, p: Point) -> bool {
        self.obstacles[p.to_index()]
    }

    pub fn is_portal(&self, p: Point) -> bool {
        self.portals.iter().any(|pair| pair.a == p || pair.b == p)
    }

    pub fn portal_exit(&self, p: Point) -> Option<(Point, usize)> {
        for (idx, pair) in self.portals.iter().enumerate() {
            if pair.a == p {
                return Some((pair.b, idx));
            }
            if pair.b == p {
                return Some((pair.a, idx));
            }
        }
        None
    }

    /// Проверяет, соответствует ли переход `from -> to` прыжку через парный портал.
    /// Возвращает `(клетка_входа, клетка_выхода, цвет_портала)`.
    pub fn portal_entry_for_jump(&self, from: Point, to: Point) -> Option<(Point, Point, Color)> {
        for pair in &self.portals {
            if to == pair.b && is_cardinal_adjacent(from, pair.a) {
                return Some((pair.a, pair.b, pair.color));
            }
            if to == pair.a && is_cardinal_adjacent(from, pair.b) {
                return Some((pair.b, pair.a, pair.color));
            }
        }
        None
    }

    /// Выполняет шаг на 1 клетку с учётом границ поля и парных телепортов.
    /// Возвращает `(конечная_клетка, Option<индекс_портала>)`.
    pub fn step(
        &self,
        from: Point,
        dir: Direction,
        wall_mode: WallMode,
    ) -> Option<(Point, Option<usize>)> {
        let raw = step_point(from, dir, wall_mode)?;
        if let Some((exit, pid)) = self.portal_exit(raw) {
            Some((exit, Some(pid)))
        } else {
            Some((raw, None))
        }
    }

    pub fn has_features(&self) -> bool {
        !self.portals.is_empty() || self.obstacles.iter().any(|&o| o)
    }

    pub fn open_cells_total(&self) -> usize {
        self.obstacles.iter().filter(|&&o| !o).count()
    }
}

pub fn player_spawn_head(game_mode: GameMode, map_mode: MapMode) -> Point {
    if game_mode == GameMode::Solo && map_mode == MapMode::Open {
        Point::new(GRID_WIDTH / 2, GRID_HEIGHT / 2)
    } else {
        Point::new(5, 5)
    }
}

pub fn rival_spawn_head() -> Point {
    Point::new(GRID_WIDTH - 6, GRID_HEIGHT - 6)
}

fn mirror_180(p: Point) -> Point {
    Point::new(GRID_WIDTH - 1 - p.x, GRID_HEIGHT - 1 - p.y)
}

fn build_spawn_safe_mask(game_mode: GameMode) -> [bool; TOTAL_CELLS] {
    let mut safe = [false; TOTAL_CELLS];

    // Безопасный коридор игрока: (1..10, 4..7)
    for y in 4..=7 {
        for x in 1..=10 {
            safe[Point::new(x, y).to_index()] = true;
        }
    }

    // Симметричный коридор соперника: (9..18, 12..15)
    if game_mode == GameMode::VsAi {
        for y in 12..=15 {
            for x in 9..=18 {
                safe[Point::new(x, y).to_index()] = true;
            }
        }
    }

    safe
}

fn place_symmetric_obstacles(grid: &mut [bool; TOTAL_CELLS], safe: &[bool; TOTAL_CELLS]) {
    let four_way = rand::gen_range(0, 2) == 0;
    let shapes = if four_way {
        rand::gen_range(3, 5)
    } else {
        rand::gen_range(5, 8)
    };

    for _ in 0..shapes {
        let bx = rand::gen_range(2, GRID_WIDTH / 2);
        let by = rand::gen_range(2, GRID_HEIGHT - 3);
        let kind = rand::gen_range(0, 4);

        let pattern: &[(i32, i32)] = match kind {
            0 => &[(0, 0), (1, 0), (2, 0)],         // горизонтальный барьер
            1 => &[(0, 0), (0, 1), (0, 2)],         // вертикальный барьер
            2 => &[(0, 0), (1, 0), (0, 1)],         // уголок L
            _ => &[(0, 0), (1, 0), (0, 1), (1, 1)], // колонна 2x2
        };

        let mut cells = Vec::with_capacity(16);
        let mut valid = true;

        for &(dx, dy) in pattern {
            let p = Point::new(bx + dx, by + dy);
            let sym_points: Vec<Point> = if four_way {
                vec![
                    p,
                    Point::new(GRID_WIDTH - 1 - p.x, p.y),
                    Point::new(p.x, GRID_HEIGHT - 1 - p.y),
                    mirror_180(p),
                ]
            } else {
                vec![p, mirror_180(p)]
            };

            for sp in sym_points {
                if sp.x < 1 || sp.x >= GRID_WIDTH - 1 || sp.y < 1 || sp.y >= GRID_HEIGHT - 1 {
                    valid = false;
                    break;
                }
                if safe[sp.to_index()] {
                    valid = false;
                    break;
                }
                cells.push(sp);
            }
            if !valid {
                break;
            }
        }

        if valid {
            for c in cells {
                grid[c.to_index()] = true;
            }
        }
    }
}

/// Убирает любые тупики шириной 1 клетку (где у открытой клетки < 2 выходов),
/// сохраняя центральную симметрию карты.
fn prune_dead_ends(grid: &mut [bool; TOTAL_CELLS], wall_mode: WallMode) {
    for _ in 0..48 {
        let mut changed = false;

        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let p = Point::new(x, y);
                if grid[p.to_index()] {
                    continue;
                }

                let mut open_neighbors = 0;
                let mut adj_wall = None;

                for dir in Direction::ALL {
                    if let Some(n) = step_point(p, dir, wall_mode) {
                        if grid[n.to_index()] {
                            adj_wall = Some(n);
                        } else {
                            open_neighbors += 1;
                        }
                    }
                }

                if open_neighbors < 2 {
                    if let Some(wall) = adj_wall {
                        grid[wall.to_index()] = false;
                        grid[mirror_180(wall).to_index()] = false;
                        changed = true;
                    }
                }
            }
        }

        if !changed {
            break;
        }
    }
}

fn open_cell_count(grid: &[bool; TOTAL_CELLS]) -> usize {
    grid.iter().filter(|&&o| !o).count()
}

fn is_fully_connected(grid: &[bool; TOTAL_CELLS], start: Point, wall_mode: WallMode) -> bool {
    if grid[start.to_index()] {
        return false;
    }

    let total_open = open_cell_count(grid);
    let mut visited = [false; TOTAL_CELLS];
    let mut queue = VecDeque::with_capacity(total_open);

    visited[start.to_index()] = true;
    queue.push_back(start);
    let mut count = 0usize;

    while let Some(curr) = queue.pop_front() {
        count += 1;
        for dir in Direction::ALL {
            let Some(next) = step_point(curr, dir, wall_mode) else {
                continue;
            };
            let ni = next.to_index();
            if !visited[ni] && !grid[ni] {
                visited[ni] = true;
                queue.push_back(next);
            }
        }
    }

    count == total_open
}

fn fallback_arena() -> [bool; TOTAL_CELLS] {
    let mut grid = [false; TOTAL_CELLS];
    for &(x, y) in &[
        (3, 3),
        (4, 3),
        (3, 4),
        (16, 3),
        (15, 3),
        (16, 4),
        (3, 16),
        (4, 16),
        (3, 15),
        (16, 16),
        (15, 16),
        (16, 15),
        (9, 9),
        (10, 9),
        (9, 10),
        (10, 10),
    ] {
        grid[Point::new(x, y).to_index()] = true;
    }
    grid
}

fn place_portal_pairs(
    obstacles: &[bool; TOTAL_CELLS],
    safe: &[bool; TOTAL_CELLS],
) -> Vec<PortalPair> {
    let palette = [
        Color::from_rgba(34, 211, 238, 255),  // электрический циан
        Color::from_rgba(232, 121, 249, 255), // неоновая фуксия
    ];

    let mut pairs: Vec<PortalPair> = Vec::with_capacity(2);

    for &color in &palette {
        let mut candidates = Vec::new();

        for y in 2..GRID_HEIGHT - 2 {
            for x in 2..GRID_WIDTH / 2 {
                let a = Point::new(x, y);
                let b = mirror_180(a);

                if (a.x - b.x).abs() + (a.y - b.y).abs() < 8 {
                    continue;
                }
                if !portal_spot_valid(a, obstacles, safe, &pairs)
                    || !portal_spot_valid(b, obstacles, safe, &pairs)
                {
                    continue;
                }
                candidates.push((a, b));
            }
        }

        if !candidates.is_empty() {
            let (a, b) = candidates[rand::gen_range(0, candidates.len())];
            pairs.push(PortalPair { a, b, color });
        }
    }

    pairs
}

fn portal_spot_valid(
    p: Point,
    obstacles: &[bool; TOTAL_CELLS],
    safe: &[bool; TOTAL_CELLS],
    existing: &[PortalPair],
) -> bool {
    if obstacles[p.to_index()] || safe[p.to_index()] {
        return false;
    }

    // Все 4 соседа вокруг портала должны быть свободны, чтобы из него всегда был безопасный выход
    for dir in Direction::ALL {
        let (dx, dy) = dir.delta();
        let n = Point::new(p.x + dx, p.y + dy);
        if obstacles[n.to_index()] {
            return false;
        }
    }

    // Не ставим порталы вплотную друг к другу
    for pair in existing {
        for other in [pair.a, pair.b] {
            if (p.x - other.x).abs() + (p.y - other.y).abs() < 5 {
                return false;
            }
        }
    }

    true
}
