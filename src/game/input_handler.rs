use glam::{Vec2, vec2};
use winit::keyboard::KeyCode;

use crate::achievements::is_skin_unlocked;
use crate::audio::{AudioEngine, SfxKind};
use crate::challenges::CHALLENGES;
use crate::game::Game;
use crate::i18n::t;
use crate::input::InputState;
use crate::storage::SaveData;
use crate::types::{
    BoardLayout, Direction, GameMode, GameState, RecordsTab, ReplayInput, SnakeSkin, TOTAL_CELLS,
};
use crate::ui::{
    ChallengeAction, CustomAction, GameOverAction, HowToPlayAction, MenuAction, PauseAction,
    RecordsAction, ReplayAction, SettingsAction, challenge_buttons, custom_buttons,
    gameover_buttons, help_buttons, menu_buttons, pause_buttons, perk_card_rects, perk_reroll_rect,
    records_buttons, replay_controls, settings_buttons, spectator_speed_rect,
};

pub const SETTINGS_ROW_COUNT: usize = 12;
pub const SETTINGS_VISIBLE_ROWS: usize = 7;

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

        // Автопауза при потере фокуса окна (не мешает AI vs AI)
        if input.focus_lost && self.state == GameState::Playing && !self.game_mode.is_ai_spectator()
        {
            self.state = GameState::Paused;
            self.focus_idx = 0;
            self.countdown_timer = 0.0;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
            self.clear_boosts_for_interrupt(true);
            let msg = t(self.lang(), "auto_paused").to_owned();
            let col = self.biome.active.combo_accent;
            self.ui_anim.show_toast(msg, col);
            return;
        }

        let mouse = input.mouse_pos;
        let clicked = input.mouse_left_pressed;
        let layout = BoardLayout::compute(screen_w, screen_h, self.shake_offset);

        self.update_ui_hover(mouse, &layout, audio);

        // Глобальные быстрые клавиши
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

        if input.is_key_pressed(KeyCode::KeyT) && self.state != GameState::Playing {
            let next_biome = self.biome.id.next();
            self.biome.set_biome(next_biome);
            audio.play(SfxKind::Toggle, 0.24);
            self.persist_settings(audio);
            self.spring_grid
                .apply_explosive_force(vec2(10.0, 10.0), 20.0, 7.5);
        }

        if input.is_key_pressed(KeyCode::KeyY) {
            self.save.settings.lang = self.save.settings.lang.toggle();
            audio.play(SfxKind::Toggle, 0.22);
            self.persist_settings(audio);
        }

        if input.is_key_pressed(KeyCode::KeyB)
            && self.state == GameState::Playing
            && !matches!(
                self.game_mode,
                GameMode::Local2P | GameMode::Daily | GameMode::Challenge | GameMode::AiSpectator
            )
            && self.active_challenge.is_none()
        {
            self.ai_enabled = !self.ai_enabled;
            self.player.input_queue.clear();
            self.recorder
                .record_event(self.sim_tick, 0, ReplayInput::ToggleAi(self.ai_enabled));
            self.refresh_ai_paths();
            audio.play(SfxKind::Toggle, 0.28);
        }

        match self.state {
            GameState::Menu => self.handle_menu_input(input, audio, mouse, clicked, &layout),
            GameState::CustomRun => self.handle_custom_input(input, audio, mouse, clicked, &layout),
            GameState::Challenges => {
                self.handle_challenges_input(input, audio, mouse, clicked, &layout)
            }
            GameState::Records => self.handle_records_input(input, audio, mouse, clicked, &layout),
            GameState::Settings => {
                self.handle_settings_input(input, audio, mouse, clicked, &layout)
            }
            GameState::HowToPlay => self.handle_help_input(input, audio, mouse, clicked, &layout),
            GameState::Playing => self.handle_playing_input(input, audio, mouse, clicked, &layout),
            GameState::Dying => {}
            GameState::PerkSelect => self.handle_perk_input(input, audio, mouse, clicked, &layout),
            GameState::Paused => self.handle_paused_input(input, audio, mouse, clicked, &layout),
            GameState::Replay => self.handle_replay_input(input, audio, mouse, clicked, &layout),
            GameState::GameOver | GameState::Won => {
                self.handle_gameover_input(input, audio, mouse, clicked, &layout)
            }
        }
    }

    fn update_ui_hover(&mut self, mouse: Vec2, layout: &BoardLayout, audio: &mut AudioEngine) {
        let hovered: Option<u32> = match self.state {
            GameState::Menu => menu_buttons(layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 100 + i as u32),
            GameState::CustomRun => custom_buttons(self, layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 150 + i as u32),
            GameState::Challenges => challenge_buttons(self, layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 180 + i as u32),
            GameState::Settings => settings_buttons(self, layout)
                .into_iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(mouse))
                .map(|(i, _)| 200 + i as u32),
            GameState::Records => records_buttons(self, layout)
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
            GameState::PerkSelect => {
                if perk_reroll_rect(layout).contains(mouse) {
                    Some(609)
                } else {
                    perk_card_rects(layout)
                        .into_iter()
                        .enumerate()
                        .find(|(_, r)| r.contains(mouse))
                        .map(|(i, _)| 600 + i as u32)
                }
            }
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
            GameState::Dying => None,
        };

        if hovered.is_some() && hovered != self.ui_anim.hovered_id {
            audio.play(SfxKind::UiHover, 0.18);
        }
        self.ui_anim.hovered_id = hovered;
    }

    fn handle_menu_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let btns = menu_buttons(layout);
        let count = btns.len();

        if input.nav_up() {
            self.focus_idx = (self.focus_idx + count - 1) % count;
            audio.play(SfxKind::UiHover, 0.18);
        } else if input.nav_down() {
            self.focus_idx = (self.focus_idx + 1) % count;
            audio.play(SfxKind::UiHover, 0.18);
        }

        if input.mouse_moved {
            for (i, (rect, _)) in btns.iter().enumerate() {
                if rect.contains(mouse) {
                    self.focus_idx = i;
                }
            }
        }

        let mut chosen: Option<MenuAction> = None;
        if input.nav_confirm() {
            chosen = btns.get(self.focus_idx).map(|(_, a)| *a);
        } else if input.is_key_pressed(KeyCode::F1) {
            chosen = Some(MenuAction::HowToPlay);
        } else if clicked {
            for (i, (rect, act)) in btns.iter().enumerate() {
                if rect.contains(mouse) {
                    self.focus_idx = i;
                    chosen = Some(*act);
                    break;
                }
            }
        }

        if let Some(action) = chosen {
            self.ui_anim.trigger_click();
            audio.play(SfxKind::UiClick, 0.28);
            match action {
                MenuAction::Play => self.start_quick_play(audio),
                MenuAction::Daily => self.start_daily_run(audio),
                MenuAction::Challenges => {
                    self.focus_idx = 0;
                    self.challenge_scroll = 0;
                    self.state = GameState::Challenges;
                    self.ui_anim.trigger_overlay(false, self.reduced_motion());
                }
                MenuAction::CustomRun => {
                    self.focus_idx = 0;
                    self.state = GameState::CustomRun;
                    self.ui_anim.trigger_overlay(false, self.reduced_motion());
                }
                MenuAction::Records => {
                    self.focus_idx = 0;
                    self.records_scroll = 0;
                    self.state = GameState::Records;
                    self.ui_anim.trigger_overlay(false, self.reduced_motion());
                }
                MenuAction::HowToPlay => {
                    self.focus_idx = 0;
                    self.help_return_state = GameState::Menu;
                    self.state = GameState::HowToPlay;
                    self.ui_anim.trigger_overlay(false, self.reduced_motion());
                }
                MenuAction::Settings => {
                    self.focus_idx = 0;
                    self.settings_scroll = 0;
                    self.settings_return_state = GameState::Menu;
                    self.state = GameState::Settings;
                    self.ui_anim.trigger_overlay(false, self.reduced_motion());
                }
                MenuAction::Quit => {
                    self.persist_settings(audio);
                    self.quit_requested = true;
                }
            }
        }
    }

    fn handle_custom_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if input.nav_back() {
            self.state = GameState::Menu;
            self.focus_idx = 3;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
            audio.play(SfxKind::Toggle, 0.20);
            return;
        }

        let btns = custom_buttons(self, layout);
        let count = btns.len();
        self.focus_idx = self.focus_idx.min(count.saturating_sub(1));

        if input.nav_up() {
            self.focus_idx = (self.focus_idx + count - 1) % count;
            audio.play(SfxKind::UiHover, 0.18);
        } else if input.nav_down() {
            self.focus_idx = (self.focus_idx + 1) % count;
            audio.play(SfxKind::UiHover, 0.18);
        }

        if input.mouse_moved {
            for (i, (rect, _)) in btns.iter().enumerate() {
                if rect.contains(mouse) {
                    self.focus_idx = i;
                }
            }
        }

        let mut trigger: Option<CustomAction> = None;
        if input.nav_confirm() || input.nav_right() || input.nav_left() {
            let act = btns.get(self.focus_idx).map(|(_, a)| *a);
            let is_dir_step = input.nav_left() || input.nav_right();
            if !is_dir_step
                || !matches!(
                    act,
                    Some(CustomAction::Start | CustomAction::WatchReplay | CustomAction::Back)
                )
            {
                trigger = act;
            }
        } else if clicked {
            for (i, (rect, act)) in btns.iter().enumerate() {
                if rect.contains(mouse) {
                    self.focus_idx = i;
                    trigger = Some(*act);
                    break;
                }
            }
        }

        let Some(action) = trigger else {
            return;
        };

        self.ui_anim.trigger_click();
        let mut changed = false;
        let mut rebuild_preview = false;

        match action {
            CustomAction::Mode => {
                self.game_mode = self.game_mode.next_custom();
                if self.game_mode == GameMode::Local2P {
                    self.ai_enabled = false;
                } else if self.game_mode.is_ai_spectator() {
                    self.ai_enabled = true;
                }
                changed = true;
                rebuild_preview = true;
            }
            CustomAction::Biome => {
                let next = self.biome.id.next();
                self.biome.set_biome(next);
                changed = true;
            }
            CustomAction::Map => {
                self.map_mode = self.map_mode.next();
                changed = true;
                rebuild_preview = true;
            }
            CustomAction::Walls => {
                self.wall_mode = self.wall_mode.toggle();
                changed = true;
                rebuild_preview = true;
            }
            CustomAction::Speed => {
                self.speed_preset = self.speed_preset.next();
                changed = true;
            }
            CustomAction::Lasers => {
                self.lasers_enabled = !self.lasers_enabled;
                changed = true;
                rebuild_preview = true;
            }
            CustomAction::Autopilot => {
                if !matches!(self.game_mode, GameMode::Local2P | GameMode::AiSpectator) {
                    self.ai_enabled = !self.ai_enabled;
                    changed = true;
                }
            }
            CustomAction::Skin => {
                let unlocked: Vec<SnakeSkin> = SnakeSkin::ALL
                    .into_iter()
                    .filter(|&s| is_skin_unlocked(s, &self.save.unlocked_achievements))
                    .collect();
                if let Some(pos) = unlocked.iter().position(|&s| s == self.save.active_skin) {
                    self.save.active_skin = unlocked[(pos + 1) % unlocked.len()];
                } else {
                    self.save.active_skin = SnakeSkin::BiomeNative;
                }
                changed = true;
            }
            CustomAction::Start => {
                audio.play(SfxKind::UiClick, 0.28);
                self.active_challenge = None;
                self.persist_settings(audio);
                self.start_new_run(audio);
                return;
            }
            CustomAction::WatchReplay => {
                if let Some(rep) = self.pick_default_replay() {
                    audio.play(SfxKind::UiClick, 0.26);
                    self.start_replay(rep, audio);
                    return;
                }
            }
            CustomAction::Back => {
                audio.play(SfxKind::UiClick, 0.24);
                self.state = GameState::Menu;
                self.focus_idx = 3;
                self.ui_anim.trigger_overlay(false, self.reduced_motion());
                return;
            }
        }

        if changed {
            audio.play(SfxKind::Toggle, 0.22);
            self.persist_settings(audio);
            if rebuild_preview {
                let prev_focus = self.focus_idx;
                self.rebuild_menu_preview();
                self.state = GameState::CustomRun;
                self.focus_idx = prev_focus;
            }
        }
    }

    fn handle_challenges_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if input.nav_back() {
            self.state = GameState::Menu;
            self.focus_idx = 2;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
            audio.play(SfxKind::Toggle, 0.20);
            return;
        }

        let total = CHALLENGES.len();
        let visible = 5usize;
        let max_scroll = total.saturating_sub(visible);

        if input.nav_up() {
            self.focus_idx = (self.focus_idx + total - 1) % total;
            audio.play(SfxKind::UiHover, 0.18);
        } else if input.nav_down() {
            self.focus_idx = (self.focus_idx + 1) % total;
            audio.play(SfxKind::UiHover, 0.18);
        } else if input.scroll_lines > 0.2 {
            self.challenge_scroll = self.challenge_scroll.saturating_sub(1);
        } else if input.scroll_lines < -0.2 {
            self.challenge_scroll = (self.challenge_scroll + 1).min(max_scroll);
        }

        // Автопрокрутка списка под клавиатурный фокус
        if self.focus_idx < self.challenge_scroll {
            self.challenge_scroll = self.focus_idx;
        } else if self.focus_idx >= self.challenge_scroll + visible {
            self.challenge_scroll = self.focus_idx + 1 - visible;
        }

        if input.nav_confirm() {
            let cid = (self.focus_idx as u8).min((total - 1) as u8);
            self.ui_anim.trigger_click();
            audio.play(SfxKind::UiClick, 0.28);
            self.start_challenge_run(cid, audio);
            return;
        }

        let btns = challenge_buttons(self, layout);
        if input.mouse_moved {
            for (rect, act) in &btns {
                if rect.contains(mouse)
                    && let ChallengeAction::PlayChallenge(id) = *act
                {
                    self.focus_idx = id as usize;
                }
            }
        }

        if clicked {
            for (rect, act) in btns {
                if rect.contains(mouse) {
                    self.ui_anim.trigger_click();
                    audio.play(SfxKind::UiClick, 0.26);
                    match act {
                        ChallengeAction::PlayChallenge(id) => {
                            self.start_challenge_run(id, audio);
                            return;
                        }
                        ChallengeAction::ScrollUp => {
                            self.challenge_scroll = self.challenge_scroll.saturating_sub(1);
                            self.focus_idx = self.challenge_scroll;
                        }
                        ChallengeAction::ScrollDown => {
                            self.challenge_scroll = (self.challenge_scroll + 1).min(max_scroll);
                            self.focus_idx = self.challenge_scroll;
                        }
                        ChallengeAction::Back => {
                            self.state = GameState::Menu;
                            self.focus_idx = 2;
                            self.ui_anim.trigger_overlay(false, self.reduced_motion());
                            return;
                        }
                    }
                    break;
                }
            }
        }
    }

    fn handle_records_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if input.nav_back() {
            self.state = GameState::Menu;
            self.focus_idx = 4;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
            audio.play(SfxKind::Toggle, 0.20);
            return;
        }

        if input.nav_left() || input.nav_right() || input.is_key_pressed(KeyCode::Tab) {
            self.records_tab = if input.nav_left() {
                match self.records_tab {
                    RecordsTab::Scores => RecordsTab::Skins,
                    RecordsTab::Achievements => RecordsTab::Scores,
                    RecordsTab::Skins => RecordsTab::Achievements,
                }
            } else {
                self.records_tab.next()
            };
            self.records_scroll = 0;
            self.focus_idx = 0;
            audio.play(SfxKind::Toggle, 0.22);
            return;
        }

        let rows = self.save.sorted_leaderboard();
        let max_scroll = match self.records_tab {
            RecordsTab::Scores => rows.len().saturating_sub(5),
            RecordsTab::Achievements => crate::achievements::AchievementId::ALL
                .len()
                .saturating_sub(6),
            RecordsTab::Skins => 0,
        };

        if input.nav_up() || input.scroll_lines > 0.2 {
            if self.records_tab == RecordsTab::Skins {
                self.focus_idx = (self.focus_idx + SnakeSkin::ALL.len() - 1) % SnakeSkin::ALL.len();
                audio.play(SfxKind::UiHover, 0.18);
            } else {
                self.records_scroll = self.records_scroll.saturating_sub(1);
            }
        } else if input.nav_down() || input.scroll_lines < -0.2 {
            if self.records_tab == RecordsTab::Skins {
                self.focus_idx = (self.focus_idx + 1) % SnakeSkin::ALL.len();
                audio.play(SfxKind::UiHover, 0.18);
            } else {
                self.records_scroll = (self.records_scroll + 1).min(max_scroll);
            }
        }

        if self.records_tab == RecordsTab::Skins && input.nav_confirm() {
            let skin = SnakeSkin::ALL[self.focus_idx % SnakeSkin::ALL.len()];
            if is_skin_unlocked(skin, &self.save.unlocked_achievements) {
                self.save.active_skin = skin;
                self.persist_settings(audio);
                audio.play(SfxKind::Perk, 0.30);
            } else {
                audio.play(SfxKind::Toggle, 0.18);
            }
            return;
        }

        if !clicked {
            return;
        }

        for (rect, action) in records_buttons(self, layout) {
            if rect.contains(mouse) {
                self.ui_anim.trigger_click();
                audio.play(SfxKind::UiClick, 0.26);
                match action {
                    RecordsAction::Tab(tab) => {
                        self.records_tab = tab;
                        self.records_scroll = 0;
                        self.focus_idx = 0;
                    }
                    RecordsAction::WatchRow(idx) => {
                        if let Some(row) = rows.get(idx)
                            && let Some(rep) = self.save.replay_for_row(&row.key, row.is_daily)
                        {
                            self.start_replay(rep, audio);
                            return;
                        }
                    }
                    RecordsAction::RaceRow(idx) => {
                        if let Some(row) = rows.get(idx)
                            && let Some(rep) = self.save.replay_for_row(&row.key, row.is_daily)
                        {
                            self.start_ghost_race(rep, audio);
                            return;
                        }
                    }
                    RecordsAction::SelectSkin(skin) => {
                        if is_skin_unlocked(skin, &self.save.unlocked_achievements) {
                            self.save.active_skin = skin;
                            self.persist_settings(audio);
                            audio.play(SfxKind::Perk, 0.30);
                        }
                    }
                    RecordsAction::ScrollUp => {
                        self.records_scroll = self.records_scroll.saturating_sub(1);
                    }
                    RecordsAction::ScrollDown => {
                        self.records_scroll = (self.records_scroll + 1).min(max_scroll);
                    }
                    RecordsAction::PasteCode => {
                        self.try_paste_replay_code(audio);
                        return;
                    }
                    RecordsAction::Back => {
                        self.state = GameState::Menu;
                        self.focus_idx = 4;
                        self.ui_anim.trigger_overlay(false, self.reduced_motion());
                        return;
                    }
                }
                break;
            }
        }
    }

    fn handle_settings_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if input.nav_back() {
            self.state = self.settings_return_state;
            self.focus_idx = 0;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
            audio.play(SfxKind::Toggle, 0.20);
            return;
        }

        let max_scroll = SETTINGS_ROW_COUNT.saturating_sub(SETTINGS_VISIBLE_ROWS);
        let total_focus = SETTINGS_ROW_COUNT + 1; // 12 строк + кнопка Back

        if input.nav_up() {
            self.focus_idx = (self.focus_idx + total_focus - 1) % total_focus;
            audio.play(SfxKind::UiHover, 0.18);
        } else if input.nav_down() {
            self.focus_idx = (self.focus_idx + 1) % total_focus;
            audio.play(SfxKind::UiHover, 0.18);
        } else if input.scroll_lines > 0.2 {
            self.settings_scroll = self.settings_scroll.saturating_sub(1);
        } else if input.scroll_lines < -0.2 {
            self.settings_scroll = (self.settings_scroll + 1).min(max_scroll);
        }

        if self.focus_idx < SETTINGS_ROW_COUNT {
            if self.focus_idx < self.settings_scroll {
                self.settings_scroll = self.focus_idx;
            } else if self.focus_idx >= self.settings_scroll + SETTINGS_VISIBLE_ROWS {
                self.settings_scroll = self.focus_idx + 1 - SETTINGS_VISIBLE_ROWS;
            }
        }

        let mut changed = false;
        if input.nav_left() && self.focus_idx < SETTINGS_ROW_COUNT {
            changed = self.adjust_setting_row(self.focus_idx, -1, audio);
        } else if input.nav_right() && self.focus_idx < SETTINGS_ROW_COUNT {
            changed = self.adjust_setting_row(self.focus_idx, 1, audio);
        } else if input.nav_confirm() {
            if self.focus_idx >= SETTINGS_ROW_COUNT {
                self.state = self.settings_return_state;
                self.focus_idx = 0;
                self.ui_anim.trigger_overlay(false, self.reduced_motion());
                audio.play(SfxKind::UiClick, 0.24);
                return;
            }
            changed = self.adjust_setting_row(self.focus_idx, 1, audio);
        }

        if clicked {
            for (rect, action) in settings_buttons(self, layout) {
                if rect.contains(mouse) {
                    self.ui_anim.trigger_click();
                    audio.play(SfxKind::UiClick, 0.24);
                    match action {
                        SettingsAction::Dec(row) => {
                            self.focus_idx = row;
                            changed = self.adjust_setting_row(row, -1, audio);
                        }
                        SettingsAction::Inc(row) | SettingsAction::Toggle(row) => {
                            self.focus_idx = row;
                            changed = self.adjust_setting_row(row, 1, audio);
                        }
                        SettingsAction::ScrollUp => {
                            self.settings_scroll = self.settings_scroll.saturating_sub(1);
                        }
                        SettingsAction::ScrollDown => {
                            self.settings_scroll = (self.settings_scroll + 1).min(max_scroll);
                        }
                        SettingsAction::Back => {
                            self.state = self.settings_return_state;
                            self.focus_idx = 0;
                            self.ui_anim.trigger_overlay(false, self.reduced_motion());
                            return;
                        }
                    }
                    break;
                }
            }
        }

        if changed {
            audio.play(SfxKind::Toggle, 0.20);
            self.persist_settings(audio);
        }
    }

    fn adjust_setting_row(&mut self, row: usize, delta: i32, audio: &mut AudioEngine) -> bool {
        let s = &mut self.save.settings;
        let step = delta as f32;
        match row {
            0 => {
                s.sfx_volume = (s.sfx_volume + step * 0.1).clamp(0.0, 1.0);
                audio.sfx_volume = s.sfx_volume;
                true
            }
            1 => {
                s.music_volume = (s.music_volume + step * 0.1).clamp(0.0, 1.0);
                audio.music_volume = s.music_volume;
                if audio.music_volume > 0.01 && audio.music_enabled && !audio.muted {
                    audio.ensure_music_started();
                }
                true
            }
            2 => {
                s.bloom_intensity = (s.bloom_intensity + step * 0.15).clamp(0.0, 1.5);
                true
            }
            3 => {
                s.shake_intensity = (s.shake_intensity + step * 0.2).clamp(0.0, 1.4);
                true
            }
            4 => {
                s.backdrop_brightness = (s.backdrop_brightness + step * 0.1).clamp(0.4, 1.4);
                true
            }
            5 => {
                s.grid_opacity = (s.grid_opacity + step * 0.1).clamp(0.0, 1.0);
                true
            }
            6 => {
                s.lighting_enabled = !s.lighting_enabled;
                true
            }
            7 => {
                s.postfx_mode = s.postfx_mode.next();
                true
            }
            8 => {
                s.reduced_motion = !s.reduced_motion;
                true
            }
            9 => {
                s.ghost_enabled = !s.ghost_enabled;
                true
            }
            10 => {
                s.ghost_same_seed = !s.ghost_same_seed;
                true
            }
            11 => {
                s.lang = s.lang.toggle();
                true
            }
            _ => false,
        }
    }

    fn handle_help_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if input.nav_back() || input.nav_confirm() || input.is_key_pressed(KeyCode::F1) {
            self.state = self.help_return_state;
            self.focus_idx = 0;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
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
                            self.focus_idx = 0;
                            self.ui_anim.trigger_overlay(false, self.reduced_motion());
                        }
                    }
                    break;
                }
            }
        }
    }

    fn handle_playing_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: Vec2,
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
            self.focus_idx = 0;
            self.countdown_timer = 0.0;
            self.ui_anim.trigger_overlay(false, self.reduced_motion());
            self.clear_boosts_for_interrupt(true);
            audio.play(SfxKind::UiClick, 0.22);
            return;
        }
        if input.is_key_pressed(KeyCode::KeyR) || pad.restart {
            self.start_new_run(audio);
            return;
        }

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
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        if input.is_key_pressed(KeyCode::KeyR)
            || (clicked && perk_reroll_rect(layout).contains(mouse))
        {
            if self.reroll_perk_offer(audio, true, false) {
                self.ui_anim.trigger_click();
            }
            return;
        }

        let mut picked: Option<usize> = None;

        if input.is_key_pressed(KeyCode::Digit1) {
            picked = Some(0);
        } else if input.is_key_pressed(KeyCode::Digit2) {
            picked = Some(1);
        } else if input.is_key_pressed(KeyCode::Digit3) {
            picked = Some(2);
        } else if input.nav_left() {
            self.roguelite.selected_offer = (self.roguelite.selected_offer + 2) % 3;
            audio.play(SfxKind::UiHover, 0.20);
        } else if input.nav_right() {
            self.roguelite.selected_offer = (self.roguelite.selected_offer + 1) % 3;
            audio.play(SfxKind::UiHover, 0.20);
        } else if input.nav_confirm() {
            picked = Some(self.roguelite.selected_offer);
        }

        let cards = perk_card_rects(layout);
        for (i, rect) in cards.iter().enumerate() {
            if rect.contains(mouse) {
                if input.mouse_moved {
                    self.roguelite.selected_offer = i;
                }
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
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let btns = pause_buttons(layout);
        let count = btns.len();

        if input.is_key_pressed(KeyCode::KeyP)
            || input.is_key_pressed(KeyCode::Escape)
            || input.gamepad.pause
        {
            self.state = GameState::Playing;
            self.trigger_countdown(audio);
            return;
        }
        if input.is_key_pressed(KeyCode::KeyR) || input.gamepad.restart {
            self.start_new_run(audio);
            return;
        }

        if input.nav_up() {
            self.focus_idx = (self.focus_idx + count - 1) % count;
            audio.play(SfxKind::UiHover, 0.18);
        } else if input.nav_down() {
            self.focus_idx = (self.focus_idx + 1) % count;
            audio.play(SfxKind::UiHover, 0.18);
        }

        if input.mouse_moved {
            for (i, (r, _)) in btns.iter().enumerate() {
                if r.contains(mouse) {
                    self.focus_idx = i;
                }
            }
        }

        let mut act: Option<PauseAction> = None;
        if input.nav_confirm() {
            act = btns.get(self.focus_idx).map(|(_, a)| *a);
        } else if clicked {
            for (i, (rect, a)) in btns.iter().enumerate() {
                if rect.contains(mouse) {
                    self.focus_idx = i;
                    act = Some(*a);
                    break;
                }
            }
        }

        if let Some(action) = act {
            self.ui_anim.trigger_click();
            audio.play(SfxKind::UiClick, 0.26);
            match action {
                PauseAction::Resume => {
                    self.state = GameState::Playing;
                    self.trigger_countdown(audio);
                }
                PauseAction::Restart => self.start_new_run(audio),
                PauseAction::Settings => {
                    self.focus_idx = 0;
                    self.settings_scroll = 0;
                    self.settings_return_state = GameState::Paused;
                    self.state = GameState::Settings;
                    self.ui_anim.trigger_overlay(false, self.reduced_motion());
                }
                PauseAction::HowToPlay => {
                    self.focus_idx = 0;
                    self.help_return_state = GameState::Paused;
                    self.state = GameState::HowToPlay;
                    self.ui_anim.trigger_overlay(false, self.reduced_motion());
                }
                PauseAction::Menu => self.rebuild_menu_preview(),
            }
        }
    }

    fn handle_replay_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let mut seek_to: Option<u64> = None;
        let mut restart_and_play = false;
        let mut exit_menu = false;

        if input.is_key_pressed(KeyCode::Space)
            || input.is_key_pressed(KeyCode::KeyP)
            || input.gamepad.confirm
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
        } else if input.nav_left() {
            seek_to = Some(self.sim_tick.saturating_sub(180));
        } else if input.nav_right() {
            seek_to = Some(self.sim_tick.saturating_add(180));
        } else if input.is_key_pressed(KeyCode::KeyC) || input.is_key_pressed(KeyCode::KeyE) {
            self.try_copy_replay_code(audio);
        } else if input.is_key_pressed(KeyCode::KeyR) {
            restart_and_play = true;
        } else if input.nav_back() || input.is_key_pressed(KeyCode::Tab) {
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
                            ReplayAction::CopyCode => self.try_copy_replay_code(audio),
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
        } else if let Some(t_tick) = seek_to {
            self.seek_replay(t_tick, audio);
        }
    }

    fn handle_gameover_input(
        &mut self,
        input: &InputState,
        audio: &mut AudioEngine,
        mouse: Vec2,
        clicked: bool,
        layout: &BoardLayout,
    ) {
        let btns = gameover_buttons(self, layout);
        let count = btns.len();
        self.focus_idx = self.focus_idx.min(count.saturating_sub(1));

        if input.nav_left() || input.nav_up() {
            self.focus_idx = (self.focus_idx + count - 1) % count;
            audio.play(SfxKind::UiHover, 0.18);
        } else if input.nav_right() || input.nav_down() {
            self.focus_idx = (self.focus_idx + 1) % count;
            audio.play(SfxKind::UiHover, 0.18);
        }

        if input.mouse_moved {
            for (i, (r, _)) in btns.iter().enumerate() {
                if r.contains(mouse) {
                    self.focus_idx = i;
                }
            }
        }

        let mut act: Option<GameOverAction> = None;
        if input.is_key_pressed(KeyCode::KeyR) || input.gamepad.restart {
            act = Some(GameOverAction::Retry);
        } else if input.is_key_pressed(KeyCode::KeyW) && self.last_replay.is_some() {
            act = Some(GameOverAction::WatchReplay);
        } else if input.is_key_pressed(KeyCode::KeyC) && self.last_replay.is_some() {
            act = Some(GameOverAction::CopyCode);
        } else if input.nav_back() || input.is_key_pressed(KeyCode::Tab) {
            act = Some(GameOverAction::Menu);
        } else if input.nav_confirm() {
            act = btns.get(self.focus_idx).map(|(_, a)| *a);
        } else if clicked {
            for (i, (rect, a)) in btns.iter().enumerate() {
                if rect.contains(mouse) {
                    self.focus_idx = i;
                    act = Some(*a);
                    break;
                }
            }
        }

        if let Some(action) = act {
            self.ui_anim.trigger_click();
            audio.play(SfxKind::UiClick, 0.26);
            match action {
                GameOverAction::Retry => self.start_new_run(audio),
                GameOverAction::WatchReplay => {
                    if let Some(rep) = self.last_replay.clone() {
                        self.start_replay(rep, audio);
                    }
                }
                GameOverAction::CopyCode => self.try_copy_replay_code(audio),
                GameOverAction::Menu => self.rebuild_menu_preview(),
            }
        }
    }

    pub(crate) fn try_copy_replay_code(&mut self, audio: &mut AudioEngine) {
        let lang = self.lang();
        let rep = self
            .replay_player
            .as_ref()
            .map(|rp| rp.data.clone())
            .or_else(|| self.last_replay.clone());
        let Some(data) = rep else {
            let col = self.biome.active.apple;
            self.ui_anim
                .show_toast(t(lang, "no_replay").to_owned(), col);
            return;
        };
        if SaveData::copy_replay_code_to_clipboard(&data) {
            let col = self.biome.active.combo_accent;
            self.ui_anim
                .show_toast(t(lang, "code_copied").to_owned(), col);
            audio.play(SfxKind::Perk, 0.28);
        } else {
            let col = self.biome.active.apple;
            self.ui_anim
                .show_toast(t(lang, "code_fail").to_owned(), col);
        }
    }

    pub(crate) fn try_paste_replay_code(&mut self, audio: &mut AudioEngine) {
        let lang = self.lang();
        if let Some(rep) = SaveData::paste_replay_code_from_clipboard() {
            let col = self.biome.active.player_head;
            self.ui_anim
                .show_toast(t(lang, "code_pasted").to_owned(), col);
            self.start_replay(rep, audio);
        } else {
            let col = self.biome.active.apple;
            self.ui_anim
                .show_toast(t(lang, "code_fail").to_owned(), col);
            audio.play(SfxKind::Toggle, 0.20);
        }
    }

    pub fn open_cells_count(&self) -> usize {
        self.map.open_cells_total().min(TOTAL_CELLS)
    }
}
