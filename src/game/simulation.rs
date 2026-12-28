use std::collections::VecDeque;

use glam::vec2;

use crate::ai::{AiQuery, Autopilot};
use crate::audio::{AudioEngine, SfxKind};
use crate::challenges::{ChallengeStatus, evaluate_challenge};
use crate::fx::FxSystem;
use crate::game::{FIXED_DT, Game, SnakeEntity, cell_center};
use crate::grid::SpringGrid;
use crate::i18n::{perk_title, powerup_label, synergy_title, t};
use crate::map::{GameMap, LaserState};
use crate::roguelite::{ArenaEventKind, unlock_new_synergies};
use crate::types::{
    AI_BOOST_MULTIPLIER, BONUS_LIFETIME, BOOST_MULTIPLIER, BOOST_PAD_DURATION, BOOST_PAD_MULT,
    BOOST_PAD_SCORE, BonusFood, COUNTDOWN_DURATION, Color, DEATH_SEQ_DURATION, Direction, GameMode,
    GameState, HITSTOP_BONUS, HITSTOP_CRASH, HITSTOP_SEVER, HITSTOP_SYNERGY, MAGNET_DURATION,
    MAGNET_RANGE, MAX_COMBO, MatchOutcome, NEAR_MISS_COMBO_BONUS, NEAR_MISS_COOLDOWN,
    NEAR_MISS_SCORE, PHASE_DURATION, POWERUP_LIFETIME, POWERUP_SPAWN_MAX, POWERUP_SPAWN_MIN,
    PerkKind, PerkRarity, Point, PowerUpItem, PowerUpKind, ROGUELITE_WAVE_APPLES, ReplayInput,
    RunSample, SLOWMO_DURATION, TOTAL_CELLS, WallMode, manhattan_dist, step_point,
};

impl Game {
    pub fn update(&mut self, raw_dt: f32, audio: &mut AudioEngine) {
        let dt = raw_dt.clamp(0.0, 0.05);
        self.fx.update(dt);
        self.fx.spawn_ambient_step(
            dt,
            self.biome.id,
            self.biome.active.frame_portal_a,
            self.biome.active.lantern_warm,
            self.reduced_motion(),
        );
        self.shake_offset = self.fx.shake_offset(self.reduced_motion());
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
        self.biome.update(dt, target_heat);

        let speed_norm = ((self.speed_preset.initial_tick() - self.player.tick_duration)
            / (self.speed_preset.initial_tick() - self.speed_preset.min_tick()).max(0.001))
        .clamp(0.0, 1.0);
        let is_muffled = matches!(
            self.state,
            GameState::Paused
                | GameState::PerkSelect
                | GameState::Settings
                | GameState::Records
                | GameState::Challenges
                | GameState::CustomRun
                | GameState::HowToPlay
        );
        audio.update_music(
            dt,
            self.biome.id,
            is_active_sim,
            is_muffled,
            self.biome.combo_heat,
            speed_norm,
            self.board_fill_ratio(),
            self.slowmo_factor(),
        );

        // Hit-stop (микропауза симуляции) не затрагивает частицы и реплеи
        if self.hitstop_timer > 0.0 {
            self.hitstop_timer = (self.hitstop_timer - dt).max(0.0);
            return;
        }

        // Кинематографичная секвенция смерти (~0.62с): последовательное рассыпание сегментов
        if self.state == GameState::Dying {
            self.update_death_sequence(dt, audio);
            return;
        }

        // Обратный отсчёт перед движением (только для живой игры)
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

    fn update_death_sequence(&mut self, dt: f32, audio: &mut AudioEngine) {
        let Some(mut ds) = self.death_seq else {
            self.state = GameState::GameOver;
            return;
        };

        ds.timer += dt;
        let prog = (ds.timer / ds.duration.max(0.01)).clamp(0.0, 1.0);

        let body_len = if ds.player_died {
            self.player.body.len()
        } else {
            self.rival.as_ref().map_or(0, |r| r.body.len())
        };

        let target_shattered = ((prog * body_len as f32).ceil() as usize).min(body_len);
        let primary_col = if ds.player_died {
            self.biome.active.player_head
        } else {
            self.biome.active.rival_head
        };
        let spark_col = self.biome.active.combo_accent;

        while ds.shattered_count < target_shattered {
            let seg_opt = if ds.player_died {
                self.player.body.get(ds.shattered_count).copied()
            } else {
                self.rival
                    .as_ref()
                    .and_then(|r| r.body.get(ds.shattered_count).copied())
            };
            if let Some(seg) = seg_opt {
                self.fx.spawn_shatter_segment(
                    vec2(seg.x as f32, seg.y as f32),
                    primary_col,
                    spark_col,
                );
                if ds.shattered_count.is_multiple_of(3) {
                    audio.play_panned(
                        SfxKind::DeathShatter,
                        AudioEngine::pan_from_grid_x(seg.x),
                        0.24,
                    );
                }
            }
            ds.shattered_count += 1;
        }

        if ds.timer >= ds.duration {
            self.death_seq = None;
            self.outcome = Some(ds.pending_outcome);
            self.finalize_run_records(ds.pending_won, false, audio);
            self.state = if ds.pending_won {
                GameState::Won
            } else {
                GameState::GameOver
            };
            self.focus_idx = 0;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
        } else {
            self.death_seq = Some(ds);
        }
    }

    pub(crate) fn fixed_step(&mut self, audio: &mut AudioEngine, silent: bool) {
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
                    ReplayInput::RerollPerks => {
                        self.reroll_perk_offer(audio, false, silent);
                    }
                    ReplayInput::ToggleAi(on) => {
                        self.ai_enabled = on;
                        self.player.input_queue.clear();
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
            self.check_achievements(false, false, audio, silent);
        }

        // Проверка условий испытания (`CHALLENGES`)
        if self.state == GameState::Playing
            && let Some(def) = self.active_challenge_def()
        {
            match evaluate_challenge(
                def,
                &self.stats,
                self.player.score,
                self.roguelite.wave,
                false,
            ) {
                ChallengeStatus::Completed => {
                    self.complete_challenge(true, audio, silent);
                    return;
                }
                ChallengeStatus::Failed => {
                    self.complete_challenge(false, audio, silent);
                    return;
                }
                ChallengeStatus::InProgress => {}
            }
        }

        // Ивенты и Боссы Roguelite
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
                    self.biome.active.laser,
                );
                self.spring_grid
                    .apply_explosive_force(cell_center(sp), 36.0, 4.5);
                self.add_shake_scaled(4.2, 8.5);
                audio.play_panned(SfxKind::LaserOn, AudioEngine::pan_from_grid_x(sp.x), 0.28);
            }
            if !silent && let Some(dp) = fb.drone_stepped {
                self.spring_grid
                    .apply_explosive_force(cell_center(dp), 12.0, 2.4);
            }
            if !silent && let Some(swp) = fb.sweep_advanced {
                self.spring_grid
                    .apply_explosive_force(cell_center(swp), 16.0, 3.2);
                audio.play_panned(
                    SfxKind::LaserWarn,
                    AudioEngine::pan_from_grid_x(swp.x),
                    0.18,
                );
            }
            if fb.boss_cleared {
                self.on_boss_cleared(audio, silent);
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

        // Периодические лазеры (Вариант Б: голова смертельна, корпус/хвост — отсечение!)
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
                                0.24,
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

            // Проверяем попадания лазеров по головам (смертельно) и по корпусам (отсечение хвоста)
            let p1_head_hit =
                self.player.phase_timer <= 0.0 && self.map.is_active_laser(self.player.head());
            let r_head_hit = self
                .rival
                .as_ref()
                .is_some_and(|r| r.phase_timer <= 0.0 && self.map.is_active_laser(r.head()));

            match (p1_head_hit, r_head_hit) {
                (true, true) => {
                    self.handle_head_on_draw(self.player.head(), audio, silent);
                    return;
                }
                (true, false) => {
                    self.handle_snake_crash(true, self.player.head(), audio, silent);
                    return;
                }
                (false, true) => {
                    if let Some(rh) = self.rival.as_ref().map(SnakeEntity::head) {
                        self.handle_snake_crash(false, rh, audio, silent);
                    }
                    return;
                }
                (false, false) => {}
            }

            self.check_laser_tail_sever(true, audio, silent);
            if self.rival.is_some() {
                self.check_laser_tail_sever(false, audio, silent);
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

        let boost_col = self.biome.active.boost_head;
        let second_col = if self.game_mode == GameMode::Local2P {
            self.biome.active.p2_head
        } else {
            self.biome.active.rival_head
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

    /// Вариант Б для лазеров: попадание по корпусу/хвосту отсекает хвост в точке удара,
    /// эффектно рассыпая сегменты в искры, вместо нечестной мгновенной смерти.
    fn check_laser_tail_sever(&mut self, is_player: bool, audio: &mut AudioEngine, silent: bool) {
        let phasing = if is_player {
            self.player.phase_timer > 0.0
        } else {
            self.rival.as_ref().is_none_or(|r| r.phase_timer > 0.0)
        };
        if phasing {
            return;
        }

        let hit_info = {
            let body = if is_player {
                &self.player.body
            } else if let Some(r) = &self.rival {
                &r.body
            } else {
                return;
            };
            body.iter()
                .enumerate()
                .skip(1)
                .find(|&(_, &seg)| self.map.is_active_laser(seg))
                .map(|(idx, &pt)| (idx, pt))
        };

        let Some((hit_idx, hit_pt)) = hit_info else {
            return;
        };

        // Если активен заряд PrismShield в Roguelite — блокируем отсечение!
        if is_player && self.roguelite.laser_shield_charges > 0 {
            self.roguelite.laser_shield_charges -= 1;
            self.player.phase_timer = self.player.phase_timer.max(1.8);
            if !silent {
                let pos = vec2(hit_pt.x as f32, hit_pt.y as f32);
                let col = PowerUpKind::Phase.color();
                self.fx.spawn_shockwave(pos, 3.0, 0.40, col);
                self.fx.spawn_popup(
                    pos,
                    t(self.lang(), "shield_blocked").to_owned(),
                    1.0,
                    col,
                    18.0,
                );
                audio.play_panned(
                    SfxKind::PowerUp,
                    AudioEngine::pan_from_grid_x(hit_pt.x),
                    0.38,
                );
            }
            return;
        }

        let keep_len = hit_idx.max(2);
        let mut severed_pts = Vec::new();
        let penalty: u32;
        {
            let s = if is_player {
                &mut self.player
            } else if let Some(r) = &mut self.rival {
                r
            } else {
                return;
            };
            while s.body.len() > keep_len {
                if let Some(seg) = s.body.pop_back() {
                    severed_pts.push(seg);
                }
            }
            s.popped_tail = None;
            s.combo = 0;
            s.combo_timer = 0.0;
            penalty = (severed_pts.len() as u32 * 10).min(s.score);
            s.score = s.score.saturating_sub(penalty);
        }

        if is_player {
            self.stats.laser_severs = self.stats.laser_severs.saturating_add(1);
            self.stats.segments_severed = self
                .stats
                .segments_severed
                .saturating_add(severed_pts.len() as u32);
            self.stats.last_sever_elapsed = Some(self.stats.elapsed);
            if self.state == GameState::Playing {
                self.recorder
                    .record_ghost_trim(severed_pts.len().min(u8::MAX as usize) as u8);
            }
            if self.roguelite.picked_perks.contains(&PerkKind::PhaseReflex) {
                self.player.phase_timer = (self.player.phase_timer + 2.0).min(PHASE_DURATION * 2.0);
            }
        }

        if !silent {
            if self.state == GameState::Playing && !self.game_mode.is_ai_spectator() {
                self.hitstop_timer = self.hitstop_timer.max(HITSTOP_SEVER);
            }
            let laser_col = self.biome.active.laser;
            let body_col = if is_player {
                self.biome.active.player_tail
            } else {
                self.biome.active.rival_tail
            };
            for &seg in &severed_pts {
                self.fx.spawn_shatter_segment(
                    vec2(seg.x as f32, seg.y as f32),
                    body_col,
                    laser_col,
                );
                self.spring_grid
                    .apply_explosive_force(cell_center(seg), 24.0, 3.0);
            }
            let hpos = vec2(hit_pt.x as f32, hit_pt.y as f32);
            self.fx.spawn_shockwave(hpos, 3.2, 0.38, laser_col);
            self.add_shake_scaled(6.5, 10.0);
            self.fx
                .trigger_flash(laser_col, 0.16, self.reduced_motion());
            let label = if penalty > 0 {
                format!(
                    "{} -{} (-{penalty})",
                    t(self.lang(), "tail_severed"),
                    severed_pts.len()
                )
            } else {
                format!("{} -{}", t(self.lang(), "tail_severed"), severed_pts.len())
            };
            self.fx.spawn_popup(hpos, label, 1.15, laser_col, 19.0);
            audio.play_panned(
                SfxKind::TailSever,
                AudioEngine::pan_from_grid_x(hit_pt.x),
                0.44,
            );
        }
    }

    fn on_boss_cleared(&mut self, audio: &mut AudioEngine, silent: bool) {
        self.stats.bosses_cleared = self.stats.bosses_cleared.saturating_add(1);
        self.roguelite.relics_earned = self.roguelite.relics_earned.saturating_add(1);
        self.roguelite.score_mult *= 1.25;
        let bonus = (300.0 * self.roguelite.score_mult).round() as u32;
        self.player.score = self.player.score.saturating_add(bonus);
        self.player.phase_timer = (self.player.phase_timer + 2.5).min(PHASE_DURATION * 2.0);
        if !silent {
            let gold = self.biome.active.bonus;
            self.fx.spawn_shockwave(vec2(10.0, 10.0), 8.0, 0.72, gold);
            self.fx.spawn_popup(
                vec2(10.0, 8.0),
                format!("{} +{bonus}", t(self.lang(), "boss_cleared")),
                1.8,
                gold,
                22.0,
            );
            audio.play(SfxKind::BossClear, 0.46);
        }
        self.check_achievements(false, false, audio, silent);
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
        let range = MAGNET_RANGE + self.roguelite.magnet_range_bonus;
        let cur_dist = manhattan_dist(item, target, self.wall_mode);
        if !(2..=range).contains(&cur_dist) {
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

        if is_player && used_portal.is_some() {
            self.stats.portals_used = self.stats.portals_used.saturating_add(1);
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
                    2.1,
                    0.36,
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
                    self.biome.active.frame_portal_b,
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

        if let Some(tile) = self.map.boost_tile_at(next_head)
            && tile.dir == dir
        {
            self.on_trigger_boost_tile(is_player, next_head, dir, audio, silent);
        }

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
        let bonus_pts = if is_player {
            (BOOST_PAD_SCORE as f32 * self.roguelite.boost_pad_score_mult).round() as u32
        } else {
            BOOST_PAD_SCORE
        };
        let was_active = {
            let s = if is_player {
                &mut self.player
            } else if let Some(r) = &mut self.rival {
                r
            } else {
                return;
            };
            let active = s.boost_pad_timer > 0.2;
            s.boost_pad_timer = BOOST_PAD_DURATION;
            if !active {
                s.score = s.score.saturating_add(bonus_pts);
            }
            active
        };
        if is_player && !was_active {
            self.stats.boost_pads_used = self.stats.boost_pads_used.saturating_add(1);
        }
        if !silent {
            let dvec = dir.vec2();
            let col = self.biome.active.frame_portal_b;
            self.fx
                .spawn_directional_sparks(vec2(at.x as f32, at.y as f32), -dvec, 14, col, 4.6);
            self.spring_grid
                .apply_directional_force(cell_center(at), dvec * 24.0, 3.6);
            if !was_active {
                self.fx.spawn_popup(
                    vec2(at.x as f32, at.y as f32),
                    format!("{} +{bonus_pts}", t(self.lang(), "boost_pad")),
                    0.75,
                    col,
                    15.0,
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
        let pts = if is_player {
            (NEAR_MISS_SCORE as f32 * self.roguelite.near_miss_mult).round() as u32
        } else {
            NEAR_MISS_SCORE
        };
        {
            let s = if is_player {
                &mut self.player
            } else if let Some(r) = &mut self.rival {
                r
            } else {
                return;
            };
            s.near_miss_cooldown = NEAR_MISS_COOLDOWN;
            s.score = s.score.saturating_add(pts);
            if s.combo > 0 {
                s.combo_timer = (s.combo_timer + NEAR_MISS_COMBO_BONUS).min(combo_cap);
            }
        }
        if is_player {
            self.stats.near_misses = self.stats.near_misses.saturating_add(1);
            if self.roguelite.phase_on_near_miss > 0.0 {
                self.player.phase_timer = (self.player.phase_timer
                    + self.roguelite.phase_on_near_miss)
                    .min(PHASE_DURATION * 2.0);
            }
        }

        if !silent {
            let spark_pos = vec2(
                head.x as f32 + sx as f32 * 0.45,
                head.y as f32 + sy as f32 * 0.45,
            );
            let col = self.biome.active.combo_accent;
            self.fx.spawn_directional_sparks(
                spark_pos,
                vec2(-dx as f32 - sx as f32 * 0.4, -dy as f32 - sy as f32 * 0.4),
                12,
                col,
                4.0,
            );
            self.fx.spawn_popup(
                spark_pos,
                format!("{} +{pts}", t(self.lang(), "near_miss")),
                0.72,
                col,
                14.5,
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
        let short_tail_bonus = self.roguelite.short_tail_bonus;
        let drift_bonus = self
            .roguelite
            .picked_perks
            .contains(&PerkKind::AdrenalineDrift);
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
            if s.pulses.len() < 6 {
                s.pulses.push(0.0);
            }

            let combo_bonus = if s.combo > 1 { combo_mult } else { 1.0 };
            let short_mul = if is_player && short_tail_bonus && s.body.len() <= 16 {
                1.35
            } else {
                1.0
            };
            let boost_mul = if is_player && drift_bonus && (s.boosting || s.boost_pad_timer > 0.0) {
                1.30
            } else {
                1.0
            };
            let gained = ((10.0 * s.combo as f32)
                * score_mult
                * combo_bonus
                * short_mul
                * boost_mul)
                .round() as u32;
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

            if self.ai_enabled && self.map.supports_hamiltonian() && self.rival.is_none() {
                self.ai
                    .mutate_cycle_safe(Some(&self.player.body), &mut self.rng, 6);
            }
        }

        if !silent {
            let pos = vec2(at.x as f32, at.y as f32);
            let burst_color = if !is_player {
                if self.game_mode == GameMode::Local2P {
                    self.biome.active.p2_head
                } else {
                    self.biome.active.rival_head
                }
            } else if combo >= 4 {
                self.biome.active.combo_accent
            } else {
                self.biome.active.apple
            };

            self.fx.spawn_burst(pos, 18, burst_color, 4.0);
            self.fx.spawn_shockwave(pos, 2.5, 0.35, burst_color);
            self.spring_grid
                .apply_explosive_force(cell_center(at), 28.0 + combo as f32 * 3.0, 4.4);
            if is_player {
                self.add_shake_scaled(2.4, 7.5);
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
                if combo >= 3 { 20.0 } else { 16.5 },
            );
            audio.play_eat_combo(combo, at.x, if is_player { 0.36 } else { 0.22 });
        }

        self.food = self.spawn_free_cell();
        if self.food.is_none() {
            self.finish_board_full(at, audio, silent);
            return;
        }

        let bonus_every = self.roguelite.bonus_every_apples.max(2);
        if apples.is_multiple_of(bonus_every)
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
                    self.biome.active.bonus,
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
                self.prepare_roguelite_offer(true);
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

    pub(crate) fn prepare_roguelite_offer(&mut self, advance_wave: bool) {
        if advance_wave {
            self.roguelite.wave = self.roguelite.wave.saturating_add(1);
            self.roguelite.reroll_used_this_wave = false;
        }
        let mut pool: Vec<PerkKind> = PerkKind::ALL
            .into_iter()
            .filter(|&p| {
                !(p == PerkKind::ArenaCompression && self.map.shrink_rings >= 2)
                    && !(p == PerkKind::LaserGrid && self.map.lasers.len() >= 6)
                    && !(p == PerkKind::BloodContract && self.map.lasers.len() >= 6)
            })
            .collect();
        if pool.len() < 3 {
            pool = PerkKind::ALL.to_vec();
        }
        self.rng.shuffle(&mut pool);
        self.roguelite.offered_perks = [pool[0], pool[1], pool[2]];
        self.roguelite.selected_offer = 0;
    }

    /// Кнопка REROLL на экране перков: тратит 2 сегмента хвоста (если длина > 6) либо 15% очков.
    pub(crate) fn reroll_perk_offer(
        &mut self,
        audio: &mut AudioEngine,
        record: bool,
        silent: bool,
    ) -> bool {
        if self.roguelite.reroll_used_this_wave {
            return false;
        }
        if self.player.body.len() > 6 {
            let mut trimmed = 0u8;
            for _ in 0..2 {
                if self.player.body.len() > 4 {
                    self.player.body.pop_back();
                    trimmed = trimmed.saturating_add(1);
                }
            }
            self.player.popped_tail = None;
            if record {
                self.recorder.record_ghost_trim(trimmed);
            }
        } else if self.player.score >= 30 {
            let cost = ((self.player.score as f32) * 0.15).round() as u32;
            self.player.score = self.player.score.saturating_sub(cost.max(20));
        } else {
            return false;
        }

        self.roguelite.reroll_used_this_wave = true;
        if record {
            self.recorder
                .record_event(self.sim_tick, 0, ReplayInput::RerollPerks);
        }
        self.prepare_roguelite_offer(false);
        self.ui_anim.trigger_overlay(true, self.reduced_motion());
        if !silent {
            audio.play(SfxKind::Reroll, 0.36);
        }
        true
    }

    fn trigger_roguelite_wave(&mut self, audio: &mut AudioEngine, silent: bool) {
        self.prepare_roguelite_offer(true);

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
            self.ui_anim.trigger_overlay(true, self.reduced_motion());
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
            PerkKind::Slipstream => {
                self.roguelite.near_miss_mult *= 2.0;
                self.roguelite.score_mult *= 1.15;
                self.roguelite.speed_mult *= 1.06;
            }
            PerkKind::AdrenalineDrift => {
                self.roguelite.speed_mult *= 1.10;
                self.roguelite.combo_window_bonus += 1.0;
            }
            PerkKind::TurboPads => {
                self.roguelite.boost_pad_score_mult *= 2.5;
                self.map
                    .add_roguelite_boost_pads(&forbidden, self.wall_mode, &mut self.rng);
                map_dirty = true;
            }
            PerkKind::RazorEdge => {
                self.roguelite.phase_on_near_miss += 1.4;
                let phase = (self.map.lasers.len() as f32) * 2.0;
                if self
                    .map
                    .spawn_laser_barrier(&forbidden, &mut self.rng, phase)
                {
                    self.laser_warned.push(false);
                    map_dirty = true;
                }
            }
            PerkKind::SurgicalBlade => {
                let mut trimmed = 0u8;
                for _ in 0..4 {
                    if self.player.body.len() > 4 {
                        self.player.body.pop_back();
                        trimmed = trimmed.saturating_add(1);
                    }
                }
                self.player.popped_tail = None;
                self.player.score = self.player.score.saturating_add(110);
                self.roguelite.bonus_ttl_mult = (self.roguelite.bonus_ttl_mult * 0.85).max(0.5);
                if self.state == GameState::Playing || self.state == GameState::PerkSelect {
                    self.recorder.record_ghost_trim(trimmed);
                }
            }
            PerkKind::CompactCoil => {
                self.roguelite.short_tail_bonus = true;
                self.roguelite.speed_mult *= 1.05;
            }
            PerkKind::TailBounty => {
                self.roguelite.scissors_bonus = self.roguelite.scissors_bonus.saturating_add(25);
                if self
                    .map
                    .add_roguelite_obstacles(&forbidden, self.wall_mode, head, &mut self.rng)
                {
                    map_dirty = true;
                }
            }
            PerkKind::GhostCore => {
                self.roguelite.buff_dur_mult *= 1.25;
                self.roguelite.speed_mult *= 1.06;
                self.roguelite.bonus_ttl_mult = (self.roguelite.bonus_ttl_mult * 0.88).max(0.5);
                self.player.phase_timer = (self.player.phase_timer + 3.0).min(PHASE_DURATION * 2.0);
            }
            PerkKind::LaserGrid => {
                self.roguelite.score_mult *= 1.30;
                self.player.score = self.player.score.saturating_add(130);
                let phase = (self.map.lasers.len() as f32) * 2.1;
                if self
                    .map
                    .spawn_laser_barrier(&forbidden, &mut self.rng, phase)
                {
                    self.laser_warned.push(false);
                    map_dirty = true;
                }
            }
            PerkKind::PhaseReflex => {
                self.roguelite.speed_mult *= 1.08;
                self.player.phase_timer = (self.player.phase_timer + 1.8).min(PHASE_DURATION * 2.0);
            }
            PerkKind::PrismShield => {
                self.roguelite.laser_shield_charges =
                    self.roguelite.laser_shield_charges.saturating_add(2);
                self.roguelite.score_mult *= 1.20;
                self.roguelite.speed_mult *= 1.08;
                let phase = (self.map.lasers.len() as f32) * 1.9;
                if self
                    .map
                    .spawn_laser_barrier(&forbidden, &mut self.rng, phase)
                {
                    self.laser_warned.push(false);
                    map_dirty = true;
                }
            }
            PerkKind::HyperFlow => {
                self.roguelite.combo_window_bonus += 2.2;
                self.roguelite.score_mult *= 1.15;
                self.roguelite.speed_mult *= 1.08;
            }
            PerkKind::Overclock => {
                self.roguelite.combo_score_mult *= 1.45;
                self.roguelite.speed_mult *= 1.14;
            }
            PerkKind::MagnetPulse => {
                self.roguelite.magnet_range_bonus += 3;
                self.player.magnet_timer =
                    (self.player.magnet_timer + 4.0).min(MAGNET_DURATION * 2.0);
                if self
                    .map
                    .add_roguelite_obstacles(&forbidden, self.wall_mode, head, &mut self.rng)
                {
                    map_dirty = true;
                }
            }
            PerkKind::GoldenHarvest => {
                self.roguelite.bonus_every_apples = self.roguelite.bonus_every_apples.min(3);
                self.roguelite.bonus_ttl_mult = (self.roguelite.bonus_ttl_mult * 0.82).max(0.5);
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
            PerkKind::BloodContract => {
                self.roguelite.score_mult *= 1.75;
                self.player.score = self.player.score.saturating_add(200);
                self.roguelite.speed_mult *= 1.18;
                let phase = (self.map.lasers.len() as f32) * 1.7;
                if self
                    .map
                    .spawn_laser_barrier(&forbidden, &mut self.rng, phase)
                {
                    self.laser_warned.push(false);
                    map_dirty = true;
                }
            }
        }

        let unlocked = unlock_new_synergies(
            &mut self.roguelite,
            &mut self.player.phase_timer,
            PHASE_DURATION * 2.0,
        );

        if map_dirty {
            self.map_version = self.map_version.wrapping_add(1);
            self.ai
                .rebuild_for_map(&self.map, Some(&self.player.body), &mut self.rng);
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

        // Каждая 5-я волна — Босс-ивент; каждая 3-я — мини-ивент арены
        let spawned_event = self.arena_events.trigger_wave_event(
            self.roguelite.wave,
            &self.map,
            &self.player.body,
            self.wall_mode,
            &mut self.rng,
        );

        if !silent {
            let lang = self.lang();
            let hpos = vec2(head.x as f32, head.y as f32);
            self.fx.spawn_shockwave(hpos, 4.2, 0.5, perk.color());
            self.fx.spawn_popup(
                hpos,
                perk_title(lang, perk).to_owned(),
                1.2,
                perk.color(),
                19.0,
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
                        20.0,
                    );
                }
            } else if perk.rarity() != PerkRarity::Common {
                audio.play(SfxKind::Synergy, 0.34);
            } else {
                audio.play(SfxKind::Perk, 0.40);
            }

            if let Some(ev_kind) = spawned_event {
                let label = match ev_kind {
                    ArenaEventKind::PulseStrikes => t(lang, "event_pulse"),
                    ArenaEventKind::HunterDrone => t(lang, "event_drone"),
                    ArenaEventKind::BossLaserSweep => t(lang, "boss_sweep"),
                    ArenaEventKind::BossGuardian => t(lang, "boss_guardian"),
                };
                self.fx.spawn_popup(
                    vec2(10.0, 3.0),
                    label.to_owned(),
                    2.0,
                    self.biome.active.laser,
                    19.0,
                );
                if ev_kind.is_boss() {
                    audio.play(SfxKind::BossWarn, 0.46);
                } else {
                    audio.play_panned(SfxKind::LaserWarn, 0.0, 0.32);
                }
            }
        }

        if self.state == GameState::PerkSelect {
            self.state = GameState::Playing;
            self.trigger_countdown(audio);
        }
        self.check_achievements(false, false, audio, silent);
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
            let gold = self.biome.active.bonus;
            self.fx.spawn_burst(pos, 32, gold, 5.4);
            self.fx.spawn_shockwave(pos, 4.0, 0.48, gold);
            self.add_shake_scaled(4.5, 9.0);
            self.fx.trigger_flash(gold, 0.14, self.reduced_motion());
            self.spring_grid
                .apply_explosive_force(cell_center(at), 52.0, 6.2);
            self.fx
                .spawn_popup(pos, format!("+{gained}!"), 1.05, gold, 21.0);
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
            if self.roguelite.picked_perks.contains(&PerkKind::PhaseReflex) {
                self.player.phase_timer = (self.player.phase_timer + 2.0).min(PHASE_DURATION * 2.0);
            }
        }

        let dur_mult = self.roguelite.buff_dur_mult;
        let scissors_bonus = self.roguelite.scissors_bonus;
        let pos = vec2(at.x as f32, at.y as f32);
        let col = kind.color();
        let pan = AudioEngine::pan_from_grid_x(at.x);
        let lang = self.lang();

        if !silent {
            self.fx.spawn_burst(pos, 26, col, 4.8);
            self.fx.spawn_shockwave(pos, 3.4, 0.45, col);
            self.add_shake_scaled(3.2, 8.0);
            self.spring_grid
                .apply_explosive_force(cell_center(at), 44.0, 5.4);
        }

        match kind {
            PowerUpKind::SlowMo => {
                self.slowmo_timer = SLOWMO_DURATION * dur_mult;
                self.slowmo_by_player = is_player;
                if !silent {
                    self.fx.trigger_flash(col, 0.14, self.reduced_motion());
                    self.fx.spawn_popup(
                        pos,
                        format!("{}!", powerup_label(lang, kind)),
                        1.1,
                        col,
                        19.0,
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
                    self.fx.trigger_flash(col, 0.12, self.reduced_motion());
                    self.fx.spawn_popup(
                        pos,
                        format!("{}!", powerup_label(lang, kind)),
                        1.1,
                        col,
                        19.0,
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
                        19.0,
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
                    let per_seg = 25 + if is_player { scissors_bonus } else { 0 };
                    let pts = if trimmed_cells.is_empty() {
                        40 + if is_player { scissors_bonus } else { 0 }
                    } else {
                        trimmed_cells.len() as u32 * per_seg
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
                    self.fx.spawn_popup(pos, text, 1.1, col, 18.5);
                    audio.play_panned(SfxKind::Scissors, pan, 0.42);
                }
            }
        }
    }

    fn complete_challenge(&mut self, won: bool, audio: &mut AudioEngine, silent: bool) {
        self.player.boosting = false;
        self.player.tick_progress = 1.0;
        self.player.ai_path.clear();
        if let Some(r) = &mut self.rival {
            r.boosting = false;
            r.tick_progress = 1.0;
            r.ai_path.clear();
        }
        self.outcome = Some(if won {
            MatchOutcome::ChallengeWin
        } else {
            MatchOutcome::ChallengeFail
        });
        self.finalize_run_records(won, false, audio);
        self.state = if won {
            GameState::Won
        } else {
            GameState::GameOver
        };
        self.focus_idx = 0;
        self.ui_anim.trigger_overlay(false, self.reduced_motion());
        if !silent {
            let head = self.player.head();
            let pos = vec2(head.x as f32, head.y as f32);
            if won {
                self.fx.spawn_burst(pos, 42, self.biome.active.bonus, 5.5);
                self.fx
                    .spawn_shockwave(pos, 5.0, 0.55, self.biome.active.bonus);
                audio.play(SfxKind::Win, 0.46);
            } else {
                audio.play(SfxKind::Crash, 0.42);
            }
        }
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

        let (pending_outcome, pending_won) = if is_player {
            let out = if self.active_challenge.is_some() {
                MatchOutcome::ChallengeFail
            } else {
                match self.game_mode {
                    GameMode::VsAi | GameMode::AiSpectator => MatchOutcome::AiWinPlayerCrash,
                    GameMode::Local2P => MatchOutcome::P2WinP1Crash,
                    _ => MatchOutcome::SoloCrash,
                }
            };
            (out, false)
        } else {
            let out = if self.active_challenge.is_some() {
                MatchOutcome::ChallengeWin
            } else if self.game_mode == GameMode::Local2P {
                MatchOutcome::P1WinP2Crash
            } else {
                MatchOutcome::PlayerWinRivalCrash
            };
            (out, true)
        };

        // Запускаем кинематографичную секвенцию смерти (~0.62с) вместо мгновенного меню
        let dur = if self.game_mode.is_ai_spectator() && self.spectator_speed >= 8.0 {
            0.18
        } else {
            DEATH_SEQ_DURATION
        };
        self.death_seq = Some(crate::types::DeathSequence {
            impact_pos: at,
            timer: 0.0,
            duration: dur,
            shattered_count: 0,
            player_died: is_player,
            pending_outcome,
            pending_won,
        });
        self.state = GameState::Dying;
        self.sim_accum = 0.0;

        if !silent {
            self.hitstop_timer = self.hitstop_timer.max(HITSTOP_CRASH);
            if is_player {
                let red = Color::from_rgba(248, 113, 113, 255);
                self.add_shake_scaled(11.0, 12.0);
                self.fx.trigger_flash(red, 0.24, self.reduced_motion());
                self.fx.spawn_burst(pos, 36, red, 5.5);
                self.fx.spawn_shockwave(pos, 4.0, 0.48, red);
                audio.play_panned(SfxKind::Crash, pan, 0.45);
            } else {
                let green = self.biome.active.player_head;
                let orange = if self.game_mode == GameMode::Local2P {
                    self.biome.active.p2_head
                } else {
                    self.biome.active.rival_head
                };
                self.add_shake_scaled(8.5, 10.5);
                self.fx.trigger_flash(green, 0.18, self.reduced_motion());
                self.fx.spawn_burst(pos, 38, orange, 5.5);
                self.fx.spawn_shockwave(pos, 4.2, 0.50, green);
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
        self.player.boosting = false;
        self.player.tick_progress = 1.0;
        if let Some(r) = &mut self.rival {
            r.boosting = false;
            r.tick_progress = 1.0;
        }
        self.death_seq = Some(crate::types::DeathSequence {
            impact_pos: at,
            timer: 0.0,
            duration: DEATH_SEQ_DURATION,
            shattered_count: 0,
            player_died: true,
            pending_outcome: MatchOutcome::DrawHeadOn,
            pending_won: false,
        });
        self.state = GameState::Dying;
        self.sim_accum = 0.0;

        if !silent {
            self.hitstop_timer = self.hitstop_timer.max(HITSTOP_CRASH);
            let pos = vec2(at.x as f32, at.y as f32);
            let amber = self.biome.active.bonus;
            self.add_shake_scaled(11.0, 12.0);
            self.fx.trigger_flash(amber, 0.22, self.reduced_motion());
            self.fx.spawn_burst(pos, 40, amber, 5.5);
            self.fx.spawn_shockwave(pos, 4.2, 0.50, amber);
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
        let green = self.biome.active.player_head;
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
                self.finalize_run_records(true, false, audio);
                self.state = GameState::Won;
            } else if rival.score > self.player.score {
                self.outcome = Some(if is_2p {
                    MatchOutcome::ScoreWinP2
                } else {
                    MatchOutcome::ScoreWinAi
                });
                self.finalize_run_records(false, false, audio);
                self.state = GameState::GameOver;
            } else {
                self.outcome = Some(MatchOutcome::ScoreDraw);
                self.finalize_run_records(false, false, audio);
                self.state = GameState::GameOver;
            }
            self.focus_idx = 0;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
            if !silent {
                self.fx.spawn_burst(pos, 48, green, 6.0);
                audio.play(SfxKind::Win, 0.45);
            }
        } else {
            self.outcome = Some(if self.active_challenge.is_some() {
                MatchOutcome::ChallengeWin
            } else {
                MatchOutcome::SoloWin
            });
            self.finalize_run_records(true, true, audio);
            self.state = GameState::Won;
            self.focus_idx = 0;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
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
