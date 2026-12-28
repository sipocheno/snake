use std::collections::VecDeque;

use crate::rng::DetRng;
use crate::types::{
    BoostTile, Color, Direction, GRID_HEIGHT, GRID_WIDTH, GameMode, MACRO_HEIGHT, MACRO_WIDTH,
    MapMode, Point, TOTAL_CELLS, TOTAL_MACRO_CELLS, WallMode, is_cardinal_adjacent, step_point,
};

#[derive(Clone, Copy, Debug)]
pub struct PortalPair {
    pub a: Point,
    pub b: Point,
    pub color: Color,
    /// Различимая буквенная метка пары (`'A'` / `'B'`) для быстрой читаемости.
    pub label: char,
    /// Индекс геометрии вихря (`0` = круговой вихрь A, `1` = ромбовидный вихрь B).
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

        let mut obstacles = [false; TOTAL_CELLS];
        if mode != MapMode::Open {
            obstacles = generate_macro_2x2_obstacles(&spawn_safe, rng);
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

        if mode == MapMode::WarpArena || game_mode == GameMode::Roguelite {
            map.place_boost_tiles(&spawn_safe, wall_mode, rng, 2);
        }

        map
    }

    /// Проверяет, что все препятствия выровнены строго по макро-блокам `2×2`
    /// и открытый макро-граф `10×10` связен (гарантия существования гамильтонова цикла).
    pub fn is_macro_aligned_and_connected(&self) -> bool {
        let mut macro_open = [false; TOTAL_MACRO_CELLS];
        let mut open_macros = 0usize;
        let mut first_open: Option<(i32, i32)> = None;

        for my in 0..MACRO_HEIGHT {
            for mx in 0..MACRO_WIDTH {
                let c0 = self.obstacles[Point::new(mx * 2, my * 2).to_index()];
                let c1 = self.obstacles[Point::new(mx * 2 + 1, my * 2).to_index()];
                let c2 = self.obstacles[Point::new(mx * 2, my * 2 + 1).to_index()];
                let c3 = self.obstacles[Point::new(mx * 2 + 1, my * 2 + 1).to_index()];
                if !(c0 == c1 && c1 == c2 && c2 == c3) {
                    return false;
                }
                if !c0 {
                    macro_open[(my * MACRO_WIDTH + mx) as usize] = true;
                    open_macros += 1;
                    if first_open.is_none() {
                        first_open = Some((mx, my));
                    }
                }
            }
        }

        let Some(start) = first_open else {
            return false;
        };
        is_macro_grid_connected(&macro_open, start, open_macros)
    }

    /// Возвращает `true`, если на карте применим гарантированный гамильтонов цикл
    /// (`Open` или `2×2` макро-препятствия, даже при наличии буст-плит, но без порталов и лазеров).
    pub fn supports_hamiltonian(&self) -> bool {
        self.portals.is_empty() && self.lasers.is_empty() && self.is_macro_aligned_and_connected()
    }

    pub fn add_roguelite_boost_pads(
        &mut self,
        forbidden: &[bool; TOTAL_CELLS],
        wall_mode: WallMode,
        rng: &mut DetRng,
    ) {
        self.place_boost_tiles(forbidden, wall_mode, rng, 1);
    }

    fn place_boost_tiles(
        &mut self,
        spawn_safe: &[bool; TOTAL_CELLS],
        wall_mode: WallMode,
        rng: &mut DetRng,
        target_pairs: usize,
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

        let mut placed = 0usize;
        while placed < target_pairs && !candidates.is_empty() {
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
            placed += 1;
        }
    }

    fn boost_spot_valid(&self, p: Point, spawn_safe: &[bool; TOTAL_CELLS]) -> bool {
        p.in_bounds()
            && !self.obstacles[p.to_index()]
            && !spawn_safe[p.to_index()]
            && !self.is_portal(p)
            && !self.is_laser_cell(p)
            && !self.is_boost_tile(p)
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

        for _ in 0..36 {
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

    pub fn open_cells_total(&self) -> usize {
        self.obstacles.iter().filter(|&&o| !o).count()
    }
}

/// Стартовая точка головы игрока, выровненная по макро-сетке `2×2` для гамильтонова цикла.
pub fn player_spawn_head(game_mode: GameMode, map_mode: MapMode) -> Point {
    if !game_mode.has_second_snake() && map_mode == MapMode::Open {
        // Тело (9,10)..=(6,10): верхняя грань макро-клеток (3,5) и (4,5)
        Point::new(9, 10)
    } else {
        // Тело (5,5)..=(2,5): нижняя грань макро-клеток (1,2) и (2,2)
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

    // Безопасная зона вокруг стартового коридора P1 (макро-клетки 0..=3, 1..=3)
    for y in 2..=7 {
        for x in 0..=7 {
            safe[Point::new(x, y).to_index()] = true;
        }
    }
    if !game_mode.has_second_snake() {
        for y in 8..=13 {
            for x in 4..=13 {
                safe[Point::new(x, y).to_index()] = true;
            }
        }
    }

    if game_mode.has_second_snake() {
        for y in 12..=17 {
            for x in 12..=19 {
                safe[Point::new(x, y).to_index()] = true;
            }
        }
    }

    safe
}

/// Генерирует симметричные препятствия строго блоками `2×2` по макро-сетке `10×10`
/// с гарантированной 4-связностью открытого макро-графа (существует 100% гамильтонов цикл).
fn generate_macro_2x2_obstacles(
    spawn_safe: &[bool; TOTAL_CELLS],
    rng: &mut DetRng,
) -> [bool; TOTAL_CELLS] {
    let mut macro_safe = [false; TOTAL_MACRO_CELLS];
    for my in 0..MACRO_HEIGHT {
        for mx in 0..MACRO_WIDTH {
            let mut touches = false;
            for dy in 0..2 {
                for dx in 0..2 {
                    if spawn_safe[Point::new(mx * 2 + dx, my * 2 + dy).to_index()] {
                        touches = true;
                    }
                }
            }
            macro_safe[(my * MACRO_WIDTH + mx) as usize] = touches;
        }
    }

    let four_way = rng.bool();
    let target_blocks = if four_way {
        rng.usize(2..4)
    } else {
        rng.usize(4..7)
    };

    let mut macro_open = [true; TOTAL_MACRO_CELLS];
    let mut open_count = TOTAL_MACRO_CELLS;
    let mut placed_groups = 0usize;

    for _ in 0..64 {
        if placed_groups >= target_blocks || open_count <= TOTAL_MACRO_CELLS - 18 {
            break;
        }
        let mx = rng.i32(1..(MACRO_WIDTH / 2));
        let my = rng.i32(1..(MACRO_HEIGHT - 1));

        let sym: Vec<(i32, i32)> = if four_way {
            vec![
                (mx, my),
                (MACRO_WIDTH - 1 - mx, my),
                (mx, MACRO_HEIGHT - 1 - my),
                (MACRO_WIDTH - 1 - mx, MACRO_HEIGHT - 1 - my),
            ]
        } else {
            vec![(mx, my), (MACRO_WIDTH - 1 - mx, MACRO_HEIGHT - 1 - my)]
        };

        let mut unique = Vec::with_capacity(4);
        let mut valid = true;
        for cell in sym {
            if !unique.contains(&cell) {
                let idx = (cell.1 * MACRO_WIDTH + cell.0) as usize;
                if macro_safe[idx] || !macro_open[idx] {
                    valid = false;
                    break;
                }
                unique.push(cell);
            }
        }
        if !valid || unique.is_empty() {
            continue;
        }

        let mut cand = macro_open;
        for &(cx, cy) in &unique {
            cand[(cy * MACRO_WIDTH + cx) as usize] = false;
        }
        let new_open = open_count - unique.len();

        // Проверяем 4-связность открытого макро-графа и отсутствие изолированных карманов
        if is_macro_grid_connected(&cand, (1, 2), new_open) {
            macro_open = cand;
            open_count = new_open;
            placed_groups += 1;
        }
    }

    if placed_groups == 0 {
        return fallback_macro_arena();
    }

    expand_macro_to_obstacles(&macro_open)
}

fn expand_macro_to_obstacles(macro_open: &[bool; TOTAL_MACRO_CELLS]) -> [bool; TOTAL_CELLS] {
    let mut grid = [false; TOTAL_CELLS];
    for my in 0..MACRO_HEIGHT {
        for mx in 0..MACRO_WIDTH {
            if !macro_open[(my * MACRO_WIDTH + mx) as usize] {
                for dy in 0..2 {
                    for dx in 0..2 {
                        grid[Point::new(mx * 2 + dx, my * 2 + dy).to_index()] = true;
                    }
                }
            }
        }
    }
    grid
}

fn fallback_macro_arena() -> [bool; TOTAL_CELLS] {
    let mut macro_open = [true; TOTAL_MACRO_CELLS];
    for &(mx, my) in &[(1, 1), (8, 1), (1, 8), (8, 8), (4, 4), (5, 5)] {
        macro_open[(my * MACRO_WIDTH + mx) as usize] = false;
    }
    expand_macro_to_obstacles(&macro_open)
}

fn is_macro_grid_connected(
    macro_open: &[bool; TOTAL_MACRO_CELLS],
    start: (i32, i32),
    expected_open: usize,
) -> bool {
    let s_idx = (start.1 * MACRO_WIDTH + start.0) as usize;
    if !macro_open[s_idx] {
        return false;
    }
    let mut visited = [false; TOTAL_MACRO_CELLS];
    let mut queue = VecDeque::with_capacity(TOTAL_MACRO_CELLS);
    visited[s_idx] = true;
    queue.push_back(start);
    let mut count = 0usize;

    while let Some((cx, cy)) = queue.pop_front() {
        count += 1;
        for dir in Direction::ALL {
            let (dx, dy) = dir.delta();
            let nx = cx + dx;
            let ny = cy + dy;
            if (0..MACRO_WIDTH).contains(&nx) && (0..MACRO_HEIGHT).contains(&ny) {
                let ni = (ny * MACRO_WIDTH + nx) as usize;
                if macro_open[ni] && !visited[ni] {
                    visited[ni] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    count == expected_open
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

fn place_portal_pairs(
    obstacles: &[bool; TOTAL_CELLS],
    safe: &[bool; TOTAL_CELLS],
    rng: &mut DetRng,
) -> Vec<PortalPair> {
    let specs = [
        (Color::from_rgba(72, 214, 224, 255), 'A', 0u8),
        (Color::from_rgba(232, 162, 92, 255), 'B', 1u8),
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
