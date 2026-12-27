use std::collections::VecDeque;

use glam::{Vec2, vec2};

use crate::ai::{AiQuery, Autopilot};
use crate::audio::{AudioEngine, SfxKind};
use crate::fx::FxSystem;
use crate::grid::SpringGrid;
use crate::i18n::{
    boost_pad_popup, event_drone_label, event_pulse_label, near_miss_popup, perk_title,
    powerup_label, synergy_title,
};
use crate::map::{GameMap, LaserState, player_spawn_head, rival_spawn_head};
use crate::replay::{GhostRunner, ReplayPlayer, ReplayRecorder};
use crate::rng::DetRng;
use crate::roguelite::{ArenaEventController, ArenaEventKind, unlock_new_synergies};
use crate::storage::SaveData;
use crate::theme::ThemeController;
use crate::types::{
    AI_BOOST_MULTIPLIER, AiStrategy, BONUS_EVERY, BONUS_LIFETIME, BOOST_MULTIPLIER,
    BOOST_PAD_DURATION, BOOST_PAD_MULT, BOOST_PAD_SCORE, BonusFood, COMBO_WINDOW,
    COUNTDOWN_DURATION, Color, DailyChallengeInfo, DebugOverlay, Direction, GRID_HEIGHT,
    GRID_WIDTH, GameMode, GameState, HITSTOP_BONUS, HITSTOP_CRASH, HITSTOP_SYNERGY, Lang,
    MAGNET_DURATION, MAGNET_RANGE, MAX_COMBO, MapMode, MatchOutcome, NEAR_MISS_COMBO_BONUS,
    NEAR_MISS_COOLDOWN, NEAR_MISS_SCORE, PHASE_DURATION, POWERUP_LIFETIME, POWERUP_SPAWN_MAX,
    POWERUP_SPAWN_MIN, PerkKind, PerkRarity, Point, PostFxMode, PowerUpItem, PowerUpKind,
    ROGUELITE_WAVE_APPLES, ReplayData, ReplayInput, RogueliteMods, RunSample, RunStats,
    SLOWMO_DURATION, SpeedPreset, TOTAL_CELLS, WallMode, manhattan_dist, step_point,
};

pub const FIXED_DT: f32 = 1.0 / 60.0;

pub(crate) fn cell_center(p: Point) -> Vec2 {
    vec2(p.x as f32 + 0.5, p.y as f32 + 0.5)
}

#[derive(Clone, Copy, Debug)]
pub struct Spring1D {
    pub value: f32,
    pub vel: f32,
    pub target: f32,
}

impl Spring1D {
    pub const fn settled(v: f32) -> Self {
        Self {
            value: v,
            vel: 0.0,
            target: v,
        }
    }

    pub fn impulse(&mut self, start_val: f32, target: f32, init_vel: f32) {
        self.value = start_val;
        self.target = target;
        self.vel = init_vel;
    }

    pub fn update(&mut self, dt: f32, stiffness: f32, damping: f32) {
        let force = (self.target - self.value) * stiffness;
        self.vel += force * dt;
        self.vel *= (-damping * dt).exp();
        self.value += self.vel * dt;
    }
}

#[derive(Clone, Debug)]
pub struct UiAnimState {
    pub overlay: Spring1D,
    pub cards: [Spring1D; 3],
    pub click_pulse: f32,
    pub toast: Option<(String, f32)>,
    pub hovered_id: Option<u32>,
}

impl Default for UiAnimState {
    fn default() -> Self {
        Self {
            overlay: Spring1D::settled(1.0),
            cards: [Spring1D::settled(1.0); 3],
            click_pulse: 0.0,
            toast: None,
            hovered_id: None,
        }
    }
}

impl UiAnimState {
    pub fn trigger_overlay(&mut self, with_cards: bool) {
        self.overlay.impulse(0.0, 1.0, 2.2);
        self.hovered_id = None;
        if with_cards {
            for (i, card) in self.cards.iter_mut().enumerate() {
                card.impulse(-0.28 * i as f32, 1.0, 1.6);
            }
        }
    }

    pub fn trigger_click(&mut self) {
        self.click_pulse = 1.0;
    }

    pub fn show_toast(&mut self, msg: String) {
        self.toast = Some((msg, 2.6));
    }

    pub fn update(&mut self, dt: f32) {
        self.overlay.update(dt, 185.0, 16.0);
        for card in &mut self.cards {
            card.update(dt, 165.0, 14.5);
        }
        self.click_pulse = (self.click_pulse - dt * 6.5).max(0.0);
        if let Some((_, ttl)) = &mut self.toast {
            *ttl -= dt;
            if *ttl <= 0.0 {
                self.toast = None;
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MenuConfig {
    pub game_mode: GameMode,
    pub map_mode: MapMode,
    pub wall_mode: WallMode,
    pub speed_preset: SpeedPreset,
    pub lasers_enabled: bool,
    pub ai_enabled: bool,
    pub ai_strategy: AiStrategy,
    pub ai2_strategy: AiStrategy,
}

pub struct SnakeEntity {
    pub body: VecDeque<Point>,
    pub popped_tail: Option<Point>,
    pub direction: Direction,
    pub input_queue: VecDeque<Direction>,
    pub last_portal_id: Option<usize>,

    pub score: u32,
    pub apples_eaten: u32,
    pub combo: u32,
    pub combo_timer: f32,

    pub tick_progress: f32,
    pub tick_duration: f32,
    pub boosting: bool,
    pub boost_trail_timer: f32,
    pub boost_pad_timer: f32,
    pub near_miss_cooldown: f32,

    pub phase_timer: f32,
    pub magnet_timer: f32,
    pub magnet_pull_accum: f32,

    /// Нормализованные позиции `0.0..=1.0` энергетических импульсов Digestive Pulse от головы к хвосту.
    pub pulses: Vec<f32>,
    pub ai_path: Vec<Point>,
    pub is_rival: bool,
    pub is_human_p2: bool,
}

impl SnakeEntity {
    fn new(
        head: Point,
        direction: Direction,
        initial_tick: f32,
        is_rival: bool,
        is_human_p2: bool,
    ) -> Self {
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
            last_portal_id: None,
            score: 0,
            apples_eaten: 0,
            combo: 0,
            combo_timer: 0.0,
            tick_progress: 1.0,
            tick_duration: initial_tick,
            boosting: false,
            boost_trail_timer: 0.0,
            boost_pad_timer: 0.0,
            near_miss_cooldown: 0.0,
            phase_timer: 0.0,
            magnet_timer: 0.0,
            magnet_pull_accum: 0.0,
            pulses: Vec::with_capacity(8),
            ai_path: Vec::new(),
            is_rival,
            is_human_p2,
        }
    }

    pub fn head(&self) -> Point {
        self.body.front().copied().unwrap_or(Point::new(0, 0))
    }

    pub fn planned_direction(&self) -> Direction {
        self.input_queue.front().copied().unwrap_or(self.direction)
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

    pub save: SaveData,
    pub speed_preset: SpeedPreset,
    pub wall_mode: WallMode,
    pub game_mode: GameMode,
    pub map_mode: MapMode,
    pub postfx_mode: PostFxMode,
    pub lighting_enabled: bool,
    pub lasers_enabled: bool,
    pub ai_strategy: AiStrategy,
    pub ai2_strategy: AiStrategy,
    pub spectator_speed: f32,
    pub daily_info: DailyChallengeInfo,
    pub theme: ThemeController,
    pub state: GameState,
    pub outcome: Option<MatchOutcome>,

    pub ai_enabled: bool,
    pub ai: Autopilot,
    pub ai2: Autopilot,
    pub fx: FxSystem,
    pub spring_grid: SpringGrid,
    pub shake_offset: Vec2,

    pub rng: DetRng,
    pub sim_tick: u64,
    sim_accum: f32,
    pub roguelite: RogueliteMods,
    pub arena_events: ArenaEventController,
    pub stats: RunStats,

    pub recorder: ReplayRecorder,
    pub last_replay: Option<ReplayData>,
    pub replay_player: Option<ReplayPlayer>,
    pub ghost: GhostRunner,
    pub debug: DebugOverlay,
    pub gamepad_connected: bool,
    pub ui_anim: UiAnimState,
    pub leaderboard_scroll: usize,
    pub(crate) settings_return_state: GameState,
    pub(crate) help_return_state: GameState,

    /// Микропауза симуляции (35–55 мс) для тактильного ощущения ударов, бонусов и синергий.
    pub hitstop_timer: f32,
    /// Короткий обратный отсчёт (`0.8s`) при старте забега, выходе из паузы и после перка.
    pub countdown_timer: f32,
    last_countdown_step: u8,

    pub(crate) prev_p1_boost: bool,
    pub(crate) prev_p2_boost: bool,
    laser_warned: Vec<bool>,
    replay_perk_pending: bool,
    pub(crate) saved_menu_config: Option<MenuConfig>,
}

impl Game {
    pub fn from_save(save: SaveData) -> Self {
        let seed = DetRng::from_time_seed().seed();
        let daily_info = DailyChallengeInfo::today();
        let mut g = Self::build(
            save.clone(),
            save.speed_preset,
            save.wall_mode,
            save.game_mode,
            save.map_mode,
            save.postfx_mode,
            save.lighting_enabled,
            save.lasers_enabled,
            save.ai_strategy,
            save.ai2_strategy,
            4.0,
            daily_info,
            ThemeController::new(save.theme),
            save.game_mode.is_ai_spectator(),
            GameState::Menu,
            1,
            seed,
            None,
            None,
            None,
            DebugOverlay::default(),
            None,
        );
        g.ui_anim.trigger_overlay(false);
        g
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        save: SaveData,
        speed_preset: SpeedPreset,
        wall_mode: WallMode,
        game_mode: GameMode,
        map_mode: MapMode,
        postfx_mode: PostFxMode,
        lighting_enabled: bool,
        lasers_enabled: bool,
        ai_strategy: AiStrategy,
        ai2_strategy: AiStrategy,
        spectator_speed: f32,
        daily_info: DailyChallengeInfo,
        theme: ThemeController,
        ai_enabled: bool,
        state: GameState,
        map_version: u64,
        seed: u64,
        last_replay: Option<ReplayData>,
        replay_player: Option<ReplayPlayer>,
        ghost_override: Option<ReplayData>,
        debug: DebugOverlay,
        saved_menu_config: Option<MenuConfig>,
    ) -> Self {
        let mut rng = DetRng::from_seed(seed);
        let eff_ai = if game_mode.is_ai_spectator() {
            true
        } else if matches!(game_mode, GameMode::Local2P | GameMode::Daily) {
            false
        } else {
            ai_enabled
        };

        let map = GameMap::generate(map_mode, wall_mode, game_mode, lasers_enabled, &mut rng);
        let init_tick = speed_preset.initial_tick();

        let p1_spawn = player_spawn_head(game_mode, map_mode);
        let player = SnakeEntity::new(p1_spawn, Direction::Right, init_tick, false, false);

        let rival = match game_mode {
            GameMode::VsAi => Some(SnakeEntity::new(
                rival_spawn_head(),
                Direction::Left,
                init_tick * 1.04,
                true,
                false,
            )),
            GameMode::AiSpectator => Some(SnakeEntity::new(
                rival_spawn_head(),
                Direction::Left,
                init_tick,
                true,
                false,
            )),
            GameMode::Local2P => Some(SnakeEntity::new(
                rival_spawn_head(),
                Direction::Left,
                init_tick,
                true,
                true,
            )),
            GameMode::Solo | GameMode::Roguelite | GameMode::Daily => None,
        };

        let ai = Autopilot::new(&mut rng, Some(&player.body));
        let ai2 = Autopilot::new(&mut rng, rival.as_ref().map(|r| &r.body));
        let powerup_spawn_timer = rng.f32_range(POWERUP_SPAWN_MIN, POWERUP_SPAWN_MAX);
        let daily_date = if game_mode == GameMode::Daily {
            Some(daily_info.date_key.clone())
        } else {
            None
        };
        let recorder = ReplayRecorder::new(
            seed,
            game_mode,
            map_mode,
            wall_mode,
            speed_preset,
            lasers_enabled,
            eff_ai,
            ai_strategy,
            ai2_strategy,
            daily_date,
        );

        let key = SaveData::mode_key(
            game_mode,
            map_mode,
            speed_preset,
            wall_mode,
            eff_ai,
            lasers_enabled,
        );
        let ghost_src = ghost_override.as_ref().or_else(|| {
            if game_mode == GameMode::Daily {
                save.daily_replays.get(&daily_info.date_key)
            } else {
                save.best_replays.get(&key)
            }
        });
        let ghost = if replay_player.is_none() && !game_mode.has_second_snake() {
            GhostRunner::from_replay(
                ghost_src,
                p1_spawn,
                seed,
                map_mode,
                lasers_enabled,
                save.settings.ghost_enabled || ghost_override.is_some(),
            )
        } else {
            GhostRunner::empty()
        };

        let laser_warned = vec![false; map.lasers.len()];

        let mut game = Self {
            player,
            rival,
            map,
            map_version,
            food: None,
            bonus_food: None,
            powerup: None,
            powerup_spawn_timer,
            slowmo_timer: 0.0,
            slowmo_by_player: true,
            save,
            speed_preset,
            wall_mode,
            game_mode,
            map_mode,
            postfx_mode,
            lighting_enabled,
            lasers_enabled,
            ai_strategy,
            ai2_strategy,
            spectator_speed,
            daily_info,
            theme,
            state,
            outcome: None,
            ai_enabled: eff_ai,
            ai,
            ai2,
            fx: FxSystem::new(),
            spring_grid: SpringGrid::new(),
            shake_offset: Vec2::ZERO,
            rng,
            sim_tick: 0,
            sim_accum: 0.0,
            roguelite: RogueliteMods::default(),
            arena_events: ArenaEventController::default(),
            stats: RunStats {
                max_length: 4,
                samples: vec![RunSample {
                    elapsed: 0.0,
                    score: 0,
                    speed_cps: 1.0 / init_tick,
                }],
                ..Default::default()
            },
            recorder,
            last_replay,
            replay_player,
            ghost,
            debug,
            gamepad_connected: false,
            ui_anim: UiAnimState::default(),
            leaderboard_scroll: 0,
            settings_return_state: GameState::Menu,
            help_return_state: GameState::Menu,
            hitstop_timer: 0.0,
            countdown_timer: 0.0,
            last_countdown_step: 0,
            prev_p1_boost: false,
            prev_p2_boost: false,
            laser_warned,
            replay_perk_pending: false,
            saved_menu_config,
        };

        game.food = game.spawn_free_cell();
        game.refresh_ai_paths();
        game
    }

    pub fn lang(&self) -> Lang {
        self.save.settings.lang
    }

    pub(crate) fn current_menu_config(&self) -> MenuConfig {
        MenuConfig {
            game_mode: self.game_mode,
            map_mode: self.map_mode,
            wall_mode: self.wall_mode,
            speed_preset: self.speed_preset,
            lasers_enabled: self.lasers_enabled,
            ai_enabled: self.ai_enabled,
            ai_strategy: self.ai_strategy,
            ai2_strategy: self.ai2_strategy,
        }
    }

    pub fn is_sim_running(&self) -> bool {
        match self.state {
            GameState::Playing => true,
            GameState::Replay => self
                .replay_player
                .as_ref()
                .is_some_and(|rp| !rp.paused && !rp.finished),
            _ => false,
        }
    }

    pub fn trigger_countdown(&mut self, audio: &mut AudioEngine) {
        if self.state != GameState::Playing || self.game_mode.is_ai_spectator() {
            self.countdown_timer = 0.0;
            self.last_countdown_step = 0;
            return;
        }
        self.countdown_timer = COUNTDOWN_DURATION;
        self.last_countdown_step = 3;
        self.sim_accum = 0.0;
        audio.play(SfxKind::CountdownTick, 0.28);
    }

    pub fn current_mode_key(&self) -> String {
        SaveData::mode_key(
            self.game_mode,
            self.map_mode,
            self.speed_preset,
            self.wall_mode,
            self.ai_enabled,
            self.lasers_enabled,
        )
    }

    pub fn current_mode_best(&self) -> u32 {
        if self.game_mode == GameMode::Daily {
            self.save.daily_best_for(&self.daily_info.date_key)
        } else {
            self.save.best_score_for(&self.current_mode_key())
        }
    }

    pub fn has_watchable_replay(&self) -> bool {
        self.last_replay.is_some()
            || if self.game_mode == GameMode::Daily {
                self.save
                    .daily_replays
                    .contains_key(&self.daily_info.date_key)
            } else {
                self.save
                    .best_replays
                    .contains_key(&self.current_mode_key())
            }
    }

    pub fn effective_combo_window(&self) -> f32 {
        COMBO_WINDOW + self.roguelite.combo_window_bonus
    }

    pub fn cycle_spectator_speed(&mut self) {
        self.spectator_speed = match self.spectator_speed {
            s if s < 2.0 => 4.0,
            s if s < 6.0 => 8.0,
            s if s < 12.0 => 16.0,
            _ => 1.0,
        };
    }

    pub(crate) fn add_shake_scaled(&mut self, amount: f32, max_shake: f32) {
        let s = self.save.settings.shake_intensity.clamp(0.0, 1.5);
        if s > 0.01 {
            self.fx.add_shake(amount * s, max_shake * s);
        }
    }

    pub(crate) fn persist_settings(&mut self, audio: &AudioEngine) {
        if self.state == GameState::Replay {
            return;
        }
        self.save.speed_preset = self.speed_preset;
        self.save.wall_mode = self.wall_mode;
        self.save.game_mode = self.game_mode;
        self.save.map_mode = self.map_mode;
        self.save.postfx_mode = self.postfx_mode;
        self.save.theme = self.theme.id;
        self.save.ai_strategy = self.ai_strategy;
        self.save.ai2_strategy = self.ai2_strategy;
        self.save.lighting_enabled = self.lighting_enabled;
        self.save.lasers_enabled = self.lasers_enabled;
        self.save.music_enabled = audio.music_enabled;
        self.save.muted = audio.muted;
        self.save.save();
    }

    pub(crate) fn clear_boosts_for_interrupt(&mut self, record: bool) {
        if self.prev_p1_boost || self.player.boosting {
            self.player.boosting = false;
            if self.prev_p1_boost {
                self.prev_p1_boost = false;
                if record {
                    self.recorder
                        .record_event(self.sim_tick, 0, ReplayInput::Boost(false));
                }
            }
        }
        if let Some(rival) = &mut self.rival
            && (self.prev_p2_boost || rival.boosting)
        {
            rival.boosting = false;
            if self.prev_p2_boost {
                self.prev_p2_boost = false;
                if record {
                    self.recorder
                        .record_event(self.sim_tick, 1, ReplayInput::Boost(false));
                }
            }
        }
    }

    pub fn start_new_run(&mut self, audio: &mut AudioEngine) {
        let next_ver = self.map_version.wrapping_add(1);
        let daily_info = DailyChallengeInfo::today();

        let (eff_speed, eff_wall, eff_map, eff_lasers, eff_ai, seed, preserved) =
            if self.game_mode == GameMode::Daily {
                (
                    daily_info.speed_preset,
                    daily_info.wall_mode,
                    daily_info.map_mode,
                    daily_info.lasers_enabled,
                    false,
                    daily_info.seed,
                    self.saved_menu_config
                        .or_else(|| Some(self.current_menu_config())),
                )
            } else {
                let mut seed = DetRng::from_time_seed().seed();
                if self.save.settings.ghost_enabled
                    && self.save.settings.ghost_same_seed
                    && !self.game_mode.has_second_snake()
                    && let Some(rep) = self.save.best_replays.get(&self.current_mode_key())
                {
                    seed = rep.seed;
                }
                (
                    self.speed_preset,
                    self.wall_mode,
                    self.map_mode,
                    self.lasers_enabled,
                    self.ai_enabled || self.game_mode.is_ai_spectator(),
                    seed,
                    self.saved_menu_config,
                )
            };

        *self = Self::build(
            self.save.clone(),
            eff_speed,
            eff_wall,
            self.game_mode,
            eff_map,
            self.postfx_mode,
            self.lighting_enabled,
            eff_lasers,
            self.ai_strategy,
            self.ai2_strategy,
            self.spectator_speed,
            daily_info,
            self.theme.clone(),
            eff_ai,
            GameState::Playing,
            next_ver,
            seed,
            self.last_replay.clone(),
            None,
            None,
            self.debug,
            preserved,
        );
        self.player.tick_progress = 0.96;
        if let Some(rival) = &mut self.rival {
            rival.tick_progress = 0.96;
        }
        self.spring_grid.reset();
        self.spring_grid
            .apply_explosive_force(cell_center(self.player.head()), 18.0, 4.0);
        audio.ensure_music_started();
        self.trigger_countdown(audio);
    }

    /// Запускает гонку с призраком на точной карте (сиде) выбранного реплея из таблицы рекордов.
    pub fn start_ghost_race(&mut self, rep: ReplayData, audio: &mut AudioEngine) {
        let preserved = self
            .saved_menu_config
            .or_else(|| Some(self.current_menu_config()));
        let next_ver = self.map_version.wrapping_add(1);
        let daily_info = DailyChallengeInfo::today();
        let mode = if rep.game_mode.has_second_snake() {
            GameMode::Solo
        } else {
            rep.game_mode
        };

        *self = Self::build(
            self.save.clone(),
            rep.speed_preset,
            rep.wall_mode,
            mode,
            rep.map_mode,
            self.postfx_mode,
            self.lighting_enabled,
            rep.lasers_enabled,
            self.ai_strategy,
            self.ai2_strategy,
            self.spectator_speed,
            daily_info,
            self.theme.clone(),
            false,
            GameState::Playing,
            next_ver,
            rep.seed,
            self.last_replay.clone(),
            None,
            Some(rep),
            self.debug,
            preserved,
        );
        self.player.tick_progress = 0.96;
        self.spring_grid.reset();
        self.spring_grid
            .apply_explosive_force(cell_center(self.player.head()), 20.0, 4.2);
        audio.ensure_music_started();
        self.trigger_countdown(audio);
    }

    pub fn start_replay(&mut self, data: ReplayData, audio: &mut AudioEngine) {
        let preserved_cfg = self
            .saved_menu_config
            .or_else(|| Some(self.current_menu_config()));
        let next_ver = self.map_version.wrapping_add(1);
        let seed = data.seed;
        let gm = data.game_mode;
        let mm = data.map_mode;
        let wm = data.wall_mode;
        let sp = data.speed_preset;
        let lasers = data.lasers_enabled;
        let ai_on = data.ai_enabled;
        let ai_strat = data.ai_strategy;
        let ai2_strat = data.ai2_strategy;
        let daily_info = DailyChallengeInfo::today();
        let player = ReplayPlayer::new(data.clone());

        *self = Self::build(
            self.save.clone(),
            sp,
            wm,
            gm,
            mm,
            self.postfx_mode,
            self.lighting_enabled,
            lasers,
            ai_strat,
            ai2_strat,
            self.spectator_speed,
            daily_info,
            self.theme.clone(),
            ai_on,
            GameState::Replay,
            next_ver,
            seed,
            Some(data),
            Some(player),
            None,
            self.debug,
            preserved_cfg,
        );
        self.player.tick_progress = 0.96;
        if let Some(rival) = &mut self.rival {
            rival.tick_progress = 0.96;
        }
        audio.ensure_music_started();
    }

    pub fn seek_replay(&mut self, target_tick: u64, audio: &mut AudioEngine) {
        let Some(rp) = &self.replay_player else {
            return;
        };
        let data = rp.data.clone();
        let was_paused = rp.paused;
        let old_speed = rp.speed;
        let clamped = target_tick.min(data.total_ticks);

        self.start_replay(data, audio);
        if let Some(rp_new) = &mut self.replay_player {
            rp_new.paused = false;
            rp_new.finished = false;
            rp_new.speed = old_speed;
        }

        while self.sim_tick < clamped && self.is_sim_running() {
            self.fixed_step(audio, true);
        }

        if let Some(rp_new) = &mut self.replay_player {
            if !rp_new.finished {
                rp_new.paused = was_paused;
            }
            rp_new.speed = old_speed;
        }
        self.sim_accum = 0.0;
        self.hitstop_timer = 0.0;
        self.fx = FxSystem::new();
        self.spring_grid.reset();
    }

    pub(crate) fn rebuild_menu_preview(&mut self) {
        if let Some(cfg) = self.saved_menu_config.take() {
            self.game_mode = cfg.game_mode;
            self.map_mode = cfg.map_mode;
            self.wall_mode = cfg.wall_mode;
            self.speed_preset = cfg.speed_preset;
            self.lasers_enabled = cfg.lasers_enabled;
            self.ai_enabled = cfg.ai_enabled;
            self.ai_strategy = cfg.ai_strategy;
            self.ai2_strategy = cfg.ai2_strategy;
        }
        let next_ver = self.map_version.wrapping_add(1);
        let daily_info = DailyChallengeInfo::today();
        let (seed, mm, wm, lasers) = if self.game_mode == GameMode::Daily {
            (
                daily_info.seed,
                daily_info.map_mode,
                daily_info.wall_mode,
                daily_info.lasers_enabled,
            )
        } else {
            (
                DetRng::from_time_seed().seed(),
                self.map_mode,
                self.wall_mode,
                self.lasers_enabled,
            )
        };
        let toast_keep = self.ui_anim.toast.clone();
        *self = Self::build(
            self.save.clone(),
            self.speed_preset,
            wm,
            self.game_mode,
            mm,
            self.postfx_mode,
            self.lighting_enabled,
            lasers,
            self.ai_strategy,
            self.ai2_strategy,
            self.spectator_speed,
            daily_info,
            self.theme.clone(),
            self.ai_enabled,
            GameState::Menu,
            next_ver,
            seed,
            self.last_replay.clone(),
            None,
            None,
            self.debug,
            None,
        );
        self.ui_anim.trigger_overlay(false);
        self.ui_anim.toast = toast_keep;
    }

    pub fn slowmo_factor(&self) -> f32 {
        if self.slowmo_timer <= 0.0 {
            0.0
        } else {
            self.slowmo_timer.min(0.8) / 0.8
        }
    }

    fn is_cell_occupied(&self, p: Point) -> bool {
        if self.map.is_solid(p)
            || self.map.is_portal(p)
            || self.map.is_laser_cell(p)
            || self.arena_events.is_lethal(p)
        {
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

    fn spawn_free_cell(&mut self) -> Option<Point> {
        let mut free = Vec::with_capacity(TOTAL_CELLS);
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
            let idx = self.rng.usize(0..free.len());
            Some(free[idx])
        }
    }

    pub(crate) fn refresh_ai_paths(&mut self) {
        let bonus_pos = self.bonus_food.as_ref().map(|b| b.pos);
        let powerup_pos = self.powerup.as_ref().map(|u| u.pos);
        let rival_phase = self.rival.as_ref().map_or(0.0, |r| r.phase_timer);
        let ev_lethal = self
            .arena_events
            .is_active()
            .then_some(&self.arena_events.lethal_mask);
        let ev_warn = self
            .arena_events
            .is_active()
            .then_some(&self.arena_events.warning_mask);

        if self.ai_enabled {
            let q = AiQuery {
                snake: &self.player.body,
                current_dir: self.player.direction,
                other_snake: self.rival.as_ref().map(|r| &r.body),
                other_dir: self.rival.as_ref().map(|r| r.direction),
                other_phase_timer: rival_phase,
                map: &self.map,
                event_lethal: ev_lethal,
                event_warning: ev_warn,
                food: self.food,
                bonus: bonus_pos,
                powerup: powerup_pos,
                wall_mode: self.wall_mode,
                phase_timer: self.player.phase_timer,
                tick_duration: self.player.tick_duration,
                elapsed: self.stats.elapsed,
                strategy: self.ai_strategy,
                last_portal_id: self.player.last_portal_id,
            };
            self.player.ai_path = self.ai.plan_path(&q, 24);
            self.ai.telemetry.path_len = self.player.ai_path.len();
            if self.debug.enabled && self.debug.board_layer == 2 {
                self.ai.update_debug_heatmap(&q);
            }
        } else {
            self.player.ai_path.clear();
            if self.debug.enabled && self.debug.board_layer == 2 {
                let q = AiQuery {
                    snake: &self.player.body,
                    current_dir: self.player.direction,
                    other_snake: self.rival.as_ref().map(|r| &r.body),
                    other_dir: self.rival.as_ref().map(|r| r.direction),
                    other_phase_timer: rival_phase,
                    map: &self.map,
                    event_lethal: ev_lethal,
                    event_warning: ev_warn,
                    food: self.food,
                    bonus: bonus_pos,
                    powerup: powerup_pos,
                    wall_mode: self.wall_mode,
                    phase_timer: self.player.phase_timer,
                    tick_duration: self.player.tick_duration,
                    elapsed: self.stats.elapsed,
                    strategy: self.ai_strategy,
                    last_portal_id: self.player.last_portal_id,
                };
                self.ai.update_debug_heatmap(&q);
            }
        }

        if let Some(rival) = &mut self.rival {
            if !rival.is_human_p2 {
                let strat = if self.game_mode.is_ai_spectator() {
                    self.ai2_strategy
                } else {
                    self.ai_strategy
                };
                let q = AiQuery {
                    snake: &rival.body,
                    current_dir: rival.direction,
                    other_snake: Some(&self.player.body),
                    other_dir: Some(self.player.direction),
                    other_phase_timer: self.player.phase_timer,
                    map: &self.map,
                    event_lethal: ev_lethal,
                    event_warning: ev_warn,
                    food: self.food,
                    bonus: bonus_pos,
                    powerup: powerup_pos,
                    wall_mode: self.wall_mode,
                    phase_timer: rival.phase_timer,
                    tick_duration: rival.tick_duration,
                    elapsed: self.stats.elapsed,
                    strategy: strat,
                    last_portal_id: rival.last_portal_id,
                };
                rival.ai_path = self.ai2.plan_path(&q, 18);
                self.ai2.telemetry.path_len = rival.ai_path.len();
            } else {
                rival.ai_path.clear();
            }
        }
    }

    pub(crate) fn queue_snake_direction(
        &mut self,
        is_player: bool,
        dir: Direction,
        audio: &mut AudioEngine,
        record: bool,
        silent: bool,
    ) {
        let snake = if is_player {
            &mut self.player
        } else if let Some(r) = &mut self.rival {
            r
        } else {
            return;
        };

        if snake.input_queue.len() >= 2 {
            return;
        }
        let reference = snake.input_queue.back().copied().unwrap_or(snake.direction);
        if dir != reference && !dir.is_opposite(reference) {
            snake.input_queue.push_back(dir);
            if record {
                self.recorder.record_event(
                    self.sim_tick,
                    u8::from(!is_player),
                    ReplayInput::Dir(dir),
                );
            }
            if !silent {
                audio.play(SfxKind::Turn, 0.14);
            }
        }
    }

    pub fn update(&mut self, raw_dt: f32, audio: &mut AudioEngine) {
        // Защита от спирали смерти при лаге/сворачивании
        let dt = raw_dt.clamp(0.0, 0.05);
        self.fx.update(dt);
        self.shake_offset = self.fx.shake_offset();
        self.spring_grid.update(dt);
        self.ui_anim.update(dt);

        let is_active_sim = self.is_sim_running();
        let max_combo_active = self
            .rival
            .as_ref()
            .filter(|r| r.is_human_p2)
            .map_or(self.player.combo, |r| self.player.combo.max(r.combo));

        let target_heat = if is_active_sim {
            (max_combo_active.saturating_sub(1) as f32 / (MAX_COMBO - 1) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.theme.update(dt, target_heat);

        let speed_norm = ((self.speed_preset.initial_tick() - self.player.tick_duration)
            / (self.speed_preset.initial_tick() - self.speed_preset.min_tick()).max(0.001))
        .clamp(0.0, 1.0);
        let is_muffled = matches!(
            self.state,
            GameState::Paused
                | GameState::PerkSelect
                | GameState::Settings
                | GameState::Leaderboard
                | GameState::HowToPlay
        );
        audio.update_music(
            dt,
            is_active_sim,
            is_muffled,
            self.theme.combo_heat,
            speed_norm,
            self.slowmo_factor(),
        );

        // Микропауза симуляции (Hit-stop) не влияет на FX/камеру и детерминизм реплеев
        if self.hitstop_timer > 0.0 {
            self.hitstop_timer = (self.hitstop_timer - dt).max(0.0);
            return;
        }

        // Обратный отсчёт перед движением (только для живой игры, не затрагивает реплеи)
        if self.state == GameState::Playing && self.countdown_timer > 0.0 {
            self.countdown_timer = (self.countdown_timer - dt).max(0.0);
            if self.countdown_timer <= 0.0 {
                self.last_countdown_step = 0;
                audio.play(SfxKind::CountdownGo, 0.34);
            } else {
                let step = ((self.countdown_timer / COUNTDOWN_DURATION) * 3.0).ceil() as u8;
                if step < self.last_countdown_step && step > 0 {
                    self.last_countdown_step = step;
                    audio.play(SfxKind::CountdownTick, 0.28);
                }
            }
            return;
        }

        match self.state {
            GameState::Playing => {
                let speed_mul = if self.game_mode.is_ai_spectator() {
                    self.spectator_speed
                } else {
                    1.0
                };
                self.sim_accum += dt * speed_mul;
                let max_steps = if self.game_mode.is_ai_spectator() {
                    24
                } else {
                    6
                };
                let silent_fast = self.game_mode.is_ai_spectator() && self.spectator_speed >= 8.0;
                let mut steps = 0;
                while self.sim_accum >= FIXED_DT
                    && self.is_sim_running()
                    && self.hitstop_timer <= 0.0
                    && steps < max_steps
                {
                    self.sim_accum -= FIXED_DT;
                    self.fixed_step(audio, silent_fast && steps > 0);
                    steps += 1;
                }
                if !self.is_sim_running() {
                    self.sim_accum = 0.0;
                }
            }
            GameState::Replay => {
                if self.is_sim_running() {
                    let speed = self.replay_player.as_ref().map_or(1.0, |rp| rp.speed);
                    self.sim_accum += dt * speed;
                    let mut steps = 0;
                    while self.sim_accum >= FIXED_DT && self.is_sim_running() && steps < 12 {
                        self.sim_accum -= FIXED_DT;
                        self.fixed_step(audio, false);
                        steps += 1;
                    }
                    if !self.is_sim_running() {
                        self.sim_accum = 0.0;
                    }
                }
            }
            _ => {}
        }
    }

    fn fixed_step(&mut self, audio: &mut AudioEngine, silent: bool) {
        let dt = FIXED_DT;

        if self.state == GameState::Replay {
            let events = self
                .replay_player
                .as_mut()
                .map(|rp| rp.take_events_for_tick(self.sim_tick))
                .unwrap_or_default();

            for ev in events {
                let is_p1 = ev.actor == 0;
                match ev.input {
                    ReplayInput::Dir(d) => {
                        self.queue_snake_direction(is_p1, d, audio, false, silent);
                    }
                    ReplayInput::Boost(b) => {
                        if is_p1 {
                            self.player.boosting = b;
                        } else if let Some(r) = &mut self.rival {
                            r.boosting = b;
                        }
                    }
                    ReplayInput::PickPerk(idx) => {
                        self.replay_perk_pending = false;
                        self.apply_perk_choice(idx as usize, audio, silent);
                    }
                    ReplayInput::ToggleAi(on) => {
                        self.ai_enabled = on;
                        self.player.input_queue.clear();
                        self.refresh_ai_paths();
                    }
                    ReplayInput::SetAiStrategy(strat) => {
                        self.ai_strategy = strat;
                        self.refresh_ai_paths();
                    }
                }
            }

            if self.replay_perk_pending {
                self.replay_perk_pending = false;
                self.apply_perk_choice(0, audio, silent);
            }
        }

        self.sim_tick = self.sim_tick.saturating_add(1);
        self.stats.elapsed += dt;

        if self.state == GameState::Playing && self.ghost.is_tick_synced() {
            self.ghost.advance_to_tick(self.sim_tick);
        }

        self.stats.sample_accum += dt;
        if self.stats.sample_accum >= 1.5 {
            self.stats.sample_accum -= 1.5;
            if self.stats.samples.len() < 120 {
                self.stats.samples.push(RunSample {
                    elapsed: self.stats.elapsed,
                    score: self.player.score,
                    speed_cps: 1.0 / self.player.tick_duration.max(0.01),
                });
            }
        }

        // Обновление мини-ивентов арены Roguelite (зоны удара / дрон-охотник)
        if self.arena_events.is_active() {
            let p_head = self.player.head();
            let fb = self
                .arena_events
                .update(dt, &self.map, p_head, self.wall_mode, &mut self.rng);
            if !silent && let Some(sp) = fb.strike_detonated {
                self.fx.spawn_shockwave(
                    vec2(sp.x as f32, sp.y as f32),
                    3.2,
                    0.42,
                    self.theme.active.laser,
                );
                self.spring_grid
                    .apply_explosive_force(cell_center(sp), 36.0, 4.5);
                self.add_shake_scaled(4.5, 9.0);
                audio.play_panned(SfxKind::LaserOn, AudioEngine::pan_from_grid_x(sp.x), 0.30);
            }
            if !silent && let Some(dp) = fb.drone_stepped {
                self.spring_grid
                    .apply_explosive_force(cell_center(dp), 12.0, 2.4);
            }
            if self.player.phase_timer <= 0.0
                && let Some(&hit) = self
                    .player
                    .body
                    .iter()
                    .find(|&&seg| self.arena_events.is_lethal(seg))
            {
                self.handle_snake_crash(true, hit, audio, silent);
                return;
            }
        }

        // Обновление периодических лазеров + SFX предупреждения/включения/выключения
        let (laser_changed, laser_on, laser_off) = self.map.update_lasers(self.stats.elapsed);
        if self.laser_warned.len() != self.map.lasers.len() {
            self.laser_warned.resize(self.map.lasers.len(), false);
        }
        for (i, barrier) in self.map.lasers.iter().enumerate() {
            match barrier.state {
                LaserState::Warning { .. } => {
                    if !self.laser_warned[i] {
                        self.laser_warned[i] = true;
                        if !silent {
                            let mid_x = barrier.cells.first().map_or(10, |p| p.x);
                            audio.play_panned(
                                SfxKind::LaserWarn,
                                AudioEngine::pan_from_grid_x(mid_x),
                                0.25,
                            );
                        }
                    }
                }
                _ => {
                    self.laser_warned[i] = false;
                }
            }
        }

        if laser_changed {
            self.map_version = self.map_version.wrapping_add(1);
            if !silent {
                let mid_x = self
                    .map
                    .lasers
                    .first()
                    .and_then(|b| b.cells.first())
                    .map_or(10, |p| p.x);
                let pan = AudioEngine::pan_from_grid_x(mid_x);
                if laser_on {
                    audio.play_panned(SfxKind::LaserOn, pan, 0.28);
                } else if laser_off {
                    audio.play_panned(SfxKind::LaserOff, pan, 0.22);
                }
            }

            let p1_hit = if self.player.phase_timer <= 0.0 {
                self.player
                    .body
                    .iter()
                    .copied()
                    .find(|&seg| self.map.is_active_laser(seg))
            } else {
                None
            };
            let r_hit = self.rival.as_ref().and_then(|r| {
                if r.phase_timer <= 0.0 {
                    r.body
                        .iter()
                        .copied()
                        .find(|&seg| self.map.is_active_laser(seg))
                } else {
                    None
                }
            });

            match (p1_hit, r_hit) {
                (Some(pt), Some(_)) => {
                    self.handle_head_on_draw(pt, audio, silent);
                    return;
                }
                (Some(pt), None) => {
                    self.handle_snake_crash(true, pt, audio, silent);
                    return;
                }
                (None, Some(pt)) => {
                    self.handle_snake_crash(false, pt, audio, silent);
                    return;
                }
                (None, None) => {}
            }
            self.refresh_ai_paths();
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
                self.powerup_spawn_timer = self.next_powerup_delay();
                self.refresh_ai_paths();
            }
        } else {
            self.powerup_spawn_timer -= dt;
            if self.powerup_spawn_timer <= 0.0 {
                if let Some(pos) = self.spawn_free_cell() {
                    let kind = PowerUpKind::random(&mut self.rng);
                    let ttl = POWERUP_LIFETIME * self.roguelite.bonus_ttl_mult;
                    self.powerup = Some(PowerUpItem {
                        pos,
                        kind,
                        ttl,
                        max_ttl: ttl,
                    });
                    if !silent {
                        self.fx.spawn_shockwave(
                            vec2(pos.x as f32, pos.y as f32),
                            2.2,
                            0.42,
                            kind.color(),
                        );
                        self.spring_grid
                            .apply_explosive_force(cell_center(pos), 20.0, 3.6);
                    }
                    self.refresh_ai_paths();
                }
                self.powerup_spawn_timer = self.next_powerup_delay();
            }
        }

        let boost_col = self.theme.active.boost_head;
        let second_col = if self.game_mode == GameMode::Local2P {
            self.theme.active.p2_head
        } else {
            self.theme.active.rival_head
        };

        let other_body_clone = self.rival.as_ref().map(|r| r.body.clone());
        let player_pull = update_snake_timers(
            &mut self.player,
            other_body_clone.as_ref(),
            &self.map,
            dt,
            &mut self.fx,
            &mut self.spring_grid,
            boost_col,
            silent,
        );
        if player_pull {
            self.apply_magnet_pull(self.player.head(), silent);
        }

        let p1_body_clone = self.player.body.clone();
        let rival_pull = if let Some(rival) = &mut self.rival {
            update_snake_timers(
                rival,
                Some(&p1_body_clone),
                &self.map,
                dt,
                &mut self.fx,
                &mut self.spring_grid,
                second_col,
                silent,
            )
        } else {
            false
        };
        if rival_pull && let Some(head) = self.rival.as_ref().map(SnakeEntity::head) {
            self.apply_magnet_pull(head, silent);
        }

        let (player_time_scale, rival_time_scale) = if self.slowmo_timer > 0.0 {
            if !self.game_mode.has_second_snake() {
                (0.54, 0.54)
            } else if self.slowmo_by_player {
                (0.84, 0.48)
            } else {
                (0.48, 0.84)
            }
        } else {
            (1.0, 1.0)
        };

        let p1_pad_mult = if self.player.boost_pad_timer > 0.0 {
            BOOST_PAD_MULT
        } else {
            1.0
        };
        let player_boost = if self.player.boosting {
            if self.ai_enabled && !self.game_mode.is_ai_spectator() {
                AI_BOOST_MULTIPLIER
            } else {
                BOOST_MULTIPLIER
            }
        } else {
            1.0
        };

        self.player.tick_progress +=
            (dt * player_boost * p1_pad_mult * player_time_scale * self.roguelite.speed_mult)
                / self.player.tick_duration;

        while self.player.tick_progress >= 1.0 && self.is_sim_running() && !self.replay_perk_pending
        {
            self.player.tick_progress -= 1.0;
            self.step_snake(true, audio, silent);
        }

        if let Some(rival) = &mut self.rival {
            let r_pad_mult = if rival.boost_pad_timer > 0.0 {
                BOOST_PAD_MULT
            } else {
                1.0
            };
            let rival_boost = if rival.is_human_p2 {
                if rival.boosting {
                    BOOST_MULTIPLIER
                } else {
                    1.0
                }
            } else if self.ai_enabled && self.player.boosting && !self.game_mode.is_ai_spectator() {
                AI_BOOST_MULTIPLIER
            } else {
                1.0
            };
            rival.tick_progress +=
                (dt * rival_boost * r_pad_mult * rival_time_scale) / rival.tick_duration;
        }

        while self.rival.as_ref().is_some_and(|r| r.tick_progress >= 1.0)
            && self.is_sim_running()
            && !self.replay_perk_pending
        {
            if let Some(rival) = &mut self.rival {
                rival.tick_progress -= 1.0;
            }
            self.step_snake(false, audio, silent);
        }

        if self.state == GameState::Replay
            && let Some(rp) = &mut self.replay_player
            && self.sim_tick >= rp.data.total_ticks
        {
            rp.paused = true;
            rp.finished = true;
            self.sim_accum = 0.0;
        }
    }

    fn next_powerup_delay(&mut self) -> f32 {
        let raw = self.rng.f32_range(POWERUP_SPAWN_MIN, POWERUP_SPAWN_MAX);
        (raw / self.roguelite.powerup_spawn_mult.max(0.25)).max(3.0)
    }

    fn apply_magnet_pull(&mut self, head: Point, silent: bool) {
        let mut moved = false;
        if let Some(food) = self.food
            && let Some(pulled) = self.pull_point_toward(food, head)
        {
            self.food = Some(pulled);
            moved = true;
            if !silent {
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
        if let Some(bonus_pos) = self.bonus_food.as_ref().map(|b| b.pos)
            && let Some(pulled) = self.pull_point_toward(bonus_pos, head)
            && let Some(bonus) = &mut self.bonus_food
        {
            bonus.pos = pulled;
            moved = true;
        }
        if moved {
            self.refresh_ai_paths();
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

    fn step_snake(&mut self, is_player: bool, audio: &mut AudioEngine, silent: bool) {
        let ev_lethal = self
            .arena_events
            .is_active()
            .then_some(&self.arena_events.lethal_mask);
        let ev_warn = self
            .arena_events
            .is_active()
            .then_some(&self.arena_events.warning_mask);

        let chosen_dir = if is_player {
            if self.ai_enabled {
                let q = AiQuery {
                    snake: &self.player.body,
                    current_dir: self.player.direction,
                    other_snake: self.rival.as_ref().map(|r| &r.body),
                    other_dir: self.rival.as_ref().map(|r| r.direction),
                    other_phase_timer: self.rival.as_ref().map_or(0.0, |r| r.phase_timer),
                    map: &self.map,
                    event_lethal: ev_lethal,
                    event_warning: ev_warn,
                    food: self.food,
                    bonus: self.bonus_food.as_ref().map(|b| b.pos),
                    powerup: self.powerup.as_ref().map(|u| u.pos),
                    wall_mode: self.wall_mode,
                    phase_timer: self.player.phase_timer,
                    tick_duration: self.player.tick_duration,
                    elapsed: self.stats.elapsed,
                    strategy: self.ai_strategy,
                    last_portal_id: self.player.last_portal_id,
                };
                self.ai.choose_direction(&q)
            } else {
                self.player.input_queue.pop_front()
            }
        } else if let Some(rival) = &mut self.rival {
            if rival.is_human_p2 {
                rival.input_queue.pop_front()
            } else {
                let strat = if self.game_mode.is_ai_spectator() {
                    self.ai2_strategy
                } else {
                    self.ai_strategy
                };
                let q = AiQuery {
                    snake: &rival.body,
                    current_dir: rival.direction,
                    other_snake: Some(&self.player.body),
                    other_dir: Some(self.player.direction),
                    other_phase_timer: self.player.phase_timer,
                    map: &self.map,
                    event_lethal: ev_lethal,
                    event_warning: ev_warn,
                    food: self.food,
                    bonus: self.bonus_food.as_ref().map(|b| b.pos),
                    powerup: self.powerup.as_ref().map(|u| u.pos),
                    wall_mode: self.wall_mode,
                    phase_timer: rival.phase_timer,
                    tick_duration: rival.tick_duration,
                    elapsed: self.stats.elapsed,
                    strategy: strat,
                    last_portal_id: rival.last_portal_id,
                };
                self.ai2.choose_direction(&q)
            }
        } else {
            return;
        };

        let (head, dir, phase_active, mover_len, mover_boosting, pad_active) = if is_player {
            if let Some(d) = chosen_dir
                && !d.is_opposite(self.player.direction)
            {
                self.player.direction = d;
            }
            (
                self.player.head(),
                self.player.direction,
                self.player.phase_timer > 0.0,
                self.player.body.len(),
                self.player.boosting,
                self.player.boost_pad_timer > 0.0,
            )
        } else {
            let Some(rival) = self.rival.as_mut() else {
                return;
            };
            if let Some(d) = chosen_dir
                && !d.is_opposite(rival.direction)
            {
                rival.direction = d;
            }
            (
                rival.head(),
                rival.direction,
                rival.phase_timer > 0.0,
                rival.body.len(),
                rival.boosting,
                rival.boost_pad_timer > 0.0,
            )
        };

        let eff_wall = if phase_active {
            WallMode::Portal
        } else {
            self.wall_mode
        };

        let Some((next_head, used_portal)) = self.map.step(head, dir, eff_wall) else {
            self.handle_snake_crash(is_player, head, audio, silent);
            return;
        };

        if !phase_active && (self.map.is_solid(next_head) || self.arena_events.is_lethal(next_head))
        {
            self.handle_snake_crash(is_player, head, audio, silent);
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
            } else if let Some(r) = &self.rival {
                &r.body
            } else {
                return;
            };
            let check_len = if will_grow {
                body.len()
            } else {
                body.len().saturating_sub(1)
            };
            if body.iter().take(check_len).any(|&seg| seg == next_head) {
                self.handle_snake_crash(is_player, next_head, audio, silent);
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
                        self.handle_snake_crash(!is_player, other_head, audio, silent);
                        return;
                    } else if mover_len < other_len {
                        self.handle_snake_crash(is_player, next_head, audio, silent);
                        return;
                    } else {
                        self.handle_head_on_draw(next_head, audio, silent);
                        return;
                    }
                }
            } else if hits_other && !phase_active && !other_phase {
                self.handle_snake_crash(is_player, next_head, audio, silent);
                return;
            }
        }

        if !silent {
            let (dx, dy) = dir.delta();
            self.spring_grid.apply_directional_force(
                cell_center(next_head),
                vec2(dx as f32, dy as f32)
                    * if mover_boosting || pad_active {
                        11.5
                    } else {
                        5.0
                    },
                if mover_boosting || pad_active {
                    3.0
                } else {
                    2.0
                },
            );

            if let Some(pid) = used_portal {
                let pair = self.map.portals[pid];
                let entry = if next_head == pair.b { pair.a } else { pair.b };
                self.spring_grid
                    .apply_explosive_force(cell_center(entry), -26.0, 3.6);
                self.spring_grid
                    .apply_explosive_force(cell_center(next_head), 30.0, 3.8);
                self.fx.spawn_burst(
                    vec2(next_head.x as f32, next_head.y as f32),
                    14,
                    pair.color,
                    3.2,
                );
                self.fx.spawn_shockwave(
                    vec2(next_head.x as f32, next_head.y as f32),
                    1.9,
                    0.34,
                    pair.color,
                );
                audio.play_panned(
                    SfxKind::Portal,
                    AudioEngine::pan_from_grid_x(next_head.x),
                    0.30,
                );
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
        }

        if is_player {
            self.player.last_portal_id = used_portal;
            self.player.body.push_front(next_head);
            if will_grow {
                self.player.popped_tail = None;
            } else {
                self.player.popped_tail = self.player.body.pop_back();
            }

            if self.state == GameState::Playing {
                self.recorder
                    .record_ghost_step(next_head, will_grow, self.sim_tick);
                if !self.ghost.is_tick_synced() {
                    self.ghost.advance_step();
                }
            }
            self.ai.telemetry.record_step(ate_food);

            let open_cells = self.map.open_cells_total().max(1);
            self.stats.max_length = self.stats.max_length.max(self.player.body.len());
            let fill = (self.player.body.len() as f32 / open_cells as f32) * 100.0;
            self.stats.peak_fill_pct = self.stats.peak_fill_pct.max(fill);
        } else if let Some(rival) = &mut self.rival {
            rival.last_portal_id = used_portal;
            rival.body.push_front(next_head);
            if will_grow {
                rival.popped_tail = None;
            } else {
                rival.popped_tail = rival.body.pop_back();
            }
            if !rival.is_human_p2 {
                self.ai2.telemetry.record_step(ate_food);
            }
        }

        // Интерактивная односторонняя буст-плитка
        if let Some(tile) = self.map.boost_tile_at(next_head)
            && tile.dir == dir
        {
            self.on_trigger_boost_tile(is_player, next_head, dir, audio, silent);
        }

        // Механика Near-Miss: опасный проход на ускорении вплотную к стене/лазеру/сопернику
        if (mover_boosting || pad_active) && !phase_active {
            self.check_near_miss(is_player, next_head, dir, audio, silent);
        }

        if ate_food {
            self.on_eat_food(is_player, next_head, audio, silent);
            if !self.is_sim_running() || self.replay_perk_pending {
                return;
            }
        }

        if ate_bonus {
            self.on_eat_bonus(is_player, next_head, audio, silent);
        }

        if let Some(kind) = ate_powerup {
            self.on_eat_powerup(is_player, next_head, kind, audio, silent);
        }

        self.refresh_ai_paths();
    }

    fn on_trigger_boost_tile(
        &mut self,
        is_player: bool,
        at: Point,
        dir: Direction,
        audio: &mut AudioEngine,
        silent: bool,
    ) {
        let s = if is_player {
            &mut self.player
        } else if let Some(r) = &mut self.rival {
            r
        } else {
            return;
        };
        let was_active = s.boost_pad_timer > 0.2;
        s.boost_pad_timer = BOOST_PAD_DURATION;
        if !was_active {
            s.score = s.score.saturating_add(BOOST_PAD_SCORE);
        }
        if !silent {
            let dvec = dir.vec2();
            let col = self.theme.active.frame_portal_b;
            self.fx
                .spawn_directional_sparks(vec2(at.x as f32, at.y as f32), -dvec, 14, col, 4.6);
            self.spring_grid
                .apply_directional_force(cell_center(at), dvec * 24.0, 3.6);
            if !was_active {
                self.fx.spawn_popup(
                    vec2(at.x as f32, at.y as f32),
                    boost_pad_popup(self.lang()).to_owned(),
                    0.75,
                    col,
                    16.0,
                );
            }
            audio.play_panned(SfxKind::BoostPad, AudioEngine::pan_from_grid_x(at.x), 0.30);
        }
    }

    fn check_near_miss(
        &mut self,
        is_player: bool,
        head: Point,
        dir: Direction,
        audio: &mut AudioEngine,
        silent: bool,
    ) {
        let on_cd = if is_player {
            self.player.near_miss_cooldown > 0.0
        } else {
            self.rival
                .as_ref()
                .is_none_or(|r| r.near_miss_cooldown > 0.0)
        };
        if on_cd {
            return;
        }

        let (dx, dy) = dir.delta();
        let sides = [(-dy, dx), (dy, -dx)];
        let mut spark_dir: Option<(i32, i32)> = None;

        for (sx, sy) in sides {
            let np = Point::new(head.x + sx, head.y + sy);
            let danger = if !np.in_bounds() {
                self.wall_mode == WallMode::Solid
            } else {
                let hit_other = if is_player {
                    self.rival.as_ref().is_some_and(|r| r.body.contains(&np))
                } else {
                    self.player.body.contains(&np)
                };
                self.map.is_solid(np) || self.arena_events.is_lethal(np) || hit_other
            };
            if danger {
                spark_dir = Some((sx, sy));
                break;
            }
        }

        let Some((sx, sy)) = spark_dir else {
            return;
        };

        let combo_cap = self.effective_combo_window();
        {
            let s = if is_player {
                &mut self.player
            } else if let Some(r) = &mut self.rival {
                r
            } else {
                return;
            };
            s.near_miss_cooldown = NEAR_MISS_COOLDOWN;
            s.score = s.score.saturating_add(NEAR_MISS_SCORE);
            if s.combo > 0 {
                s.combo_timer = (s.combo_timer + NEAR_MISS_COMBO_BONUS).min(combo_cap);
            }
        }
        if is_player {
            self.stats.near_misses = self.stats.near_misses.saturating_add(1);
        }

        if !silent {
            let spark_pos = vec2(
                head.x as f32 + sx as f32 * 0.45,
                head.y as f32 + sy as f32 * 0.45,
            );
            let col = self.theme.active.combo_accent;
            self.fx.spawn_directional_sparks(
                spark_pos,
                vec2(-dx as f32 - sx as f32 * 0.4, -dy as f32 - sy as f32 * 0.4),
                12,
                col,
                4.0,
            );
            self.fx.spawn_popup(
                spark_pos,
                near_miss_popup(self.lang()).to_owned(),
                0.72,
                col,
                15.0,
            );
            audio.play_panned(
                SfxKind::NearMiss,
                AudioEngine::pan_from_grid_x(head.x),
                0.28,
            );
        }
    }

    fn on_eat_food(&mut self, is_player: bool, at: Point, audio: &mut AudioEngine, silent: bool) {
        let speed = self.speed_preset;
        let combo_window = self.effective_combo_window();
        let score_mult = self.roguelite.score_mult;
        let combo_mult = self.roguelite.combo_score_mult;
        let fair_bench = self.game_mode.is_ai_spectator();

        let (gained, combo, apples) = {
            let s = if is_player {
                &mut self.player
            } else if let Some(r) = &mut self.rival {
                r
            } else {
                return;
            };
            s.apples_eaten += 1;
            s.combo = (s.combo + 1).min(MAX_COMBO);
            s.combo_timer = combo_window;
            // Запускаем световой импульс Digestive Pulse от головы к хвосту
            if s.pulses.len() < 6 {
                s.pulses.push(0.0);
            }

            let combo_bonus = if s.combo > 1 { combo_mult } else { 1.0 };
            let gained = ((10.0 * s.combo as f32) * score_mult * combo_bonus).round() as u32;
            s.score = s.score.saturating_add(gained);

            let base = if s.is_rival && !s.is_human_p2 && !fair_bench {
                1.04
            } else {
                1.0
            };
            s.tick_duration = ((speed.initial_tick() - s.apples_eaten as f32 * speed.speed_step())
                .max(speed.min_tick()))
                * base;
            (gained, s.combo, s.apples_eaten)
        };

        if is_player {
            self.stats.apples_eaten = self.stats.apples_eaten.saturating_add(1);
            self.stats.max_combo = self.stats.max_combo.max(combo);

            if self.ai_enabled
                && self.ai_strategy == AiStrategy::Hamiltonian
                && !self.map.has_features()
                && self.rival.is_none()
            {
                self.ai
                    .mutate_cycle_safe(Some(&self.player.body), &mut self.rng, 6);
            }
        }

        if !silent {
            let pos = vec2(at.x as f32, at.y as f32);
            let burst_color = if !is_player {
                if self.game_mode == GameMode::Local2P {
                    self.theme.active.p2_head
                } else {
                    self.theme.active.rival_head
                }
            } else if combo >= 4 {
                self.theme.active.combo_accent
            } else {
                self.theme.active.apple
            };

            self.fx.spawn_burst(pos, 18, burst_color, 4.0);
            self.fx.spawn_shockwave(pos, 2.5, 0.35, burst_color);
            self.spring_grid
                .apply_explosive_force(cell_center(at), 28.0 + combo as f32 * 3.0, 4.4);
            if is_player {
                self.add_shake_scaled(2.6, 8.0);
            }

            let label = if combo > 1 {
                format!("+{gained} X{combo}")
            } else {
                format!("+{gained}")
            };
            self.fx.spawn_popup(
                pos,
                label,
                0.85,
                burst_color,
                if combo >= 3 { 22.0 } else { 18.0 },
            );
            audio.play_eat_combo(combo, at.x, if is_player { 0.36 } else { 0.22 });
        }

        self.food = self.spawn_free_cell();
        if self.food.is_none() {
            self.finish_board_full(at, audio, silent);
            return;
        }

        if apples.is_multiple_of(BONUS_EVERY)
            && self.bonus_food.is_none()
            && let Some(bonus_pos) = self.spawn_free_cell()
        {
            let ttl = BONUS_LIFETIME * self.roguelite.bonus_ttl_mult;
            self.bonus_food = Some(BonusFood {
                pos: bonus_pos,
                ttl,
                max_ttl: ttl,
            });
            if !silent {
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

        if is_player
            && self.game_mode == GameMode::Roguelite
            && apples.is_multiple_of(ROGUELITE_WAVE_APPLES)
        {
            if self.state == GameState::Playing {
                self.trigger_roguelite_wave(audio, silent);
            } else if self.state == GameState::Replay {
                self.prepare_roguelite_offer();
                if self.ai_enabled {
                    let pick = Autopilot::choose_roguelite_perk(
                        &self.roguelite.offered_perks,
                        self.player.body.len(),
                        &self.map,
                        &self.roguelite,
                    );
                    self.apply_perk_choice(pick, audio, silent);
                } else {
                    self.player.boosting = false;
                    self.replay_perk_pending = true;
                }
            }
        }
    }

    fn prepare_roguelite_offer(&mut self) {
        self.roguelite.wave = self.roguelite.wave.saturating_add(1);
        let mut pool: Vec<PerkKind> = PerkKind::ALL
            .into_iter()
            .filter(|&p| {
                !(p == PerkKind::ArenaCompression && self.map.shrink_rings >= 2)
                    && !(p == PerkKind::LaserGrid && self.map.lasers.len() >= 6)
            })
            .collect();
        if pool.len() < 3 {
            pool = PerkKind::ALL.to_vec();
        }
        self.rng.shuffle(&mut pool);
        self.roguelite.offered_perks = [pool[0], pool[1], pool[2]];
        self.roguelite.selected_offer = 0;
    }

    fn trigger_roguelite_wave(&mut self, audio: &mut AudioEngine, silent: bool) {
        self.prepare_roguelite_offer();

        if self.ai_enabled {
            let pick = Autopilot::choose_roguelite_perk(
                &self.roguelite.offered_perks,
                self.player.body.len(),
                &self.map,
                &self.roguelite,
            );
            self.apply_perk_choice(pick, audio, silent);
        } else {
            self.clear_boosts_for_interrupt(true);
            self.state = GameState::PerkSelect;
            self.ui_anim.trigger_overlay(true);
            if !silent {
                audio.play(SfxKind::Perk, 0.36);
            }
        }
    }

    pub(crate) fn apply_perk_choice(&mut self, idx: usize, audio: &mut AudioEngine, silent: bool) {
        let perk = self.roguelite.offered_perks[idx.min(2)];
        self.roguelite.picked_perks.push(perk);

        let mut forbidden = [false; TOTAL_CELLS];
        for &p in &self.player.body {
            if p.in_bounds() {
                forbidden[p.to_index()] = true;
            }
        }
        let head = self.player.head();
        for dy in -2..=2 {
            for dx in -2..=2 {
                let np = Point::new(head.x + dx, head.y + dy);
                if np.in_bounds() {
                    forbidden[np.to_index()] = true;
                }
            }
        }
        if let Some(f) = self.food {
            forbidden[f.to_index()] = true;
        }

        let mut map_dirty = false;
        match perk {
            PerkKind::ComboExtender => {
                self.roguelite.combo_window_bonus += 2.2;
                self.roguelite.score_mult *= 1.15;
                self.roguelite.speed_mult *= 1.08;
            }
            PerkKind::OverclockScore => {
                self.roguelite.combo_score_mult *= 1.45;
                self.roguelite.speed_mult *= 1.14;
            }
            PerkKind::PowerSurge => {
                self.roguelite.powerup_spawn_mult *= 1.45;
                self.roguelite.buff_dur_mult *= 1.30;
                if self
                    .map
                    .add_roguelite_obstacles(&forbidden, self.wall_mode, head, &mut self.rng)
                {
                    map_dirty = true;
                }
            }
            PerkKind::LaserGrid => {
                self.roguelite.score_mult *= 1.30;
                self.player.score = self.player.score.saturating_add(120);
                let phase = (self.map.lasers.len() as f32) * 2.1;
                if self
                    .map
                    .spawn_laser_barrier(&forbidden, &mut self.rng, phase)
                {
                    self.laser_warned.push(false);
                    map_dirty = true;
                }
            }
            PerkKind::ArenaCompression => {
                self.roguelite.score_mult *= 1.50;
                let mut trimmed = 0u8;
                for _ in 0..3 {
                    if self.player.body.len() > 4 {
                        self.player.body.pop_back();
                        trimmed = trimmed.saturating_add(1);
                    }
                }
                self.player.popped_tail = None;
                if self.state == GameState::Playing || self.state == GameState::PerkSelect {
                    self.recorder.record_ghost_trim(trimmed);
                }
                if self
                    .map
                    .shrink_arena_ring(&forbidden, &self.player.body, self.wall_mode)
                {
                    self.laser_warned.resize(self.map.lasers.len(), false);
                    map_dirty = true;
                }
            }
            PerkKind::PhaseMaster => {
                self.roguelite.buff_dur_mult *= 1.25;
                self.roguelite.speed_mult *= 1.06;
                self.roguelite.bonus_ttl_mult = (self.roguelite.bonus_ttl_mult * 0.88).max(0.5);
                self.player.phase_timer = (self.player.phase_timer + 3.0).min(PHASE_DURATION * 2.0);
            }
        }

        // Проверка и активация парных синергий
        let unlocked = unlock_new_synergies(
            &mut self.roguelite,
            &mut self.player.phase_timer,
            PHASE_DURATION * 2.0,
        );

        if map_dirty {
            self.map_version = self.map_version.wrapping_add(1);
            if self
                .food
                .is_some_and(|f| self.map.is_solid(f) || self.map.is_laser_cell(f))
            {
                self.food = self.spawn_free_cell();
                if self.food.is_none() {
                    self.finish_board_full(head, audio, silent);
                    return;
                }
            }
            if self
                .bonus_food
                .as_ref()
                .is_some_and(|b| self.map.is_solid(b.pos) || self.map.is_laser_cell(b.pos))
            {
                if let Some(new_pos) = self.spawn_free_cell() {
                    if let Some(bonus) = &mut self.bonus_food {
                        bonus.pos = new_pos;
                    }
                } else {
                    self.bonus_food = None;
                }
            }
            if self
                .powerup
                .as_ref()
                .is_some_and(|u| self.map.is_solid(u.pos) || self.map.is_laser_cell(u.pos))
            {
                if let Some(new_pos) = self.spawn_free_cell() {
                    if let Some(pu) = &mut self.powerup {
                        pu.pos = new_pos;
                    }
                } else {
                    self.powerup = None;
                }
            }
        }

        // Каждую 3-ю волну запускаем мини-ивент арены (импульсы или дрон-охотник)
        let spawned_event = if self.roguelite.wave.is_multiple_of(3) {
            self.arena_events.trigger_wave_event(
                self.roguelite.wave,
                &self.map,
                &self.player.body,
                self.wall_mode,
                &mut self.rng,
            )
        } else {
            None
        };

        if !silent {
            let lang = self.lang();
            let hpos = vec2(head.x as f32, head.y as f32);
            self.fx.spawn_shockwave(hpos, 4.2, 0.5, perk.color());
            self.fx.spawn_popup(
                hpos,
                perk_title(lang, perk).to_owned(),
                1.2,
                perk.color(),
                21.0,
            );
            self.spring_grid
                .apply_explosive_force(cell_center(head), 45.0, 6.0);

            if !unlocked.is_empty() {
                if self.state != GameState::Replay {
                    self.hitstop_timer = self.hitstop_timer.max(HITSTOP_SYNERGY);
                }
                audio.play(SfxKind::Synergy, 0.44);
                for (k, &syn) in unlocked.iter().enumerate() {
                    let sp = vec2(head.x as f32, (head.y as f32 - 1.2 - k as f32).max(1.0));
                    self.fx.spawn_shockwave(sp, 5.5, 0.65, syn.color());
                    self.fx.spawn_popup(
                        sp,
                        synergy_title(lang, syn).to_owned(),
                        1.6,
                        syn.color(),
                        22.0,
                    );
                }
            } else if perk.rarity() != PerkRarity::Common {
                audio.play(SfxKind::Synergy, 0.34);
            } else {
                audio.play(SfxKind::Perk, 0.40);
            }

            if let Some(ev_kind) = spawned_event {
                let label = match ev_kind {
                    ArenaEventKind::PulseStrikes => event_pulse_label(lang),
                    ArenaEventKind::HunterDrone => event_drone_label(lang),
                };
                self.fx.spawn_popup(
                    vec2(10.0, 3.0),
                    label.to_owned(),
                    1.8,
                    self.theme.active.laser,
                    20.0,
                );
                audio.play_panned(SfxKind::LaserWarn, 0.0, 0.32);
            }
        }

        if self.state == GameState::PerkSelect {
            self.state = GameState::Playing;
            self.trigger_countdown(audio);
        }
        self.refresh_ai_paths();
    }

    fn on_eat_bonus(&mut self, is_player: bool, at: Point, audio: &mut AudioEngine, silent: bool) {
        self.bonus_food = None;
        let combo_window = self.effective_combo_window();
        let score_mult = self.roguelite.score_mult;

        let gained = {
            let s = if is_player {
                &mut self.player
            } else if let Some(r) = &mut self.rival {
                r
            } else {
                return;
            };
            s.combo = (s.combo + 1).min(MAX_COMBO);
            s.combo_timer = combo_window;
            if s.pulses.len() < 6 {
                s.pulses.push(0.0);
            }
            let g = ((35.0 * s.combo as f32) * score_mult).round() as u32;
            s.score = s.score.saturating_add(g);
            g
        };

        if is_player {
            self.stats.bonuses_collected = self.stats.bonuses_collected.saturating_add(1);
            self.stats.max_combo = self.stats.max_combo.max(self.player.combo);
        }

        if !silent {
            if self.state == GameState::Playing && !self.game_mode.is_ai_spectator() {
                self.hitstop_timer = self.hitstop_timer.max(HITSTOP_BONUS);
            }
            let pos = vec2(at.x as f32, at.y as f32);
            let gold = self.theme.active.bonus;
            self.fx.spawn_burst(pos, 32, gold, 5.4);
            self.fx.spawn_shockwave(pos, 4.0, 0.48, gold);
            self.add_shake_scaled(5.0, 10.0);
            self.fx.trigger_flash(gold, 0.14);
            self.spring_grid
                .apply_explosive_force(cell_center(at), 52.0, 6.2);
            self.fx
                .spawn_popup(pos, format!("+{gained}!"), 1.05, gold, 23.0);
            audio.play_panned(SfxKind::Bonus, AudioEngine::pan_from_grid_x(at.x), 0.40);
        }
    }

    fn on_eat_powerup(
        &mut self,
        is_player: bool,
        at: Point,
        kind: PowerUpKind,
        audio: &mut AudioEngine,
        silent: bool,
    ) {
        self.powerup = None;
        self.powerup_spawn_timer = self.next_powerup_delay();
        if is_player {
            self.stats.powerups_collected = self.stats.powerups_collected.saturating_add(1);
        }

        let dur_mult = self.roguelite.buff_dur_mult;
        let pos = vec2(at.x as f32, at.y as f32);
        let col = kind.color();
        let pan = AudioEngine::pan_from_grid_x(at.x);
        let lang = self.lang();

        if !silent {
            self.fx.spawn_burst(pos, 26, col, 4.8);
            self.fx.spawn_shockwave(pos, 3.4, 0.45, col);
            self.add_shake_scaled(3.5, 9.0);
            self.spring_grid
                .apply_explosive_force(cell_center(at), 44.0, 5.4);
        }

        match kind {
            PowerUpKind::SlowMo => {
                self.slowmo_timer = SLOWMO_DURATION * dur_mult;
                self.slowmo_by_player = is_player;
                if !silent {
                    self.fx.trigger_flash(col, 0.14);
                    self.fx.spawn_popup(
                        pos,
                        format!("{}!", powerup_label(lang, kind)),
                        1.1,
                        col,
                        21.0,
                    );
                    audio.play(SfxKind::SlowMo, 0.42);
                }
            }
            PowerUpKind::Phase => {
                let s = if is_player {
                    &mut self.player
                } else if let Some(r) = &mut self.rival {
                    r
                } else {
                    return;
                };
                s.phase_timer = PHASE_DURATION * dur_mult;
                if !silent {
                    self.fx.trigger_flash(col, 0.12);
                    self.fx.spawn_popup(
                        pos,
                        format!("{}!", powerup_label(lang, kind)),
                        1.1,
                        col,
                        21.0,
                    );
                    audio.play_panned(SfxKind::PowerUp, pan, 0.38);
                }
            }
            PowerUpKind::Magnet => {
                let s = if is_player {
                    &mut self.player
                } else if let Some(r) = &mut self.rival {
                    r
                } else {
                    return;
                };
                s.magnet_timer = MAGNET_DURATION * dur_mult;
                s.magnet_pull_accum = 0.0;
                if !silent {
                    self.fx.spawn_popup(
                        pos,
                        format!("{}!", powerup_label(lang, kind)),
                        1.1,
                        col,
                        21.0,
                    );
                    audio.play_panned(SfxKind::PowerUp, pan, 0.38);
                }
            }
            PowerUpKind::Scissors => {
                let mut trimmed_cells = Vec::new();
                let bonus_pts = {
                    let s = if is_player {
                        &mut self.player
                    } else if let Some(r) = &mut self.rival {
                        r
                    } else {
                        return;
                    };
                    for _ in 0..5 {
                        if s.body.len() > 4
                            && let Some(seg) = s.body.pop_back()
                        {
                            trimmed_cells.push(seg);
                        }
                    }
                    s.popped_tail = None;
                    let pts = if trimmed_cells.is_empty() {
                        40
                    } else {
                        trimmed_cells.len() as u32 * 25
                    };
                    s.score = s.score.saturating_add(pts);
                    pts
                };

                if is_player && self.state == GameState::Playing {
                    self.recorder.record_ghost_trim(trimmed_cells.len() as u8);
                }

                if !silent {
                    for &seg in &trimmed_cells {
                        self.fx
                            .spawn_burst(vec2(seg.x as f32, seg.y as f32), 10, col, 3.2);
                        self.spring_grid
                            .apply_explosive_force(cell_center(seg), 18.0, 2.8);
                    }
                    let text = if trimmed_cells.is_empty() {
                        format!("{} +{bonus_pts}", powerup_label(lang, kind))
                    } else {
                        format!("-{} +{bonus_pts}", trimmed_cells.len())
                    };
                    self.fx.spawn_popup(pos, text, 1.1, col, 20.0);
                    audio.play_panned(SfxKind::Scissors, pan, 0.42);
                }
            }
        }
    }

    fn finalize_run_records(&mut self, won: bool) {
        if self.state == GameState::Replay {
            return;
        }
        let replay = self.recorder.finalize(self.player.score, self.sim_tick);
        self.last_replay = Some(replay.clone());

        if self.game_mode == GameMode::Daily {
            let dk = self.daily_info.date_key.clone();
            self.save.update_daily_record(
                &dk,
                self.player.score,
                self.stats.max_length,
                self.stats.max_combo,
                won,
                Some(replay),
            );
        } else {
            let key = self.current_mode_key();
            self.save.update_record(
                &key,
                self.player.score,
                self.stats.max_length,
                self.stats.max_combo,
                won,
                Some(replay),
            );
            if won && self.game_mode == GameMode::VsAi {
                self.save.vs_ai_wins = self.save.vs_ai_wins.saturating_add(1);
            }
        }
        self.save.save();
    }

    fn handle_snake_crash(
        &mut self,
        is_player: bool,
        at: Point,
        audio: &mut AudioEngine,
        silent: bool,
    ) {
        let was_replay = self.state == GameState::Replay;
        self.player.boosting = false;
        self.player.tick_progress = 1.0;
        self.player.ai_path.clear();
        if let Some(r) = &mut self.rival {
            r.boosting = false;
            r.tick_progress = 1.0;
            r.ai_path.clear();
        }

        let pos = vec2(at.x as f32, at.y as f32);
        let pan = AudioEngine::pan_from_grid_x(at.x);
        if !silent {
            self.spring_grid
                .apply_explosive_force(cell_center(at), 68.0, 7.5);
        }

        if was_replay {
            if let Some(rp) = &mut self.replay_player {
                rp.paused = true;
                rp.finished = true;
            }
            self.sim_accum = 0.0;
            if !silent {
                let red = Color::from_rgba(248, 113, 113, 255);
                self.fx.spawn_burst(pos, 32, red, 5.2);
                audio.play_panned(SfxKind::Crash, pan, 0.35);
            }
            return;
        }

        if is_player {
            self.outcome = Some(match self.game_mode {
                GameMode::VsAi | GameMode::AiSpectator => MatchOutcome::AiWinPlayerCrash,
                GameMode::Local2P => MatchOutcome::P2WinP1Crash,
                GameMode::Solo | GameMode::Roguelite | GameMode::Daily => MatchOutcome::SoloCrash,
            });
            self.finalize_run_records(false);
            self.state = GameState::GameOver;
            self.ui_anim.trigger_overlay(false);

            if !silent {
                self.hitstop_timer = self.hitstop_timer.max(HITSTOP_CRASH);
                let red = Color::from_rgba(248, 113, 113, 255);
                self.add_shake_scaled(12.0, 12.0);
                self.fx.trigger_flash(red, 0.28);
                self.fx.spawn_burst(pos, 42, red, 5.8);
                self.fx.spawn_shockwave(pos, 3.8, 0.45, red);
                audio.play_panned(SfxKind::Crash, pan, 0.45);
            }
        } else {
            self.outcome = Some(if self.game_mode == GameMode::Local2P {
                MatchOutcome::P1WinP2Crash
            } else {
                MatchOutcome::PlayerWinRivalCrash
            });
            self.finalize_run_records(true);
            self.state = GameState::Won;
            self.ui_anim.trigger_overlay(false);

            if !silent {
                self.hitstop_timer = self.hitstop_timer.max(HITSTOP_CRASH);
                let green = self.theme.active.player_head;
                let orange = if self.game_mode == GameMode::Local2P {
                    self.theme.active.p2_head
                } else {
                    self.theme.active.rival_head
                };
                self.add_shake_scaled(9.0, 11.0);
                self.fx.trigger_flash(green, 0.20);
                self.fx.spawn_burst(pos, 44, orange, 5.8);
                self.fx.spawn_shockwave(pos, 4.2, 0.5, green);
                audio.play(SfxKind::Win, 0.45);
            }
        }
    }

    fn handle_head_on_draw(&mut self, at: Point, audio: &mut AudioEngine, silent: bool) {
        if self.state == GameState::Replay {
            if let Some(rp) = &mut self.replay_player {
                rp.paused = true;
                rp.finished = true;
            }
            self.sim_accum = 0.0;
            return;
        }
        self.outcome = Some(MatchOutcome::DrawHeadOn);
        self.finalize_run_records(false);
        self.state = GameState::GameOver;
        self.ui_anim.trigger_overlay(false);
        self.player.boosting = false;
        self.player.tick_progress = 1.0;
        if let Some(r) = &mut self.rival {
            r.boosting = false;
            r.tick_progress = 1.0;
        }
        if !silent {
            self.hitstop_timer = self.hitstop_timer.max(HITSTOP_CRASH);
            let pos = vec2(at.x as f32, at.y as f32);
            let amber = self.theme.active.bonus;
            self.add_shake_scaled(12.0, 12.0);
            self.fx.trigger_flash(amber, 0.25);
            self.fx.spawn_burst(pos, 44, amber, 5.8);
            self.fx.spawn_shockwave(pos, 4.2, 0.5, amber);
            self.spring_grid
                .apply_explosive_force(cell_center(at), 72.0, 8.0);
            audio.play_panned(SfxKind::Crash, AudioEngine::pan_from_grid_x(at.x), 0.45);
        }
    }

    fn finish_board_full(&mut self, at: Point, audio: &mut AudioEngine, silent: bool) {
        if self.state == GameState::Replay {
            if let Some(rp) = &mut self.replay_player {
                rp.paused = true;
                rp.finished = true;
            }
            self.sim_accum = 0.0;
            return;
        }

        self.bonus_food = None;
        self.powerup = None;
        self.player.boosting = false;
        self.player.tick_progress = 1.0;
        self.player.ai_path.clear();

        let pos = vec2(at.x as f32, at.y as f32);
        let green = self.theme.active.player_head;
        if !silent {
            self.spring_grid
                .apply_explosive_force(cell_center(at), 60.0, 9.0);
        }

        if let Some(rival) = &self.rival {
            let is_2p = rival.is_human_p2;
            if self.player.score > rival.score {
                self.outcome = Some(if is_2p {
                    MatchOutcome::ScoreWinP1
                } else {
                    MatchOutcome::ScoreWinPlayer
                });
                self.finalize_run_records(true);
                self.state = GameState::Won;
                self.ui_anim.trigger_overlay(false);
                if !silent {
                    self.fx.spawn_burst(pos, 48, green, 6.0);
                    audio.play(SfxKind::Win, 0.45);
                }
            } else if rival.score > self.player.score {
                self.outcome = Some(if is_2p {
                    MatchOutcome::ScoreWinP2
                } else {
                    MatchOutcome::ScoreWinAi
                });
                self.finalize_run_records(false);
                self.state = GameState::GameOver;
                self.ui_anim.trigger_overlay(false);
                if !silent {
                    audio.play_panned(SfxKind::Crash, AudioEngine::pan_from_grid_x(at.x), 0.42);
                }
            } else {
                self.outcome = Some(MatchOutcome::ScoreDraw);
                self.finalize_run_records(false);
                self.state = GameState::GameOver;
                self.ui_anim.trigger_overlay(false);
                if !silent {
                    audio.play(SfxKind::Win, 0.35);
                }
            }
        } else {
            self.outcome = Some(MatchOutcome::SoloWin);
            self.finalize_run_records(true);
            self.state = GameState::Won;
            self.ui_anim.trigger_overlay(false);
            if !silent {
                self.fx.spawn_burst(pos, 48, green, 6.0);
                audio.play(SfxKind::Win, 0.45);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_snake_timers(
    s: &mut SnakeEntity,
    other_body: Option<&VecDeque<Point>>,
    map: &GameMap,
    dt: f32,
    fx: &mut FxSystem,
    grid: &mut SpringGrid,
    trail_col: Color,
    silent: bool,
) -> bool {
    if s.combo > 0 {
        s.combo_timer -= dt;
        if s.combo_timer <= 0.0 {
            s.combo = 0;
            s.combo_timer = 0.0;
        }
    }

    if s.near_miss_cooldown > 0.0 {
        s.near_miss_cooldown = (s.near_miss_cooldown - dt).max(0.0);
    }

    if s.boost_pad_timer > 0.0 {
        s.boost_pad_timer = (s.boost_pad_timer - dt).max(0.0);
    }

    // Продвижение энергетических импульсов Digestive Pulse от 0.0 к 1.0
    if !s.pulses.is_empty() {
        let travel_rate = (2.1 - (s.body.len() as f32 * 0.012)).clamp(0.75, 2.0);
        for p in &mut s.pulses {
            *p += dt * travel_rate;
        }
        s.pulses.retain(|&p| p <= 1.08);
    }

    if s.phase_timer > 0.0 {
        s.phase_timer = (s.phase_timer - dt).max(0.0);
        if s.phase_timer <= 0.0 {
            let head = s.head();
            let body_in_solid = s.body.iter().any(|&seg| map.is_solid(seg));
            let head_in_self = s.body.iter().skip(1).any(|&seg| seg == head);
            let head_in_other = other_body.is_some_and(|ob| ob.contains(&head));
            if body_in_solid || head_in_self || head_in_other {
                s.phase_timer = 0.10;
            }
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

    if (s.boosting || s.boost_pad_timer > 0.0) && !silent {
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
