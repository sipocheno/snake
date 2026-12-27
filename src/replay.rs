use std::collections::VecDeque;

use crate::types::{
    AiStrategy, Direction, GameMode, GhostStep, MapMode, Point, ReplayData, ReplayEvent,
    ReplayInput, SAVE_SCHEMA_VERSION, SpeedPreset, WallMode,
};

pub struct ReplayRecorder {
    pub seed: u64,
    pub game_mode: GameMode,
    pub map_mode: MapMode,
    pub wall_mode: WallMode,
    pub speed_preset: SpeedPreset,
    pub lasers_enabled: bool,
    pub ai_enabled: bool,
    pub ai_strategy: AiStrategy,
    pub ai2_strategy: AiStrategy,
    pub daily_date: Option<String>,
    pub events: Vec<ReplayEvent>,
    pub ghost_steps: Vec<GhostStep>,
}

impl ReplayRecorder {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        seed: u64,
        game_mode: GameMode,
        map_mode: MapMode,
        wall_mode: WallMode,
        speed_preset: SpeedPreset,
        lasers_enabled: bool,
        ai_enabled: bool,
        ai_strategy: AiStrategy,
        ai2_strategy: AiStrategy,
        daily_date: Option<String>,
    ) -> Self {
        Self {
            seed,
            game_mode,
            map_mode,
            wall_mode,
            speed_preset,
            lasers_enabled,
            ai_enabled,
            ai_strategy,
            ai2_strategy,
            daily_date,
            events: Vec::with_capacity(256),
            ghost_steps: Vec::with_capacity(512),
        }
    }

    pub fn record_event(&mut self, tick: u64, actor: u8, input: ReplayInput) {
        self.events.push(ReplayEvent { tick, actor, input });
    }

    pub fn record_ghost_step(&mut self, head: Point, grew: bool, tick: u64) {
        if self.ghost_steps.len() < 8_000 {
            self.ghost_steps.push(GhostStep {
                head,
                grew,
                trim: 0,
                tick,
            });
        }
    }

    pub fn record_ghost_trim(&mut self, count: u8) {
        if count > 0
            && let Some(last) = self.ghost_steps.last_mut()
        {
            last.trim = last.trim.saturating_add(count);
        }
    }

    pub fn finalize(&self, final_score: u32, total_ticks: u64) -> ReplayData {
        ReplayData {
            schema_version: SAVE_SCHEMA_VERSION,
            seed: self.seed,
            game_mode: self.game_mode,
            map_mode: self.map_mode,
            wall_mode: self.wall_mode,
            speed_preset: self.speed_preset,
            lasers_enabled: self.lasers_enabled,
            ai_enabled: self.ai_enabled,
            ai_strategy: self.ai_strategy,
            ai2_strategy: self.ai2_strategy,
            daily_date: self.daily_date.clone(),
            final_score,
            total_ticks,
            events: self.events.clone(),
            ghost_steps: self.ghost_steps.clone(),
        }
    }
}

pub struct ReplayPlayer {
    pub data: ReplayData,
    pub cursor: usize,
    pub paused: bool,
    pub finished: bool,
    pub speed: f32,
}

impl ReplayPlayer {
    pub fn new(data: ReplayData) -> Self {
        Self {
            data,
            cursor: 0,
            paused: false,
            finished: false,
            speed: 1.0,
        }
    }

    pub fn take_events_for_tick(&mut self, tick: u64) -> Vec<ReplayEvent> {
        let mut out = Vec::new();
        while let Some(&ev) = self.data.events.get(self.cursor) {
            if ev.tick > tick {
                break;
            }
            if ev.tick == tick {
                out.push(ev);
            }
            self.cursor += 1;
        }
        out
    }

    pub fn cycle_speed(&mut self) {
        self.speed = match self.speed {
            s if s < 0.75 => 1.0,
            s if s < 1.5 => 2.0,
            s if s < 3.0 => 4.0,
            _ => 0.5,
        };
    }

    pub fn progress(&self, current_tick: u64) -> f32 {
        if self.data.total_ticks == 0 {
            1.0
        } else {
            (current_tick as f32 / self.data.total_ticks as f32).clamp(0.0, 1.0)
        }
    }
}

/// Полупрозрачный «призрак» лучшего забега на совместимой арене (тик-синхронизированный).
pub struct GhostRunner {
    pub steps: Vec<GhostStep>,
    pub body: VecDeque<Point>,
    pub step_idx: usize,
    pub active: bool,
    tick_synced: bool,
}

impl GhostRunner {
    pub fn from_replay(
        replay: Option<&ReplayData>,
        spawn_head: Point,
        current_seed: u64,
        map_mode: MapMode,
        lasers_enabled: bool,
        enabled: bool,
    ) -> Self {
        if !enabled {
            return Self::empty();
        }
        let Some(rep) = replay else {
            return Self::empty();
        };
        if rep.ghost_steps.is_empty() {
            return Self::empty();
        }
        let same_geometry =
            rep.seed == current_seed || (map_mode == MapMode::Open && !lasers_enabled);
        if rep.map_mode != map_mode || rep.lasers_enabled != lasers_enabled || !same_geometry {
            return Self::empty();
        }

        let (dx, dy) = Direction::Right.delta();
        let body = VecDeque::from([
            spawn_head,
            Point::new(spawn_head.x - dx, spawn_head.y - dy),
            Point::new(spawn_head.x - dx * 2, spawn_head.y - dy * 2),
            Point::new(spawn_head.x - dx * 3, spawn_head.y - dy * 3),
        ]);
        let tick_synced = rep.ghost_steps.first().is_some_and(|s| s.tick > 0);
        Self {
            steps: rep.ghost_steps.clone(),
            body,
            step_idx: 0,
            active: true,
            tick_synced,
        }
    }

    pub fn empty() -> Self {
        Self {
            steps: Vec::new(),
            body: VecDeque::new(),
            step_idx: 0,
            active: false,
            tick_synced: false,
        }
    }

    pub fn is_tick_synced(&self) -> bool {
        self.tick_synced
    }

    pub fn advance_to_tick(&mut self, sim_tick: u64) {
        if !self.active || !self.tick_synced {
            return;
        }
        while let Some(&step) = self.steps.get(self.step_idx) {
            if step.tick > sim_tick {
                break;
            }
            self.apply_step(step);
            self.step_idx += 1;
        }
        if self.step_idx >= self.steps.len() {
            self.active = false;
        }
    }

    pub fn advance_step(&mut self) {
        if !self.active || self.tick_synced {
            return;
        }
        if let Some(&step) = self.steps.get(self.step_idx) {
            self.apply_step(step);
            self.step_idx += 1;
        } else {
            self.active = false;
        }
    }

    fn apply_step(&mut self, step: GhostStep) {
        self.body.push_front(step.head);
        if !step.grew {
            self.body.pop_back();
        }
        for _ in 0..step.trim {
            if self.body.len() > 4 {
                self.body.pop_back();
            }
        }
    }
}
