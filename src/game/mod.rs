pub mod input_handler;
pub mod simulation;

use std::collections::VecDeque;

use glam::{Vec2, vec2};

use crate::achievements::{AchievementEvalCtx, AchievementId, evaluate_achievements};
use crate::ai::{AiQuery, Autopilot};
use crate::audio::{AudioEngine, SfxKind};
use crate::biomes::BiomeController;
use crate::challenges::{ChallengeDef, challenge_by_id};
use crate::fx::FxSystem;
use crate::grid::SpringGrid;
use crate::i18n::{achievement_info, skin_name, t};
use crate::map::{GameMap, player_spawn_head, rival_spawn_head};
use crate::replay::{GhostRunner, ReplayPlayer, ReplayRecorder};
use crate::rng::DetRng;
use crate::roguelite::ArenaEventController;
use crate::storage::SaveData;
use crate::types::{
    BiomeId, COUNTDOWN_DURATION, Color, DailyChallengeInfo, DeathSequence, DebugOverlay, Direction,
    GRID_HEIGHT, GRID_WIDTH, GameMode, GameState, Lang, MapMode, MatchOutcome, POWERUP_SPAWN_MAX,
    POWERUP_SPAWN_MIN, Point, PowerUpItem, RecordsTab, ReplayData, ReplayInput, RogueliteMods,
    RunSample, RunStats, SpeedPreset, TOTAL_CELLS, WallMode,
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
pub struct ToastItem {
    pub text: String,
    pub accent: Color,
    pub ttl: f32,
}

#[derive(Clone, Debug)]
pub struct UiAnimState {
    pub overlay: Spring1D,
    pub cards: [Spring1D; 3],
    pub click_pulse: f32,
    pub toasts: VecDeque<ToastItem>,
    pub hovered_id: Option<u32>,
}

impl Default for UiAnimState {
    fn default() -> Self {
        Self {
            overlay: Spring1D::settled(1.0),
            cards: [Spring1D::settled(1.0); 3],
            click_pulse: 0.0,
            toasts: VecDeque::new(),
            hovered_id: None,
        }
    }
}

impl UiAnimState {
    pub fn trigger_overlay(&mut self, with_cards: bool, reduced_motion: bool) {
        if reduced_motion {
            self.overlay = Spring1D::settled(1.0);
            self.cards = [Spring1D::settled(1.0); 3];
        } else {
            self.overlay.impulse(0.0, 1.0, 2.2);
            if with_cards {
                for (i, card) in self.cards.iter_mut().enumerate() {
                    card.impulse(-0.26 * i as f32, 1.0, 1.6);
                }
            }
        }
        self.hovered_id = None;
    }

    pub fn trigger_click(&mut self) {
        self.click_pulse = 1.0;
    }

    pub fn show_toast(&mut self, msg: String, accent: Color) {
        if self.toasts.len() >= 4 {
            self.toasts.pop_front();
        }
        self.toasts.push_back(ToastItem {
            text: msg,
            accent,
            ttl: 2.8,
        });
    }

    pub fn active_toast(&self) -> Option<&ToastItem> {
        self.toasts.front()
    }

    pub fn update(&mut self, dt: f32) {
        self.overlay.update(dt, 185.0, 16.0);
        for card in &mut self.cards {
            card.update(dt, 165.0, 14.5);
        }
        self.click_pulse = (self.click_pulse - dt * 6.5).max(0.0);
        if let Some(front) = self.toasts.front_mut() {
            front.ttl -= dt;
            if front.ttl <= 0.0 {
                self.toasts.pop_front();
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
    pub biome: BiomeId,
    pub lasers_enabled: bool,
    pub ai_enabled: bool,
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

    /// Нормализованные позиции `0.0..=1.0` импульсов Digestive Pulse от головы к хвосту.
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
    pub bonus_food: Option<crate::types::BonusFood>,
    pub powerup: Option<PowerUpItem>,
    pub(crate) powerup_spawn_timer: f32,

    pub slowmo_timer: f32,
    pub slowmo_by_player: bool,

    pub save: SaveData,
    pub speed_preset: SpeedPreset,
    pub wall_mode: WallMode,
    pub game_mode: GameMode,
    pub map_mode: MapMode,
    pub lasers_enabled: bool,
    pub spectator_speed: f32,
    pub daily_info: DailyChallengeInfo,
    pub biome: BiomeController,
    pub state: GameState,
    pub outcome: Option<MatchOutcome>,
    pub active_challenge: Option<u8>,
    pub death_seq: Option<DeathSequence>,

    pub ai_enabled: bool,
    pub ai: Autopilot,
    pub ai2: Autopilot,
    pub fx: FxSystem,
    pub spring_grid: SpringGrid,
    pub shake_offset: Vec2,

    pub rng: DetRng,
    pub sim_tick: u64,
    pub(crate) sim_accum: f32,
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

    // Состояние клавиатурно-геймпадной навигации по всем экранам
    pub focus_idx: usize,
    pub records_tab: RecordsTab,
    pub records_scroll: usize,
    pub challenge_scroll: usize,
    pub settings_scroll: usize,
    pub quit_requested: bool,
    pub(crate) settings_return_state: GameState,
    pub(crate) help_return_state: GameState,

    pub hitstop_timer: f32,
    pub countdown_timer: f32,
    pub(crate) last_countdown_step: u8,

    pub(crate) prev_p1_boost: bool,
    pub(crate) prev_p2_boost: bool,
    pub(crate) laser_warned: Vec<bool>,
    pub(crate) replay_perk_pending: bool,
    pub(crate) saved_menu_config: Option<MenuConfig>,
}

impl Game {
    pub fn from_save(save: SaveData) -> Self {
        let seed = DetRng::from_time_seed().seed();
        let daily_info = DailyChallengeInfo::today();
        let initial_mode = if matches!(save.game_mode, GameMode::Daily | GameMode::Challenge) {
            GameMode::Solo
        } else {
            save.game_mode
        };
        let mut g = Self::build(
            save.clone(),
            save.speed_preset,
            save.wall_mode,
            initial_mode,
            save.map_mode,
            save.lasers_enabled,
            0,
            4.0,
            daily_info,
            BiomeController::new(save.biome),
            initial_mode.is_ai_spectator(),
            GameState::Menu,
            1,
            seed,
            None,
            None,
            None,
            None,
            DebugOverlay::default(),
            None,
        );
        g.ui_anim
            .trigger_overlay(false, g.save.settings.reduced_motion);
        g
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        save: SaveData,
        speed_preset: SpeedPreset,
        wall_mode: WallMode,
        game_mode: GameMode,
        map_mode: MapMode,
        lasers_enabled: bool,
        extra_lasers: u8,
        spectator_speed: f32,
        daily_info: DailyChallengeInfo,
        biome: BiomeController,
        ai_enabled: bool,
        state: GameState,
        map_version: u64,
        seed: u64,
        active_challenge: Option<u8>,
        last_replay: Option<ReplayData>,
        replay_player: Option<ReplayPlayer>,
        ghost_override: Option<ReplayData>,
        debug: DebugOverlay,
        saved_menu_config: Option<MenuConfig>,
    ) -> Self {
        let mut rng = DetRng::from_seed(seed);
        let eff_ai = if game_mode.is_ai_spectator() {
            true
        } else if matches!(
            game_mode,
            GameMode::Local2P | GameMode::Daily | GameMode::Challenge
        ) {
            false
        } else {
            ai_enabled
        };

        let mut map = GameMap::generate(map_mode, wall_mode, game_mode, lasers_enabled, &mut rng);
        if extra_lasers > 0 {
            let mut safe = [false; TOTAL_CELLS];
            for y in 2..=7 {
                for x in 0..=8 {
                    safe[Point::new(x, y).to_index()] = true;
                }
            }
            for k in 0..extra_lasers {
                let phase = (map.lasers.len() as f32 + k as f32) * 1.9;
                map.spawn_laser_barrier(&safe, &mut rng, phase);
            }
        }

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
            GameMode::Solo | GameMode::Roguelite | GameMode::Daily | GameMode::Challenge => None,
        };

        let ai = Autopilot::new(&map, &mut rng, Some(&player.body));
        let ai2 = Autopilot::new(&map, &mut rng, rival.as_ref().map(|r| &r.body));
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
            biome.id,
            lasers_enabled,
            eff_ai,
            active_challenge,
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
            lasers_enabled,
            spectator_speed,
            daily_info,
            biome,
            state,
            outcome: None,
            active_challenge,
            death_seq: None,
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
            focus_idx: 0,
            records_tab: RecordsTab::Scores,
            records_scroll: 0,
            challenge_scroll: 0,
            settings_scroll: 0,
            quit_requested: false,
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

    pub fn reduced_motion(&self) -> bool {
        self.save.settings.reduced_motion
    }

    pub fn active_challenge_def(&self) -> Option<&'static ChallengeDef> {
        self.active_challenge.map(challenge_by_id)
    }

    pub(crate) fn current_menu_config(&self) -> MenuConfig {
        MenuConfig {
            game_mode: self.game_mode,
            map_mode: self.map_mode,
            wall_mode: self.wall_mode,
            speed_preset: self.speed_preset,
            biome: self.biome.id,
            lasers_enabled: self.lasers_enabled,
            ai_enabled: self.ai_enabled,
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

    pub fn board_fill_ratio(&self) -> f32 {
        let open = self.map.open_cells_total().max(1) as f32;
        (self.player.body.len() as f32 / open).clamp(0.0, 1.0)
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
        crate::types::COMBO_WINDOW + self.roguelite.combo_window_bonus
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
            self.fx
                .add_shake(amount * s, max_shake * s, self.reduced_motion());
        }
    }

    pub fn persist_settings(&mut self, audio: &AudioEngine) {
        if self.state == GameState::Replay {
            return;
        }
        self.save.speed_preset = self.speed_preset;
        self.save.wall_mode = self.wall_mode;
        if !matches!(self.game_mode, GameMode::Daily | GameMode::Challenge) {
            self.save.game_mode = self.game_mode;
        }
        self.save.map_mode = self.map_mode;
        self.save.biome = self.biome.id;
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

    pub fn start_quick_play(&mut self, audio: &mut AudioEngine) {
        self.active_challenge = None;
        if matches!(self.game_mode, GameMode::Daily | GameMode::Challenge) {
            self.game_mode = GameMode::Solo;
        }
        self.start_new_run(audio);
    }

    pub fn start_daily_run(&mut self, audio: &mut AudioEngine) {
        self.saved_menu_config = self
            .saved_menu_config
            .or_else(|| Some(self.current_menu_config()));
        self.active_challenge = None;
        self.game_mode = GameMode::Daily;
        self.start_new_run(audio);
    }

    pub fn start_challenge_run(&mut self, id: u8, audio: &mut AudioEngine) {
        let def = challenge_by_id(id);
        let preserved = self
            .saved_menu_config
            .or_else(|| Some(self.current_menu_config()));
        let next_ver = self.map_version.wrapping_add(1);
        let daily_info = DailyChallengeInfo::today();
        let mut biome = self.biome.clone();
        biome.set_biome(def.biome);

        *self = Self::build(
            self.save.clone(),
            def.speed,
            def.wall_mode,
            def.base_mode,
            def.map_mode,
            def.lasers,
            def.extra_lasers,
            self.spectator_speed,
            daily_info,
            biome,
            false,
            GameState::Playing,
            next_ver,
            def.seed,
            Some(def.id),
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

    pub fn start_new_run(&mut self, audio: &mut AudioEngine) {
        if let Some(cid) = self.active_challenge {
            self.start_challenge_run(cid, audio);
            return;
        }

        let next_ver = self.map_version.wrapping_add(1);
        let daily_info = DailyChallengeInfo::today();
        let mut biome = self.biome.clone();

        let (eff_speed, eff_wall, eff_map, eff_lasers, eff_ai, seed, preserved) =
            if self.game_mode == GameMode::Daily {
                biome.set_biome(daily_info.biome);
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
            eff_lasers,
            0,
            self.spectator_speed,
            daily_info,
            biome,
            eff_ai,
            GameState::Playing,
            next_ver,
            seed,
            None,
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

    pub fn start_ghost_race(&mut self, rep: ReplayData, audio: &mut AudioEngine) {
        let preserved = self
            .saved_menu_config
            .or_else(|| Some(self.current_menu_config()));
        let next_ver = self.map_version.wrapping_add(1);
        let daily_info = DailyChallengeInfo::today();
        let mut biome = self.biome.clone();
        biome.set_biome(rep.biome);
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
            rep.lasers_enabled,
            0,
            self.spectator_speed,
            daily_info,
            biome,
            false,
            GameState::Playing,
            next_ver,
            rep.seed,
            None,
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
        let cid = data.challenge_id;
        let extra_lasers = cid.map_or(0, |id| challenge_by_id(id).extra_lasers);
        let daily_info = DailyChallengeInfo::today();
        let mut biome = self.biome.clone();
        biome.set_biome(data.biome);
        let player = ReplayPlayer::new(data.clone());

        *self = Self::build(
            self.save.clone(),
            sp,
            wm,
            gm,
            mm,
            lasers,
            extra_lasers,
            self.spectator_speed,
            daily_info,
            biome,
            ai_on,
            GameState::Replay,
            next_ver,
            seed,
            cid,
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

    pub fn rebuild_menu_preview(&mut self) {
        if let Some(cfg) = self.saved_menu_config.take() {
            self.game_mode = cfg.game_mode;
            self.map_mode = cfg.map_mode;
            self.wall_mode = cfg.wall_mode;
            self.speed_preset = cfg.speed_preset;
            self.biome.set_biome(cfg.biome);
            self.lasers_enabled = cfg.lasers_enabled;
            self.ai_enabled = cfg.ai_enabled;
        }
        let next_ver = self.map_version.wrapping_add(1);
        let daily_info = DailyChallengeInfo::today();
        let seed = DetRng::from_time_seed().seed();
        let toasts_keep = self.ui_anim.toasts.clone();
        let reduced = self.reduced_motion();

        *self = Self::build(
            self.save.clone(),
            self.speed_preset,
            self.wall_mode,
            if matches!(self.game_mode, GameMode::Daily | GameMode::Challenge) {
                GameMode::Solo
            } else {
                self.game_mode
            },
            self.map_mode,
            self.lasers_enabled,
            0,
            self.spectator_speed,
            daily_info,
            self.biome.clone(),
            self.ai_enabled,
            GameState::Menu,
            next_ver,
            seed,
            None,
            self.last_replay.clone(),
            None,
            None,
            self.debug,
            None,
        );
        self.focus_idx = 0;
        self.ui_anim.trigger_overlay(false, reduced);
        self.ui_anim.toasts = toasts_keep;
    }

    pub fn slowmo_factor(&self) -> f32 {
        let base = if self.slowmo_timer <= 0.0 {
            0.0
        } else {
            self.slowmo_timer.min(0.8) / 0.8
        };
        if let Some(ds) = &self.death_seq {
            let death_slow = (1.0 - ds.timer / ds.duration.max(0.01)).clamp(0.0, 1.0) * 0.65;
            base.max(death_slow)
        } else {
            base
        }
    }

    pub(crate) fn is_cell_occupied(&self, p: Point) -> bool {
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

    pub(crate) fn spawn_free_cell(&mut self) -> Option<Point> {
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
                    last_portal_id: self.player.last_portal_id,
                };
                self.ai.update_debug_heatmap(&q);
            }
        }

        if let Some(rival) = &mut self.rival {
            if !rival.is_human_p2 {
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

    pub(crate) fn check_achievements(
        &mut self,
        won_run: bool,
        full_board_clear: bool,
        audio: &mut AudioEngine,
        silent: bool,
    ) {
        if self.state == GameState::Replay || self.game_mode.is_ai_spectator() {
            return;
        }
        let ctx = AchievementEvalCtx {
            stats: &self.stats,
            score: self.player.score,
            game_mode: self.game_mode,
            speed_preset: self.speed_preset,
            ai_enabled: self.ai_enabled,
            synergies_count: self.roguelite.active_synergies.len(),
            challenges_completed: self.save.completed_challenges.len(),
            won_run,
            full_board_clear,
        };
        let newly = evaluate_achievements(&ctx, &mut self.save.unlocked_achievements);
        if !newly.is_empty() {
            let lang = self.lang();
            let gold = self.biome.active.bonus;
            for id in newly {
                let (title, _) = achievement_info(lang, id);
                let mut msg = format!("{} {title}", t(lang, "ach_unlocked"));
                if let Some(skin) = id.unlocks_skin() {
                    msg.push_str(&format!(" (+{})", skin_name(lang, skin)));
                }
                self.ui_anim.show_toast(msg, gold);
            }
            if !silent {
                audio.play(SfxKind::Achievement, 0.42);
            }
            self.save.save();
        }
    }

    pub(crate) fn finalize_run_records(
        &mut self,
        won: bool,
        full_board: bool,
        audio: &mut AudioEngine,
    ) {
        if self.state == GameState::Replay {
            return;
        }
        let replay = self.recorder.finalize(self.player.score, self.sim_tick);
        self.last_replay = Some(replay.clone());

        if let Some(cid) = self.active_challenge {
            if won {
                self.save.mark_challenge_completed(cid, self.stats.elapsed);
            }
        } else if self.game_mode == GameMode::Daily {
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
        self.check_achievements(won, full_board, audio, false);
        self.save.save();
    }

    pub(crate) fn pick_default_replay(&self) -> Option<ReplayData> {
        self.last_replay.clone().or_else(|| {
            if self.game_mode == GameMode::Daily {
                self.save
                    .daily_replays
                    .get(&self.daily_info.date_key)
                    .cloned()
            } else {
                self.save
                    .best_replays
                    .get(&self.current_mode_key())
                    .cloned()
            }
        })
    }

    pub(crate) fn achievement_unlocked(&self, id: AchievementId) -> bool {
        self.save.unlocked_achievements.contains(&id)
    }
}
