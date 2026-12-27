use macroquad::prelude::*;

use crate::audio::AudioBank;
use crate::game::Game;
use crate::i18n::{
    game_mode_label, map_mode_label, on_off, outcome_title, perk_reward, perk_risk, perk_title,
    rarity_label, speed_label, t, wall_mode_label,
};
use crate::input::mouse_pos_vec2;
use crate::roguelite::synergy_hint_for_perk;
use crate::theme::ThemePalette;
use crate::types::{BoardLayout, GameMode, GameState, PowerUpKind, UiRect, WallMode, with_alpha};
use crate::vector_font::{
    draw_vector_text, draw_vector_text_centered, draw_vector_text_centered_fit,
    draw_vector_text_fit, measure_vector_text,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Mode,
    Map,
    Lasers,
    Theme,
    Speed,
    Walls,
    Autopilot,
    AiStrategy,
    Ai2Strategy,
    Lighting,
    PostFx,
    Music,
    Leaderboard,
    Settings,
    Lang,
    WatchReplay,
    Play,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    SfxDown,
    SfxUp,
    MusicDown,
    MusicUp,
    BloomDown,
    BloomUp,
    ShakeDown,
    ShakeUp,
    GhostToggle,
    GhostSeedToggle,
    LangToggle,
    Back,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LeaderboardAction {
    WatchRow(usize),
    RaceRow(usize),
    ScrollUp,
    ScrollDown,
    ImportReplay,
    Back,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    Resume,
    Restart,
    Settings,
    Menu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GameOverAction {
    Retry,
    WatchReplay,
    ExportReplay,
    Menu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ReplayAction {
    Rewind,
    PlayPause,
    Forward,
    Speed,
    Export,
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

pub fn menu_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, MenuAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let btn_w = (layout.board_w * 0.82).clamp(160.0, 470.0);

    let start_y = layout.origin_y + layout.board_h * 0.19;
    let bottom_pad = (layout.board_h * 0.025).clamp(6.0, 14.0);
    let avail_h = (layout.origin_y + layout.board_h - bottom_pad - start_y).max(160.0);

    // 8 опций + 2 ряда по 3 кнопки + 1 кнопка PLAY (1.32x)
    let gap = (avail_h * 0.012).clamp(2.5, 6.0);
    let row_h = ((avail_h - gap * 11.4) / 11.32).clamp(13.5, 29.0);
    let play_h = (row_h * 1.32).clamp(19.0, 42.0);

    let rows = if game.game_mode.is_ai_spectator() {
        [
            MenuAction::Mode,
            MenuAction::Map,
            MenuAction::Lasers,
            MenuAction::Theme,
            MenuAction::Speed,
            MenuAction::Walls,
            MenuAction::AiStrategy,
            MenuAction::Ai2Strategy,
        ]
    } else {
        [
            MenuAction::Mode,
            MenuAction::Map,
            MenuAction::Lasers,
            MenuAction::Theme,
            MenuAction::Speed,
            MenuAction::Walls,
            MenuAction::Autopilot,
            MenuAction::AiStrategy,
        ]
    };

    let mut out = Vec::with_capacity(18);
    for (i, act) in rows.into_iter().enumerate() {
        let y = start_y + i as f32 * (row_h + gap);
        out.push((UiRect::new(cx - btn_w * 0.5, y, btn_w, row_h), act));
    }

    // Ряд 1 утилит: SDF, FX, MUSIC
    let inner_gap = 6.0;
    let third_w = (btn_w - inner_gap * 2.0) / 3.0;
    let toggle_y = start_y + rows.len() as f32 * (row_h + gap) + gap * 0.3;
    out.push((
        UiRect::new(cx - btn_w * 0.5, toggle_y, third_w, row_h),
        MenuAction::Lighting,
    ));
    out.push((
        UiRect::new(cx - third_w * 0.5, toggle_y, third_w, row_h),
        MenuAction::PostFx,
    ));
    out.push((
        UiRect::new(cx + btn_w * 0.5 - third_w, toggle_y, third_w, row_h),
        MenuAction::Music,
    ));

    // Ряд 2 утилит: RECORDS, SETTINGS, EN/RU
    let util_y = toggle_y + row_h + gap;
    out.push((
        UiRect::new(cx - btn_w * 0.5, util_y, third_w, row_h),
        MenuAction::Leaderboard,
    ));
    out.push((
        UiRect::new(cx - third_w * 0.5, util_y, third_w, row_h),
        MenuAction::Settings,
    ));
    out.push((
        UiRect::new(cx + btn_w * 0.5 - third_w, util_y, third_w, row_h),
        MenuAction::Lang,
    ));

    // Нижний ряд: PLAY + опциональная кнопка REPLAY
    let play_y = util_y + row_h + gap * 1.3;
    if game.has_watchable_replay() {
        let half = (btn_w - 8.0) * 0.5;
        let play_w = half * 1.15;
        let rep_w = btn_w - play_w - 8.0;
        out.push((
            UiRect::new(cx - btn_w * 0.5, play_y, play_w, play_h),
            MenuAction::Play,
        ));
        out.push((
            UiRect::new(cx - btn_w * 0.5 + play_w + 8.0, play_y, rep_w, play_h),
            MenuAction::WatchReplay,
        ));
    } else {
        out.push((
            UiRect::new(cx - btn_w * 0.5, play_y, btn_w, play_h),
            MenuAction::Play,
        ));
    }

    out
}

pub fn settings_buttons(layout: &BoardLayout) -> Vec<(UiRect, SettingsAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.84).clamp(180.0, 470.0);
    let x0 = cx - panel_w * 0.5;
    let start_y = layout.origin_y + layout.board_h * 0.21;
    let row_h = (layout.board_h * 0.062).clamp(24.0, 36.0);
    let gap = (layout.board_h * 0.018).clamp(6.0, 11.0);
    let step_w = (panel_w * 0.11).clamp(28.0, 44.0);
    let val_gap = (panel_w * 0.24).clamp(68.0, 110.0);
    let right_x = x0 + panel_w;

    let mut out = Vec::with_capacity(14);
    let sliders = [
        (SettingsAction::SfxDown, SettingsAction::SfxUp),
        (SettingsAction::MusicDown, SettingsAction::MusicUp),
        (SettingsAction::BloomDown, SettingsAction::BloomUp),
        (SettingsAction::ShakeDown, SettingsAction::ShakeUp),
    ];
    for (i, (dn, up)) in sliders.into_iter().enumerate() {
        let y = start_y + i as f32 * (row_h + gap);
        out.push((
            UiRect::new(right_x - step_w * 2.0 - val_gap, y, step_w, row_h),
            dn,
        ));
        out.push((UiRect::new(right_x - step_w, y, step_w, row_h), up));
    }

    let toggles = [
        SettingsAction::GhostToggle,
        SettingsAction::GhostSeedToggle,
        SettingsAction::LangToggle,
    ];
    let tog_w = (panel_w * 0.34).clamp(80.0, 150.0);
    for (k, act) in toggles.into_iter().enumerate() {
        let y = start_y + (sliders.len() + k) as f32 * (row_h + gap);
        out.push((UiRect::new(right_x - tog_w, y, tog_w, row_h), act));
    }

    let back_y = layout.origin_y + layout.board_h - row_h - 18.0;
    let back_w = (panel_w * 0.52).clamp(120.0, 220.0);
    out.push((
        UiRect::new(cx - back_w * 0.5, back_y, back_w, row_h + 4.0),
        SettingsAction::Back,
    ));
    out
}

pub fn leaderboard_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, LeaderboardAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.90).clamp(190.0, 520.0);
    let x0 = cx - panel_w * 0.5;
    let start_y = layout.origin_y + layout.board_h * 0.19;
    let row_h = (layout.board_h * 0.088).clamp(32.0, 50.0);
    let gap = 7.0;

    let rows = game.save.sorted_leaderboard();
    let mut out = Vec::with_capacity(18);
    let act_w = (panel_w * 0.16).clamp(46.0, 76.0);

    for (vis_idx, (row_idx, row)) in rows
        .iter()
        .enumerate()
        .skip(game.leaderboard_scroll)
        .take(6)
        .enumerate()
    {
        let y = start_y + vis_idx as f32 * (row_h + gap);
        if row.has_replay {
            let can_race = game
                .save
                .replay_for_row(&row.key, row.is_daily)
                .is_some_and(|r| !r.game_mode.has_second_snake());
            let watch_x = x0 + panel_w - act_w - 4.0;
            out.push((
                UiRect::new(watch_x, y + 4.0, act_w, row_h - 8.0),
                LeaderboardAction::WatchRow(row_idx),
            ));
            if can_race {
                out.push((
                    UiRect::new(watch_x - act_w - 5.0, y + 4.0, act_w, row_h - 8.0),
                    LeaderboardAction::RaceRow(row_idx),
                ));
            }
        }
    }

    // Нижняя панель навигации таблицы рекордов
    let bh = 32.0;
    let by = layout.origin_y + layout.board_h - bh - 14.0;
    let bgap = 8.0;
    let bw = (panel_w - bgap * 3.0) / 4.0;
    out.push((UiRect::new(x0, by, bw, bh), LeaderboardAction::ScrollUp));
    out.push((
        UiRect::new(x0 + bw + bgap, by, bw, bh),
        LeaderboardAction::ScrollDown,
    ));
    out.push((
        UiRect::new(x0 + (bw + bgap) * 2.0, by, bw, bh),
        LeaderboardAction::ImportReplay,
    ));
    out.push((
        UiRect::new(x0 + (bw + bgap) * 3.0, by, bw, bh),
        LeaderboardAction::Back,
    ));
    out
}

pub fn perk_card_rects(layout: &BoardLayout) -> [UiRect; 3] {
    let pad = (layout.board_w * 0.035).clamp(8.0, 20.0);
    let gap = (layout.board_w * 0.022).clamp(6.0, 14.0);
    let card_w = ((layout.board_w - pad * 2.0 - gap * 2.0) / 3.0).max(52.0);
    let card_h = (layout.board_h * 0.48).clamp(140.0, 265.0);
    let y = layout.origin_y + (layout.board_h - card_h) * 0.54;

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

pub fn pause_buttons(layout: &BoardLayout) -> [(UiRect, PauseAction); 4] {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let cy = layout.origin_y + layout.board_h * 0.45;
    let w = (layout.board_w * 0.52).clamp(140.0, 260.0);
    let h = (layout.board_h * 0.064).clamp(26.0, 38.0);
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
            PauseAction::Menu,
        ),
    ]
}

pub fn gameover_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, GameOverAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let h = (layout.board_h * 0.065).clamp(26.0, 36.0);
    let y = layout.origin_y + layout.board_h - h - 16.0;
    let total_w = (layout.board_w * 0.90).min(510.0);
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
                GameOverAction::ExportReplay,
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
            ReplayAction::Export,
        ),
        (
            UiRect::new(bar_x + (bw + gap) * 5.0, btn_y, bw, bh),
            ReplayAction::Exit,
        ),
    ];

    (btns, timeline)
}

pub fn draw_hud(game: &Game, layout: &BoardLayout, pal: &ThemePalette, audio: &AudioBank) {
    let lang = game.lang();
    let scale = (layout.board_w / 620.0).clamp(0.62, 1.08);
    let score_sz = (17.0 * scale).clamp(10.5, 19.0);
    let top_y = (layout.origin_y - 62.0).max(8.0);
    let cx = layout.origin_x + layout.board_w * 0.5;

    if let Some(rival) = &game.rival {
        let p_label = if game.game_mode.is_ai_spectator() {
            format!("AI1({})", game.ai_strategy.short_label())
        } else if game.game_mode == GameMode::Local2P {
            "P1".to_owned()
        } else if game.ai_enabled {
            "AI-1".to_owned()
        } else {
            "P1".to_owned()
        };
        draw_vector_text_fit(
            &format!("{p_label} {}", game.player.score),
            layout.origin_x,
            top_y,
            score_sz,
            layout.board_w * 0.36,
            pal.player_head,
            true,
        );

        let r_tag = if game.game_mode.is_ai_spectator() {
            format!("AI2({})", game.ai2_strategy.short_label())
        } else if rival.is_human_p2 {
            "P2".to_owned()
        } else {
            "AI".to_owned()
        };
        let r_str = format!("{r_tag} {}", rival.score);
        let r_sz = crate::vector_font::fit_vector_size(&r_str, score_sz, layout.board_w * 0.36);
        let rw = measure_vector_text(&r_str, r_sz);
        draw_vector_text(
            &r_str,
            layout.origin_x + layout.board_w - rw,
            top_y,
            r_sz,
            if rival.is_human_p2 {
                pal.p2_head
            } else {
                pal.rival_head
            },
            true,
        );
    } else {
        draw_vector_text_fit(
            &format!("{} {}", t(lang, "score"), game.player.score),
            layout.origin_x,
            top_y,
            score_sz,
            layout.board_w * 0.38,
            pal.hud_main,
            true,
        );

        let best = game.current_mode_best().max(game.player.score);
        let mute_tag = if audio.muted { " MUTE" } else { "" };
        let best_str = format!("{} {best}{mute_tag}", t(lang, "best"));
        let b_sz =
            crate::vector_font::fit_vector_size(&best_str, score_sz * 0.84, layout.board_w * 0.36);
        let bw = measure_vector_text(&best_str, b_sz);
        draw_vector_text(
            &best_str,
            layout.origin_x + layout.board_w - bw,
            top_y + 2.0,
            b_sz,
            pal.hud_muted,
            false,
        );
    }

    // Центр HUD: комбо, волна Roguelite, Daily дата или тег режима
    if game.player.combo >= 2 && game.player.combo_timer > 0.0 && !game.game_mode.is_ai_spectator()
    {
        let bar_w = (112.0 * scale).clamp(72.0, 124.0);
        let bar_h = 4.5;
        let frac = (game.player.combo_timer / game.effective_combo_window()).clamp(0.0, 1.0);
        let col = if game.player.combo >= 4 {
            pal.combo_accent
        } else {
            pal.player_head
        };
        draw_vector_text_centered(
            &format!("X{}", game.player.combo),
            cx,
            top_y + 7.0,
            (15.5 * scale).clamp(11.0, 17.5),
            col,
            true,
        );
        draw_rectangle(cx - bar_w * 0.5, top_y + 19.0, bar_w, bar_h, pal.tile_b);
        draw_rectangle(cx - bar_w * 0.5, top_y + 19.0, bar_w * frac, bar_h, col);
    } else {
        let center_text = if game.state == GameState::Replay {
            "REPLAY".to_owned()
        } else if game.game_mode == GameMode::Daily {
            format!("DAILY {}", game.daily_info.date_key)
        } else if game.game_mode == GameMode::AiSpectator {
            format!("BENCH {:.0}X", game.spectator_speed)
        } else if game.game_mode == GameMode::Roguelite {
            format!("W{} X{:.1}", game.roguelite.wave, game.roguelite.score_mult)
        } else if game.game_mode == GameMode::VsAi {
            format!("VS AI | W:{}", game.save.vs_ai_wins)
        } else if game.game_mode == GameMode::Local2P {
            "2P LOCAL".to_owned()
        } else {
            let ai_tag = if game.ai_enabled {
                format!(" | {}", game.ai_strategy.short_label())
            } else {
                String::new()
            };
            format!("{}{}", game.wall_mode.short_label(), ai_tag)
        };
        draw_vector_text_centered_fit(
            &center_text,
            cx,
            top_y + 10.0,
            (12.5 * scale).clamp(9.0, 14.0),
            layout.board_w * 0.32,
            pal.hud_muted,
            false,
        );
    }

    // Нижняя строка HUD: сравнительная телеметрия AI-vs-AI, бейджи перков/синергий Roguelite или активные бафы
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
        draw_vector_text_centered_fit(
            &metrics,
            cx,
            sub_y,
            (10.0 * scale).clamp(7.5, 11.5),
            layout.board_w,
            pal.hud_main,
            false,
        );

        // Кликабельная кнопка скорости бенчмарка
        let spd_rect = spectator_speed_rect(layout);
        let hov = spd_rect.contains(mouse_pos_vec2());
        draw_ui_button(
            spd_rect,
            &format!("[S] {:.0}X", game.spectator_speed),
            pal.combo_accent,
            pal,
            hov,
            false,
            game.ui_anim.click_pulse,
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
    if let Some(r) = &game.rival
        && r.is_human_p2
        && r.phase_timer > 0.0
    {
        badges.push((format!("P2 PH {:.1}S", r.phase_timer), pal.p2_head));
    }

    // Бейджи активных синергий и перков Roguelite
    if game.game_mode == GameMode::Roguelite {
        for &syn in &game.roguelite.active_synergies {
            badges.push((syn.badge().to_owned(), syn.color()));
        }
        for &perk in game.roguelite.picked_perks.iter().rev().take(5) {
            badges.push((perk.badge().to_owned(), perk.color()));
        }
    }

    if !badges.is_empty() {
        let count = badges.len().min(7);
        let spacing = (layout.board_w / count as f32).min(96.0);
        let start_x = cx - ((count as f32 - 1.0) * spacing) * 0.5;
        let bsize = (10.5 * scale).clamp(8.0, 11.5);
        for (i, (text, col)) in badges.iter().take(count).enumerate() {
            let bx = start_x + i as f32 * spacing;
            let pill_w = (spacing - 6.0).max(36.0);
            draw_rectangle(
                bx - pill_w * 0.5,
                sub_y - 8.5,
                pill_w,
                16.5,
                with_alpha(*col, 0.16),
            );
            draw_rectangle_lines(
                bx - pill_w * 0.5,
                sub_y - 8.5,
                pill_w,
                16.5,
                1.0,
                with_alpha(*col, 0.72),
            );
            draw_vector_text_centered_fit(text, bx, sub_y, bsize, pill_w - 6.0, *col, false);
        }
    }
}

pub fn draw_footer(game: &Game, layout: &BoardLayout, pal: &ThemePalette, audio: &AudioBank) {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let y = (layout.origin_y + layout.board_h + 18.0).min(screen_height() - 12.0);
    let lang = game.lang();

    let line = format!(
        "[T]{} | [L]SDF:{} | [F]{} | [K]MUS:{} | [Y]{} | [F2]DBG",
        game.theme.id.label(),
        on_off(lang, game.lighting_enabled),
        game.postfx_mode.label(),
        on_off(lang, audio.music_enabled && !audio.muted),
        lang.code()
    );

    draw_vector_text_centered_fit(
        &line,
        cx,
        y,
        10.5,
        layout.board_w + 18.0,
        with_alpha(pal.hud_muted, 0.85),
        false,
    );
}

pub fn draw_toast(game: &Game, layout: &BoardLayout, pal: &ThemePalette) {
    let Some((msg, ttl)) = &game.ui_anim.toast else {
        return;
    };
    let alpha = (*ttl * 2.0).clamp(0.0, 1.0);
    let cx = layout.origin_x + layout.board_w * 0.5;
    let w = (layout.board_w * 0.62).clamp(180.0, 360.0);
    let h = 28.0;
    let y = layout.origin_y + 12.0;

    draw_rectangle(
        cx - w * 0.5,
        y,
        w,
        h,
        with_alpha(Color::from_rgba(12, 18, 30, 235), alpha * 0.94),
    );
    draw_rectangle_lines(
        cx - w * 0.5,
        y,
        w,
        h,
        1.8,
        with_alpha(pal.combo_accent, alpha),
    );
    draw_vector_text_centered_fit(
        msg,
        cx,
        y + h * 0.5,
        11.5,
        w - 14.0,
        with_alpha(pal.combo_accent, alpha),
        true,
    );
}

pub fn draw_state_overlay(
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    audio: &AudioBank,
) {
    let mouse = mouse_pos_vec2();
    let cx = layout.origin_x + layout.board_w * 0.5;
    let cy = layout.origin_y + layout.board_h * 0.5;
    let lang = game.lang();
    let anim = game.ui_anim.overlay.value.clamp(0.0, 1.15);
    let slide_y = (1.0 - anim) * 24.0;
    let fade = anim.clamp(0.0, 1.0);

    match game.state {
        GameState::Playing => {}
        GameState::Menu => {
            draw_menu_overlay(game, layout, pal, audio, mouse, slide_y, fade);
        }
        GameState::Settings => {
            draw_settings_overlay(game, layout, pal, mouse, slide_y, fade);
        }
        GameState::Leaderboard => {
            draw_leaderboard_overlay(game, layout, pal, mouse, slide_y, fade);
        }
        GameState::PerkSelect => {
            draw_perk_overlay(game, layout, pal, mouse, fade);
        }
        GameState::Paused => {
            draw_rectangle(
                layout.origin_x,
                layout.origin_y,
                layout.board_w,
                layout.board_h,
                with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
            );
            draw_vector_text_centered_fit(
                t(lang, "paused"),
                cx,
                cy - (layout.board_h * 0.14).clamp(44.0, 74.0) + slide_y,
                (layout.board_w * 0.064).clamp(20.0, 38.0),
                layout.board_w * 0.85,
                with_alpha(pal.bonus, fade),
                true,
            );
            for (mut rect, action) in pause_buttons(layout) {
                rect.y += slide_y;
                let (label, col) = match action {
                    PauseAction::Resume => (t(lang, "resume"), pal.player_head),
                    PauseAction::Restart => (t(lang, "restart"), pal.frame_portal_b),
                    PauseAction::Settings => (t(lang, "settings"), pal.combo_accent),
                    PauseAction::Menu => (t(lang, "menu"), pal.hud_muted),
                };
                draw_ui_button(
                    rect,
                    label,
                    with_alpha(col, fade),
                    pal,
                    rect.contains(mouse),
                    false,
                    game.ui_anim.click_pulse,
                );
            }
        }
        GameState::Replay => {
            draw_replay_overlay(game, layout, pal, mouse);
        }
        GameState::GameOver | GameState::Won => {
            draw_gameover_summary(game, layout, pal, mouse, slide_y, fade);
        }
    }
}

fn draw_menu_overlay(
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    audio: &AudioBank,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    draw_rectangle(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );

    let title_sz = (layout.board_w * 0.062).clamp(16.0, 38.0);
    draw_vector_text_centered_fit(
        t(lang, "title"),
        cx,
        layout.origin_y + layout.board_h * 0.08 + slide_y * 0.5,
        title_sz,
        layout.board_w * 0.88,
        with_alpha(pal.player_head, fade),
        true,
    );

    let best = game.current_mode_best();
    let sub_line = if game.game_mode == GameMode::Daily {
        format!(
            "{} {}: {best}",
            t(lang, "daily_rec"),
            game.daily_info.date_key
        )
    } else {
        format!("{}: {best}", t(lang, "mode_rec"))
    };
    draw_vector_text_centered_fit(
        &sub_line,
        cx,
        layout.origin_y + layout.board_h * 0.145 + slide_y * 0.5,
        (layout.board_w * 0.022).clamp(9.5, 14.0),
        layout.board_w * 0.86,
        with_alpha(pal.bonus, fade),
        false,
    );

    for (mut rect, action) in menu_buttons(game, layout) {
        rect.y += slide_y;
        let hovered = rect.contains(mouse);
        let is_daily = game.game_mode == GameMode::Daily;
        let (label, accent) = match action {
            MenuAction::Mode => (
                format!("[V] {}", game_mode_label(lang, game.game_mode)),
                match game.game_mode {
                    GameMode::VsAi | GameMode::AiSpectator => pal.rival_head,
                    GameMode::Local2P => pal.p2_head,
                    GameMode::Roguelite => pal.combo_accent,
                    GameMode::Daily => pal.bonus,
                    GameMode::Solo => pal.player_head,
                },
            ),
            MenuAction::Map => {
                let mm = if is_daily {
                    game.daily_info.map_mode
                } else {
                    game.map_mode
                };
                (
                    format!("[G] {}", map_mode_label(lang, mm)),
                    if is_daily {
                        pal.hud_muted
                    } else {
                        pal.frame_portal_b
                    },
                )
            }
            MenuAction::Lasers => {
                let on = if is_daily {
                    game.daily_info.lasers_enabled
                } else {
                    game.lasers_enabled
                };
                (
                    format!("[X] LASERS: {}", on_off(lang, on)),
                    if on { pal.laser } else { pal.hud_muted },
                )
            }
            MenuAction::Theme => (format!("[T] {}", game.theme.id.label()), pal.combo_accent),
            MenuAction::Speed => {
                let sp = if is_daily {
                    game.daily_info.speed_preset
                } else {
                    game.speed_preset
                };
                (
                    format!("[1/2/3] {}", speed_label(lang, sp)),
                    if is_daily {
                        pal.hud_muted
                    } else {
                        pal.hud_main
                    },
                )
            }
            MenuAction::Walls => {
                let wm = if is_daily {
                    game.daily_info.wall_mode
                } else {
                    game.wall_mode
                };
                (
                    format!("[TAB] {}", wall_mode_label(lang, wm)),
                    if wm == WallMode::Portal {
                        pal.frame_portal_a
                    } else {
                        pal.frame_solid
                    },
                )
            }
            MenuAction::Autopilot => {
                let txt = if matches!(game.game_mode, GameMode::Local2P | GameMode::Daily) {
                    "[B] AI: ---".to_owned()
                } else {
                    format!("[B] AI: {}", on_off(lang, game.ai_enabled))
                };
                (
                    txt,
                    if game.ai_enabled {
                        pal.ai_head
                    } else {
                        pal.hud_muted
                    },
                )
            }
            MenuAction::AiStrategy => (
                format!(
                    "[N] {}: {}",
                    if game.game_mode.is_ai_spectator() {
                        "AI-1"
                    } else {
                        "AI"
                    },
                    game.ai_strategy.label()
                ),
                pal.ai_head,
            ),
            MenuAction::Ai2Strategy => (
                format!("AI-2: {}", game.ai2_strategy.label()),
                pal.rival_head,
            ),
            MenuAction::Lighting => (
                format!("[L] SDF:{}", on_off(lang, game.lighting_enabled)),
                pal.hud_main,
            ),
            MenuAction::PostFx => (format!("[F] {}", game.postfx_mode.label()), pal.hud_main),
            MenuAction::Music => (
                format!(
                    "[K] MUS:{}",
                    on_off(lang, audio.music_enabled && !audio.muted)
                ),
                pal.hud_main,
            ),
            MenuAction::Leaderboard => (format!("[H] {}", t(lang, "leaderboard")), pal.bonus),
            MenuAction::Settings => (format!("[O] {}", t(lang, "settings")), pal.frame_portal_b),
            MenuAction::Lang => (format!("[Y] {}", lang.code()), pal.combo_accent),
            MenuAction::WatchReplay => (t(lang, "replay").to_owned(), pal.frame_portal_b),
            MenuAction::Play => (t(lang, "play").to_owned(), pal.bonus),
        };

        let is_primary = matches!(action, MenuAction::Play);
        draw_ui_button(
            rect,
            &label,
            with_alpha(accent, fade),
            pal,
            hovered,
            is_primary,
            game.ui_anim.click_pulse,
        );
    }
}

fn draw_settings_overlay(
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.84).clamp(180.0, 470.0);
    let x0 = cx - panel_w * 0.5;
    let start_y = layout.origin_y + layout.board_h * 0.21 + slide_y;
    let row_h = (layout.board_h * 0.062).clamp(24.0, 36.0);
    let gap = (layout.board_h * 0.018).clamp(6.0, 11.0);
    let step_w = (panel_w * 0.11).clamp(28.0, 44.0);
    let val_gap = (panel_w * 0.24).clamp(68.0, 110.0);
    let right_x = x0 + panel_w;
    let val_cx = right_x - step_w - val_gap * 0.5;

    draw_rectangle(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );
    draw_vector_text_centered_fit(
        t(lang, "settings"),
        cx,
        layout.origin_y + layout.board_h * 0.11 + slide_y * 0.5,
        (layout.board_w * 0.052).clamp(16.0, 32.0),
        layout.board_w * 0.85,
        with_alpha(pal.frame_portal_b, fade),
        true,
    );

    let s = &game.save.settings;
    let slider_rows = [
        (
            t(lang, "sfx_vol"),
            format!("{}%", (s.sfx_volume * 100.0).round() as i32),
        ),
        (
            t(lang, "mus_vol"),
            format!("{}%", (s.music_volume * 100.0).round() as i32),
        ),
        (
            t(lang, "bloom_int"),
            format!("{}%", (s.bloom_intensity * 100.0).round() as i32),
        ),
        (
            t(lang, "shake_int"),
            format!("{}%", (s.shake_intensity * 100.0).round() as i32),
        ),
    ];
    let label_max_w = (panel_w - step_w * 2.0 - val_gap - 12.0).max(60.0);
    for (i, (name, val)) in slider_rows.iter().enumerate() {
        let y = start_y + i as f32 * (row_h + gap);
        draw_vector_text_fit(
            name,
            x0,
            y + row_h * 0.30,
            12.0,
            label_max_w,
            with_alpha(pal.hud_main, fade),
            false,
        );
        draw_vector_text_centered_fit(
            val,
            val_cx,
            y + row_h * 0.5,
            12.5,
            val_gap - 8.0,
            with_alpha(pal.combo_accent, fade),
            true,
        );
    }

    let toggle_labels = [
        t(lang, "ghost_opt"),
        t(lang, "ghost_seed"),
        t(lang, "lang_opt"),
    ];
    let tog_w = (panel_w * 0.34).clamp(80.0, 150.0);
    for (k, name) in toggle_labels.iter().enumerate() {
        let y = start_y + (slider_rows.len() + k) as f32 * (row_h + gap);
        draw_vector_text_fit(
            name,
            x0,
            y + row_h * 0.30,
            12.0,
            (panel_w - tog_w - 12.0).max(60.0),
            with_alpha(pal.hud_main, fade),
            false,
        );
    }

    for (mut rect, act) in settings_buttons(layout) {
        rect.y += slide_y;
        let (label, col, primary) = match act {
            SettingsAction::SfxDown
            | SettingsAction::MusicDown
            | SettingsAction::BloomDown
            | SettingsAction::ShakeDown => ("-", pal.hud_main, false),
            SettingsAction::SfxUp
            | SettingsAction::MusicUp
            | SettingsAction::BloomUp
            | SettingsAction::ShakeUp => ("+", pal.frame_portal_b, false),
            SettingsAction::GhostToggle => (
                on_off(lang, s.ghost_enabled),
                if s.ghost_enabled {
                    pal.player_head
                } else {
                    pal.hud_muted
                },
                false,
            ),
            SettingsAction::GhostSeedToggle => (
                on_off(lang, s.ghost_same_seed),
                if s.ghost_same_seed {
                    pal.combo_accent
                } else {
                    pal.hud_muted
                },
                false,
            ),
            SettingsAction::LangToggle => (lang.code(), pal.combo_accent, false),
            SettingsAction::Back => (t(lang, "back"), pal.bonus, true),
        };
        draw_ui_button(
            rect,
            label,
            with_alpha(col, fade),
            pal,
            rect.contains(mouse),
            primary,
            game.ui_anim.click_pulse,
        );
    }
}

fn draw_leaderboard_overlay(
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.90).clamp(190.0, 520.0);
    let x0 = cx - panel_w * 0.5;
    let start_y = layout.origin_y + layout.board_h * 0.19 + slide_y;
    let row_h = (layout.board_h * 0.088).clamp(32.0, 50.0);
    let gap = 7.0;

    draw_rectangle(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );
    draw_vector_text_centered_fit(
        t(lang, "leaderboard"),
        cx,
        layout.origin_y + layout.board_h * 0.10 + slide_y * 0.5,
        (layout.board_w * 0.050).clamp(16.0, 30.0),
        layout.board_w * 0.86,
        with_alpha(pal.bonus, fade),
        true,
    );

    let rows = game.save.sorted_leaderboard();
    if rows.is_empty() {
        draw_vector_text_centered_fit(
            t(lang, "no_records"),
            cx,
            layout.origin_y + layout.board_h * 0.48,
            14.0,
            panel_w,
            with_alpha(pal.hud_muted, fade),
            false,
        );
    } else {
        let act_w = (panel_w * 0.16).clamp(46.0, 76.0);
        let text_max_w = (panel_w - act_w * 2.0 - 24.0).max(80.0);
        for (vis_idx, (rank, row)) in rows
            .iter()
            .enumerate()
            .skip(game.leaderboard_scroll)
            .take(6)
            .enumerate()
        {
            let y = start_y + vis_idx as f32 * (row_h + gap);
            let accent = if row.is_daily {
                pal.bonus
            } else if rank == 0 {
                pal.player_head
            } else {
                pal.frame_portal_b
            };
            draw_rectangle(
                x0,
                y,
                panel_w,
                row_h,
                with_alpha(Color::from_rgba(16, 22, 34, 210), fade),
            );
            draw_rectangle_lines(x0, y, panel_w, row_h, 1.2, with_alpha(accent, 0.55 * fade));

            let key_label = if row.is_daily {
                format!("#{} DAILY {}", rank + 1, row.key)
            } else {
                format!("#{} {}", rank + 1, row.key)
            };
            let stat_label = format!(
                "{} PTS  X{}  LEN:{}  R:{}",
                row.record.best_score,
                row.record.max_combo.max(1),
                row.record.best_length,
                row.record.runs_played
            );
            draw_vector_text_fit(
                &key_label,
                x0 + 8.0,
                y + 6.0,
                10.5,
                text_max_w,
                with_alpha(accent, fade),
                false,
            );
            draw_vector_text_fit(
                &stat_label,
                x0 + 8.0,
                y + row_h * 0.56,
                10.0,
                text_max_w,
                with_alpha(pal.hud_main, fade),
                false,
            );
        }
    }

    for (mut rect, act) in leaderboard_buttons(game, layout) {
        rect.y += slide_y;
        let (label, col, primary) = match act {
            LeaderboardAction::WatchRow(_) => (t(lang, "watch"), pal.frame_portal_b, false),
            LeaderboardAction::RaceRow(_) => (t(lang, "race"), pal.player_head, false),
            LeaderboardAction::ScrollUp => ("^", pal.hud_main, false),
            LeaderboardAction::ScrollDown => ("V", pal.hud_main, false),
            LeaderboardAction::ImportReplay => (t(lang, "import"), pal.combo_accent, false),
            LeaderboardAction::Back => (t(lang, "back"), pal.bonus, true),
        };
        draw_ui_button(
            rect,
            label,
            with_alpha(col, fade),
            pal,
            rect.contains(mouse),
            primary,
            game.ui_anim.click_pulse,
        );
    }
}

fn draw_perk_overlay(
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    mouse: Vec2,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    draw_rectangle(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );
    draw_vector_text_centered_fit(
        &format!("WAVE {} - {}", game.roguelite.wave, t(lang, "title")),
        cx,
        layout.origin_y + layout.board_h * 0.12,
        (layout.board_w * 0.040).clamp(13.0, 24.0),
        layout.board_w * 0.88,
        with_alpha(pal.combo_accent, fade),
        true,
    );
    draw_vector_text_centered_fit(
        t(lang, "pick_perk_hint"),
        cx,
        layout.origin_y + layout.board_h * 0.19,
        11.0,
        layout.board_w * 0.86,
        with_alpha(pal.hud_muted, fade),
        false,
    );

    let cards = perk_card_rects(layout);
    for (i, &(mut rect)) in cards.iter().enumerate() {
        let card_anim = game.ui_anim.cards[i].value.clamp(0.0, 1.15);
        let card_fade = card_anim.clamp(0.0, 1.0);
        rect.y += (1.0 - card_anim) * 42.0;

        let perk = game.roguelite.offered_perks[i];
        let rarity = perk.rarity();
        let syn_hint = synergy_hint_for_perk(&game.roguelite, perk);
        let selected = i == game.roguelite.selected_offer || rect.contains(mouse);
        if selected {
            rect.y -= 5.0;
        }
        let col = perk.color();
        let rar_col = rarity.color();
        let bg = if selected {
            with_alpha(col, 0.24 * card_fade)
        } else {
            with_alpha(Color::from_rgba(16, 22, 34, 232), card_fade)
        };
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, bg);
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            if selected { 3.0 } else { 1.5 },
            with_alpha(if selected { col } else { rar_col }, card_fade),
        );

        let rcx = rect.x + rect.w * 0.5;
        let max_text_w = (rect.w - 12.0).max(40.0);

        // Бейдж редкости вверху карточки
        draw_rectangle(
            rect.x + 6.0,
            rect.y + 6.0,
            rect.w - 12.0,
            17.0,
            with_alpha(rar_col, 0.22 * card_fade),
        );
        draw_vector_text_centered_fit(
            rarity_label(lang, rarity),
            rcx,
            rect.y + 14.5,
            9.0,
            max_text_w - 4.0,
            with_alpha(rar_col, card_fade),
            selected,
        );

        draw_vector_text_centered(
            &format!("[{}]", i + 1),
            rcx,
            rect.y + 36.0,
            (rect.h * 0.072).clamp(10.0, 15.0),
            with_alpha(col, card_fade),
            selected,
        );
        draw_vector_text_centered_fit(
            perk_title(lang, perk),
            rcx,
            rect.y + rect.h * 0.36,
            (rect.w * 0.092).clamp(9.5, 14.5),
            max_text_w,
            with_alpha(WHITE, card_fade),
            selected,
        );
        draw_vector_text_centered_fit(
            perk_reward(lang, perk),
            rcx,
            rect.y + rect.h * 0.56,
            (rect.w * 0.075).clamp(8.5, 11.5),
            max_text_w,
            with_alpha(pal.player_head, card_fade),
            false,
        );
        draw_vector_text_centered_fit(
            perk_risk(lang, perk),
            rcx,
            rect.y + rect.h * 0.72,
            (rect.w * 0.072).clamp(8.0, 11.0),
            max_text_w,
            with_alpha(pal.apple, card_fade),
            false,
        );

        if let Some(syn) = syn_hint {
            draw_vector_text_centered_fit(
                t(lang, "synergy_hint"),
                rcx,
                rect.y + rect.h * 0.88,
                9.5,
                max_text_w,
                with_alpha(syn.color(), card_fade),
                true,
            );
        }
    }
}

fn draw_replay_overlay(game: &Game, layout: &BoardLayout, pal: &ThemePalette, mouse: Vec2) {
    let Some(rp) = &game.replay_player else {
        return;
    };
    let lang = game.lang();
    let (btns, timeline) = replay_controls(layout);
    let panel_y = timeline.y - 10.0;
    draw_rectangle(
        timeline.x - 10.0,
        panel_y,
        timeline.w + 20.0,
        66.0,
        Color::from_rgba(10, 14, 24, 212),
    );
    draw_rectangle_lines(
        timeline.x - 10.0,
        panel_y,
        timeline.w + 20.0,
        66.0,
        1.5,
        with_alpha(pal.frame_portal_b, 0.75),
    );

    let prog = rp.progress(game.sim_tick);
    draw_rectangle(timeline.x, timeline.y, timeline.w, timeline.h, pal.tile_b);
    draw_rectangle(
        timeline.x,
        timeline.y,
        timeline.w * prog,
        timeline.h,
        pal.frame_portal_b,
    );
    draw_rectangle_lines(
        timeline.x,
        timeline.y,
        timeline.w,
        timeline.h,
        1.0,
        pal.hud_muted,
    );

    for (rect, action) in btns {
        let speed_label;
        let label = match action {
            ReplayAction::Rewind => "<< -3S",
            ReplayAction::PlayPause => {
                if rp.paused {
                    "PLAY"
                } else {
                    "PAUSE"
                }
            }
            ReplayAction::Forward => "+3S >>",
            ReplayAction::Speed => {
                speed_label = format!("{:.1}X", rp.speed);
                &speed_label
            }
            ReplayAction::Export => t(lang, "export"),
            ReplayAction::Exit => "EXIT",
        };
        draw_ui_button(
            rect,
            label,
            pal.frame_portal_b,
            pal,
            rect.contains(mouse),
            false,
            game.ui_anim.click_pulse,
        );
    }
}

fn draw_gameover_summary(
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    draw_rectangle(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );

    let cx = layout.origin_x + layout.board_w * 0.5;
    let title = outcome_title(lang, game.outcome, game.game_mode.is_ai_spectator());
    let title_col = match game.outcome {
        Some(
            crate::types::MatchOutcome::SoloWin
            | crate::types::MatchOutcome::PlayerWinRivalCrash
            | crate::types::MatchOutcome::P1WinP2Crash
            | crate::types::MatchOutcome::ScoreWinP1
            | crate::types::MatchOutcome::ScoreWinPlayer,
        ) => pal.player_head,
        Some(crate::types::MatchOutcome::P2WinP1Crash | crate::types::MatchOutcome::ScoreWinP2) => {
            pal.p2_head
        }
        Some(
            crate::types::MatchOutcome::AiWinPlayerCrash | crate::types::MatchOutcome::ScoreWinAi,
        ) => pal.rival_head,
        Some(crate::types::MatchOutcome::DrawHeadOn | crate::types::MatchOutcome::ScoreDraw) => {
            pal.bonus
        }
        _ => pal.apple,
    };

    draw_vector_text_centered_fit(
        title,
        cx,
        layout.origin_y + layout.board_h * 0.095 + slide_y * 0.5,
        (layout.board_w * 0.052).clamp(15.0, 34.0),
        layout.board_w * 0.88,
        with_alpha(title_col, fade),
        true,
    );

    let rec = if game.game_mode == GameMode::Daily {
        game.save.daily_record_for(&game.daily_info.date_key)
    } else {
        game.save.record_for(&game.current_mode_key())
    };
    let stat_x = layout.origin_x + layout.board_w * 0.06;
    let col2_x = layout.origin_x + layout.board_w * 0.52;
    let col_max_w = layout.board_w * 0.43;
    let mut y = layout.origin_y + layout.board_h * 0.18 + slide_y;
    let fsz = (layout.board_w * 0.021).clamp(9.0, 13.0);
    let line_h = fsz + 9.0;

    let left_stats = [
        format!(
            "{}: {} ({} {})",
            t(lang, "score"),
            game.player.score,
            t(lang, "best"),
            rec.best_score
        ),
        format!(
            "COMBO: X{} (MAX X{})",
            game.stats.max_combo.max(1),
            rec.max_combo.max(1)
        ),
        format!(
            "FILL: {:.1}%  NEAR: {}",
            game.stats.peak_fill_pct, game.stats.near_misses
        ),
        format!("AVG/APPLE: {:.2}S", game.stats.avg_sec_per_apple()),
    ];
    let right_stats = [
        format!("TIME: {:.1}S", game.stats.elapsed),
        format!(
            "BUFFS: {}  GOLD: {}",
            game.stats.powerups_collected, game.stats.bonuses_collected
        ),
        format!("RUNS: {}  WINS: {}", rec.runs_played, rec.wins),
        if let Some(rival) = &game.rival {
            format!(
                "{} {}: {}",
                if game.game_mode.is_ai_spectator() {
                    "AI-2"
                } else if rival.is_human_p2 {
                    "P2"
                } else {
                    "AI"
                },
                t(lang, "score"),
                rival.score
            )
        } else if game.game_mode == GameMode::Roguelite {
            format!(
                "W:{} PERKS:{} SYN:{}",
                game.roguelite.wave,
                game.roguelite.picked_perks.len(),
                game.roguelite.active_synergies.len()
            )
        } else {
            format!("MAX LEN: {}", game.stats.max_length)
        },
    ];

    for (left, right) in left_stats.iter().zip(right_stats.iter()) {
        draw_vector_text_fit(
            left,
            stat_x,
            y,
            fsz,
            col_max_w,
            with_alpha(pal.hud_main, fade),
            false,
        );
        draw_vector_text_fit(
            right,
            col2_x,
            y,
            fsz,
            col_max_w,
            with_alpha(pal.hud_muted, fade),
            false,
        );
        y += line_h;
    }

    let btns = gameover_buttons(game, layout);
    let btn_top = btns
        .first()
        .map_or(layout.origin_y + layout.board_h - 52.0, |(r, _)| r.y);

    let chart_x = stat_x;
    let chart_y = y + 6.0;
    let chart_w = layout.board_w * 0.88;
    let chart_h = (btn_top - 12.0 - chart_y).clamp(0.0, 150.0);
    if chart_h >= 44.0 {
        draw_run_chart(
            game,
            UiRect::new(chart_x, chart_y, chart_w, chart_h),
            pal,
            fade,
        );
    }

    for (mut rect, action) in btns {
        rect.y += slide_y;
        let (label, col, primary) = match action {
            GameOverAction::Retry => (t(lang, "retry"), pal.player_head, true),
            GameOverAction::WatchReplay => (t(lang, "replay"), pal.frame_portal_b, false),
            GameOverAction::ExportReplay => (t(lang, "export"), pal.combo_accent, false),
            GameOverAction::Menu => (t(lang, "menu"), pal.hud_muted, false),
        };
        draw_ui_button(
            rect,
            label,
            with_alpha(col, fade),
            pal,
            rect.contains(mouse),
            primary,
            game.ui_anim.click_pulse,
        );
    }
}

fn draw_run_chart(game: &Game, rect: UiRect, pal: &ThemePalette, fade: f32) {
    let lang = game.lang();
    draw_rectangle(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        with_alpha(Color::from_rgba(12, 16, 26, 210), fade),
    );
    draw_rectangle_lines(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        1.2,
        with_alpha(pal.hud_muted, 0.5 * fade),
    );
    draw_vector_text_fit(
        t(lang, "chart_title"),
        rect.x + 8.0,
        rect.y + 6.0,
        9.0,
        rect.w - 16.0,
        with_alpha(pal.hud_muted, fade),
        false,
    );

    let samples = &game.stats.samples;
    if samples.len() < 2 {
        draw_vector_text_centered_fit(
            t(lang, "not_enough"),
            rect.x + rect.w * 0.5,
            rect.y + rect.h * 0.58,
            10.5,
            rect.w - 16.0,
            with_alpha(pal.hud_muted, fade),
            false,
        );
        return;
    }

    let max_score = samples.iter().map(|s| s.score).max().unwrap_or(10).max(10) as f32;
    let max_spd = samples.iter().map(|s| s.speed_cps).fold(1.0f32, f32::max);
    let min_spd = samples.iter().map(|s| s.speed_cps).fold(max_spd, f32::min);
    let spd_span = (max_spd - min_spd).max(1.0);

    let pad_l = 8.0;
    let pad_r = 8.0;
    let pad_t = 22.0;
    let pad_b = 10.0;
    let pw = (rect.w - pad_l - pad_r).max(10.0);
    let ph = (rect.h - pad_t - pad_b).max(10.0);

    let n = (samples.len() - 1) as f32;
    for i in 0..samples.len() - 1 {
        let x1 = rect.x + pad_l + (i as f32 / n) * pw;
        let x2 = rect.x + pad_l + ((i + 1) as f32 / n) * pw;

        let sy1 = rect.y + pad_t + ph * (1.0 - samples[i].score as f32 / max_score);
        let sy2 = rect.y + pad_t + ph * (1.0 - samples[i + 1].score as f32 / max_score);
        draw_line(x1, sy1, x2, sy2, 2.2, with_alpha(pal.player_head, fade));

        let sp1 = rect.y + pad_t + ph * (1.0 - (samples[i].speed_cps - min_spd) / spd_span);
        let sp2 = rect.y + pad_t + ph * (1.0 - (samples[i + 1].speed_cps - min_spd) / spd_span);
        draw_line(
            x1,
            sp1,
            x2,
            sp2,
            1.6,
            with_alpha(pal.frame_portal_b, 0.85 * fade),
        );
    }
}

fn draw_ui_button(
    mut rect: UiRect,
    label: &str,
    accent: Color,
    pal: &ThemePalette,
    hovered: bool,
    primary: bool,
    click_pulse: f32,
) {
    // Лёгкий spring-отклик при наведении и клике
    let expand = if hovered {
        1.8 - click_pulse * 1.4
    } else {
        0.0
    };
    rect.x -= expand;
    rect.y -= expand * 0.5;
    rect.w += expand * 2.0;
    rect.h += expand;

    let fill = if hovered {
        with_alpha(accent, (if primary { 0.36 } else { 0.24 }) * accent.a)
    } else if primary {
        with_alpha(accent, 0.16 * accent.a)
    } else {
        with_alpha(Color::from_rgba(16, 22, 34, 200), accent.a)
    };
    let border = if hovered || primary {
        accent
    } else {
        with_alpha(pal.hud_muted, 0.42 * accent.a)
    };
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
    draw_rectangle_lines(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        if hovered || primary { 2.0 } else { 1.1 },
        border,
    );

    let text_col = if hovered || primary {
        accent
    } else {
        with_alpha(pal.hud_main, accent.a)
    };
    let max_w = (rect.w - 10.0).max(20.0);
    let base_sz = (rect.h * if primary { 0.44 } else { 0.46 }).clamp(8.5, 16.5);
    draw_vector_text_centered_fit(
        label,
        rect.x + rect.w * 0.5,
        rect.y + rect.h * 0.5,
        base_sz,
        max_w,
        text_col,
        hovered || primary,
    );
}
