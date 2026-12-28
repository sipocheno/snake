pub mod screens;

use glam::{Vec2, vec2};

use crate::audio::AudioEngine;
use crate::biomes::BiomePalette;
use crate::challenges::{CHALLENGES, challenge_progress_hud};
use crate::font::{draw_text_centered, draw_text_centered_fit, draw_text_fit, draw_text_right};
use crate::game::Game;
use crate::game::input_handler::{SETTINGS_ROW_COUNT, SETTINGS_VISIBLE_ROWS};
use crate::gfx::ShapeBatch;
use crate::i18n::{biome_name, on_off, t};
use crate::types::{
    BoardLayout, Color, GameMode, GameState, PowerUpKind, RecordsTab, SnakeSkin, UiRect, with_alpha,
};

pub use screens::draw_state_overlay;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Play,
    Daily,
    Challenges,
    CustomRun,
    Records,
    HowToPlay,
    Settings,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CustomAction {
    Mode,
    Biome,
    Map,
    Walls,
    Speed,
    Lasers,
    Autopilot,
    Skin,
    Start,
    WatchReplay,
    Back,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChallengeAction {
    PlayChallenge(u8),
    ScrollUp,
    ScrollDown,
    Back,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RecordsAction {
    Tab(RecordsTab),
    WatchRow(usize),
    RaceRow(usize),
    SelectSkin(SnakeSkin),
    ScrollUp,
    ScrollDown,
    PasteCode,
    Back,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    Dec(usize),
    Inc(usize),
    Toggle(usize),
    ScrollUp,
    ScrollDown,
    Back,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HowToPlayAction {
    Back,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    Resume,
    Restart,
    Settings,
    HowToPlay,
    Menu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GameOverAction {
    Retry,
    WatchReplay,
    CopyCode,
    Menu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ReplayAction {
    Rewind,
    PlayPause,
    Forward,
    Speed,
    CopyCode,
    Exit,
}

pub fn spectator_speed_rect(layout: &BoardLayout) -> UiRect {
    let w = 96.0;
    let h = 24.0;
    UiRect::new(
        layout.origin_x + layout.board_w - w - 8.0,
        layout.origin_y + 8.0,
        w,
        h,
    )
}

/// Лаконичное главное меню: 8 чистых пунктов без технического шума.
pub fn menu_buttons(layout: &BoardLayout) -> [(UiRect, MenuAction); 8] {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let btn_w = (layout.board_w * 0.58).clamp(180.0, 340.0);
    let start_y = layout.origin_y + layout.board_h * 0.27;
    let bottom_pad = (layout.board_h * 0.045).clamp(12.0, 26.0);
    let avail_h = (layout.origin_y + layout.board_h - bottom_pad - start_y).max(200.0);

    let gap = (avail_h * 0.028).clamp(5.0, 11.0);
    let row_h = ((avail_h - gap * 7.4) / 8.30).clamp(20.0, 38.0);
    let play_h = (row_h * 1.30).clamp(26.0, 48.0);

    let actions = [
        MenuAction::Play,
        MenuAction::Daily,
        MenuAction::Challenges,
        MenuAction::CustomRun,
        MenuAction::Records,
        MenuAction::HowToPlay,
        MenuAction::Settings,
        MenuAction::Quit,
    ];

    let mut y = start_y;
    std::array::from_fn(|i| {
        let h = if i == 0 { play_h } else { row_h };
        let rect = UiRect::new(cx - btn_w * 0.5, y, btn_w, h);
        y += h + if i == 0 { gap * 1.4 } else { gap };
        (rect, actions[i])
    })
}

pub fn custom_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, CustomAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.84).clamp(180.0, 480.0);
    let x0 = cx - panel_w * 0.5;
    let start_y = layout.origin_y + layout.board_h * 0.17;
    let bottom_pad = 16.0;
    let avail_h = (layout.origin_y + layout.board_h - bottom_pad - start_y).max(200.0);

    let gap = (avail_h * 0.018).clamp(4.0, 8.0);
    let row_h = ((avail_h - gap * 9.5) / 9.45).clamp(18.0, 34.0);
    let foot_h = (row_h * 1.25).clamp(24.0, 40.0);

    let rows = [
        CustomAction::Mode,
        CustomAction::Biome,
        CustomAction::Map,
        CustomAction::Walls,
        CustomAction::Speed,
        CustomAction::Lasers,
        CustomAction::Autopilot,
        CustomAction::Skin,
    ];

    let mut out = Vec::with_capacity(11);
    for (i, act) in rows.into_iter().enumerate() {
        let y = start_y + i as f32 * (row_h + gap);
        out.push((UiRect::new(x0, y, panel_w, row_h), act));
    }

    let foot_y = start_y + rows.len() as f32 * (row_h + gap) + gap * 1.2;
    let bgap = 8.0;
    if game.has_watchable_replay() {
        let w_start = (panel_w - bgap * 2.0) * 0.44;
        let w_rep = (panel_w - bgap * 2.0) * 0.32;
        let w_back = panel_w - w_start - w_rep - bgap * 2.0;
        out.push((
            UiRect::new(x0, foot_y, w_start, foot_h),
            CustomAction::Start,
        ));
        out.push((
            UiRect::new(x0 + w_start + bgap, foot_y, w_rep, foot_h),
            CustomAction::WatchReplay,
        ));
        out.push((
            UiRect::new(x0 + w_start + w_rep + bgap * 2.0, foot_y, w_back, foot_h),
            CustomAction::Back,
        ));
    } else {
        let w_start = (panel_w - bgap) * 0.65;
        let w_back = panel_w - w_start - bgap;
        out.push((
            UiRect::new(x0, foot_y, w_start, foot_h),
            CustomAction::Start,
        ));
        out.push((
            UiRect::new(x0 + w_start + bgap, foot_y, w_back, foot_h),
            CustomAction::Back,
        ));
    }
    out
}

pub fn challenge_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, ChallengeAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.88).clamp(200.0, 520.0);
    let x0 = cx - panel_w * 0.5;
    let start_y = layout.origin_y + layout.board_h * 0.175;
    let bh = 32.0;
    let foot_y = layout.origin_y + layout.board_h - bh - 14.0;
    let list_h = (foot_y - 12.0 - start_y).max(160.0);

    let visible = 5usize;
    let gap = 7.0;
    let row_h = ((list_h - gap * (visible - 1) as f32) / visible as f32).clamp(28.0, 62.0);

    let mut out = Vec::with_capacity(visible + 3);
    for (vis, def) in CHALLENGES
        .iter()
        .skip(game.challenge_scroll)
        .take(visible)
        .enumerate()
    {
        let y = start_y + vis as f32 * (row_h + gap);
        out.push((
            UiRect::new(x0, y, panel_w, row_h),
            ChallengeAction::PlayChallenge(def.id),
        ));
    }

    let bgap = 8.0;
    let bw = (panel_w - bgap * 2.0) / 3.0;
    out.push((UiRect::new(x0, foot_y, bw, bh), ChallengeAction::ScrollUp));
    out.push((
        UiRect::new(x0 + bw + bgap, foot_y, bw, bh),
        ChallengeAction::ScrollDown,
    ));
    out.push((
        UiRect::new(x0 + (bw + bgap) * 2.0, foot_y, bw, bh),
        ChallengeAction::Back,
    ));
    out
}

pub fn records_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, RecordsAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.90).clamp(200.0, 530.0);
    let x0 = cx - panel_w * 0.5;

    let tab_y = layout.origin_y + layout.board_h * 0.145;
    let tab_h = 28.0;
    let tab_gap = 6.0;
    let tab_w = (panel_w - tab_gap * 2.0) / 3.0;

    let mut out = Vec::with_capacity(22);
    out.push((
        UiRect::new(x0, tab_y, tab_w, tab_h),
        RecordsAction::Tab(RecordsTab::Scores),
    ));
    out.push((
        UiRect::new(x0 + tab_w + tab_gap, tab_y, tab_w, tab_h),
        RecordsAction::Tab(RecordsTab::Achievements),
    ));
    out.push((
        UiRect::new(x0 + (tab_w + tab_gap) * 2.0, tab_y, tab_w, tab_h),
        RecordsAction::Tab(RecordsTab::Skins),
    ));

    let list_y = tab_y + tab_h + 12.0;
    let bh = 32.0;
    let foot_y = layout.origin_y + layout.board_h - bh - 14.0;
    let list_h = (foot_y - 10.0 - list_y).max(140.0);

    match game.records_tab {
        RecordsTab::Scores => {
            let rows = game.save.sorted_leaderboard();
            let gap = 7.0;
            let row_h = ((list_h - gap * 4.0) / 5.0).clamp(30.0, 54.0);
            let act_w = (panel_w * 0.16).clamp(48.0, 76.0);
            for (vis, (idx, row)) in rows
                .iter()
                .enumerate()
                .skip(game.records_scroll)
                .take(5)
                .enumerate()
            {
                let y = list_y + vis as f32 * (row_h + gap);
                if row.has_replay {
                    let can_race = game
                        .save
                        .replay_for_row(&row.key, row.is_daily)
                        .is_some_and(|r| !r.game_mode.has_second_snake());
                    let wx = x0 + panel_w - act_w - 5.0;
                    out.push((
                        UiRect::new(wx, y + 5.0, act_w, row_h - 10.0),
                        RecordsAction::WatchRow(idx),
                    ));
                    if can_race {
                        out.push((
                            UiRect::new(wx - act_w - 5.0, y + 5.0, act_w, row_h - 10.0),
                            RecordsAction::RaceRow(idx),
                        ));
                    }
                }
            }
        }
        RecordsTab::Achievements => {}
        RecordsTab::Skins => {
            let gap = 8.0;
            let row_h = ((list_h - gap * 4.0) / 5.0).clamp(32.0, 56.0);
            for (i, &skin) in SnakeSkin::ALL.iter().enumerate() {
                let y = list_y + i as f32 * (row_h + gap);
                out.push((
                    UiRect::new(x0, y, panel_w, row_h),
                    RecordsAction::SelectSkin(skin),
                ));
            }
        }
    }

    let bgap = 7.0;
    let bw = (panel_w - bgap * 3.0) / 4.0;
    out.push((UiRect::new(x0, foot_y, bw, bh), RecordsAction::ScrollUp));
    out.push((
        UiRect::new(x0 + bw + bgap, foot_y, bw, bh),
        RecordsAction::ScrollDown,
    ));
    out.push((
        UiRect::new(x0 + (bw + bgap) * 2.0, foot_y, bw, bh),
        RecordsAction::PasteCode,
    ));
    out.push((
        UiRect::new(x0 + (bw + bgap) * 3.0, foot_y, bw, bh),
        RecordsAction::Back,
    ));
    out
}

pub fn settings_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, SettingsAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.86).clamp(190.0, 490.0);
    let x0 = cx - panel_w * 0.5;
    let start_y = layout.origin_y + layout.board_h * 0.18;
    let bh = 32.0;
    let foot_y = layout.origin_y + layout.board_h - bh - 14.0;
    let list_h = (foot_y - 12.0 - start_y).max(160.0);

    let gap = 7.0;
    let row_h = ((list_h - gap * (SETTINGS_VISIBLE_ROWS - 1) as f32)
        / SETTINGS_VISIBLE_ROWS as f32)
        .clamp(22.0, 38.0);
    let step_w = (panel_w * 0.10).clamp(28.0, 42.0);
    let val_gap = (panel_w * 0.22).clamp(62.0, 102.0);
    let tog_w = (panel_w * 0.36).clamp(92.0, 165.0);
    let right_x = x0 + panel_w;

    let mut out = Vec::with_capacity(SETTINGS_VISIBLE_ROWS * 2 + 3);
    let end = (game.settings_scroll + SETTINGS_VISIBLE_ROWS).min(SETTINGS_ROW_COUNT);
    for (vis, row) in (game.settings_scroll..end).enumerate() {
        let y = start_y + vis as f32 * (row_h + gap);
        if row < 6 {
            out.push((
                UiRect::new(right_x - step_w * 2.0 - val_gap, y, step_w, row_h),
                SettingsAction::Dec(row),
            ));
            out.push((
                UiRect::new(right_x - step_w, y, step_w, row_h),
                SettingsAction::Inc(row),
            ));
        } else {
            out.push((
                UiRect::new(right_x - tog_w, y, tog_w, row_h),
                SettingsAction::Toggle(row),
            ));
        }
    }

    let bgap = 8.0;
    let bw = (panel_w - bgap * 2.0) / 3.0;
    out.push((UiRect::new(x0, foot_y, bw, bh), SettingsAction::ScrollUp));
    out.push((
        UiRect::new(x0 + bw + bgap, foot_y, bw, bh),
        SettingsAction::ScrollDown,
    ));
    out.push((
        UiRect::new(x0 + (bw + bgap) * 2.0, foot_y, bw, bh),
        SettingsAction::Back,
    ));
    out
}

pub fn help_buttons(layout: &BoardLayout) -> [(UiRect, HowToPlayAction); 1] {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let w = (layout.board_w * 0.44).clamp(120.0, 220.0);
    let h = (layout.board_h * 0.062).clamp(26.0, 36.0);
    let y = layout.origin_y + layout.board_h - h - 16.0;
    [(UiRect::new(cx - w * 0.5, y, w, h), HowToPlayAction::Back)]
}

pub fn perk_card_rects(layout: &BoardLayout) -> [UiRect; 3] {
    let pad = (layout.board_w * 0.035).clamp(8.0, 20.0);
    let gap = (layout.board_w * 0.022).clamp(6.0, 14.0);
    let card_w = ((layout.board_w - pad * 2.0 - gap * 2.0) / 3.0).max(56.0);
    let card_h = (layout.board_h * 0.48).clamp(146.0, 270.0);
    let y = layout.origin_y + (layout.board_h - card_h) * 0.48;

    [
        UiRect::new(layout.origin_x + pad, y, card_w, card_h),
        UiRect::new(layout.origin_x + pad + card_w + gap, y, card_w, card_h),
        UiRect::new(
            layout.origin_x + pad + (card_w + gap) * 2.0,
            y,
            card_w,
            card_h,
        ),
    ]
}

pub fn perk_reroll_rect(layout: &BoardLayout) -> UiRect {
    let cards = perk_card_rects(layout);
    let cx = layout.origin_x + layout.board_w * 0.5;
    let w = (layout.board_w * 0.58).clamp(180.0, 360.0);
    let h = 32.0;
    let y = (cards[0].y + cards[0].h + 18.0).min(layout.origin_y + layout.board_h - h - 12.0);
    UiRect::new(cx - w * 0.5, y, w, h)
}

pub fn pause_buttons(layout: &BoardLayout) -> [(UiRect, PauseAction); 5] {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let cy = layout.origin_y + layout.board_h * 0.37;
    let w = (layout.board_w * 0.52).clamp(150.0, 270.0);
    let h = (layout.board_h * 0.062).clamp(24.0, 36.0);
    let step = h + 10.0;
    [
        (UiRect::new(cx - w * 0.5, cy, w, h), PauseAction::Resume),
        (
            UiRect::new(cx - w * 0.5, cy + step, w, h),
            PauseAction::Restart,
        ),
        (
            UiRect::new(cx - w * 0.5, cy + step * 2.0, w, h),
            PauseAction::Settings,
        ),
        (
            UiRect::new(cx - w * 0.5, cy + step * 3.0, w, h),
            PauseAction::HowToPlay,
        ),
        (
            UiRect::new(cx - w * 0.5, cy + step * 4.0, w, h),
            PauseAction::Menu,
        ),
    ]
}

pub fn gameover_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, GameOverAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let h = (layout.board_h * 0.064).clamp(26.0, 36.0);
    let y = layout.origin_y + layout.board_h - h - 16.0;
    let total_w = (layout.board_w * 0.90).min(520.0);
    let gap = 7.0;

    if game.last_replay.is_some() {
        let bw = (total_w - gap * 3.0) / 4.0;
        let x0 = cx - total_w * 0.5;
        vec![
            (UiRect::new(x0, y, bw, h), GameOverAction::Retry),
            (
                UiRect::new(x0 + bw + gap, y, bw, h),
                GameOverAction::WatchReplay,
            ),
            (
                UiRect::new(x0 + (bw + gap) * 2.0, y, bw, h),
                GameOverAction::CopyCode,
            ),
            (
                UiRect::new(x0 + (bw + gap) * 3.0, y, bw, h),
                GameOverAction::Menu,
            ),
        ]
    } else {
        let bw = (total_w - gap) * 0.5;
        let x0 = cx - total_w * 0.5;
        vec![
            (UiRect::new(x0, y, bw, h), GameOverAction::Retry),
            (UiRect::new(x0 + bw + gap, y, bw, h), GameOverAction::Menu),
        ]
    }
}

pub fn replay_controls(layout: &BoardLayout) -> ([(UiRect, ReplayAction); 6], UiRect) {
    let bar_w = (layout.board_w * 0.92).min(540.0);
    let bar_x = layout.origin_x + (layout.board_w - bar_w) * 0.5;
    let bar_y = layout.origin_y + layout.board_h - 58.0;
    let timeline = UiRect::new(bar_x, bar_y, bar_w, 12.0);

    let btn_y = bar_y + 18.0;
    let gap = 5.0;
    let bw = (bar_w - gap * 5.0) / 6.0;
    let bh = 28.0;

    let btns = [
        (UiRect::new(bar_x, btn_y, bw, bh), ReplayAction::Rewind),
        (
            UiRect::new(bar_x + (bw + gap), btn_y, bw, bh),
            ReplayAction::PlayPause,
        ),
        (
            UiRect::new(bar_x + (bw + gap) * 2.0, btn_y, bw, bh),
            ReplayAction::Forward,
        ),
        (
            UiRect::new(bar_x + (bw + gap) * 3.0, btn_y, bw, bh),
            ReplayAction::Speed,
        ),
        (
            UiRect::new(bar_x + (bw + gap) * 4.0, btn_y, bw, bh),
            ReplayAction::CopyCode,
        ),
        (
            UiRect::new(bar_x + (bw + gap) * 5.0, btn_y, bw, bh),
            ReplayAction::Exit,
        ),
    ];

    (btns, timeline)
}

pub fn draw_hud(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    audio: &AudioEngine,
    mouse: Vec2,
) {
    let lang = game.lang();
    let scale = (layout.board_w / 620.0).clamp(0.62, 1.08);
    let score_sz = (17.5 * scale).clamp(11.0, 20.0);
    let top_y = (layout.origin_y - 64.0).max(8.0);
    let cx = layout.origin_x + layout.board_w * 0.5;

    if let Some(rival) = &game.rival {
        let p_label = if game.game_mode.is_ai_spectator() {
            "AI-1"
        } else if game.game_mode == GameMode::Local2P {
            "P1"
        } else if game.ai_enabled {
            "AUTO"
        } else {
            "P1"
        };
        draw_text_fit(
            batch,
            &format!("{p_label} {}", game.player.score),
            layout.origin_x,
            top_y,
            score_sz,
            layout.board_w * 0.34,
            pal.player_head,
            true,
        );

        let r_tag = if game.game_mode.is_ai_spectator() {
            "AI-2"
        } else if rival.is_human_p2 {
            "P2"
        } else {
            "AI"
        };
        draw_text_right(
            batch,
            &format!("{r_tag} {}", rival.score),
            layout.origin_x + layout.board_w,
            top_y,
            score_sz,
            layout.board_w * 0.34,
            if rival.is_human_p2 {
                pal.p2_head
            } else {
                pal.rival_head
            },
            true,
        );
    } else {
        draw_text_fit(
            batch,
            &format!("{} {}", t(lang, "score"), game.player.score),
            layout.origin_x,
            top_y,
            score_sz,
            layout.board_w * 0.36,
            pal.hud_main,
            true,
        );

        let best = game.current_mode_best().max(game.player.score);
        let mute_tag = if audio.muted { " MUTE" } else { "" };
        draw_text_right(
            batch,
            &format!("{} {best}{mute_tag}", t(lang, "best")),
            layout.origin_x + layout.board_w,
            top_y + 2.0,
            score_sz * 0.84,
            layout.board_w * 0.34,
            pal.hud_muted,
            false,
        );
    }

    // Центр HUD: босс-таймер / прогресс испытания / комбо-бар / название биома и режима
    if let Some((boss_frac, is_sweep)) = game.arena_events.boss_hud_progress() {
        let bar_w = (152.0 * scale).clamp(94.0, 174.0);
        let label = if is_sweep {
            t(lang, "boss_sweep")
        } else {
            t(lang, "boss_guardian")
        };
        draw_text_centered_fit(
            batch,
            label,
            cx,
            top_y + 7.0,
            (11.5 * scale).clamp(8.5, 13.0),
            bar_w + 30.0,
            pal.laser,
            true,
        );
        batch.round_rect(cx - bar_w * 0.5, top_y + 19.0, bar_w, 5.0, 2.5, pal.tile_b);
        batch.round_rect(
            cx - bar_w * 0.5,
            top_y + 19.0,
            bar_w * boss_frac,
            5.0,
            2.5,
            pal.laser.hdr(1.45),
        );
    } else if let Some(def) = game.active_challenge_def()
        && matches!(game.state, GameState::Playing | GameState::Paused)
    {
        let prog = challenge_progress_hud(def, &game.stats, game.player.score, game.roguelite.wave);
        draw_text_centered_fit(
            batch,
            &prog,
            cx,
            top_y + 10.0,
            (13.0 * scale).clamp(9.5, 15.0),
            layout.board_w * 0.36,
            pal.bonus,
            true,
        );
    } else if game.player.combo >= 2
        && game.player.combo_timer > 0.0
        && !game.game_mode.is_ai_spectator()
    {
        let bar_w = (116.0 * scale).clamp(74.0, 130.0);
        let bar_h = 4.5;
        let frac = (game.player.combo_timer / game.effective_combo_window()).clamp(0.0, 1.0);
        let col = if game.player.combo >= 4 {
            pal.combo_accent
        } else {
            pal.player_head
        };
        draw_text_centered(
            batch,
            &format!("X{}", game.player.combo),
            cx,
            top_y + 7.0,
            (15.5 * scale).clamp(11.0, 17.5),
            col,
            true,
        );
        batch.round_rect(
            cx - bar_w * 0.5,
            top_y + 19.0,
            bar_w,
            bar_h,
            2.0,
            pal.tile_b,
        );
        batch.round_rect(
            cx - bar_w * 0.5,
            top_y + 19.0,
            bar_w * frac,
            bar_h,
            2.0,
            col.hdr(1.38),
        );
    } else {
        let center_text = if game.state == GameState::Replay {
            "REPLAY".to_owned()
        } else if game.game_mode == GameMode::Daily {
            format!("DAILY {}", game.daily_info.date_key)
        } else if game.game_mode == GameMode::AiSpectator {
            format!("BENCHMARK {:.0}X", game.spectator_speed)
        } else if game.game_mode == GameMode::Roguelite {
            format!(
                "WAVE {}  X{:.1}",
                game.roguelite.wave, game.roguelite.score_mult
            )
        } else {
            biome_name(lang, game.biome.id).to_owned()
        };
        draw_text_centered_fit(
            batch,
            &center_text,
            cx,
            top_y + 10.0,
            (12.5 * scale).clamp(9.0, 14.0),
            layout.board_w * 0.34,
            pal.hud_muted,
            false,
        );
    }

    // Нижняя строка HUD: телеметрия AI-vs-AI, бейджи бафов, синергий и перков
    let sub_y = (layout.origin_y - 16.0).max(top_y + 34.0);
    if game.game_mode.is_ai_spectator()
        && matches!(game.state, GameState::Playing | GameState::Paused)
    {
        let metrics = format!(
            "AI1:{}A {:.1}ST {}US  |  AI2:{}A {:.1}ST {}US",
            game.player.apples_eaten,
            game.ai.telemetry.avg_steps_per_apple(),
            game.ai.telemetry.last_calc_us,
            game.rival.as_ref().map_or(0, |r| r.apples_eaten),
            game.ai2.telemetry.avg_steps_per_apple(),
            game.ai2.telemetry.last_calc_us,
        );
        draw_text_centered_fit(
            batch,
            &metrics,
            cx,
            sub_y,
            (10.0 * scale).clamp(7.5, 11.5),
            layout.board_w,
            pal.hud_main,
            false,
        );

        let spd_rect = spectator_speed_rect(layout);
        let hov = spd_rect.contains(mouse);
        draw_ui_button(
            batch,
            spd_rect,
            &format!("[S] {:.0}X", game.spectator_speed),
            pal.combo_accent,
            pal,
            hov,
            false,
            false,
            game.ui_anim.click_pulse,
            mouse,
        );
        return;
    }

    let mut badges: Vec<(String, Color)> = Vec::new();
    if game.slowmo_timer > 0.0 {
        badges.push((
            format!("SLOW {:.1}S", game.slowmo_timer),
            PowerUpKind::SlowMo.color(),
        ));
    }
    if game.player.phase_timer > 0.0 {
        badges.push((
            format!("PHASE {:.1}S", game.player.phase_timer),
            PowerUpKind::Phase.color(),
        ));
    }
    if game.player.magnet_timer > 0.0 {
        badges.push((
            format!("MAG {:.1}S", game.player.magnet_timer),
            PowerUpKind::Magnet.color(),
        ));
    }
    if game.roguelite.laser_shield_charges > 0 {
        badges.push((
            format!("SHD:{}", game.roguelite.laser_shield_charges),
            PowerUpKind::Phase.color(),
        ));
    }
    if let Some(r) = &game.rival
        && r.is_human_p2
        && r.phase_timer > 0.0
    {
        badges.push((format!("P2 PH {:.1}S", r.phase_timer), pal.p2_head));
    }

    if game.game_mode == GameMode::Roguelite {
        for &syn in &game.roguelite.active_synergies {
            badges.push((syn.badge().to_owned(), syn.color()));
        }
        for &perk in game.roguelite.picked_perks.iter().rev().take(4) {
            badges.push((perk.badge().to_owned(), perk.color()));
        }
    }

    if !badges.is_empty() {
        let count = badges.len().min(7);
        let spacing = (layout.board_w / count as f32).min(96.0);
        let start_x = cx - ((count as f32 - 1.0) * spacing) * 0.5;
        let bsize = (10.2 * scale).clamp(8.0, 11.2);
        for (i, (text, col)) in badges.iter().take(count).enumerate() {
            let bx = start_x + i as f32 * spacing;
            let pill_w = (spacing - 6.0).max(38.0);
            batch.glass_panel(
                bx - pill_w * 0.5,
                sub_y - 8.5,
                pill_w,
                16.5,
                4.5,
                1.0,
                with_alpha(*col, 0.16),
                with_alpha(col.hdr(1.22), 0.78),
                0.25,
            );
            draw_text_centered_fit(batch, text, bx, sub_y, bsize, pill_w - 6.0, *col, false);
        }
    }
}

pub fn draw_footer(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    audio: &AudioEngine,
) {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let y = (layout.origin_y + layout.board_h + 18.0).min(layout.screen_h - 12.0);
    let lang = game.lang();

    let line = format!(
        "{}  |  [T] Biome  |  [K] Music: {}  |  [Y] {}  |  [F11] Fullscreen",
        biome_name(lang, game.biome.id),
        on_off(lang, audio.music_enabled && !audio.muted),
        lang.code()
    );

    draw_text_centered_fit(
        batch,
        &line,
        cx,
        y,
        10.2,
        layout.board_w + 18.0,
        with_alpha(pal.hud_muted, 0.84),
        false,
    );
}

pub fn draw_toast(batch: &mut ShapeBatch, game: &Game, layout: &BoardLayout, pal: &BiomePalette) {
    let Some(toast) = game.ui_anim.active_toast() else {
        return;
    };
    let alpha = (toast.ttl * 2.2).clamp(0.0, 1.0);
    let cx = layout.origin_x + layout.board_w * 0.5;
    let w = (layout.board_w * 0.70).clamp(200.0, 420.0);
    let h = 30.0;
    let y = layout.origin_y + 12.0;

    batch.shadow_round_rect(
        cx - w * 0.5 + 3.0,
        y + 5.0,
        w,
        h,
        7.0,
        8.0,
        with_alpha(pal.shadow_tint, 0.55 * alpha),
    );
    batch.glass_panel(
        cx - w * 0.5,
        y,
        w,
        h,
        7.0,
        1.8,
        with_alpha(pal.panel_bg, alpha * 0.96),
        with_alpha(toast.accent.hdr(1.32), alpha),
        0.55,
    );
    draw_text_centered_fit(
        batch,
        &toast.text,
        cx,
        y + h * 0.5,
        11.2,
        w - 16.0,
        with_alpha(toast.accent, alpha),
        true,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_ui_button(
    batch: &mut ShapeBatch,
    mut rect: UiRect,
    label: &str,
    accent: Color,
    pal: &BiomePalette,
    hovered: bool,
    focused: bool,
    primary: bool,
    click_pulse: f32,
    mouse: Vec2,
) {
    let active = hovered || focused;
    if active {
        let expand = 2.0 - click_pulse * 1.4;
        rect = rect.expanded(expand, expand * 0.50);
        if hovered {
            let pull = ((mouse - rect.center()) * 0.04).clamp(vec2(-2.0, -1.4), vec2(2.0, 1.4));
            rect.x += pull.x;
            rect.y += pull.y;
        }
    }

    let radius = (rect.h * 0.24).clamp(4.0, 9.0);
    batch.shadow_round_rect(
        rect.x + 2.0,
        rect.y + 4.0,
        rect.w,
        rect.h,
        radius,
        6.0,
        with_alpha(pal.shadow_tint, 0.42 * accent.a),
    );

    let fill = if active {
        with_alpha(accent, (if primary { 0.34 } else { 0.22 }) * accent.a)
    } else if primary {
        with_alpha(accent, 0.16 * accent.a)
    } else {
        with_alpha(pal.panel_bg, 0.90 * accent.a)
    };
    let border = if active || primary {
        accent.hdr(if active { 1.42 } else { 1.22 })
    } else {
        with_alpha(pal.hud_muted, 0.42 * accent.a)
    };

    batch.glass_panel(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        radius,
        if active {
            2.2
        } else if primary {
            1.8
        } else {
            1.1
        },
        fill,
        border,
        if active {
            0.85
        } else if primary {
            0.52
        } else {
            0.22
        },
    );

    // Заметная левая полоска фокуса для клавиатуры и геймпада
    if focused {
        batch.round_rect(
            rect.x + 4.0,
            rect.y + 4.0,
            3.5,
            (rect.h - 8.0).max(4.0),
            2.0,
            accent.hdr(1.55),
        );
    }

    let text_col = if active || primary {
        accent
    } else {
        with_alpha(pal.hud_main, accent.a)
    };
    let max_w = (rect.w - 18.0).max(20.0);
    let base_sz = (rect.h * if primary { 0.44 } else { 0.46 }).clamp(9.0, 16.5);
    draw_text_centered_fit(
        batch,
        label,
        rect.x + rect.w * 0.5,
        rect.y + rect.h * 0.5,
        base_sz,
        max_w,
        text_col,
        active || primary,
    );
}
