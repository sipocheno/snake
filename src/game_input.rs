use glam::vec2;
use winit::keyboard::KeyCode;

use crate::audio::{AudioEngine, SfxKind};
use crate::game::Game;
use crate::i18n::t;
use crate::input::InputState;
use crate::storage::SaveData;
use crate::types::{BoardLayout, Direction, GameMode, GameState, ReplayInput, SpeedPreset};
use crate::ui::{
    GameOverAction, HowToPlayAction, LeaderboardAction, MenuAction, PauseAction, ReplayAction,
    SettingsAction, gameover_buttons, help_buttons, leaderboard_buttons, menu_buttons,
    pause_buttons, perk_card_rects, replay_controls, settings_buttons, spectator_speed_rect,
};

impl Game {
    pub fn handle_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        screen_w: f32,
        screen_h: f32,
    ) {
        self.gamepad_connected = input.gamepad.connected;
        if input.any_gesture {
            audio.try_open_stream();
        }

        // Автопауза при потере фокуса окна (не мешает AI-бенчмарку)
        if input.focus_lost && self.state == GameState::Playing && !self.game_mode.is_ai_spectator()
        {
            self.state = GameState::Paused;
            self.countdown_timer = 0.0;
            self.ui_anim.trigger_overlay(false);
            self.clear_boosts_for_interrupt(true);
            let msg = t(self.lang(), "auto_paused").to_owned();
            self.ui_anim.show_toast(msg);
            return;
        }

        let mouse = input.mouse_pos;
        let clicked = input.mouse_left_pressed;
        let layout = BoardLayout::compute(screen_w, screen_h, self.shake_offset);

        // Тактильный звук ховера UI-кнопок
        self.update_ui_hover(mouse, &layout, audio);

        // Глобальные хоткеи
        if input.is_key_pressed(KeyCode::F2) {
            self.debug.enabled = !self.debug.enabled;
            if self.debug.enabled && self.debug.board_layer == 0 {
                self.debug.board_layer = 1;
            }
            self.refresh_ai_paths();
            audio.play(SfxKind::Toggle, 0.22);
        }

        if input.is_key_pressed(KeyCode::F3) {
            self.debug.board_layer = (self.debug.board_layer + 1) % 3;
            self.refresh_ai_paths();
            audio.play(SfxKind::Toggle, 0.22);
        }

        if input.is_key_pressed(KeyCode::KeyM) {
            audio.muted = !audio.muted;
            if audio.muted {
                audio.stop_music();
            } else if audio.music_enabled {
                audio.ensure_music_started();
            }
            self.persist_settings(audio);
        }

        if input.is_key_pressed(KeyCode::KeyK) {
            audio.music_enabled = !audio.music_enabled;
            if audio.music_enabled && !audio.muted {
                audio.ensure_music_started();
            } else {
                audio.stop_music();
            }
            audio.play(SfxKind::Toggle, 0.22);
            self.persist_settings(audio);
        }

        if input.is_key_pressed(KeyCode::KeyF) {
            self.postfx_mode = self.postfx_mode.next();
            audio.play(SfxKind::Toggle, 0.25);
            self.persist_settings(audio);
        }

        if input.is_key_pressed(KeyCode::KeyT) {
            let next_theme = self.theme.id.next();
            self.theme.set_theme(next_theme);
            audio.play(SfxKind::Toggle, 0.25);
            self.persist_settings(audio);
            self.spring_grid
                .apply_explosive_force(vec2(10.0, 10.0), 22.0, 8.0);
        }

        if input.is_key_pressed(KeyCode::KeyL) {
            self.lighting_enabled = !self.lighting_enabled;
            audio.play(SfxKind::Toggle, 0.24);
            self.persist_settings(audio);
        }

        if input.is_key_pressed(KeyCode::KeyY) {
            self.save.settings.lang = self.save.settings.lang.toggle();
            audio.play(SfxKind::Toggle, 0.22);
            self.persist_settings(audio);
        }

        if input.is_key_pressed(KeyCode::KeyN) && self.state != GameState::Replay {
            self.ai_strategy = self.ai_strategy.next();
            if self.state == GameState::Playing {
                self.recorder.record_event(
                    self.sim_tick,
                    0,
                    ReplayInput::SetAiStrategy(self.ai_strategy),
                );
            }
            self.refresh_ai_paths();
            audio.play(SfxKind::Toggle, 0.24);
            self.persist_settings(audio);
        }

        if input.is_key_pressed(KeyCode::KeyB)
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
                    | GameState::HowToPlay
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
            audio.play(SfxKind::Toggle, 0.30);
        }

        match self.state {
            GameState::Menu => self.handle_menu_input(input, audio, mouse, clicked, &layout),
            GameState::Settings => {
                self.handle_settings_input(input, audio, mouse, clicked, &layout)
            }
            GameState::Leaderboard => {
                self.handle_leaderboard_input(input, audio, mouse, clicked, &layout)
            }
            GameState::HowToPlay => self.handle_help_input(input, audio, mouse, clicked, &layout),
            GameState::Playing => self.handle_playing_input(input, audio, mouse, clicked, &layout),
            GameState::PerkSelect => self.handle_perk_input(input, audio, mouse, clicked, &layout),
            GameState::Paused => self.handle_paused_input(input, audio, mouse, clicked, &layout),
            GameState::Replay => self.handle_replay_input(input, audio, mouse, clicked, &layout),
            GameState::GameOver | GameState::Won => {
                self.handle_gameover_input(input, audio, mouse, clicked, &layout)
            }
        }
    }

    fn update_ui_hover(
        &mut self,
        mouse: glam::Vec2,
        layout: &BoardLayout,
        audio: &mut AudioEngine,
    ) {
        let hovered: Option<u32> = match self.state {
            GameState::Menu => menu_buttons(self, layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 100 + i as u32),
            GameState::Settings => settings_buttons(layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 200 + i as u32),
            GameState::Leaderboard => leaderboard_buttons(self, layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 300 + i as u32),
            GameState::HowToPlay => help_buttons(layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 400 + i as u32),
            GameState::Paused => pause_buttons(layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 500 + i as u32),
            GameState::PerkSelect => perk_card_rects(layout)
                .into_iter()
                .enumerate()
                .find(|(_, r)| r.contains(mouse))
                .map(|(i, _)| 600 + i as u32),
            GameState::GameOver | GameState::Won => gameover_buttons(self, layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 700 + i as u32),
            GameState::Replay => {
                let (btns, _) = replay_controls(layout);
                btns.into_iter()
                    .enumerate()
                    .find(|(_, (r, _))| r.contains(mouse))
                    .map(|(i, _)| 800 + i as u32)
            }
            GameState::Playing => {
                if self.game_mode.is_ai_spectator() && spectator_speed_rect(layout).contains(mouse)
                {
                    Some(900)
                } else {
                    None
                }
            }
        };

        if hovered.is_some() && hovered != self.ui_anim.hovered_id {
            audio.play(SfxKind::UiHover, 0.20);
        }
        self.ui_anim.hovered_id = hovered;
    }

    fn handle_menu_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: glam::Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let pad = &input.gamepad;
        let mut changed = false;
        let mut rebuild = false;
        let confirm_enter = input.is_key_pressed(KeyCode::Enter) && !input.is_alt_down();

        if input.is_key_pressed(KeyCode::Digit1) {
            self.speed_preset = SpeedPreset::Chill;
            changed = true;
        } else if input.is_key_pressed(KeyCode::Digit2) {
            self.speed_preset = SpeedPreset::Classic;
            changed = true;
        } else if input.is_key_pressed(KeyCode::Digit3) {
            self.speed_preset = SpeedPreset::Turbo;
            changed = true;
        } else if input.is_key_pressed(KeyCode::KeyV) {
            self.game_mode = self.game_mode.next();
            if matches!(self.game_mode, GameMode::Local2P | GameMode::Daily) {
                self.ai_enabled = false;
            } else if self.game_mode.is_ai_spectator() {
                self.ai_enabled = true;
            }
            changed = true;
            rebuild = true;
        } else if input.is_key_pressed(KeyCode::KeyG) && self.game_mode != GameMode::Daily {
            self.map_mode = self.map_mode.next();
            changed = true;
            rebuild = true;
        } else if input.is_key_pressed(KeyCode::KeyX) && self.game_mode != GameMode::Daily {
            self.lasers_enabled = !self.lasers_enabled;
            changed = true;
            rebuild = true;
        } else if input.is_key_pressed(KeyCode::Tab) && self.game_mode != GameMode::Daily {
            self.wall_mode = self.wall_mode.toggle();
            changed = true;
            rebuild = true;
        } else if input.is_key_pressed(KeyCode::KeyH) {
            self.leaderboard_scroll = 0;
            self.state = GameState::Leaderboard;
            self.ui_anim.trigger_overlay(false);
            audio.play(SfxKind::UiClick, 0.26);
            return;
        } else if input.is_key_pressed(KeyCode::KeyO) {
            self.settings_return_state = GameState::Menu;
            self.state = GameState::Settings;
            self.ui_anim.trigger_overlay(false);
            audio.play(SfxKind::UiClick, 0.26);
            return;
        } else if input.is_key_pressed(KeyCode::KeyI) || input.is_key_pressed(KeyCode::F1) {
            self.help_return_state = GameState::Menu;
            self.state = GameState::HowToPlay;
            self.ui_anim.trigger_overlay(false);
            audio.play(SfxKind::UiClick, 0.26);
            return;
        } else if input.is_key_pressed(KeyCode::KeyW) {
            if let Some(rep) = self.pick_default_replay() {
                self.start_replay(rep, audio);
                return;
            }
        } else if input.is_key_pressed(KeyCode::Space) || confirm_enter || pad.confirm {
            self.start_new_run(audio);
            return;
        }

        if clicked {
            for (rect, action) in menu_buttons(self, layout) {
                if rect.contains(mouse) {
                    self.ui_anim.trigger_click();
                    audio.play(SfxKind::UiClick, 0.28);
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
                            return;
                        }
                        MenuAction::Settings => {
                            self.settings_return_state = GameState::Menu;
                            self.state = GameState::Settings;
                            self.ui_anim.trigger_overlay(false);
                            return;
                        }
                        MenuAction::HowToPlay => {
                            self.help_return_state = GameState::Menu;
                            self.state = GameState::HowToPlay;
                            self.ui_anim.trigger_overlay(false);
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
            audio.play(SfxKind::Toggle, 0.22);
            self.persist_settings(audio);
            if rebuild {
                self.rebuild_menu_preview();
            }
        }
    }

    fn handle_settings_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: glam::Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if input.is_key_pressed(KeyCode::Escape)
            || input.is_key_pressed(KeyCode::Tab)
            || input.gamepad.back
        {
            self.state = self.settings_return_state;
            self.ui_anim.trigger_overlay(false);
            audio.play(SfxKind::Toggle, 0.20);
            return;
        }

        if !clicked {
            return;
        }
        let mut changed = false;
        for (rect, action) in settings_buttons(layout) {
            if rect.contains(mouse) {
                self.ui_anim.trigger_click();
                audio.play(SfxKind::UiClick, 0.26);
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
                        return;
                    }
                }
                break;
            }
        }
        if changed {
            self.persist_settings(audio);
        }
    }

    fn handle_help_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: glam::Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if input.is_key_pressed(KeyCode::Escape)
            || input.is_key_pressed(KeyCode::Tab)
            || input.is_key_pressed(KeyCode::F1)
            || input.is_key_pressed(KeyCode::Space)
            || input.gamepad.back
        {
            self.state = self.help_return_state;
            self.ui_anim.trigger_overlay(false);
            audio.play(SfxKind::Toggle, 0.20);
            return;
        }
        if clicked {
            for (rect, action) in help_buttons(layout) {
                if rect.contains(mouse) {
                    self.ui_anim.trigger_click();
                    audio.play(SfxKind::UiClick, 0.26);
                    match action {
                        HowToPlayAction::Back => {
                            self.state = self.help_return_state;
                            self.ui_anim.trigger_overlay(false);
                        }
                    }
                    break;
                }
            }
        }
    }

    fn handle_leaderboard_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: glam::Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if input.is_key_pressed(KeyCode::Escape)
            || input.is_key_pressed(KeyCode::Tab)
            || input.gamepad.back
        {
            self.state = GameState::Menu;
            self.ui_anim.trigger_overlay(false);
            audio.play(SfxKind::Toggle, 0.20);
            return;
        }
        let rows = self.save.sorted_leaderboard();
        let max_scroll = rows.len().saturating_sub(6);

        if input.is_key_pressed(KeyCode::ArrowUp)
            || input.is_key_pressed(KeyCode::KeyW)
            || input.scroll_lines > 0.2
        {
            self.leaderboard_scroll = self.leaderboard_scroll.saturating_sub(1);
        } else if input.is_key_pressed(KeyCode::ArrowDown)
            || input.is_key_pressed(KeyCode::KeyS)
            || input.scroll_lines < -0.2
        {
            self.leaderboard_scroll = (self.leaderboard_scroll + 1).min(max_scroll);
        }

        if !clicked {
            return;
        }
        for (rect, action) in leaderboard_buttons(self, layout) {
            if rect.contains(mouse) {
                self.ui_anim.trigger_click();
                audio.play(SfxKind::UiClick, 0.26);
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
                    }
                    LeaderboardAction::ScrollDown => {
                        self.leaderboard_scroll = (self.leaderboard_scroll + 1).min(max_scroll);
                    }
                    LeaderboardAction::ImportReplay => {
                        self.try_import_replay(audio);
                        return;
                    }
                    LeaderboardAction::Back => {
                        self.state = GameState::Menu;
                        self.ui_anim.trigger_overlay(false);
                        return;
                    }
                }
                break;
            }
        }
    }

    fn handle_playing_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: glam::Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let pad = &input.gamepad;

        if input.is_key_pressed(KeyCode::Space)
            || input.is_key_pressed(KeyCode::KeyP)
            || input.is_key_pressed(KeyCode::Escape)
            || pad.pause
        {
            self.state = GameState::Paused;
            self.countdown_timer = 0.0;
            self.ui_anim.trigger_overlay(false);
            self.clear_boosts_for_interrupt(true);
            audio.play(SfxKind::UiClick, 0.22);
            return;
        }
        if input.is_key_pressed(KeyCode::KeyR) || pad.restart {
            self.start_new_run(audio);
            return;
        }

        // Режим AI vs AI Spectator / Benchmark: скорость 1x / 4x / 8x / 16x
        if self.game_mode.is_ai_spectator() {
            if input.is_key_pressed(KeyCode::KeyS)
                || (clicked && spectator_speed_rect(layout).contains(mouse))
            {
                self.cycle_spectator_speed();
                audio.play(SfxKind::UiClick, 0.24);
            }
            return;
        }

        let p1_boost = if self.game_mode == GameMode::Local2P {
            input.is_key_down(KeyCode::ShiftLeft) || pad.p1_boost
        } else {
            input.is_key_down(KeyCode::ShiftLeft)
                || input.is_key_down(KeyCode::ShiftRight)
                || pad.p1_boost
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
                if input.is_key_pressed(KeyCode::KeyW) {
                    p1_dirs.push(Direction::Up);
                }
                if input.is_key_pressed(KeyCode::KeyS) {
                    p1_dirs.push(Direction::Down);
                }
                if input.is_key_pressed(KeyCode::KeyA) {
                    p1_dirs.push(Direction::Left);
                }
                if input.is_key_pressed(KeyCode::KeyD) {
                    p1_dirs.push(Direction::Right);
                }
            } else {
                if input.is_key_pressed(KeyCode::ArrowUp) || input.is_key_pressed(KeyCode::KeyW) {
                    p1_dirs.push(Direction::Up);
                }
                if input.is_key_pressed(KeyCode::ArrowDown) || input.is_key_pressed(KeyCode::KeyS) {
                    p1_dirs.push(Direction::Down);
                }
                if input.is_key_pressed(KeyCode::ArrowLeft) || input.is_key_pressed(KeyCode::KeyA) {
                    p1_dirs.push(Direction::Left);
                }
                if input.is_key_pressed(KeyCode::ArrowRight) || input.is_key_pressed(KeyCode::KeyD)
                {
                    p1_dirs.push(Direction::Right);
                }
            }

            for d in p1_dirs {
                self.queue_snake_direction(true, d, audio, true, false);
            }
        }

        if self.game_mode == GameMode::Local2P {
            let p2_boost = input.is_key_down(KeyCode::ShiftRight);
            if p2_boost != self.prev_p2_boost {
                self.prev_p2_boost = p2_boost;
                self.recorder
                    .record_event(self.sim_tick, 1, ReplayInput::Boost(p2_boost));
            }
            if let Some(r) = &mut self.rival {
                r.boosting = p2_boost;
            }

            let mut p2_dirs: Vec<Direction> = Vec::with_capacity(2);
            if input.is_key_pressed(KeyCode::ArrowUp) {
                p2_dirs.push(Direction::Up);
            }
            if input.is_key_pressed(KeyCode::ArrowDown) {
                p2_dirs.push(Direction::Down);
            }
            if input.is_key_pressed(KeyCode::ArrowLeft) {
                p2_dirs.push(Direction::Left);
            }
            if input.is_key_pressed(KeyCode::ArrowRight) {
                p2_dirs.push(Direction::Right);
            }
            for d in p2_dirs {
                self.queue_snake_direction(false, d, audio, true, false);
            }
        }
    }

    fn handle_perk_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: glam::Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let pad = &input.gamepad;
        let confirm_enter = input.is_key_pressed(KeyCode::Enter) && !input.is_alt_down();
        let mut picked: Option<usize> = None;

        if input.is_key_pressed(KeyCode::Digit1) {
            picked = Some(0);
        } else if input.is_key_pressed(KeyCode::Digit2) {
            picked = Some(1);
        } else if input.is_key_pressed(KeyCode::Digit3) {
            picked = Some(2);
        } else if input.is_key_pressed(KeyCode::ArrowLeft)
            || input.is_key_pressed(KeyCode::KeyA)
            || pad.p1_dir == Some(Direction::Left)
        {
            self.roguelite.selected_offer = (self.roguelite.selected_offer + 2) % 3;
            audio.play(SfxKind::UiHover, 0.22);
        } else if input.is_key_pressed(KeyCode::ArrowRight)
            || input.is_key_pressed(KeyCode::KeyD)
            || pad.p1_dir == Some(Direction::Right)
        {
            self.roguelite.selected_offer = (self.roguelite.selected_offer + 1) % 3;
            audio.play(SfxKind::UiHover, 0.22);
        } else if confirm_enter || input.is_key_pressed(KeyCode::Space) || pad.confirm {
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
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: glam::Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let pad = &input.gamepad;
        if input.is_key_pressed(KeyCode::Space)
            || input.is_key_pressed(KeyCode::KeyP)
            || input.is_key_pressed(KeyCode::Escape)
            || pad.pause
            || pad.confirm
        {
            self.state = GameState::Playing;
            self.trigger_countdown(audio);
        } else if input.is_key_pressed(KeyCode::KeyR) || pad.restart {
            self.start_new_run(audio);
        } else if input.is_key_pressed(KeyCode::F1) || input.is_key_pressed(KeyCode::KeyI) {
            self.help_return_state = GameState::Paused;
            self.state = GameState::HowToPlay;
            self.ui_anim.trigger_overlay(false);
            audio.play(SfxKind::UiClick, 0.24);
        } else if input.is_key_pressed(KeyCode::Tab) || pad.back {
            self.rebuild_menu_preview();
        } else if clicked {
            for (rect, action) in pause_buttons(layout) {
                if rect.contains(mouse) {
                    self.ui_anim.trigger_click();
                    audio.play(SfxKind::UiClick, 0.26);
                    match action {
                        PauseAction::Resume => {
                            self.state = GameState::Playing;
                            self.trigger_countdown(audio);
                        }
                        PauseAction::Restart => self.start_new_run(audio),
                        PauseAction::Settings => {
                            self.settings_return_state = GameState::Paused;
                            self.state = GameState::Settings;
                            self.ui_anim.trigger_overlay(false);
                        }
                        PauseAction::HowToPlay => {
                            self.help_return_state = GameState::Paused;
                            self.state = GameState::HowToPlay;
                            self.ui_anim.trigger_overlay(false);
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
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: glam::Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let pad = &input.gamepad;
        let mut seek_to: Option<u64> = None;
        let mut restart_and_play = false;
        let mut exit_menu = false;

        if input.is_key_pressed(KeyCode::Space)
            || input.is_key_pressed(KeyCode::KeyP)
            || pad.confirm
        {
            if let Some(rp) = &mut self.replay_player {
                if rp.finished {
                    restart_and_play = true;
                } else {
                    rp.paused = !rp.paused;
                }
            }
        } else if input.is_key_pressed(KeyCode::KeyS) {
            if let Some(rp) = &mut self.replay_player {
                rp.cycle_speed();
            }
        } else if input.is_key_pressed(KeyCode::ArrowLeft) || input.is_key_pressed(KeyCode::KeyA) {
            seek_to = Some(self.sim_tick.saturating_sub(180));
        } else if input.is_key_pressed(KeyCode::ArrowRight) || input.is_key_pressed(KeyCode::KeyD) {
            seek_to = Some(self.sim_tick.saturating_add(180));
        } else if input.is_key_pressed(KeyCode::KeyE) {
            self.try_export_replay(audio);
        } else if input.is_key_pressed(KeyCode::KeyR) {
            restart_and_play = true;
        } else if input.is_key_pressed(KeyCode::Tab)
            || input.is_key_pressed(KeyCode::Escape)
            || pad.back
        {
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
                        audio.play(SfxKind::UiClick, 0.24);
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
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: glam::Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let pad = &input.gamepad;
        let confirm_enter = input.is_key_pressed(KeyCode::Enter) && !input.is_alt_down();

        if input.is_key_pressed(KeyCode::Space)
            || confirm_enter
            || input.is_key_pressed(KeyCode::KeyR)
            || pad.confirm
            || pad.restart
        {
            self.start_new_run(audio);
        } else if input.is_key_pressed(KeyCode::KeyW) {
            if let Some(rep) = self.last_replay.clone() {
                self.start_replay(rep, audio);
            }
        } else if input.is_key_pressed(KeyCode::KeyE) {
            self.try_export_replay(audio);
        } else if input.is_key_pressed(KeyCode::Tab)
            || input.is_key_pressed(KeyCode::Escape)
            || pad.back
        {
            self.rebuild_menu_preview();
        } else if clicked {
            for (rect, action) in gameover_buttons(self, layout) {
                if rect.contains(mouse) {
                    self.ui_anim.trigger_click();
                    audio.play(SfxKind::UiClick, 0.26);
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

    fn try_export_replay(&mut self, audio: &mut AudioEngine) {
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
            audio.play(SfxKind::Perk, 0.30);
        } else {
            self.ui_anim.show_toast(t(lang, "export_fail").to_owned());
        }
    }

    fn try_import_replay(&mut self, audio: &mut AudioEngine) {
        let lang = self.lang();
        if let Some(rep) = SaveData::import_replay_json() {
            self.ui_anim.show_toast(t(lang, "imported_ok").to_owned());
            self.start_replay(rep, audio);
        } else {
            self.ui_anim.show_toast(t(lang, "import_fail").to_owned());
            audio.play(SfxKind::Toggle, 0.20);
        }
    }
}
