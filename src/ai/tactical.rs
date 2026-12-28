use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

use crate::ai::AiQuery;
use crate::map::{GameMap, LaserState};
use crate::types::{Direction, Point, TOTAL_CELLS, WallMode, is_cardinal_adjacent, manhattan_dist};

/// Единый тактический движок для `WarpArena`, `Roguelite`, лазеров и PvP (`VS AI` / `AI vs AI`):
/// - пространственно-временной A* с портальной геометрией и проверкой связности пространства;
/// - учёт полного интервала транзита тела сквозь лазеры (`[t_enter, t_enter + len * dt]`);
/// - Dual-BFS гонка за целью + 1-шаговый Trap-Kill в PvP;
/// - Path Stretching (локальное растягивание пути до хвоста в гармошку) при отсутствии безопасного A*.
pub(super) fn tactical_choose_direction(q: &AiQuery<'_>) -> Option<Direction> {
    let head = *q.snake.front()?;
    let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    let can_phase_walls = q.phase_timer > (q.tick_duration * 8.0).max(1.1);
    let laser_map = build_laser_cell_map(q.map);

    // 0. В PvP сначала проверяем 1-шаговый Trap-Kill:
    //    подрезаем соперника, если это запирает его в области < rival.len() при сохранении нашего хвоста.
    if q.other_snake.is_some()
        && let Some(kill_dir) = try_pvp_trap_kill(q, &laser_map)
    {
        return Some(kill_dir);
    }

    // 1. Формируем приоритизированный список целей с Dual-BFS оценкой гонки в PvP
    let targets = build_prioritized_targets(q, eff_wall);

    // 2. Пространственно-временной A* к целям (сначала строго без отсечения хвоста,
    //    при невозможности — допускаем управляемый транзит сквозь лазер, но никогда головой).
    for avoid_sever in [true, false] {
        for &target in &targets {
            if let Some(path) = astar_path_map(
                head,
                target,
                q,
                can_phase_walls,
                true,
                avoid_sever,
                &laser_map,
            ) && let Some(&first_step) = path.first()
                && let Some(dir) =
                    direction_to_map(head, first_step, q.current_dir, q.map, eff_wall)
            {
                let portal_pingpong = q.last_portal_id.is_some()
                    && q.map
                        .step(head, dir, eff_wall)
                        .is_some_and(|(_, pid)| pid == q.last_portal_id);
                if !portal_pingpong
                    && !is_risky_head_on(first_step, q)
                    && is_path_safe(&path, q, &laser_map, avoid_sever)
                {
                    return Some(dir);
                }
            }
        }
        if q.map.lasers.is_empty() {
            break;
        }
    }

    // 3. Path Stretching (растягивание BFS-пути до хвоста в гармошку) для плотного складывания тела
    if let Some(stretch_dir) = try_path_stretching_move(q, &laser_map) {
        return Some(stretch_dir);
    }

    // 4. Резервное тактическое выживание: избегаем лобовых, лазеров, карманов и держим связность,
    //    используя Вороного строго как мягкий тай-брейкер.
    let fallback_target = targets.first().copied().unwrap_or(head);
    let mut best_dir: Option<Direction> = None;
    let mut best_rank: (u8, u8, u8, u8, u8, i32, i32, i32) =
        (0, 0, 0, 0, 0, i32::MIN, i32::MIN, i32::MIN);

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

        let sim_query = next_step_query(q, &sim, dir, used_portal);

        let avoid_head_on = u8::from(!is_risky_head_on(next, q));
        let head_laser = is_laser_head_lethal_at(next.to_index(), 1, q, &laser_map, true);
        let avoid_hazard = u8::from(!is_any_warning_or_solid(next, q) && !head_laser);
        let avoid_sever = u8::from(!would_laser_sever_body(next.to_index(), 1, q, &laser_map));
        let avoid_pingpong = u8::from(!(used_portal.is_some() && used_portal == q.last_portal_id));

        let tail_dist_opt = time_aware_tail_dist(&sim_query, &laser_map);
        let tail_ok = u8::from(tail_dist_opt.is_some());
        let space = flood_fill_map(&sim_query) as i32;
        let voronoi_tiebreak = if q.other_snake.is_some() {
            voronoi_advantage(&sim_query).clamp(-40, 40)
        } else {
            0
        };
        let boost_bonus = boost_tile_bonus(next, dir, q, space, sim.len() as i32);
        let hugging = adjacent_occupied_count(next, &sim, q.map, eff_wall);
        let dead_end_pen = dead_end_pocket_penalty(next, &sim, q.map, eff_wall);

        let stall_score = if let Some(td) = tail_dist_opt {
            dead_end_pen + hugging * 6 + (td as i32).min(64) * 3 + voronoi_tiebreak + boost_bonus
        } else {
            dead_end_pen + hugging * 2 + voronoi_tiebreak
        };
        let dist_bias = -portal_aware_dist(next, fallback_target, q.map, eff_wall);

        let rank = (
            avoid_head_on,
            avoid_hazard,
            avoid_sever,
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

/// Dual-BFS оценка гонки в PvP: если соперник явно успевает к цели первым,
/// снижаем её приоритет в пользу бафов, альтернативных плодов или контроля центра.
fn build_prioritized_targets(q: &AiQuery<'_>, eff_wall: WallMode) -> Vec<Point> {
    let Some(&head) = q.snake.front() else {
        return Vec::new();
    };

    let mut raw: Vec<(i32, Point)> = Vec::with_capacity(4);
    let duel_dists = q.other_snake.and_then(|other| {
        let &other_head = other.front()?;
        let my_blocked = build_blocked_mask(q, true, q.phase_timer > 0.0, false);
        let other_blocked = build_other_blocked_mask(q, other);
        let my_d = bfs_distances(head, Some(q.current_dir), q.map, eff_wall, &my_blocked);
        let other_wall = effective_wall_mode(q.wall_mode, q.other_phase_timer);
        let other_d = bfs_distances(other_head, q.other_dir, q.map, other_wall, &other_blocked);
        Some((my_d, other_d))
    });

    let race_score = |p: Point, base_priority: i32| -> i32 {
        let d_me = duel_dists.as_ref().map_or_else(
            || portal_aware_dist(head, p, q.map, eff_wall),
            |(md, _)| i32::from(md[p.to_index()].min(400)),
        );
        if let Some((md, od)) = &duel_dists {
            let my_steps = md[p.to_index()];
            let rival_steps = od[p.to_index()];
            if rival_steps != u16::MAX && my_steps != u16::MAX && rival_steps + 2 < my_steps {
                // Соперник гарантированно заберёт цель раньше — переносим в конец очереди
                return base_priority - 200 - d_me;
            }
        }
        base_priority - d_me * 2
    };

    if let Some(b) = q.bonus {
        raw.push((race_score(b, 140), b));
    }
    if let Some(p) = q.powerup {
        let d_pow = portal_aware_dist(head, p, q.map, eff_wall);
        let d_food = q
            .food
            .map_or(99, |f| portal_aware_dist(head, f, q.map, eff_wall));
        let bonus = if d_pow <= 6 || d_pow + 2 < d_food {
            125
        } else {
            65
        };
        raw.push((race_score(p, bonus), p));
    }
    if let Some(f) = q.food {
        raw.push((race_score(f, 110), f));
    }

    raw.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<Point> = Vec::with_capacity(raw.len());
    for (_, p) in raw {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// 1-шаговый Trap-Kill в PvP: если безопасный ход отрезает соперника в зоне `< rival.len()`,
/// немедленно перехватываем его, сохраняя собственный путь к хвосту.
fn try_pvp_trap_kill(q: &AiQuery<'_>, laser_map: &[u8; TOTAL_CELLS]) -> Option<Direction> {
    if q.phase_timer > 0.0 || q.other_phase_timer > 0.0 {
        return None;
    }
    let other = q.other_snake?;
    let &head = q.snake.front()?;
    let &other_head = other.front()?;
    let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    if portal_aware_dist(head, other_head, q.map, eff_wall) > 7 {
        return None;
    }

    let before_rival_space = rival_flood_fill(q, q.snake, other);
    if before_rival_space < other.len() {
        return None;
    }

    let mut best_kill: Option<(usize, Direction)> = None;

    for dir in Direction::ALL {
        if dir.is_opposite(q.current_dir) {
            continue;
        }
        let Some((next, used_portal)) = q.map.step(head, dir, eff_wall) else {
            continue;
        };
        let will_eat = q.food == Some(next) || q.bonus == Some(next);
        if is_fatal_move(next, will_eat, q)
            || is_risky_head_on(next, q)
            || is_laser_head_lethal_at(next.to_index(), 1, q, laser_map, true)
        {
            continue;
        }

        let mut sim = q.snake.clone();
        sim.push_front(next);
        if !will_eat {
            sim.pop_back();
        }

        let after_rival_space = rival_flood_fill(q, &sim, other);
        if after_rival_space < other.len() {
            let sim_q = next_step_query(q, &sim, dir, used_portal);
            if time_aware_tail_dist(&sim_q, laser_map).is_some()
                && flood_fill_map(&sim_q) >= sim.len()
                && best_kill.is_none_or(|(best_sp, _)| after_rival_space < best_sp)
            {
                best_kill = Some((after_rival_space, dir));
            }
        }
    }

    best_kill.map(|(_, d)| d)
}

/// Локальное растягивание BFS-пути до хвоста (Path Stretching):
/// превращает прямой путь в плотную «гармошку», избегая 1×1-дырок и «швейцарского сыра».
fn try_path_stretching_move(q: &AiQuery<'_>, laser_map: &[u8; TOTAL_CELLS]) -> Option<Direction> {
    let &head = q.snake.front()?;
    let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    let base_path = time_aware_tail_path(q, laser_map)?;
    if base_path.is_empty() {
        return None;
    }

    let mut full: Vec<Point> = Vec::with_capacity(base_path.len() + 32);
    full.push(head);
    full.extend_from_slice(&base_path);

    let mut occ = build_blocked_mask(q, true, false, true);
    for &p in &full {
        occ[p.to_index()] = true;
    }

    // Итеративно встраиваем соседние свободные пары клеток (u -> u2 -> v2 -> v)
    let mut stretches = 0usize;
    for _pass in 0..3 {
        let mut changed = false;
        let mut i = 0usize;
        while i + 1 < full.len() && stretches < 28 && full.len() < 120 {
            let u = full[i];
            let v = full[i + 1];
            if !is_cardinal_adjacent(u, v) {
                i += 1;
                continue;
            }
            let perps = if u.y == v.y {
                [Direction::Up, Direction::Down]
            } else {
                [Direction::Left, Direction::Right]
            };

            let mut inserted = false;
            for pdir in perps {
                if i == 0 && pdir.is_opposite(q.current_dir) {
                    continue;
                }
                let Some((u2, p_u)) = q.map.step(u, pdir, eff_wall) else {
                    continue;
                };
                let Some((v2, p_v)) = q.map.step(v, pdir, eff_wall) else {
                    continue;
                };
                if p_u.is_some() || p_v.is_some() || !is_cardinal_adjacent(u2, v2) {
                    continue;
                }
                let ui = u2.to_index();
                let vi = v2.to_index();
                if occ[ui] || occ[vi] {
                    continue;
                }
                if is_laser_head_lethal_at(ui, (i + 1) as i32, q, laser_map, true)
                    || is_laser_head_lethal_at(vi, (i + 2) as i32, q, laser_map, true)
                    || would_laser_sever_body(ui, (i + 1) as i32, q, laser_map)
                    || would_laser_sever_body(vi, (i + 2) as i32, q, laser_map)
                {
                    continue;
                }
                if i == 0 && (is_risky_head_on(u2, q) || is_fatal_move(u2, false, q)) {
                    continue;
                }

                occ[ui] = true;
                occ[vi] = true;
                full.splice((i + 1)..(i + 1), [u2, v2]);
                stretches += 1;
                changed = true;
                inserted = true;
                break;
            }

            if inserted {
                i += 3;
            } else {
                i += 1;
            }
        }
        if !changed {
            break;
        }
    }

    let first_step = *full.get(1)?;
    let dir = direction_to_map(head, first_step, q.current_dir, q.map, eff_wall)?;
    let will_eat = q.food == Some(first_step) || q.bonus == Some(first_step);
    if is_fatal_move(first_step, will_eat, q)
        || is_risky_head_on(first_step, q)
        || is_laser_head_lethal_at(first_step.to_index(), 1, q, laser_map, true)
    {
        return None;
    }

    // Проверяем, что растянутый первый ход не создаёт 1×1-дырку и не ломает связность
    let (_, used_portal) = q.map.step(head, dir, eff_wall)?;
    if used_portal.is_some() && used_portal == q.last_portal_id {
        return None;
    }
    let mut sim = q.snake.clone();
    sim.push_front(first_step);
    if !will_eat {
        sim.pop_back();
    }
    let sim_q = next_step_query(q, &sim, dir, used_portal);
    if time_aware_tail_dist(&sim_q, laser_map).is_some() {
        Some(dir)
    } else {
        None
    }
}

fn next_step_query<'a>(
    q: &'a AiQuery<'a>,
    sim: &'a VecDeque<Point>,
    dir: Direction,
    used_portal: Option<usize>,
) -> AiQuery<'a> {
    AiQuery {
        snake: sim,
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
        last_portal_id: used_portal,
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

pub(super) fn effective_wall_mode(wall_mode: WallMode, phase_timer: f32) -> WallMode {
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

/// Проверяет, будет ли лазер смертелен для ГОЛОВЫ в момент входа на шаге `step`.
fn is_laser_head_lethal_at(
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
    let t_enter = q.elapsed + dt_ahead;
    if matches!(barrier.evaluate(t_enter), LaserState::Active) {
        return true;
    }
    if avoid_upcoming {
        let lookahead = (q.tick_duration * 2.5).max(0.28);
        match barrier.evaluate(t_enter + lookahead) {
            LaserState::Active => return true,
            LaserState::Warning { progress } if progress >= 0.60 => return true,
            _ => {}
        }
    }
    false
}

/// Вариант Б: вычисляет полный интервал транзита тела `[t_enter, t_enter + len * tick_duration]`
/// через клетку лазера и определяет, успеет ли лазер включиться по хвосту (без прикрытия Phase).
fn would_laser_sever_body(
    cell_idx: usize,
    step: i32,
    q: &AiQuery<'_>,
    laser_map: &[u8; TOTAL_CELLS],
) -> bool {
    let tag = laser_map[cell_idx];
    if tag == u8::MAX {
        return false;
    }
    let Some(barrier) = q.map.lasers.get(tag as usize) else {
        return false;
    };
    let t_enter = q.elapsed + step as f32 * q.tick_duration;
    let transit_dur = q.snake.len() as f32 * q.tick_duration;
    let t_exit = t_enter + transit_dur;

    // Если Phase покрывает весь транзит тела — безопасно
    if q.elapsed + q.phase_timer >= t_exit + q.tick_duration {
        return false;
    }

    // Проверяем интервал [max(t_enter, t_phase_end), t_exit] с шагом ~0.25 с
    let check_start = t_enter.max(q.elapsed + q.phase_timer);
    if check_start >= t_exit {
        return false;
    }
    let samples = ((t_exit - check_start) / 0.25).ceil().clamp(1.0, 24.0) as usize;
    for k in 0..=samples {
        let frac = k as f32 / samples.max(1) as f32;
        let t = check_start + (t_exit - check_start) * frac;
        if matches!(barrier.evaluate(t), LaserState::Active) {
            return true;
        }
    }
    false
}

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

/// Проверяет безопасность A*-пути:
/// 1) отсутствие смертельного столкновения головой с лазером (и отсечения тела при `avoid_sever`);
/// 2) достижимость собственного хвоста после поедания цели;
/// 3) проверка связности свободного пространства (запрещает отрезать крупную компоненту).
fn is_path_safe(
    path: &[Point],
    q: &AiQuery<'_>,
    laser_map: &[u8; TOTAL_CELLS],
    avoid_sever: bool,
) -> bool {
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
                if matches!(barrier.evaluate(sim_t), LaserState::Active) {
                    if barrier.cells.contains(&p) {
                        return false;
                    }
                    if avoid_sever && barrier.cells.iter().any(|c| sim.contains(c)) {
                        return false;
                    }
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
        last_portal_id: None,
    };

    if time_aware_tail_dist(&sim_query, laser_map).is_none() {
        return false;
    }

    // Проверка связности: запрещаем нырки, отсекающие крупную компоненту свободного пространства
    let total_free = count_free_cells(&sim_query);
    if total_free > 12 {
        let reachable = flood_fill_map(&sim_query);
        let min_ratio_pct = if sim.len() > q.map.open_cells_total() / 3 {
            86
        } else {
            72
        };
        if reachable * 100 < total_free * min_ratio_pct && total_free.saturating_sub(reachable) > 6
        {
            return false;
        }
    }

    true
}

fn count_free_cells(q: &AiQuery<'_>) -> usize {
    let blocked = build_blocked_mask(q, true, false, false);
    blocked.iter().filter(|&&b| !b).count()
}

pub(super) fn build_blocked_mask(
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

fn build_other_blocked_mask(q: &AiQuery<'_>, other: &VecDeque<Point>) -> [bool; TOTAL_CELLS] {
    let mut blocked = [false; TOTAL_CELLS];
    if q.other_phase_timer <= 0.0 {
        for (i, slot) in blocked.iter_mut().enumerate() {
            if q.map.obstacles[i] || q.map.active_lasers[i] || q.event_lethal.is_some_and(|m| m[i])
            {
                *slot = true;
            }
        }
    }
    for seg in other.iter().take(other.len().saturating_sub(1)) {
        blocked[seg.to_index()] = true;
    }
    if q.other_phase_timer <= 0.0 && q.phase_timer <= 0.0 {
        for seg in q.snake {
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

/// Исправлено: использует `map.step` для корректного учёта геометрии порталов.
fn open_neighbors_for_compactness(
    p: Point,
    vacate: &[u16; TOTAL_CELLS],
    map: &GameMap,
    wall_mode: WallMode,
) -> usize {
    let mut open = 0usize;
    for dir in Direction::ALL {
        if let Some((n, _)) = map.step(p, dir, wall_mode)
            && vacate[n.to_index()] == 0
        {
            open += 1;
        }
    }
    open
}

#[allow(clippy::too_many_arguments)]
fn astar_path_map(
    start: Point,
    goal: Point,
    q: &AiQuery<'_>,
    allow_phase_walls: bool,
    avoid_warning_hazards: bool,
    avoid_sever: bool,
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
            if is_laser_head_lethal_at(ni, next_steps as i32, q, laser_map, avoid_warning_hazards) {
                continue;
            }
            let sever_pen = if would_laser_sever_body(ni, next_steps as i32, q, laser_map) {
                if avoid_sever {
                    continue;
                }
                65
            } else {
                0
            };

            let open_pen = open_neighbors_for_compactness(next, &vacate, q.map, eff_wall)
                .saturating_sub(2) as i32;
            let pingpong_pen =
                if curr == start && used_portal.is_some() && used_portal == q.last_portal_id {
                    40
                } else {
                    0
                };
            let ng = cost + 10 + open_pen + pingpong_pen + sever_pen;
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
            if is_laser_head_lethal_at(ni, nd as i32, q, laser_map, false) {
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

fn time_aware_tail_path(q: &AiQuery<'_>, laser_map: &[u8; TOTAL_CELLS]) -> Option<Vec<Point>> {
    let &head = q.snake.front()?;
    let &tail = q.snake.back()?;
    let eff_wall = effective_wall_mode(q.wall_mode, q.phase_timer);
    let vacate = build_vacate_mask(q, false);

    let mut dist = [u16::MAX; TOTAL_CELLS];
    let mut parent: [Option<Point>; TOTAL_CELLS] = [None; TOTAL_CELLS];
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
            if is_laser_head_lethal_at(ni, nd as i32, q, laser_map, false) {
                continue;
            }
            parent[ni] = Some(curr);
            if next == tail {
                let mut path = Vec::new();
                let mut node = tail;
                while node != head {
                    path.push(node);
                    node = parent[node.to_index()]?;
                }
                path.reverse();
                return Some(path);
            }
            dist[ni] = nd;
            queue.push_back(next);
        }
    }
    None
}

/// Исправлено: ходит через `map.step`, корректно учитывая порталы.
fn adjacent_occupied_count(
    p: Point,
    sim: &VecDeque<Point>,
    map: &GameMap,
    wall_mode: WallMode,
) -> i32 {
    let mut count = 0;
    let body_tail = sim.back().copied();
    for dir in Direction::ALL {
        let Some((n, _)) = map.step(p, dir, wall_mode) else {
            count += 1;
            continue;
        };
        if map.is_solid(n) || (Some(n) != body_tail && sim.iter().skip(1).any(|&s| s == n)) {
            count += 1;
        }
    }
    count
}

/// Исправлено: ходит через `map.step`, штрафует создание 1×1-дырок и тупиков.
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
        let Some((nb, _)) = map.step(next, dir, wall_mode) else {
            continue;
        };
        if occ[nb.to_index()] {
            continue;
        }
        let mut free_exits = 0;
        for d2 in Direction::ALL {
            if let Some((nn, _)) = map.step(nb, d2, wall_mode)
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
    flood_fill_from(head, Some(q.current_dir), q.map, eff_wall, &blocked)
}

fn rival_flood_fill(q: &AiQuery<'_>, my_body: &VecDeque<Point>, other: &VecDeque<Point>) -> usize {
    let Some(&other_head) = other.front() else {
        return 0;
    };
    let other_wall = effective_wall_mode(q.wall_mode, q.other_phase_timer);
    let mut blocked = [false; TOTAL_CELLS];
    for (i, slot) in blocked.iter_mut().enumerate() {
        if q.map.obstacles[i] || q.map.active_lasers[i] || q.event_lethal.is_some_and(|m| m[i]) {
            *slot = true;
        }
    }
    for seg in other.iter().take(other.len().saturating_sub(1)) {
        blocked[seg.to_index()] = true;
    }
    for seg in my_body {
        blocked[seg.to_index()] = true;
    }
    flood_fill_from(other_head, q.other_dir, q.map, other_wall, &blocked)
}

fn flood_fill_from(
    head: Point,
    initial_dir: Option<Direction>,
    map: &GameMap,
    wall_mode: WallMode,
    blocked: &[bool; TOTAL_CELLS],
) -> usize {
    let mut visited = [false; TOTAL_CELLS];
    let mut queue = VecDeque::with_capacity(TOTAL_CELLS);

    visited[head.to_index()] = true;
    queue.push_back(head);

    let mut count = 0usize;
    while let Some(curr) = queue.pop_front() {
        count += 1;
        for dir in Direction::ALL {
            if curr == head && initial_dir.is_some_and(|id| dir.is_opposite(id)) {
                continue;
            }
            let Some((next, _)) = map.step(curr, dir, wall_mode) else {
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
    let other_blocked = build_other_blocked_mask(q, other);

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

pub(super) fn collides_with_self(snake: &VecDeque<Point>, next: Point, will_eat: bool) -> bool {
    let check_len = if will_eat {
        snake.len()
    } else {
        snake.len().saturating_sub(1)
    };
    snake.iter().take(check_len).any(|&seg| seg == next)
}
