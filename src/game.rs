use std::collections::VecDeque;

use macroquad::prelude::*;

use crate::ai::Autopilot;
use crate::audio::AudioBank;
use crate::fx::FxSystem;
use crate::storage::SaveData;
use crate::types::{
    AI_BOOST_MULTIPLIER, BONUS_EVERY, BONUS_LIFETIME, BOOST_MULTIPLIER, BonusFood, COMBO_WINDOW,
    Direction, GRID_HEIGHT, GRID_WIDTH, GameState, MAX_COMBO, Point, PostFxMode, SpeedPreset,
    WallMode, step_point,
};

pub struct Game {
    pub snake: VecDeque<Point>,
    pub popped_tail: Option<Point>,
    pub direction: Direction,
    pub input_queue: VecDeque<Direction>,

    pub food: Option<Point>,
    pub bonus_food: Option<BonusFood>,
    pub apples_eaten: u32,

    pub score: u32,
    pub best_score: u32,
    pub combo: u32,
    pub combo_timer: f32,

    pub speed_preset: SpeedPreset,
    pub wall_mode: WallMode,
    pub postfx_mode: PostFxMode,
    pub state: GameState,

    pub tick_progress: f32,
    pub tick_duration: f32,
    pub boosting: bool,
    boost_trail_timer: f32,

    pub ai_enabled: bool,
    pub ai_path: Vec<Point>,
    ai: Autopilot,

    pub fx: FxSystem,
}

impl Game {
    pub fn from_save(save: &SaveData) -> Self {
        Self::build(
            save.best_score,
            save.speed_preset,
            save.wall_mode,
            save.postfx_mode,
            false,
            GameState::Menu,
        )
    }

    fn build(
        best_score: u32,
        speed_preset: SpeedPreset,
        wall_mode: WallMode,
        postfx_mode: PostFxMode,
        ai_enabled: bool,
        state: GameState,
    ) -> Self {
        let cx = GRID_WIDTH / 2;
        let cy = GRID_HEIGHT / 2;

        // Голова смотрит вправо на чётной строке 10 — совпадает с направлением гамильтонова цикла
        let snake = VecDeque::from([
            Point::new(cx, cy),
            Point::new(cx - 1, cy),
            Point::new(cx - 2, cy),
            Point::new(cx - 3, cy),
        ]);

        let mut game = Self {
            snake,
            popped_tail: None,
            direction: Direction::Right,
            input_queue: VecDeque::with_capacity(2),
            food: None,
            bonus_food: None,
            apples_eaten: 0,
            score: 0,
            best_score,
            combo: 0,
            combo_timer: 0.0,
            speed_preset,
            wall_mode,
            postfx_mode,
            state,
            tick_progress: 1.0,
            tick_duration: speed_preset.initial_tick(),
            boosting: false,
            boost_trail_timer: 0.0,
            ai_enabled,
            ai_path: Vec::new(),
            ai: Autopilot::new(),
            fx: FxSystem::new(),
        };
        game.food = game.spawn_free_cell();
        if ai_enabled {
            game.refresh_ai_path();
        }
        game
    }

    fn save_state(&self, muted: bool) {
        SaveData {
            best_score: self.best_score,
            speed_preset: self.speed_preset,
            wall_mode: self.wall_mode,
            postfx_mode: self.postfx_mode,
            muted,
        }
        .save();
    }

    pub fn start_new_run(&mut self) {
        *self = Self::build(
            self.best_score,
            self.speed_preset,
            self.wall_mode,
            self.postfx_mode,
            self.ai_enabled,
            GameState::Playing,
        );
        self.tick_progress = 0.96;
    }

    fn spawn_free_cell(&self) -> Option<Point> {
        let bonus_pos = self.bonus_food.as_ref().map(|b| b.pos);
        let mut free = Vec::with_capacity((GRID_WIDTH * GRID_HEIGHT) as usize);
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let p = Point::new(x, y);
                if Some(p) != self.food && Some(p) != bonus_pos && !self.snake.contains(&p) {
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

    fn refresh_ai_path(&mut self) {
        if self.ai_enabled {
            let bonus_pos = self.bonus_food.as_ref().map(|b| b.pos);
            self.ai_path = self
                .ai
                .plan_path(&self.snake, self.food, bonus_pos, self.wall_mode, 32);
        } else {
            self.ai_path.clear();
        }
    }

    fn queue_direction(&mut self, dir: Direction, audio: &AudioBank) {
        if self.input_queue.len() >= 2 {
            return;
        }
        let reference = self.input_queue.back().copied().unwrap_or(self.direction);
        if dir != reference && !dir.is_opposite(reference) {
            self.input_queue.push_back(dir);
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

        if is_key_pressed(KeyCode::B) {
            self.ai_enabled = !self.ai_enabled;
            self.input_queue.clear();
            self.refresh_ai_path();
            audio.play(&audio.toggle, 0.30);
        }

        match self.state {
            GameState::Menu => {
                let mut changed = false;
                if is_key_pressed(KeyCode::Key1) {
                    self.speed_preset = SpeedPreset::Chill;
                    changed = true;
                } else if is_key_pressed(KeyCode::Key2) {
                    self.speed_preset = SpeedPreset::Classic;
                    changed = true;
                } else if is_key_pressed(KeyCode::Key3) {
                    self.speed_preset = SpeedPreset::Turbo;
                    changed = true;
                } else if is_key_pressed(KeyCode::Tab) {
                    self.wall_mode = self.wall_mode.toggle();
                    changed = true;
                } else if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                    self.start_new_run();
                }

                if changed {
                    audio.play(&audio.toggle, 0.22);
                    self.save_state(audio.muted);
                }
            }
            GameState::Playing => {
                if is_key_pressed(KeyCode::Space)
                    || is_key_pressed(KeyCode::P)
                    || is_key_pressed(KeyCode::Escape)
                {
                    self.state = GameState::Paused;
                    self.boosting = false;
                    return;
                }
                if is_key_pressed(KeyCode::R) {
                    self.start_new_run();
                    return;
                }

                self.boosting = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);

                if !self.ai_enabled {
                    if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
                        self.queue_direction(Direction::Up, audio);
                    }
                    if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
                        self.queue_direction(Direction::Down, audio);
                    }
                    if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
                        self.queue_direction(Direction::Left, audio);
                    }
                    if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
                        self.queue_direction(Direction::Right, audio);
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
                    self.state = GameState::Menu;
                }
            }
            GameState::GameOver | GameState::Won => {
                if is_key_pressed(KeyCode::Space)
                    || is_key_pressed(KeyCode::Enter)
                    || is_key_pressed(KeyCode::R)
                {
                    self.start_new_run();
                } else if is_key_pressed(KeyCode::Tab) || is_key_pressed(KeyCode::Escape) {
                    *self = Self::build(
                        self.best_score,
                        self.speed_preset,
                        self.wall_mode,
                        self.postfx_mode,
                        self.ai_enabled,
                        GameState::Menu,
                    );
                }
            }
        }
    }

    pub fn update(&mut self, dt: f32, audio: &AudioBank) {
        let dt = dt.min(0.08);
        self.fx.update(dt);

        if self.state != GameState::Playing {
            return;
        }

        if self.combo > 0 {
            self.combo_timer -= dt;
            if self.combo_timer <= 0.0 {
                self.combo = 0;
                self.combo_timer = 0.0;
            }
        }

        if let Some(bonus) = &mut self.bonus_food {
            bonus.ttl -= dt;
            if bonus.ttl <= 0.0 {
                self.bonus_food = None;
                self.refresh_ai_path();
            }
        }

        if self.boosting {
            self.boost_trail_timer += dt;
            if self.boost_trail_timer >= 0.032 {
                self.boost_trail_timer = 0.0;
                if let Some(&tail) = self.snake.back() {
                    let trail_col = if self.ai_enabled {
                        Color::from_rgba(167, 139, 250, 220)
                    } else {
                        Color::from_rgba(56, 189, 248, 220)
                    };
                    self.fx
                        .spawn_trail(vec2(tail.x as f32, tail.y as f32), trail_col);
                }
            }
        }

        let speed_mult = if self.boosting {
            if self.ai_enabled {
                AI_BOOST_MULTIPLIER
            } else {
                BOOST_MULTIPLIER
            }
        } else {
            1.0
        };

        self.tick_progress += (dt * speed_mult) / self.tick_duration;

        while self.tick_progress >= 1.0 && self.state == GameState::Playing {
            self.tick_progress -= 1.0;
            self.step(audio);
        }
    }

    fn step(&mut self, audio: &AudioBank) {
        if self.ai_enabled {
            let bonus_pos = self.bonus_food.as_ref().map(|b| b.pos);
            if let Some(ai_dir) =
                self.ai
                    .choose_direction(&self.snake, self.food, bonus_pos, self.wall_mode)
            {
                self.direction = ai_dir;
            }
        } else if let Some(next_dir) = self.input_queue.pop_front() {
            self.direction = next_dir;
        }

        let head = *self.snake.front().expect("snake must have a head");
        let Some(next_head) = step_point(head, self.direction, self.wall_mode) else {
            self.trigger_crash(head, audio);
            return;
        };

        let ate_food = self.food == Some(next_head);
        let ate_bonus = self.bonus_food.as_ref().is_some_and(|b| b.pos == next_head);
        let will_grow = ate_food || ate_bonus;

        let check_len = if will_grow {
            self.snake.len()
        } else {
            self.snake.len() - 1
        };

        if self
            .snake
            .iter()
            .take(check_len)
            .any(|&seg| seg == next_head)
        {
            self.trigger_crash(next_head, audio);
            return;
        }

        if (next_head.x - head.x).abs() > 1 || (next_head.y - head.y).abs() > 1 {
            self.fx.spawn_burst(
                vec2(next_head.x as f32, next_head.y as f32),
                6,
                Color::from_rgba(56, 189, 248, 255),
                1.8,
            );
        }

        self.snake.push_front(next_head);

        if will_grow {
            self.popped_tail = None;
        } else {
            self.popped_tail = self.snake.pop_back();
        }

        if ate_food {
            self.apples_eaten += 1;
            self.combo = (self.combo + 1).min(MAX_COMBO);
            self.combo_timer = COMBO_WINDOW;

            let gained = 10 * self.combo;
            self.add_score(gained, audio.muted);

            let pos = vec2(next_head.x as f32, next_head.y as f32);
            let burst_color = if self.combo >= 4 {
                Color::from_rgba(251, 191, 36, 255)
            } else {
                Color::from_rgba(251, 113, 133, 255)
            };

            self.fx.spawn_burst(pos, 18, burst_color, 3.8);
            self.fx.spawn_shockwave(pos, 2.6, 0.36, burst_color);
            self.fx.add_shake(2.6, 8.0);

            let label = if self.combo > 1 {
                format!("+{gained} x{}", self.combo)
            } else {
                format!("+{gained}")
            };
            self.fx.spawn_popup(
                pos,
                label,
                0.85,
                burst_color,
                if self.combo >= 3 { 24.0 } else { 20.0 },
            );

            audio.play(&audio.eat, 0.34);

            self.tick_duration = (self.speed_preset.initial_tick()
                - self.apples_eaten as f32 * self.speed_preset.speed_step())
            .max(self.speed_preset.min_tick());

            self.food = self.spawn_free_cell();
            if self.food.is_none() {
                self.bonus_food = None;
                self.ai_path.clear();
                self.state = GameState::Won;
                self.boosting = false;
                self.tick_progress = 1.0;
                self.fx
                    .spawn_burst(pos, 48, Color::from_rgba(52, 211, 153, 255), 6.0);
                audio.play(&audio.win, 0.45);
                return;
            }

            if self.apples_eaten % BONUS_EVERY == 0 && self.bonus_food.is_none() {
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
                        Color::from_rgba(251, 191, 36, 255),
                    );
                }
            }
        }

        if ate_bonus {
            self.bonus_food = None;
            self.combo = (self.combo + 1).min(MAX_COMBO);
            self.combo_timer = COMBO_WINDOW;

            let gained = 35 * self.combo;
            self.add_score(gained, audio.muted);

            let pos = vec2(next_head.x as f32, next_head.y as f32);
            let gold = Color::from_rgba(251, 191, 36, 255);
            self.fx.spawn_burst(pos, 32, gold, 5.2);
            self.fx.spawn_shockwave(pos, 4.0, 0.48, gold);
            self.fx.add_shake(5.5, 10.0);
            self.fx.trigger_flash(gold, 0.16);
            self.fx
                .spawn_popup(pos, format!("BONUS +{gained}!"), 1.05, gold, 25.0);
            audio.play(&audio.bonus, 0.40);
        }

        if self.ai_enabled {
            self.refresh_ai_path();
        }
    }

    fn add_score(&mut self, points: u32, muted: bool) {
        self.score += points;
        if self.score > self.best_score {
            self.best_score = self.score;
            self.save_state(muted);
        }
    }

    fn trigger_crash(&mut self, at: Point, audio: &AudioBank) {
        self.state = GameState::GameOver;
        self.boosting = false;
        self.tick_progress = 1.0;
        self.ai_path.clear();

        let red = Color::from_rgba(248, 113, 113, 255);
        self.fx.add_shake(12.0, 12.0);
        self.fx.trigger_flash(red, 0.28);
        self.fx
            .spawn_burst(vec2(at.x as f32, at.y as f32), 36, red, 5.5);
        self.fx
            .spawn_shockwave(vec2(at.x as f32, at.y as f32), 3.8, 0.45, red);
        audio.play(&audio.crash, 0.45);
    }
}
