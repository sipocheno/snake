use macroquad::prelude::*;

use crate::audio::AudioBank;
use crate::game::Game;
use crate::i18n::t;
use crate::input::{GamepadFrame, mouse_pos_vec2};
use crate::storage::SaveData;
use crate::types::{BoardLayout, Direction, GameMode, GameState, ReplayInput, SpeedPreset};
use crate::ui::{
    GameOverAction, LeaderboardAction, MenuAction, PauseAction, ReplayAction, SettingsAction,
    gameover_buttons, leaderboard_buttons, menu_buttons, pause_buttons, perk_card_rects,
    replay_controls, settings_buttons, spectator_speed_rect,
};

impl Game {
    pub fn handle_input(&mut self, audio: &mut AudioBank, pad: &GamepadFrame) {
        self.gamepad_connected = pad.connected;
        let mouse = mouse_pos_vec2();
        let clicked = is_mouse_button_pressed(MouseButton::Left);
        let layout = BoardLayout::compute(self.shake_offset);

        // Глобальные хоткеи
        if is_key_pressed(KeyCode::F2) {
            self.debug.enabled = !self.debug.enabled;
            if self.debug.enabled && self.debug.board_layer == 0 {
                self.debug.board_layer = 1;
            }
            self.refresh_ai_paths();
            audio.play(&audio.toggle, 0.22);
        }

        if is_key_pressed(KeyCode::F3) {
            self.debug.board_layer = (self.debug.board_layer + 1) % 3;
            self.refresh_ai_paths();
            audio.play(&audio.toggle, 0.22);
        }

        if is_key_pressed(KeyCode::M) {
            audio.muted = !audio.muted;
            if audio.muted {
                audio.stop_music();
            } else if audio.music_enabled {
                audio.ensure_music_started();
            }
            self.persist_settings(audio);
        }

        if is_key_pressed(KeyCode::K) {
            audio.music_enabled = !audio.music_enabled;
            if audio.music_enabled && !audio.muted {
                audio.ensure_music_started();
            } else {
                audio.stop_music();
            }
            audio.play(&audio.toggle, 0.22);
            self.persist_settings(audio);
        }

        if is_key_pressed(KeyCode::F) {
            self.postfx_mode = self.postfx_mode.next();
            audio.play(&audio.toggle, 0.25);
            self.persist_settings(audio);
        }

        if is_key_pressed(KeyCode::T) {
            let next_theme = self.theme.id.next();
            self.theme.set_theme(next_theme);
            audio.play(&audio.toggle, 0.25);
            self.persist_settings(audio);
            self.spring_grid
                .apply_explosive_force(vec2(10.0, 10.0), 22.0, 8.0);
        }

        if is_key_pressed(KeyCode::L) {
            self.lighting_enabled = !self.lighting_enabled;
            audio.play(&audio.toggle, 0.24);
            self.persist_settings(audio);
        }

        if is_key_pressed(KeyCode::Y) {
            self.save.settings.lang = self.save.settings.lang.toggle();
            audio.play(&audio.toggle, 0.22);
            self.persist_settings(audio);
        }

        if is_key_pressed(KeyCode::N) && self.state != GameState::Replay {
            self.ai_strategy = self.ai_strategy.next();
            if self.state == GameState::Playing {
                self.recorder.record_event(
                    self.sim_tick,
                    0,
                    ReplayInput::SetAiStrategy(self.ai_strategy),
                );
            }
            self.refresh_ai_paths();
            audio.play(&audio.toggle, 0.24);
            self.persist_settings(audio);
        }

        if is_key_pressed(KeyCode::B)
            && !matches!(
                self.game_mode,
                GameMode::Local2P | GameMode::Daily | GameMode::AiSpectator
            )
            && !matches!(
                self.state,
                GameState::Replay
                    | GameState::PerkSelect
                    | GameState::Settings
                    | GameState::Leaderboard
            )
        {
            self.ai_enabled = !self.ai_enabled;
            self.player.input_queue.clear();
            if self.state == GameState::Playing {
                self.recorder.record_event(
                    self.sim_tick,
                    0,
                    ReplayInput::ToggleAi(self.ai_enabled),
                );
            }
            self.refresh_ai_paths();
            audio.play(&audio.toggle, 0.30);
        }

        match self.state {
            GameState::Menu => self.handle_menu_input(audio, pad, mouse, clicked, &layout),
            GameState::Settings => self.handle_settings_input(audio, pad, mouse, clicked, &layout),
            GameState::Leaderboard => {
                self.handle_leaderboard_input(audio, pad, mouse, clicked, &layout)
            }
            GameState::Playing => self.handle_playing_input(audio, pad, mouse, clicked, &layout),
            GameState::PerkSelect => self.handle_perk_input(audio, pad, mouse, clicked, &layout),
            GameState::Paused => self.handle_paused_input(audio, pad, mouse, clicked, &layout),
            GameState::Replay => self.handle_replay_input(audio, pad, mouse, clicked, &layout),
            GameState::GameOver | GameState::Won => {
                self.handle_gameover_input(audio, pad, mouse, clicked, &layout)
            }
        }
    }

    fn handle_menu_input(
        &mut self,
        audio: &mut AudioBank,
        pad: &GamepadFrame,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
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
            self.game_mode = self.game_mode.next();
            if matches!(self.game_mode, GameMode::Local2P | GameMode::Daily) {
                self.ai_enabled = false;
            } else if self.game_mode.is_ai_spectator() {
                self.ai_enabled = true;
            }
            changed = true;
            rebuild = true;
        } else if is_key_pressed(KeyCode::G) && self.game_mode != GameMode::Daily {
            self.map_mode = self.map_mode.next();
            changed = true;
            rebuild = true;
        } else if is_key_pressed(KeyCode::X) && self.game_mode != GameMode::Daily {
            self.lasers_enabled = !self.lasers_enabled;
            changed = true;
            rebuild = true;
        } else if is_key_pressed(KeyCode::Tab) && self.game_mode != GameMode::Daily {
            self.wall_mode = self.wall_mode.toggle();
            changed = true;
            rebuild = true;
        } else if is_key_pressed(KeyCode::H) {
            self.leaderboard_scroll = 0;
            self.state = GameState::Leaderboard;
            self.ui_anim.trigger_overlay(false);
            audio.play(&audio.toggle, 0.22);
            return;
        } else if is_key_pressed(KeyCode::O) {
            self.settings_return_state = GameState::Menu;
            self.state = GameState::Settings;
            self.ui_anim.trigger_overlay(false);
            audio.play(&audio.toggle, 0.22);
            return;
        } else if is_key_pressed(KeyCode::W) {
            if let Some(rep) = self.pick_default_replay() {
                self.start_replay(rep, audio);
                return;
            }
        } else if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) || pad.confirm {
            self.start_new_run(audio);
            return;
        }

        if clicked {
            for (rect, action) in menu_buttons(self, layout) {
                if rect.contains(mouse) {
                    self.ui_anim.trigger_click();
                    match action {
                        MenuAction::Mode => {
                            self.game_mode = self.game_mode.next();
                            if matches!(self.game_mode, GameMode::Local2P | GameMode::Daily) {
                                self.ai_enabled = false;
                            } else if self.game_mode.is_ai_spectator() {
                                self.ai_enabled = true;
                            }
                            changed = true;
                            rebuild = true;
                        }
                        MenuAction::Map => {
                            if self.game_mode != GameMode::Daily {
                                self.map_mode = self.map_mode.next();
                                changed = true;
                                rebuild = true;
                            }
                        }
                        MenuAction::Lasers => {
                            if self.game_mode != GameMode::Daily {
                                self.lasers_enabled = !self.lasers_enabled;
                                changed = true;
                                rebuild = true;
                            }
                        }
                        MenuAction::Theme => {
                            let next = self.theme.id.next();
                            self.theme.set_theme(next);
                            changed = true;
                        }
                        MenuAction::Speed => {
                            if self.game_mode != GameMode::Daily {
                                self.speed_preset = self.speed_preset.next();
                                changed = true;
                            }
                        }
                        MenuAction::Walls => {
                            if self.game_mode != GameMode::Daily {
                                self.wall_mode = self.wall_mode.toggle();
                                changed = true;
                                rebuild = true;
                            }
                        }
                        MenuAction::Autopilot => {
                            if !matches!(
                                self.game_mode,
                                GameMode::Local2P | GameMode::Daily | GameMode::AiSpectator
                            ) {
                                self.ai_enabled = !self.ai_enabled;
                                changed = true;
                            }
                        }
                        MenuAction::AiStrategy => {
                            self.ai_strategy = self.ai_strategy.next();
                            changed = true;
                        }
                        MenuAction::Ai2Strategy => {
                            self.ai2_strategy = self.ai2_strategy.next();
                            changed = true;
                        }
                        MenuAction::Lighting => {
                            self.lighting_enabled = !self.lighting_enabled;
                            changed = true;
                        }
                        MenuAction::PostFx => {
                            self.postfx_mode = self.postfx_mode.next();
                            changed = true;
                        }
                        MenuAction::Music => {
                            audio.music_enabled = !audio.music_enabled;
                            if audio.music_enabled && !audio.muted {
                                audio.ensure_music_started();
                            } else {
                                audio.stop_music();
                            }
                            changed = true;
                        }
                        MenuAction::Leaderboard => {
                            self.leaderboard_scroll = 0;
                            self.state = GameState::Leaderboard;
                            self.ui_anim.trigger_overlay(false);
                            audio.play(&audio.toggle, 0.22);
                            return;
                        }
                        MenuAction::Settings => {
                            self.settings_return_state = GameState::Menu;
                            self.state = GameState::Settings;
                            self.ui_anim.trigger_overlay(false);
                            audio.play(&audio.toggle, 0.22);
                            return;
                        }
                        MenuAction::Lang => {
                            self.save.settings.lang = self.save.settings.lang.toggle();
                            changed = true;
                        }
                        MenuAction::WatchReplay => {
                            if let Some(rep) = self.pick_default_replay() {
                                self.start_replay(rep, audio);
                                return;
                            }
                        }
                        MenuAction::Play => {
                            self.start_new_run(audio);
                            return;
                        }
                    }
                    break;
                }
            }
        }

        if changed {
            audio.play(&audio.toggle, 0.22);
            self.persist_settings(audio);
            if rebuild {
                self.rebuild_menu_preview();
            }
        }
    }

    fn handle_settings_input(
        &mut self,
        audio: &mut AudioBank,
        pad: &GamepadFrame,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Tab) || pad.back {
            self.state = self.settings_return_state;
            self.ui_anim.trigger_overlay(false);
            audio.play(&audio.toggle, 0.20);
            return;
        }

        if !clicked {
            return;
        }
        let mut changed = false;
        for (rect, action) in settings_buttons(layout) {
            if rect.contains(mouse) {
                self.ui_anim.trigger_click();
                match action {
                    SettingsAction::SfxDown => {
                        self.save.settings.sfx_volume =
                            (self.save.settings.sfx_volume - 0.1).clamp(0.0, 1.0);
                        audio.sfx_volume = self.save.settings.sfx_volume;
                        changed = true;
                    }
                    SettingsAction::SfxUp => {
                        self.save.settings.sfx_volume =
                            (self.save.settings.sfx_volume + 0.1).clamp(0.0, 1.0);
                        audio.sfx_volume = self.save.settings.sfx_volume;
                        changed = true;
                    }
                    SettingsAction::MusicDown => {
                        self.save.settings.music_volume =
                            (self.save.settings.music_volume - 0.1).clamp(0.0, 1.0);
                        audio.music_volume = self.save.settings.music_volume;
                        changed = true;
                    }
                    SettingsAction::MusicUp => {
                        self.save.settings.music_volume =
                            (self.save.settings.music_volume + 0.1).clamp(0.0, 1.0);
                        audio.music_volume = self.save.settings.music_volume;
                        if audio.music_volume > 0.01 && audio.music_enabled && !audio.muted {
                            audio.ensure_music_started();
                        }
                        changed = true;
                    }
                    SettingsAction::BloomDown => {
                        self.save.settings.bloom_intensity =
                            (self.save.settings.bloom_intensity - 0.15).clamp(0.0, 1.5);
                        changed = true;
                    }
                    SettingsAction::BloomUp => {
                        self.save.settings.bloom_intensity =
                            (self.save.settings.bloom_intensity + 0.15).clamp(0.0, 1.5);
                        changed = true;
                    }
                    SettingsAction::ShakeDown => {
                        self.save.settings.shake_intensity =
                            (self.save.settings.shake_intensity - 0.2).clamp(0.0, 1.4);
                        changed = true;
                    }
                    SettingsAction::ShakeUp => {
                        self.save.settings.shake_intensity =
                            (self.save.settings.shake_intensity + 0.2).clamp(0.0, 1.4);
                        changed = true;
                    }
                    SettingsAction::GhostToggle => {
                        self.save.settings.ghost_enabled = !self.save.settings.ghost_enabled;
                        changed = true;
                    }
                    SettingsAction::GhostSeedToggle => {
                        self.save.settings.ghost_same_seed = !self.save.settings.ghost_same_seed;
                        changed = true;
                    }
                    SettingsAction::LangToggle => {
                        self.save.settings.lang = self.save.settings.lang.toggle();
                        changed = true;
                    }
                    SettingsAction::Back => {
                        self.state = self.settings_return_state;
                        self.ui_anim.trigger_overlay(false);
                        audio.play(&audio.toggle, 0.22);
                        return;
                    }
                }
                break;
            }
        }
        if changed {
            audio.play(&audio.toggle, 0.22);
            self.persist_settings(audio);
        }
    }

    fn handle_leaderboard_input(
        &mut self,
        audio: &mut AudioBank,
        pad: &GamepadFrame,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Tab) || pad.back {
            self.state = GameState::Menu;
            self.ui_anim.trigger_overlay(false);
            audio.play(&audio.toggle, 0.20);
            return;
        }
        let rows = self.save.sorted_leaderboard();
        let max_scroll = rows.len().saturating_sub(6);

        if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
            self.leaderboard_scroll = self.leaderboard_scroll.saturating_sub(1);
        } else if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
            self.leaderboard_scroll = (self.leaderboard_scroll + 1).min(max_scroll);
        }

        if !clicked {
            return;
        }
        for (rect, action) in leaderboard_buttons(self, layout) {
            if rect.contains(mouse) {
                self.ui_anim.trigger_click();
                match action {
                    LeaderboardAction::WatchRow(idx) => {
                        if let Some(row) = rows.get(idx)
                            && let Some(rep) = self.save.replay_for_row(&row.key, row.is_daily)
                        {
                            self.start_replay(rep, audio);
                            return;
                        }
                    }
                    LeaderboardAction::RaceRow(idx) => {
                        if let Some(row) = rows.get(idx)
                            && let Some(rep) = self.save.replay_for_row(&row.key, row.is_daily)
                        {
                            self.start_ghost_race(rep, audio);
                            return;
                        }
                    }
                    LeaderboardAction::ScrollUp => {
                        self.leaderboard_scroll = self.leaderboard_scroll.saturating_sub(1);
                        audio.play(&audio.toggle, 0.18);
                    }
                    LeaderboardAction::ScrollDown => {
                        self.leaderboard_scroll = (self.leaderboard_scroll + 1).min(max_scroll);
                        audio.play(&audio.toggle, 0.18);
                    }
                    LeaderboardAction::ImportReplay => {
                        self.try_import_replay(audio);
                        return;
                    }
                    LeaderboardAction::Back => {
                        self.state = GameState::Menu;
                        self.ui_anim.trigger_overlay(false);
                        audio.play(&audio.toggle, 0.20);
                        return;
                    }
                }
                break;
            }
        }
    }

    fn handle_playing_input(
        &mut self,
        audio: &mut AudioBank,
        pad: &GamepadFrame,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::P)
            || is_key_pressed(KeyCode::Escape)
            || pad.pause
        {
            self.state = GameState::Paused;
            self.ui_anim.trigger_overlay(false);
            self.clear_boosts_for_interrupt(true);
            return;
        }
        if is_key_pressed(KeyCode::R) || pad.restart {
            self.start_new_run(audio);
            return;
        }

        // Режим AI vs AI Spectator / Benchmark: переключение скорости 1x / 4x / 8x / 16x
        if self.game_mode.is_ai_spectator() {
            if is_key_pressed(KeyCode::S)
                || (clicked && spectator_speed_rect(layout).contains(mouse))
            {
                self.cycle_spectator_speed();
                audio.play(&audio.toggle, 0.20);
            }
            return;
        }

        let p1_boost = if self.game_mode == GameMode::Local2P {
            is_key_down(KeyCode::LeftShift) || pad.p1_boost
        } else {
            is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift) || pad.p1_boost
        };
        if p1_boost != self.prev_p1_boost {
            self.prev_p1_boost = p1_boost;
            self.recorder
                .record_event(self.sim_tick, 0, ReplayInput::Boost(p1_boost));
        }
        self.player.boosting = p1_boost;

        if !self.ai_enabled {
            let mut p1_dirs: Vec<Direction> = Vec::with_capacity(2);
            if let Some(d) = pad.p1_dir {
                p1_dirs.push(d);
            }
            if self.game_mode == GameMode::Local2P {
                if is_key_pressed(KeyCode::W) {
                    p1_dirs.push(Direction::Up);
                }
                if is_key_pressed(KeyCode::S) {
                    p1_dirs.push(Direction::Down);
                }
                if is_key_pressed(KeyCode::A) {
                    p1_dirs.push(Direction::Left);
                }
                if is_key_pressed(KeyCode::D) {
                    p1_dirs.push(Direction::Right);
                }
            } else {
                if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
                    p1_dirs.push(Direction::Up);
                }
                if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
                    p1_dirs.push(Direction::Down);
                }
                if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
                    p1_dirs.push(Direction::Left);
                }
                if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
                    p1_dirs.push(Direction::Right);
                }
            }

            for d in p1_dirs {
                self.queue_snake_direction(true, d, audio, true, false);
            }
        }

        if self.game_mode == GameMode::Local2P {
            let p2_boost = is_key_down(KeyCode::RightShift);
            if p2_boost != self.prev_p2_boost {
                self.prev_p2_boost = p2_boost;
                self.recorder
                    .record_event(self.sim_tick, 1, ReplayInput::Boost(p2_boost));
            }
            if let Some(r) = &mut self.rival {
                r.boosting = p2_boost;
            }

            let mut p2_dirs: Vec<Direction> = Vec::with_capacity(2);
            if is_key_pressed(KeyCode::Up) {
                p2_dirs.push(Direction::Up);
            }
            if is_key_pressed(KeyCode::Down) {
                p2_dirs.push(Direction::Down);
            }
            if is_key_pressed(KeyCode::Left) {
                p2_dirs.push(Direction::Left);
            }
            if is_key_pressed(KeyCode::Right) {
                p2_dirs.push(Direction::Right);
            }
            for d in p2_dirs {
                self.queue_snake_direction(false, d, audio, true, false);
            }
        }
    }

    fn handle_perk_input(
        &mut self,
        audio: &mut AudioBank,
        pad: &GamepadFrame,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let mut picked: Option<usize> = None;

        if is_key_pressed(KeyCode::Key1) {
            picked = Some(0);
        } else if is_key_pressed(KeyCode::Key2) {
            picked = Some(1);
        } else if is_key_pressed(KeyCode::Key3) {
            picked = Some(2);
        } else if is_key_pressed(KeyCode::Left)
            || is_key_pressed(KeyCode::A)
            || pad.p1_dir == Some(Direction::Left)
        {
            self.roguelite.selected_offer = (self.roguelite.selected_offer + 2) % 3;
            audio.play(&audio.toggle, 0.18);
        } else if is_key_pressed(KeyCode::Right)
            || is_key_pressed(KeyCode::D)
            || pad.p1_dir == Some(Direction::Right)
        {
            self.roguelite.selected_offer = (self.roguelite.selected_offer + 1) % 3;
            audio.play(&audio.toggle, 0.18);
        } else if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) || pad.confirm {
            picked = Some(self.roguelite.selected_offer);
        }

        let cards = perk_card_rects(layout);
        for (i, rect) in cards.iter().enumerate() {
            if rect.contains(mouse) {
                self.roguelite.selected_offer = i;
                if clicked {
                    picked = Some(i);
                }
            }
        }

        if let Some(idx) = picked {
            self.ui_anim.trigger_click();
            self.recorder
                .record_event(self.sim_tick, 0, ReplayInput::PickPerk(idx as u8));
            self.apply_perk_choice(idx, audio, false);
        }
    }

    fn handle_paused_input(
        &mut self,
        audio: &mut AudioBank,
        pad: &GamepadFrame,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::P)
            || is_key_pressed(KeyCode::Escape)
            || pad.pause
            || pad.confirm
        {
            self.state = GameState::Playing;
        } else if is_key_pressed(KeyCode::R) || pad.restart {
            self.start_new_run(audio);
        } else if is_key_pressed(KeyCode::Tab) || pad.back {
            self.rebuild_menu_preview();
        } else if clicked {
            for (rect, action) in pause_buttons(layout) {
                if rect.contains(mouse) {
                    self.ui_anim.trigger_click();
                    match action {
                        PauseAction::Resume => self.state = GameState::Playing,
                        PauseAction::Restart => self.start_new_run(audio),
                        PauseAction::Settings => {
                            self.settings_return_state = GameState::Paused;
                            self.state = GameState::Settings;
                            self.ui_anim.trigger_overlay(false);
                            audio.play(&audio.toggle, 0.22);
                        }
                        PauseAction::Menu => self.rebuild_menu_preview(),
                    }
                    break;
                }
            }
        }
    }

    fn handle_replay_input(
        &mut self,
        audio: &mut AudioBank,
        pad: &GamepadFrame,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let mut seek_to: Option<u64> = None;
        let mut restart_and_play = false;
        let mut exit_menu = false;

        if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::P) || pad.confirm {
            if let Some(rp) = &mut self.replay_player {
                if rp.finished {
                    restart_and_play = true;
                } else {
                    rp.paused = !rp.paused;
                }
            }
        } else if is_key_pressed(KeyCode::S) {
            if let Some(rp) = &mut self.replay_player {
                rp.cycle_speed();
            }
        } else if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
            seek_to = Some(self.sim_tick.saturating_sub(180));
        } else if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
            seek_to = Some(self.sim_tick.saturating_add(180));
        } else if is_key_pressed(KeyCode::E) {
            self.try_export_replay(audio);
        } else if is_key_pressed(KeyCode::R) {
            restart_and_play = true;
        } else if is_key_pressed(KeyCode::Tab) || is_key_pressed(KeyCode::Escape) || pad.back {
            exit_menu = true;
        }

        if clicked {
            let (btns, timeline) = replay_controls(layout);
            if timeline.contains(mouse) {
                if let Some(rp) = &self.replay_player {
                    let frac = ((mouse.x - timeline.x) / timeline.w).clamp(0.0, 1.0);
                    seek_to = Some((frac * rp.data.total_ticks as f32) as u64);
                }
            } else {
                for (rect, action) in btns {
                    if rect.contains(mouse) {
                        self.ui_anim.trigger_click();
                        match action {
                            ReplayAction::PlayPause => {
                                if let Some(rp) = &mut self.replay_player {
                                    if rp.finished {
                                        restart_and_play = true;
                                    } else {
                                        rp.paused = !rp.paused;
                                    }
                                }
                            }
                            ReplayAction::Rewind => {
                                seek_to = Some(self.sim_tick.saturating_sub(180));
                            }
                            ReplayAction::Forward => {
                                seek_to = Some(self.sim_tick.saturating_add(180));
                            }
                            ReplayAction::Speed => {
                                if let Some(rp) = &mut self.replay_player {
                                    rp.cycle_speed();
                                }
                            }
                            ReplayAction::Export => self.try_export_replay(audio),
                            ReplayAction::Exit => exit_menu = true,
                        }
                        break;
                    }
                }
            }
        }

        if exit_menu {
            self.rebuild_menu_preview();
        } else if restart_and_play {
            if let Some((data, speed)) = self
                .replay_player
                .as_ref()
                .map(|rp| (rp.data.clone(), rp.speed))
            {
                self.start_replay(data, audio);
                if let Some(rp) = &mut self.replay_player {
                    rp.speed = speed;
                }
            }
        } else if let Some(t) = seek_to {
            self.seek_replay(t, audio);
        }
    }

    fn handle_gameover_input(
        &mut self,
        audio: &mut AudioBank,
        pad: &GamepadFrame,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::R)
            || pad.confirm
            || pad.restart
        {
            self.start_new_run(audio);
        } else if is_key_pressed(KeyCode::W) {
            if let Some(rep) = self.last_replay.clone() {
                self.start_replay(rep, audio);
            }
        } else if is_key_pressed(KeyCode::E) {
            self.try_export_replay(audio);
        } else if is_key_pressed(KeyCode::Tab) || is_key_pressed(KeyCode::Escape) || pad.back {
            self.rebuild_menu_preview();
        } else if clicked {
            for (rect, action) in gameover_buttons(self, layout) {
                if rect.contains(mouse) {
                    self.ui_anim.trigger_click();
                    match action {
                        GameOverAction::Retry => self.start_new_run(audio),
                        GameOverAction::WatchReplay => {
                            if let Some(rep) = self.last_replay.clone() {
                                self.start_replay(rep, audio);
                            }
                        }
                        GameOverAction::ExportReplay => self.try_export_replay(audio),
                        GameOverAction::Menu => self.rebuild_menu_preview(),
                    }
                    break;
                }
            }
        }
    }

    fn pick_default_replay(&self) -> Option<crate::types::ReplayData> {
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

    fn try_export_replay(&mut self, audio: &AudioBank) {
        let lang = self.lang();
        let rep = self
            .replay_player
            .as_ref()
            .map(|rp| rp.data.clone())
            .or_else(|| self.last_replay.clone());
        let Some(data) = rep else {
            self.ui_anim.show_toast(t(lang, "no_replay").to_owned());
            return;
        };
        if SaveData::export_replay_json(&data) {
            self.ui_anim.show_toast(t(lang, "exported_ok").to_owned());
            audio.play(&audio.perk, 0.30);
        } else {
            self.ui_anim.show_toast(t(lang, "export_fail").to_owned());
        }
    }

    fn try_import_replay(&mut self, audio: &mut AudioBank) {
        let lang = self.lang();
        if let Some(rep) = SaveData::import_replay_json() {
            self.ui_anim.show_toast(t(lang, "imported_ok").to_owned());
            self.start_replay(rep, audio);
        } else {
            self.ui_anim.show_toast(t(lang, "import_fail").to_owned());
            audio.play(&audio.toggle, 0.20);
        }
    }
}
