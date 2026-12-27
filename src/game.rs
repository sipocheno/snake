use std::collections::VecDeque;

use macroquad::prelude::*;

use crate::ai::{AiQuery, Autopilot};
use crate::audio::AudioBank;
use crate::fx::FxSystem;
use crate::grid::SpringGrid;
use crate::map::{GameMap, player_spawn_head, rival_spawn_head};
use crate::storage::SaveData;
use crate::theme::ThemeController;
use crate::types::{
    AI_BOOST_MULTIPLIER, BONUS_EVERY, BONUS_LIFETIME, BOOST_MULTIPLIER, BonusFood, COMBO_WINDOW,
    Direction, GRID_HEIGHT, GRID_WIDTH, GameMode, GameState, MAGNET_DURATION, MAGNET_RANGE,
    MAX_COMBO, MapMode, MatchOutcome, PHASE_DURATION, POWERUP_LIFETIME, POWERUP_SPAWN_MAX,
    POWERUP_SPAWN_MIN, Point, PostFxMode, PowerUpItem, PowerUpKind, SLOWMO_DURATION, SpeedPreset,
    WallMode, manhattan_dist, step_point,
};

fn cell_center(p: Point) -> Vec2 {
    vec2(p.x as f32 + 0.5, p.y as f32 + 0.5)
}

pub struct SnakeEntity {
    pub body: VecDeque<Point>,
    pub popped_tail: Option<Point>,
    pub direction: Direction,
    pub input_queue: VecDeque<Direction>,

    pub score: u32,
    pub apples_eaten: u32,
    pub combo: u32,
    pub combo_timer: f32,

    pub tick_progress: f32,
    pub tick_duration: f32,
    pub boosting: bool,
    pub boost_trail_timer: f32,

    pub phase_timer: f32,
    pub magnet_timer: f32,
    pub magnet_pull_accum: f32,

    pub ai_path: Vec<Point>,
    pub is_rival: bool,
}

impl SnakeEntity {
    fn new(head: Point, direction: Direction, initial_tick: f32, is_rival: bool) -> Self {
        let (dx, dy) = direction.delta();
        let body = VecDeque::from([
            head,
            Point::new(head.x - dx, head.y - dy),
            Point::new(head.x - dx * 2, head.y - dy * 2),
            Point::new(head.x - dx * 3, head.y - dy * 3),
        ]);

        Self {
            body,
            popped_tail: None,
            direction,
            input_queue: VecDeque::with_capacity(2),
            score: 0,
            apples_eaten: 0,
            combo: 0,
            combo_timer: 0.0,
            tick_progress: 1.0,
            tick_duration: initial_tick,
            boosting: false,
            boost_trail_timer: 0.0,
            phase_timer: 0.0,
            magnet_timer: 0.0,
            magnet_pull_accum: 0.0,
            ai_path: Vec::new(),
            is_rival,
        }
    }

    pub fn head(&self) -> Point {
        *self.body.front().expect("snake must have a head")
    }
}

pub struct Game {
    pub player: SnakeEntity,
    pub rival: Option<SnakeEntity>,
    pub map: GameMap,
    pub map_version: u64,

    pub food: Option<Point>,
    pub bonus_food: Option<BonusFood>,
    pub powerup: Option<PowerUpItem>,
    powerup_spawn_timer: f32,

    pub slowmo_timer: f32,
    pub slowmo_by_player: bool,

    pub best_score: u32,
    pub vs_ai_wins: u32,
    pub speed_preset: SpeedPreset,
    pub wall_mode: WallMode,
    pub game_mode: GameMode,
    pub map_mode: MapMode,
    pub postfx_mode: PostFxMode,
    pub lighting_enabled: bool,
    pub theme: ThemeController,
    pub state: GameState,
    pub outcome: Option<MatchOutcome>,

    pub ai_enabled: bool,
    ai: Autopilot,
    pub fx: FxSystem,
    pub spring_grid: SpringGrid,
}

impl Game {
    pub fn from_save(save: &SaveData) -> Self {
        Self::build(
            save.best_score,
            save.vs_ai_wins,
            save.speed_preset,
            save.wall_mode,
            save.game_mode,
            save.map_mode,
            save.postfx_mode,
            save.lighting_enabled,
            ThemeController::new(save.theme),
            false,
            GameState::Menu,
            1,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        best_score: u32,
        vs_ai_wins: u32,
        speed_preset: SpeedPreset,
        wall_mode: WallMode,
        game_mode: GameMode,
        map_mode: MapMode,
        postfx_mode: PostFxMode,
        lighting_enabled: bool,
        theme: ThemeController,
        ai_enabled: bool,
        state: GameState,
        map_version: u64,
    ) -> Self {
        let map = GameMap::generate(map_mode, wall_mode, game_mode);
        let init_tick = speed_preset.initial_tick();

        let player = SnakeEntity::new(
            player_spawn_head(game_mode, map_mode),
            Direction::Right,
            init_tick,
            false,
        );

        let rival = if game_mode == GameMode::VsAi {
            Some(SnakeEntity::new(
                rival_spawn_head(),
                Direction::Left,
                init_tick * 1.04,
                true,
            ))
        } else {
            None
        };

        let mut game = Self {
            player,
            rival,
            map,
            map_version,
            food: None,
            bonus_food: None,
            powerup: None,
            powerup_spawn_timer: rand::gen_range(POWERUP_SPAWN_MIN, POWERUP_SPAWN_MAX),
            slowmo_timer: 0.0,
            slowmo_by_player: true,
            best_score,
            vs_ai_wins,
            speed_preset,
            wall_mode,
            game_mode,
            map_mode,
            postfx_mode,
            lighting_enabled,
            theme,
            state,
            outcome: None,
            ai_enabled,
            ai: Autopilot::new(),
            fx: FxSystem::new(),
            spring_grid: SpringGrid::new(),
        };

        game.food = game.spawn_free_cell();
        game.refresh_ai_paths();
        game
    }

    fn save_state(&self, muted: bool) {
        SaveData {
            best_score: self.best_score,
            vs_ai_wins: self.vs_ai_wins,
            speed_preset: self.speed_preset,
            wall_mode: self.wall_mode,
            game_mode: self.game_mode,
            map_mode: self.map_mode,
            postfx_mode: self.postfx_mode,
            theme: self.theme.id,
            lighting_enabled: self.lighting_enabled,
            muted,
        }
        .save();
    }

    pub fn start_new_run(&mut self) {
        let next_ver = self.map_version.wrapping_add(1);
        *self = Self::build(
            self.best_score,
            self.vs_ai_wins,
            self.speed_preset,
            self.wall_mode,
            self.game_mode,
            self.map_mode,
            self.postfx_mode,
            self.lighting_enabled,
            self.theme.clone(),
            self.ai_enabled,
            GameState::Playing,
            next_ver,
        );
        self.player.tick_progress = 0.96;
        if let Some(rival) = &mut self.rival {
            rival.tick_progress = 0.96;
        }
        self.spring_grid.reset();
        self.spring_grid
            .apply_explosive_force(cell_center(self.player.head()), 18.0, 4.0);
    }

    fn rebuild_menu_preview(&mut self) {
        let next_ver = self.map_version.wrapping_add(1);
        *self = Self::build(
            self.best_score,
            self.vs_ai_wins,
            self.speed_preset,
            self.wall_mode,
            self.game_mode,
            self.map_mode,
            self.postfx_mode,
            self.lighting_enabled,
            self.theme.clone(),
            self.ai_enabled,
            GameState::Menu,
            next_ver,
        );
    }

    pub fn slowmo_factor(&self) -> f32 {
        if self.slowmo_timer <= 0.0 {
            0.0
        } else {
            self.slowmo_timer.min(0.8) / 0.8
        }
    }

    fn is_cell_occupied(&self, p: Point) -> bool {
        if self.map.is_obstacle(p) || self.map.is_portal(p) {
            return true;
        }
        if Some(p) == self.food
            || self.bonus_food.as_ref().is_some_and(|b| b.pos == p)
            || self.powerup.as_ref().is_some_and(|u| u.pos == p)
        {
            return true;
        }
        if self.player.body.contains(&p) {
            return true;
        }
        if self.rival.as_ref().is_some_and(|r| r.body.contains(&p)) {
            return true;
        }
        false
    }

    fn spawn_free_cell(&self) -> Option<Point> {
        let mut free = Vec::with_capacity((GRID_WIDTH * GRID_HEIGHT) as usize);
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let p = Point::new(x, y);
                if !self.is_cell_occupied(p) {
                    free.push(p);
                }
            }
        }
        if free.is_empty() {
            None
        } else {
            Some(free[rand::gen_range(0, free.len())])
        }
    }

    fn refresh_ai_paths(&mut self) {
        let bonus_pos = self.bonus_food.as_ref().map(|b| b.pos);
        let powerup_pos = self.powerup.as_ref().map(|u| u.pos);

        if self.ai_enabled {
            let q = AiQuery {
                snake: &self.player.body,
                other_snake: self.rival.as_ref().map(|r| &r.body),
                map: &self.map,
                food: self.food,
                bonus: bonus_pos,
                powerup: powerup_pos,
                wall_mode: self.wall_mode,
                phase_timer: self.player.phase_timer,
            };
            self.player.ai_path = self.ai.plan_path(&q, 28);
        } else {
            self.player.ai_path.clear();
        }

        if let Some(rival) = &mut self.rival {
            let q = AiQuery {
                snake: &rival.body,
                other_snake: Some(&self.player.body),
                map: &self.map,
                food: self.food,
                bonus: bonus_pos,
                powerup: powerup_pos,
                wall_mode: self.wall_mode,
                phase_timer: rival.phase_timer,
            };
            rival.ai_path = self.ai.plan_path(&q, 18);
        }
    }

    fn queue_player_direction(&mut self, dir: Direction, audio: &AudioBank) {
        if self.player.input_queue.len() >= 2 {
            return;
        }
        let reference = self
            .player
            .input_queue
            .back()
            .copied()
            .unwrap_or(self.player.direction);
        if dir != reference && !dir.is_opposite(reference) {
            self.player.input_queue.push_back(dir);
            audio.play(&audio.turn, 0.12);
        }
    }

    pub fn handle_input(&mut self, audio: &mut AudioBank) {
        if is_key_pressed(KeyCode::M) {
            audio.muted = !audio.muted;
            self.save_state(audio.muted);
        }

        if is_key_pressed(KeyCode::F) {
            self.postfx_mode = self.postfx_mode.next();
            audio.play(&audio.toggle, 0.25);
            self.save_state(audio.muted);
        }

        if is_key_pressed(KeyCode::T) {
            let next_theme = self.theme.id.next();
            self.theme.set_theme(next_theme);
            audio.play(&audio.toggle, 0.25);
            self.save_state(audio.muted);
            self.spring_grid
                .apply_explosive_force(vec2(10.0, 10.0), 22.0, 8.0);
        }

        if is_key_pressed(KeyCode::L) {
            self.lighting_enabled = !self.lighting_enabled;
            audio.play(&audio.toggle, 0.24);
            self.save_state(audio.muted);
        }

        if is_key_pressed(KeyCode::B) {
            self.ai_enabled = !self.ai_enabled;
            self.player.input_queue.clear();
            self.refresh_ai_paths();
            audio.play(&audio.toggle, 0.30);
        }

        match self.state {
            GameState::Menu => {
                let mut changed = false;
                let mut rebuild = false;

                if is_key_pressed(KeyCode::Key1) {
                    self.speed_preset = SpeedPreset::Chill;
                    changed = true;
                } else if is_key_pressed(KeyCode::Key2) {
                    self.speed_preset = SpeedPreset::Classic;
                    changed = true;
                } else if is_key_pressed(KeyCode::Key3) {
                    self.speed_preset = SpeedPreset::Turbo;
                    changed = true;
                } else if is_key_pressed(KeyCode::V) {
                    self.game_mode = self.game_mode.toggle();
                    changed = true;
                    rebuild = true;
                } else if is_key_pressed(KeyCode::G) {
                    self.map_mode = self.map_mode.next();
                    changed = true;
                    rebuild = true;
                } else if is_key_pressed(KeyCode::Tab) {
                    self.wall_mode = self.wall_mode.toggle();
                    changed = true;
                    rebuild = true;
                } else if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                    self.start_new_run();
                }

                if changed {
                    audio.play(&audio.toggle, 0.22);
                    self.save_state(audio.muted);
                    if rebuild {
                        self.rebuild_menu_preview();
                    }
                }
            }
            GameState::Playing => {
                if is_key_pressed(KeyCode::Space)
                    || is_key_pressed(KeyCode::P)
                    || is_key_pressed(KeyCode::Escape)
                {
                    self.state = GameState::Paused;
                    self.player.boosting = false;
                    return;
                }
                if is_key_pressed(KeyCode::R) {
                    self.start_new_run();
                    return;
                }

                self.player.boosting =
                    is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);

                if !self.ai_enabled {
                    if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
                        self.queue_player_direction(Direction::Up, audio);
                    }
                    if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
                        self.queue_player_direction(Direction::Down, audio);
                    }
                    if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
                        self.queue_player_direction(Direction::Left, audio);
                    }
                    if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
                        self.queue_player_direction(Direction::Right, audio);
                    }
                }
            }
            GameState::Paused => {
                if is_key_pressed(KeyCode::Space)
                    || is_key_pressed(KeyCode::P)
                    || is_key_pressed(KeyCode::Escape)
                {
                    self.state = GameState::Playing;
                } else if is_key_pressed(KeyCode::R) {
                    self.start_new_run();
                } else if is_key_pressed(KeyCode::Tab) {
                    self.rebuild_menu_preview();
                }
            }
            GameState::GameOver | GameState::Won => {
                if is_key_pressed(KeyCode::Space)
                    || is_key_pressed(KeyCode::Enter)
                    || is_key_pressed(KeyCode::R)
                {
                    self.start_new_run();
                } else if is_key_pressed(KeyCode::Tab) || is_key_pressed(KeyCode::Escape) {
                    self.rebuild_menu_preview();
                }
            }
        }
    }

    pub fn update(&mut self, dt: f32, audio: &AudioBank) {
        let dt = dt.min(0.08);
        self.fx.update(dt);
        self.spring_grid.update(dt);

        let target_heat = if self.state == GameState::Playing {
            (self.player.combo.saturating_sub(1) as f32 / (MAX_COMBO - 1) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.theme.update(dt, target_heat);

        if self.state != GameState::Playing {
            return;
        }

        if self.slowmo_timer > 0.0 {
            self.slowmo_timer = (self.slowmo_timer - dt).max(0.0);
        }

        if let Some(bonus) = &mut self.bonus_food {
            bonus.ttl -= dt;
            if bonus.ttl <= 0.0 {
                self.bonus_food = None;
                self.refresh_ai_paths();
            }
        }

        if let Some(pu) = &mut self.powerup {
            pu.ttl -= dt;
            if pu.ttl <= 0.0 {
                self.powerup = None;
                self.powerup_spawn_timer = rand::gen_range(POWERUP_SPAWN_MIN, POWERUP_SPAWN_MAX);
                self.refresh_ai_paths();
            }
        } else {
            self.powerup_spawn_timer -= dt;
            if self.powerup_spawn_timer <= 0.0 {
                if let Some(pos) = self.spawn_free_cell() {
                    let kind = PowerUpKind::random();
                    self.powerup = Some(PowerUpItem {
                        pos,
                        kind,
                        ttl: POWERUP_LIFETIME,
                        max_ttl: POWERUP_LIFETIME,
                    });
                    self.fx.spawn_shockwave(
                        vec2(pos.x as f32, pos.y as f32),
                        2.2,
                        0.42,
                        kind.color(),
                    );
                    self.spring_grid
                        .apply_explosive_force(cell_center(pos), 20.0, 3.6);
                    self.refresh_ai_paths();
                }
                self.powerup_spawn_timer = rand::gen_range(POWERUP_SPAWN_MIN, POWERUP_SPAWN_MAX);
            }
        }

        let boost_col = self.theme.active.boost_head;
        let rival_col = self.theme.active.rival_head;

        let player_pull = update_snake_timers(
            &mut self.player,
            &self.map,
            dt,
            &mut self.fx,
            &mut self.spring_grid,
            boost_col,
        );
        if player_pull {
            self.apply_magnet_pull(self.player.head());
        }

        let rival_pull = if let Some(rival) = &mut self.rival {
            update_snake_timers(
                rival,
                &self.map,
                dt,
                &mut self.fx,
                &mut self.spring_grid,
                rival_col,
            )
        } else {
            false
        };
        if rival_pull {
            if let Some(head) = self.rival.as_ref().map(SnakeEntity::head) {
                self.apply_magnet_pull(head);
            }
        }

        let (player_time_scale, rival_time_scale) = if self.slowmo_timer > 0.0 {
            if self.game_mode == GameMode::Solo {
                (0.54, 0.54)
            } else if self.slowmo_by_player {
                (0.84, 0.48)
            } else {
                (0.56, 0.84)
            }
        } else {
            (1.0, 1.0)
        };

        let player_boost = if self.player.boosting {
            if self.ai_enabled {
                AI_BOOST_MULTIPLIER
            } else {
                BOOST_MULTIPLIER
            }
        } else {
            1.0
        };

        self.player.tick_progress +=
            (dt * player_boost * player_time_scale) / self.player.tick_duration;

        while self.player.tick_progress >= 1.0 && self.state == GameState::Playing {
            self.player.tick_progress -= 1.0;
            self.step_snake(true, audio);
        }

        if let Some(rival) = &mut self.rival {
            let rival_boost = if self.ai_enabled && self.player.boosting {
                AI_BOOST_MULTIPLIER
            } else {
                1.0
            };
            rival.tick_progress += (dt * rival_boost * rival_time_scale) / rival.tick_duration;
        }

        while self.rival.as_ref().is_some_and(|r| r.tick_progress >= 1.0)
            && self.state == GameState::Playing
        {
            if let Some(rival) = &mut self.rival {
                rival.tick_progress -= 1.0;
            }
            self.step_snake(false, audio);
        }
    }

    fn apply_magnet_pull(&mut self, head: Point) {
        if let Some(food) = self.food {
            if let Some(pulled) = self.pull_point_toward(food, head) {
                self.food = Some(pulled);
                self.fx.spawn_burst(
                    vec2(pulled.x as f32, pulled.y as f32),
                    4,
                    PowerUpKind::Magnet.color(),
                    1.5,
                );
                self.spring_grid
                    .apply_explosive_force(cell_center(pulled), -10.0, 2.2);
            }
        }
        if let Some(bonus_pos) = self.bonus_food.as_ref().map(|b| b.pos) {
            if let Some(pulled) = self.pull_point_toward(bonus_pos, head) {
                if let Some(bonus) = &mut self.bonus_food {
                    bonus.pos = pulled;
                }
            }
        }
    }

    fn pull_point_toward(&self, item: Point, target: Point) -> Option<Point> {
        let cur_dist = manhattan_dist(item, target, self.wall_mode);
        if !(2..=MAGNET_RANGE).contains(&cur_dist) {
            return None;
        }

        let mut best: Option<(i32, Point)> = None;
        for dir in Direction::ALL {
            let Some(next) = step_point(item, dir, self.wall_mode) else {
                continue;
            };
            if self.is_cell_occupied(next) {
                continue;
            }
            let d = manhattan_dist(next, target, self.wall_mode);
            if d < cur_dist && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, next));
            }
        }
        best.map(|(_, p)| p)
    }

    fn step_snake(&mut self, is_player: bool, audio: &AudioBank) {
        let chosen_dir = if is_player {
            if self.ai_enabled {
                let q = AiQuery {
                    snake: &self.player.body,
                    other_snake: self.rival.as_ref().map(|r| &r.body),
                    map: &self.map,
                    food: self.food,
                    bonus: self.bonus_food.as_ref().map(|b| b.pos),
                    powerup: self.powerup.as_ref().map(|u| u.pos),
                    wall_mode: self.wall_mode,
                    phase_timer: self.player.phase_timer,
                };
                self.ai.choose_direction(&q)
            } else {
                self.player.input_queue.pop_front()
            }
        } else if let Some(rival) = &self.rival {
            let q = AiQuery {
                snake: &rival.body,
                other_snake: Some(&self.player.body),
                map: &self.map,
                food: self.food,
                bonus: self.bonus_food.as_ref().map(|b| b.pos),
                powerup: self.powerup.as_ref().map(|u| u.pos),
                wall_mode: self.wall_mode,
                phase_timer: rival.phase_timer,
            };
            self.ai.choose_direction(&q)
        } else {
            return;
        };

        let (head, dir, phase_active, mover_len, mover_boosting) = if is_player {
            if let Some(d) = chosen_dir {
                self.player.direction = d;
            }
            (
                self.player.head(),
                self.player.direction,
                self.player.phase_timer > 0.0,
                self.player.body.len(),
                self.player.boosting,
            )
        } else {
            let rival = self.rival.as_mut().expect("rival exists");
            if let Some(d) = chosen_dir {
                rival.direction = d;
            }
            (
                rival.head(),
                rival.direction,
                rival.phase_timer > 0.0,
                rival.body.len(),
                rival.boosting,
            )
        };

        let Some((next_head, used_portal)) = self.map.step(head, dir, self.wall_mode) else {
            self.handle_snake_crash(is_player, head, audio);
            return;
        };

        if !phase_active && self.map.is_obstacle(next_head) {
            self.handle_snake_crash(is_player, head, audio);
            return;
        }

        let ate_food = self.food == Some(next_head);
        let ate_bonus = self.bonus_food.as_ref().is_some_and(|b| b.pos == next_head);
        let ate_powerup = self
            .powerup
            .as_ref()
            .filter(|u| u.pos == next_head)
            .map(|u| u.kind);
        let will_grow = ate_food || ate_bonus;

        if !phase_active {
            let body = if is_player {
                &self.player.body
            } else {
                &self.rival.as_ref().expect("rival exists").body
            };
            let check_len = if will_grow {
                body.len()
            } else {
                body.len().saturating_sub(1)
            };
            if body.iter().take(check_len).any(|&seg| seg == next_head) {
                self.handle_snake_crash(is_player, next_head, audio);
                return;
            }
        }

        let other_info = if is_player {
            self.rival.as_ref().map(|r| {
                (
                    r.head(),
                    r.body.len(),
                    r.phase_timer > 0.0,
                    r.body.contains(&next_head),
                )
            })
        } else {
            Some((
                self.player.head(),
                self.player.body.len(),
                self.player.phase_timer > 0.0,
                self.player.body.contains(&next_head),
            ))
        };

        if let Some((other_head, other_len, other_phase, hits_other)) = other_info {
            if next_head == other_head {
                if !phase_active && !other_phase {
                    if mover_len > other_len {
                        self.handle_snake_crash(!is_player, other_head, audio);
                        return;
                    } else if mover_len < other_len {
                        self.handle_snake_crash(is_player, next_head, audio);
                        return;
                    } else {
                        self.handle_head_on_draw(next_head, audio);
                        return;
                    }
                }
            } else if hits_other && !phase_active {
                self.handle_snake_crash(is_player, next_head, audio);
                return;
            }
        }

        // Кильватер пружинной сетки от движения головы
        let (dx, dy) = dir.delta();
        self.spring_grid.apply_directional_force(
            cell_center(next_head),
            vec2(dx as f32, dy as f32) * if mover_boosting { 11.5 } else { 5.0 },
            if mover_boosting { 3.0 } else { 2.0 },
        );

        // Эффект порталов и граничного прохода
        if let Some(pid) = used_portal {
            let pair = self.map.portals[pid];
            let entry = if next_head == pair.b { pair.a } else { pair.b };
            self.spring_grid
                .apply_explosive_force(cell_center(entry), -26.0, 3.6);
            self.spring_grid
                .apply_explosive_force(cell_center(next_head), 30.0, 3.8);

            self.fx.spawn_burst(
                vec2(next_head.x as f32, next_head.y as f32),
                12,
                pair.color,
                2.8,
            );
            self.fx.spawn_shockwave(
                vec2(next_head.x as f32, next_head.y as f32),
                1.8,
                0.32,
                pair.color,
            );
            audio.play(&audio.portal, 0.28);
        } else if (next_head.x - head.x).abs() > 1 || (next_head.y - head.y).abs() > 1 {
            self.fx.spawn_burst(
                vec2(next_head.x as f32, next_head.y as f32),
                6,
                self.theme.active.frame_portal_b,
                1.8,
            );
            self.spring_grid
                .apply_explosive_force(cell_center(next_head), 14.0, 2.8);
        }

        let snake = if is_player {
            &mut self.player
        } else {
            self.rival.as_mut().expect("rival exists")
        };
        snake.body.push_front(next_head);
        if will_grow {
            snake.popped_tail = None;
        } else {
            snake.popped_tail = snake.body.pop_back();
        }

        if ate_food {
            self.on_eat_food(is_player, next_head, audio);
            if self.state != GameState::Playing {
                return;
            }
        }

        if ate_bonus {
            self.on_eat_bonus(is_player, next_head, audio);
        }

        if let Some(kind) = ate_powerup {
            self.on_eat_powerup(is_player, next_head, kind, audio);
        }

        self.refresh_ai_paths();
    }

    fn on_eat_food(&mut self, is_player: bool, at: Point, audio: &AudioBank) {
        let speed = self.speed_preset;
        let (gained, combo, apples) = {
            let s = if is_player {
                &mut self.player
            } else {
                self.rival.as_mut().expect("rival exists")
            };
            s.apples_eaten += 1;
            s.combo = (s.combo + 1).min(MAX_COMBO);
            s.combo_timer = COMBO_WINDOW;
            let gained = 10 * s.combo;
            s.score += gained;
            let base = if s.is_rival { 1.04 } else { 1.0 };
            s.tick_duration = ((speed.initial_tick() - s.apples_eaten as f32 * speed.speed_step())
                .max(speed.min_tick()))
                * base;
            (gained, s.combo, s.apples_eaten)
        };

        if is_player && self.player.score > self.best_score {
            self.best_score = self.player.score;
            self.save_state(audio.muted);
        }

        let pos = vec2(at.x as f32, at.y as f32);
        let burst_color = if !is_player {
            self.theme.active.rival_head
        } else if combo >= 4 {
            self.theme.active.combo_accent
        } else {
            self.theme.active.apple
        };

        self.fx.spawn_burst(pos, 18, burst_color, 3.8);
        self.fx.spawn_shockwave(pos, 2.5, 0.35, burst_color);
        self.spring_grid
            .apply_explosive_force(cell_center(at), 28.0 + combo as f32 * 3.0, 4.4);
        if is_player {
            self.fx.add_shake(2.6, 8.0);
        }

        let label = if combo > 1 {
            format!("+{gained} x{combo}")
        } else {
            format!("+{gained}")
        };
        self.fx.spawn_popup(
            pos,
            label,
            0.85,
            burst_color,
            if combo >= 3 { 24.0 } else { 20.0 },
        );
        audio.play(&audio.eat, if is_player { 0.34 } else { 0.18 });

        self.food = self.spawn_free_cell();
        if self.food.is_none() {
            self.finish_board_full(at, audio);
            return;
        }

        if apples % BONUS_EVERY == 0 && self.bonus_food.is_none() {
            if let Some(bonus_pos) = self.spawn_free_cell() {
                self.bonus_food = Some(BonusFood {
                    pos: bonus_pos,
                    ttl: BONUS_LIFETIME,
                    max_ttl: BONUS_LIFETIME,
                });
                self.fx.spawn_shockwave(
                    vec2(bonus_pos.x as f32, bonus_pos.y as f32),
                    2.0,
                    0.4,
                    self.theme.active.bonus,
                );
                self.spring_grid
                    .apply_explosive_force(cell_center(bonus_pos), 22.0, 3.8);
            }
        }
    }

    fn on_eat_bonus(&mut self, is_player: bool, at: Point, audio: &AudioBank) {
        self.bonus_food = None;
        let gained = {
            let s = if is_player {
                &mut self.player
            } else {
                self.rival.as_mut().expect("rival exists")
            };
            s.combo = (s.combo + 1).min(MAX_COMBO);
            s.combo_timer = COMBO_WINDOW;
            let g = 35 * s.combo;
            s.score += g;
            g
        };

        if is_player && self.player.score > self.best_score {
            self.best_score = self.player.score;
            self.save_state(audio.muted);
        }

        let pos = vec2(at.x as f32, at.y as f32);
        let gold = self.theme.active.bonus;
        self.fx.spawn_burst(pos, 32, gold, 5.2);
        self.fx.spawn_shockwave(pos, 4.0, 0.48, gold);
        self.fx.add_shake(5.0, 10.0);
        self.fx.trigger_flash(gold, 0.14);
        self.spring_grid
            .apply_explosive_force(cell_center(at), 52.0, 6.2);
        self.fx
            .spawn_popup(pos, format!("BONUS +{gained}!"), 1.05, gold, 25.0);
        audio.play(&audio.bonus, 0.40);
    }

    fn on_eat_powerup(&mut self, is_player: bool, at: Point, kind: PowerUpKind, audio: &AudioBank) {
        self.powerup = None;
        self.powerup_spawn_timer = rand::gen_range(POWERUP_SPAWN_MIN, POWERUP_SPAWN_MAX);

        let pos = vec2(at.x as f32, at.y as f32);
        let col = kind.color();
        self.fx.spawn_burst(pos, 26, col, 4.6);
        self.fx.spawn_shockwave(pos, 3.4, 0.45, col);
        self.fx.add_shake(3.5, 9.0);
        self.spring_grid
            .apply_explosive_force(cell_center(at), 44.0, 5.4);

        match kind {
            PowerUpKind::SlowMo => {
                self.slowmo_timer = SLOWMO_DURATION;
                self.slowmo_by_player = is_player;
                self.fx.trigger_flash(col, 0.14);
                self.fx
                    .spawn_popup(pos, "SLOW-MO!".to_owned(), 1.1, col, 24.0);
                audio.play(&audio.slowmo, 0.42);
            }
            PowerUpKind::Phase => {
                let s = if is_player {
                    &mut self.player
                } else {
                    self.rival.as_mut().expect("rival exists")
                };
                s.phase_timer = PHASE_DURATION;
                self.fx.trigger_flash(col, 0.12);
                self.fx
                    .spawn_popup(pos, "PHASE SHIFT!".to_owned(), 1.1, col, 24.0);
                audio.play(&audio.powerup, 0.38);
            }
            PowerUpKind::Magnet => {
                let s = if is_player {
                    &mut self.player
                } else {
                    self.rival.as_mut().expect("rival exists")
                };
                s.magnet_timer = MAGNET_DURATION;
                s.magnet_pull_accum = 0.0;
                self.fx
                    .spawn_popup(pos, "MAGNET!".to_owned(), 1.1, col, 24.0);
                audio.play(&audio.powerup, 0.38);
            }
            PowerUpKind::Scissors => {
                let mut trimmed_cells = Vec::new();
                let bonus_pts = {
                    let s = if is_player {
                        &mut self.player
                    } else {
                        self.rival.as_mut().expect("rival exists")
                    };
                    for _ in 0..5 {
                        if s.body.len() > 4 {
                            if let Some(seg) = s.body.pop_back() {
                                trimmed_cells.push(seg);
                            }
                        }
                    }
                    s.popped_tail = None;
                    let pts = if trimmed_cells.is_empty() {
                        40
                    } else {
                        trimmed_cells.len() as u32 * 25
                    };
                    s.score += pts;
                    pts
                };

                for &seg in &trimmed_cells {
                    self.fx
                        .spawn_burst(vec2(seg.x as f32, seg.y as f32), 10, col, 3.2);
                    self.spring_grid
                        .apply_explosive_force(cell_center(seg), 18.0, 2.8);
                }
                if is_player && self.player.score > self.best_score {
                    self.best_score = self.player.score;
                    self.save_state(audio.muted);
                }

                let text = if trimmed_cells.is_empty() {
                    format!("SNIP +{bonus_pts}")
                } else {
                    format!("TRIM -{}  +{bonus_pts}", trimmed_cells.len())
                };
                self.fx.spawn_popup(pos, text, 1.1, col, 23.0);
                audio.play(&audio.scissors, 0.42);
            }
        }
    }

    fn handle_snake_crash(&mut self, is_player: bool, at: Point, audio: &AudioBank) {
        self.player.boosting = false;
        self.player.tick_progress = 1.0;
        self.player.ai_path.clear();
        if let Some(r) = &mut self.rival {
            r.tick_progress = 1.0;
            r.ai_path.clear();
        }

        let pos = vec2(at.x as f32, at.y as f32);
        self.spring_grid
            .apply_explosive_force(cell_center(at), 68.0, 7.5);

        if is_player {
            self.state = GameState::GameOver;
            self.outcome = Some(if self.game_mode == GameMode::VsAi {
                MatchOutcome::AiWinPlayerCrash
            } else {
                MatchOutcome::SoloCrash
            });
            let red = Color::from_rgba(248, 113, 113, 255);
            self.fx.add_shake(12.0, 12.0);
            self.fx.trigger_flash(red, 0.28);
            self.fx.spawn_burst(pos, 38, red, 5.5);
            self.fx.spawn_shockwave(pos, 3.8, 0.45, red);
            audio.play(&audio.crash, 0.45);
        } else {
            self.state = GameState::Won;
            self.outcome = Some(MatchOutcome::PlayerWinRivalCrash);
            self.vs_ai_wins += 1;
            self.save_state(audio.muted);

            let green = self.theme.active.player_head;
            let orange = self.theme.active.rival_head;
            self.fx.add_shake(9.0, 11.0);
            self.fx.trigger_flash(green, 0.20);
            self.fx.spawn_burst(pos, 42, orange, 5.8);
            self.fx.spawn_shockwave(pos, 4.2, 0.5, green);
            audio.play(&audio.win, 0.45);
        }
    }

    fn handle_head_on_draw(&mut self, at: Point, audio: &AudioBank) {
        self.state = GameState::GameOver;
        self.outcome = Some(MatchOutcome::DrawHeadOn);
        self.player.boosting = false;
        self.player.tick_progress = 1.0;
        if let Some(r) = &mut self.rival {
            r.tick_progress = 1.0;
        }
        let pos = vec2(at.x as f32, at.y as f32);
        let amber = self.theme.active.bonus;
        self.fx.add_shake(12.0, 12.0);
        self.fx.trigger_flash(amber, 0.25);
        self.fx.spawn_burst(pos, 44, amber, 5.8);
        self.fx.spawn_shockwave(pos, 4.2, 0.5, amber);
        self.spring_grid
            .apply_explosive_force(cell_center(at), 72.0, 8.0);
        audio.play(&audio.crash, 0.45);
    }

    fn finish_board_full(&mut self, at: Point, audio: &AudioBank) {
        self.bonus_food = None;
        self.powerup = None;
        self.player.boosting = false;
        self.player.tick_progress = 1.0;
        self.player.ai_path.clear();

        let pos = vec2(at.x as f32, at.y as f32);
        let green = self.theme.active.player_head;
        self.spring_grid
            .apply_explosive_force(cell_center(at), 60.0, 9.0);

        if let Some(rival) = &self.rival {
            if self.player.score > rival.score {
                self.state = GameState::Won;
                self.outcome = Some(MatchOutcome::ScoreWinPlayer);
                self.vs_ai_wins += 1;
                self.save_state(audio.muted);
                self.fx.spawn_burst(pos, 48, green, 6.0);
                audio.play(&audio.win, 0.45);
            } else if rival.score > self.player.score {
                self.state = GameState::GameOver;
                self.outcome = Some(MatchOutcome::ScoreWinAi);
                audio.play(&audio.crash, 0.42);
            } else {
                self.state = GameState::GameOver;
                self.outcome = Some(MatchOutcome::ScoreDraw);
                audio.play(&audio.win, 0.35);
            }
        } else {
            self.state = GameState::Won;
            self.outcome = Some(MatchOutcome::SoloWin);
            self.fx.spawn_burst(pos, 48, green, 6.0);
            audio.play(&audio.win, 0.45);
        }
    }
}

fn update_snake_timers(
    s: &mut SnakeEntity,
    map: &GameMap,
    dt: f32,
    fx: &mut FxSystem,
    grid: &mut SpringGrid,
    trail_col: Color,
) -> bool {
    if s.combo > 0 {
        s.combo_timer -= dt;
        if s.combo_timer <= 0.0 {
            s.combo = 0;
            s.combo_timer = 0.0;
        }
    }

    if s.phase_timer > 0.0 {
        s.phase_timer = (s.phase_timer - dt).max(0.0);
        if s.phase_timer <= 0.0 && map.is_obstacle(s.head()) {
            s.phase_timer = 0.08;
        }
    }

    let mut trigger_magnet = false;
    if s.magnet_timer > 0.0 {
        s.magnet_timer = (s.magnet_timer - dt).max(0.0);
        s.magnet_pull_accum += dt;
        if s.magnet_pull_accum >= 0.24 {
            s.magnet_pull_accum -= 0.24;
            trigger_magnet = true;
        }
    }

    if s.boosting {
        s.boost_trail_timer += dt;
        if s.boost_trail_timer >= 0.032 {
            s.boost_trail_timer = 0.0;
            if let Some(&tail) = s.body.back() {
                fx.spawn_trail(vec2(tail.x as f32, tail.y as f32), trail_col);
                grid.apply_explosive_force(cell_center(tail), 7.5, 2.2);
            }
        }
    }

    trigger_magnet
}
