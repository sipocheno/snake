use std::collections::VecDeque;

use crate::rng::DetRng;
use crate::types::{
    BoostTile, Color, Direction, GRID_HEIGHT, GRID_WIDTH, GameMode, MapMode, Point, TOTAL_CELLS,
    WallMode, is_cardinal_adjacent, step_point,
};

#[derive(Clone, Copy, Debug)]
pub struct PortalPair {
    pub a: Point,
    pub b: Point,
    pub color: Color,
    /// Различимая буквенная метка пары (`'A'` / `'B'`) для быстрой читаемости.
    pub label: char,
    /// Индекс формы ядра (`0` = кольцо/круг, `1` = ромб) для цветовой доступности.
    pub shape_id: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LaserState {
    Off,
    Warning { progress: f32 },
    Active,
}

#[derive(Clone, Debug)]
pub struct LaserBarrier {
    pub emitter_a: Point,
    pub emitter_b: Point,
    pub cells: Vec<Point>,
    pub period: f32,
    pub warn_dur: f32,
    pub active_dur: f32,
    pub phase_offset: f32,
    pub state: LaserState,
}

impl LaserBarrier {
    pub fn evaluate(&self, elapsed: f32) -> LaserState {
        let t = (elapsed + self.phase_offset).rem_euclid(self.period);
        let off_dur = (self.period - self.warn_dur - self.active_dur).max(0.5);
        if t < off_dur {
            LaserState::Off
        } else if t < off_dur + self.warn_dur {
            let into_warn = t - off_dur;
            LaserState::Warning {
                progress: (into_warn / self.warn_dur).clamp(0.0, 1.0),
            }
        } else {
            LaserState::Active
        }
    }
}

pub struct GameMap {
    pub obstacles: [bool; TOTAL_CELLS],
    pub active_lasers: [bool; TOTAL_CELLS],
    pub warning_lasers: [bool; TOTAL_CELLS],
    pub portals: Vec<PortalPair>,
    pub lasers: Vec<LaserBarrier>,
    pub boost_tiles: Vec<BoostTile>,
    pub shrink_rings: i32,
}

impl GameMap {
    pub fn generate(
        mode: MapMode,
        wall_mode: WallMode,
        game_mode: GameMode,
        lasers_enabled: bool,
        rng: &mut DetRng,
    ) -> Self {
        let spawn_safe = build_spawn_safe_mask(game_mode);
        let seed_point = player_spawn_head(game_mode, mode);

        let mut obstacles = [false; TOTAL_CELLS];
        if mode != MapMode::Open {
            let mut generated = false;
            for _ in 0..24 {
                let mut grid = [false; TOTAL_CELLS];
                place_symmetric_obstacles(&mut grid, &spawn_safe, rng);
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
        }

        let portals = if mode == MapMode::WarpArena {
            place_portal_pairs(&obstacles, &spawn_safe, rng)
        } else {
            Vec::new()
        };

        let mut map = Self {
            obstacles,
            active_lasers: [false; TOTAL_CELLS],
            warning_lasers: [false; TOTAL_CELLS],
            portals,
            lasers: Vec::new(),
            boost_tiles: Vec::new(),
            shrink_rings: 0,
        };

        if lasers_enabled {
            map.spawn_laser_barrier(&spawn_safe, rng, 0.0);
            if mode != MapMode::Open {
                map.spawn_laser_barrier(&spawn_safe, rng, 3.6);
            }
        }

        // Односторонние буст-плитки генерируются в WarpArena и Roguelite
        if mode == MapMode::WarpArena || game_mode == GameMode::Roguelite {
            map.place_boost_tiles(&spawn_safe, wall_mode, rng);
        }

        map
    }

    fn place_boost_tiles(
        &mut self,
        spawn_safe: &[bool; TOTAL_CELLS],
        wall_mode: WallMode,
        rng: &mut DetRng,
    ) {
        let mut candidates: Vec<(Point, Direction)> = Vec::new();
        for y in 2..(GRID_HEIGHT - 2) {
            for x in 2..(GRID_WIDTH / 2) {
                let a = Point::new(x, y);
                let b = mirror_180(a);
                if a == b
                    || !self.boost_spot_valid(a, spawn_safe)
                    || !self.boost_spot_valid(b, spawn_safe)
                {
                    continue;
                }
                for dir in Direction::ALL {
                    let opp = dir.opposite();
                    if self.boost_runway_clear(a, dir, wall_mode)
                        && self.boost_runway_clear(b, opp, wall_mode)
                    {
                        candidates.push((a, dir));
                    }
                }
            }
        }

        let target_pairs = 2usize;
        for _ in 0..target_pairs {
            if candidates.is_empty() {
                break;
            }
            let idx = rng.usize(0..candidates.len());
            let (a, dir_a) = candidates.swap_remove(idx);
            let b = mirror_180(a);
            let dir_b = dir_a.opposite();
            if self
                .boost_tiles
                .iter()
                .any(|t| (t.pos.x - a.x).abs() + (t.pos.y - a.y).abs() < 4)
            {
                continue;
            }
            self.boost_tiles.push(BoostTile { pos: a, dir: dir_a });
            self.boost_tiles.push(BoostTile { pos: b, dir: dir_b });
        }
    }

    fn boost_spot_valid(&self, p: Point, spawn_safe: &[bool; TOTAL_CELLS]) -> bool {
        p.in_bounds()
            && !self.obstacles[p.to_index()]
            && !spawn_safe[p.to_index()]
            && !self.is_portal(p)
            && !self.is_laser_cell(p)
            && !self.is_near_portal(p)
    }

    fn boost_runway_clear(&self, p: Point, dir: Direction, wall_mode: WallMode) -> bool {
        let Some(n1) = step_point(p, dir, wall_mode) else {
            return false;
        };
        let Some(n2) = step_point(n1, dir, wall_mode) else {
            return false;
        };
        !self.obstacles[n1.to_index()]
            && !self.obstacles[n2.to_index()]
            && !self.is_portal(n1)
            && !self.is_laser_cell(n1)
    }

    pub fn update_lasers(&mut self, elapsed: f32) -> (bool, bool, bool) {
        if self.lasers.is_empty() {
            return (false, false, false);
        }
        let prev_active = self.active_lasers;
        let prev_any_active = prev_active.iter().any(|&v| v);
        self.active_lasers.fill(false);
        self.warning_lasers.fill(false);

        for barrier in &mut self.lasers {
            let st = barrier.evaluate(elapsed);
            barrier.state = st;
            match st {
                LaserState::Active => {
                    for &c in &barrier.cells {
                        self.active_lasers[c.to_index()] = true;
                    }
                }
                LaserState::Warning { progress } if progress >= 0.35 => {
                    for &c in &barrier.cells {
                        self.warning_lasers[c.to_index()] = true;
                    }
                }
                _ => {}
            }
        }

        let changed = prev_active != self.active_lasers;
        let now_any_active = self.active_lasers.iter().any(|&v| v);
        let turned_on = changed
            && self
                .active_lasers
                .iter()
                .zip(prev_active.iter())
                .any(|(&n, &p)| n && !p);
        let turned_off = changed
            && !turned_on
            && ((prev_any_active && !now_any_active)
                || self
                    .active_lasers
                    .iter()
                    .zip(prev_active.iter())
                    .any(|(&n, &p)| !n && p));
        (changed, turned_on, turned_off)
    }

    /// Добавляет динамический лазерный барьер (используется при старте и в перках Roguelite).
    pub fn spawn_laser_barrier(
        &mut self,
        forbidden: &[bool; TOTAL_CELLS],
        rng: &mut DetRng,
        phase_offset: f32,
    ) -> bool {
        let mut candidates: Vec<(Point, Point, Vec<Point>)> = Vec::new();
        let min_b = 2 + self.shrink_rings;
        let max_w = GRID_WIDTH - 2 - self.shrink_rings;
        let max_h = GRID_HEIGHT - 2 - self.shrink_rings;
        if max_w - min_b < 6 || max_h - min_b < 6 {
            return false;
        }

        for horizontal in [true, false] {
            for len in [4i32, 3] {
                if horizontal {
                    for y in min_b..max_h {
                        for x in min_b..=(max_w - len) {
                            let emitter_a = Point::new(x - 1, y);
                            let emitter_b = Point::new(x + len, y);
                            let cells: Vec<Point> =
                                (0..len).map(|k| Point::new(x + k, y)).collect();
                            if self.laser_emitter_valid(emitter_a)
                                && self.laser_emitter_valid(emitter_b)
                                && self.laser_cells_valid(&cells, forbidden)
                            {
                                candidates.push((emitter_a, emitter_b, cells));
                            }
                        }
                    }
                } else {
                    for x in min_b..max_w {
                        for y in min_b..=(max_h - len) {
                            let emitter_a = Point::new(x, y - 1);
                            let emitter_b = Point::new(x, y + len);
                            let cells: Vec<Point> =
                                (0..len).map(|k| Point::new(x, y + k)).collect();
                            if self.laser_emitter_valid(emitter_a)
                                && self.laser_emitter_valid(emitter_b)
                                && self.laser_cells_valid(&cells, forbidden)
                            {
                                candidates.push((emitter_a, emitter_b, cells));
                            }
                        }
                    }
                }
            }
        }

        if candidates.is_empty() {
            return false;
        }

        let idx = rng.usize(0..candidates.len());
        let (emitter_a, emitter_b, cells) = candidates.swap_remove(idx);
        self.lasers.push(LaserBarrier {
            emitter_a,
            emitter_b,
            cells,
            period: 7.4,
            warn_dur: 1.5,
            active_dur: 2.6,
            phase_offset,
            state: LaserState::Off,
        });
        true
    }

    fn laser_emitter_valid(&self, p: Point) -> bool {
        p.in_bounds() && !self.is_portal(p) && !self.is_laser_cell(p) && !self.is_boost_tile(p)
    }

    fn laser_cells_valid(&self, cells: &[Point], forbidden: &[bool; TOTAL_CELLS]) -> bool {
        for &p in cells {
            if !p.in_bounds()
                || self.obstacles[p.to_index()]
                || forbidden[p.to_index()]
                || self.is_portal(p)
                || self.is_boost_tile(p)
            {
                return false;
            }
            if self.lasers.iter().any(|l| l.cells.contains(&p)) {
                return false;
            }
        }
        true
    }

    /// Добавляет симметричные препятствия во время Roguelite-забега, проверяя связность карты и выходы порталов.
    pub fn add_roguelite_obstacles(
        &mut self,
        forbidden: &[bool; TOTAL_CELLS],
        wall_mode: WallMode,
        seed_point: Point,
        rng: &mut DetRng,
    ) -> bool {
        let min_x = 2 + self.shrink_rings;
        let max_x = GRID_WIDTH / 2;
        let min_y = 2 + self.shrink_rings;
        let max_y = GRID_HEIGHT - 2 - self.shrink_rings;
        if min_x >= max_x || min_y >= max_y {
            return false;
        }

        for _ in 0..32 {
            let x = rng.i32(min_x..max_x);
            let y = rng.i32(min_y..max_y);
            let a = Point::new(x, y);
            let b = mirror_180(a);
            if a == b {
                continue;
            }
            if forbidden[a.to_index()]
                || forbidden[b.to_index()]
                || self.obstacles[a.to_index()]
                || self.obstacles[b.to_index()]
                || self.is_portal(a)
                || self.is_portal(b)
                || self.is_near_portal(a)
                || self.is_near_portal(b)
                || self.is_laser_cell(a)
                || self.is_laser_cell(b)
                || self.is_boost_tile(a)
                || self.is_boost_tile(b)
            {
                continue;
            }

            let mut candidate = self.obstacles;
            candidate[a.to_index()] = true;
            candidate[b.to_index()] = true;
            if is_fully_connected(&candidate, seed_point, wall_mode)
                && !creates_dead_end(&candidate, a, wall_mode)
                && !creates_dead_end(&candidate, b, wall_mode)
            {
                self.obstacles = candidate;
                return true;
            }
        }
        false
    }

    /// Сужает арену на 1 кольцо по периметру (до 2 колец в Roguelite),
    /// сохраняя связность графа и запечатывая изолированные карманы.
    pub fn shrink_arena_ring(
        &mut self,
        forbidden: &[bool; TOTAL_CELLS],
        snake_body: &VecDeque<Point>,
        wall_mode: WallMode,
    ) -> bool {
        if self.shrink_rings >= 2 {
            return false;
        }
        let Some(&seed_point) = snake_body.front() else {
            return false;
        };

        let r = self.shrink_rings;
        let mut candidate = self.obstacles;

        for x in r..(GRID_WIDTH - r) {
            for y in [r, GRID_HEIGHT - 1 - r] {
                let p = Point::new(x, y);
                if !forbidden[p.to_index()] && !self.is_portal(p) && !self.is_laser_cell(p) {
                    candidate[p.to_index()] = true;
                }
            }
        }
        for y in r..(GRID_HEIGHT - r) {
            for x in [r, GRID_WIDTH - 1 - r] {
                let p = Point::new(x, y);
                if !forbidden[p.to_index()] && !self.is_portal(p) && !self.is_laser_cell(p) {
                    candidate[p.to_index()] = true;
                }
            }
        }

        let reachable =
            reachable_mask_with_portals(&candidate, &self.portals, seed_point, wall_mode);

        if snake_body
            .iter()
            .any(|seg| !seg.in_bounds() || !reachable[seg.to_index()])
        {
            return false;
        }
        if self
            .portals
            .iter()
            .any(|pair| !reachable[pair.a.to_index()] || !reachable[pair.b.to_index()])
        {
            return false;
        }

        for (idx, wall) in candidate.iter_mut().enumerate() {
            if !*wall && !reachable[idx] {
                *wall = true;
            }
        }

        if open_cell_count(&candidate) < 64 {
            return false;
        }

        self.obstacles = candidate;
        self.boost_tiles
            .retain(|b| !self.obstacles[b.pos.to_index()]);
        self.lasers
            .retain(|b| b.cells.iter().all(|c| !self.obstacles[c.to_index()]));
        self.active_lasers.fill(false);
        self.warning_lasers.fill(false);
        for barrier in &self.lasers {
            match barrier.state {
                LaserState::Active => {
                    for &c in &barrier.cells {
                        self.active_lasers[c.to_index()] = true;
                    }
                }
                LaserState::Warning { progress } if progress >= 0.35 => {
                    for &c in &barrier.cells {
                        self.warning_lasers[c.to_index()] = true;
                    }
                }
                _ => {}
            }
        }
        self.shrink_rings += 1;
        true
    }

    pub fn boost_tile_at(&self, p: Point) -> Option<BoostTile> {
        self.boost_tiles.iter().copied().find(|b| b.pos == p)
    }

    pub fn is_boost_tile(&self, p: Point) -> bool {
        self.boost_tiles.iter().any(|b| b.pos == p)
    }

    pub fn is_obstacle(&self, p: Point) -> bool {
        p.in_bounds() && self.obstacles[p.to_index()]
    }

    pub fn is_active_laser(&self, p: Point) -> bool {
        p.in_bounds() && self.active_lasers[p.to_index()]
    }

    pub fn is_warning_laser(&self, p: Point) -> bool {
        p.in_bounds() && self.warning_lasers[p.to_index()]
    }

    pub fn is_laser_cell(&self, p: Point) -> bool {
        self.lasers.iter().any(|l| l.cells.contains(&p))
    }

    pub fn is_solid(&self, p: Point) -> bool {
        self.is_obstacle(p) || self.is_active_laser(p)
    }

    pub fn is_portal(&self, p: Point) -> bool {
        self.portals.iter().any(|pair| pair.a == p || pair.b == p)
    }

    fn is_near_portal(&self, p: Point) -> bool {
        self.portals
            .iter()
            .any(|pair| is_cardinal_adjacent(p, pair.a) || is_cardinal_adjacent(p, pair.b))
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
        !self.portals.is_empty()
            || !self.lasers.is_empty()
            || !self.boost_tiles.is_empty()
            || self.obstacles.iter().any(|&o| o)
    }

    pub fn open_cells_total(&self) -> usize {
        self.obstacles.iter().filter(|&&o| !o).count()
    }
}

pub fn player_spawn_head(game_mode: GameMode, map_mode: MapMode) -> Point {
    if !game_mode.has_second_snake() && map_mode == MapMode::Open {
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

    for y in 4..=7 {
        for x in 1..=10 {
            safe[Point::new(x, y).to_index()] = true;
        }
    }
    if !game_mode.has_second_snake() {
        for y in 8..=12 {
            for x in 5..=14 {
                safe[Point::new(x, y).to_index()] = true;
            }
        }
    }

    if game_mode.has_second_snake() {
        for y in 12..=15 {
            for x in 9..=18 {
                safe[Point::new(x, y).to_index()] = true;
            }
        }
    }

    safe
}

fn place_symmetric_obstacles(
    grid: &mut [bool; TOTAL_CELLS],
    safe: &[bool; TOTAL_CELLS],
    rng: &mut DetRng,
) {
    let four_way = rng.bool();
    let shapes = if four_way {
        rng.i32(3..5)
    } else {
        rng.i32(5..8)
    };

    for _ in 0..shapes {
        let bx = rng.i32(2..(GRID_WIDTH / 2));
        let by = rng.i32(2..(GRID_HEIGHT - 3));
        let kind = rng.i32(0..4);

        let pattern: &[(i32, i32)] = match kind {
            0 => &[(0, 0), (1, 0), (2, 0)],
            1 => &[(0, 0), (0, 1), (0, 2)],
            2 => &[(0, 0), (1, 0), (0, 1)],
            _ => &[(0, 0), (1, 0), (0, 1), (1, 1)],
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

fn creates_dead_end(grid: &[bool; TOTAL_CELLS], around: Point, wall_mode: WallMode) -> bool {
    for dir in Direction::ALL {
        let Some(n) = step_point(around, dir, wall_mode) else {
            continue;
        };
        if grid[n.to_index()] {
            continue;
        }
        let open_exits = Direction::ALL
            .into_iter()
            .filter_map(|d| step_point(n, d, wall_mode))
            .filter(|&nn| !grid[nn.to_index()])
            .count();
        if open_exits < 2 {
            return true;
        }
    }
    false
}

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

                if open_neighbors < 2
                    && let Some(wall) = adj_wall
                {
                    grid[wall.to_index()] = false;
                    grid[mirror_180(wall).to_index()] = false;
                    changed = true;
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

fn reachable_mask_with_portals(
    grid: &[bool; TOTAL_CELLS],
    portals: &[PortalPair],
    start: Point,
    wall_mode: WallMode,
) -> [bool; TOTAL_CELLS] {
    let mut visited = [false; TOTAL_CELLS];
    if !start.in_bounds() || grid[start.to_index()] {
        return visited;
    }

    let mut queue = VecDeque::with_capacity(TOTAL_CELLS);
    visited[start.to_index()] = true;
    queue.push_back(start);

    while let Some(curr) = queue.pop_front() {
        for dir in Direction::ALL {
            let Some(raw) = step_point(curr, dir, wall_mode) else {
                continue;
            };
            let next = portals
                .iter()
                .find_map(|pair| {
                    if pair.a == raw {
                        Some(pair.b)
                    } else if pair.b == raw {
                        Some(pair.a)
                    } else {
                        None
                    }
                })
                .unwrap_or(raw);
            let ni = next.to_index();
            if !visited[ni] && !grid[ni] {
                visited[ni] = true;
                queue.push_back(next);
            }
        }
    }

    visited
}

fn is_fully_connected(grid: &[bool; TOTAL_CELLS], start: Point, wall_mode: WallMode) -> bool {
    if !start.in_bounds() || grid[start.to_index()] {
        return false;
    }

    let total_open = open_cell_count(grid);
    let visited = reachable_mask_with_portals(grid, &[], start, wall_mode);
    let count = visited.iter().filter(|&&v| v).count();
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
    rng: &mut DetRng,
) -> Vec<PortalPair> {
    let specs = [
        (Color::from_rgba(34, 211, 238, 255), 'A', 0u8),
        (Color::from_rgba(232, 121, 249, 255), 'B', 1u8),
    ];

    let mut pairs: Vec<PortalPair> = Vec::with_capacity(2);

    for (color, label, shape_id) in specs {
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
            let (a, b) = candidates[rng.usize(0..candidates.len())];
            pairs.push(PortalPair {
                a,
                b,
                color,
                label,
                shape_id,
            });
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

    for dir in Direction::ALL {
        let (dx, dy) = dir.delta();
        let n = Point::new(p.x + dx, p.y + dy);
        if !n.in_bounds() || obstacles[n.to_index()] {
            return false;
        }
    }

    for pair in existing {
        for other in [pair.a, pair.b] {
            if (p.x - other.x).abs() + (p.y - other.y).abs() < 5 {
                return false;
            }
        }
    }

    true
}
