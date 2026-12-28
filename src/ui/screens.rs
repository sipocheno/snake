use glam::{Vec2, vec2};

use crate::achievements::{AchievementId, is_skin_unlocked, skin_unlock_requirement};
use crate::audio::AudioEngine;
use crate::biomes::{BiomePalette, skin_colors};
use crate::challenges::CHALLENGES;
use crate::font::{draw_text_centered, draw_text_centered_fit, draw_text_fit, draw_text_right};
use crate::game::Game;
use crate::game::input_handler::{SETTINGS_ROW_COUNT, SETTINGS_VISIBLE_ROWS};
use crate::gfx::ShapeBatch;
use crate::i18n::{
    achievement_info, biome_name, challenge_info, game_mode_label, help_sections, map_mode_label,
    on_off, outcome_title, perk_reward, perk_risk, perk_title, rarity_label, skin_name,
    speed_label, t, wall_mode_label,
};
use crate::roguelite::synergy_hint_for_perk;
use crate::types::{
    BoardLayout, Color, GameMode, GameState, MatchOutcome, PowerUpKind, RecordsTab, SnakeSkin,
    UiRect, WHITE, with_alpha,
};
use crate::ui::{
    ChallengeAction, CustomAction, GameOverAction, MenuAction, PauseAction, RecordsAction,
    ReplayAction, SettingsAction, challenge_buttons, custom_buttons, draw_ui_button,
    gameover_buttons, help_buttons, menu_buttons, pause_buttons, perk_card_rects, perk_reroll_rect,
    records_buttons, replay_controls, settings_buttons,
};

pub fn draw_state_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    _audio: &AudioEngine,
    mouse: Vec2,
) {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let cy = layout.origin_y + layout.board_h * 0.5;
    let lang = game.lang();
    let anim = game.ui_anim.overlay.value.clamp(0.0, 1.15);
    let slide_y = (1.0 - anim) * 22.0;
    let fade = anim.clamp(0.0, 1.0);

    match game.state {
        GameState::Playing | GameState::Dying => {}
        GameState::Menu => {
            draw_menu_overlay(batch, game, layout, pal, mouse, slide_y, fade);
        }
        GameState::CustomRun => {
            draw_custom_overlay(batch, game, layout, pal, mouse, slide_y, fade);
        }
        GameState::Challenges => {
            draw_challenges_overlay(batch, game, layout, pal, mouse, slide_y, fade);
        }
        GameState::Records => {
            draw_records_overlay(batch, game, layout, pal, mouse, slide_y, fade);
        }
        GameState::Settings => {
            draw_settings_overlay(batch, game, layout, pal, mouse, slide_y, fade);
        }
        GameState::HowToPlay => {
            draw_help_overlay(batch, game, layout, pal, mouse, slide_y, fade);
        }
        GameState::PerkSelect => {
            draw_perk_overlay(batch, game, layout, pal, mouse, fade);
        }
        GameState::Paused => {
            batch.rect(
                layout.origin_x,
                layout.origin_y,
                layout.board_w,
                layout.board_h,
                with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
            );
            draw_text_centered_fit(
                batch,
                t(lang, "paused"),
                cx,
                cy - (layout.board_h * 0.22).clamp(62.0, 118.0) + slide_y,
                (layout.board_w * 0.060).clamp(20.0, 36.0),
                layout.board_w * 0.85,
                with_alpha(pal.bonus, fade),
                true,
            );
            for (i, (mut rect, action)) in pause_buttons(layout).into_iter().enumerate() {
                rect.y += slide_y;
                let (label, col) = match action {
                    PauseAction::Resume => (t(lang, "resume"), pal.player_head),
                    PauseAction::Restart => (t(lang, "restart"), pal.frame_portal_b),
                    PauseAction::Settings => (t(lang, "settings"), pal.combo_accent),
                    PauseAction::HowToPlay => (t(lang, "how_to_play"), pal.ai_head),
                    PauseAction::Menu => (t(lang, "menu"), pal.hud_muted),
                };
                draw_ui_button(
                    batch,
                    rect,
                    label,
                    with_alpha(col, fade),
                    pal,
                    rect.contains(mouse),
                    game.focus_idx == i,
                    matches!(action, PauseAction::Resume),
                    game.ui_anim.click_pulse,
                    mouse,
                );
            }
        }
        GameState::Replay => {
            draw_replay_overlay(batch, game, layout, pal, mouse);
        }
        GameState::GameOver | GameState::Won => {
            draw_gameover_summary(batch, game, layout, pal, mouse, slide_y, fade);
        }
    }
}

fn draw_menu_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    batch.rect(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * 0.86 * fade),
    );

    draw_text_centered_fit(
        batch,
        t(lang, "title"),
        cx,
        layout.origin_y + layout.board_h * 0.105 + slide_y * 0.5,
        (layout.board_w * 0.062).clamp(18.0, 38.0),
        layout.board_w * 0.88,
        with_alpha(pal.player_head, fade),
        true,
    );

    let sub = format!(
        "{}  |  {}  |  {}/10",
        biome_name(lang, game.biome.id),
        t(lang, "subtitle"),
        game.save.completed_challenges.len()
    );
    draw_text_centered_fit(
        batch,
        &sub,
        cx,
        layout.origin_y + layout.board_h * 0.18 + slide_y * 0.5,
        (layout.board_w * 0.021).clamp(9.5, 13.5),
        layout.board_w * 0.86,
        with_alpha(pal.combo_accent, fade),
        false,
    );

    for (i, (mut rect, action)) in menu_buttons(layout).into_iter().enumerate() {
        rect.y += slide_y;
        let (label, accent, primary) = match action {
            MenuAction::Play => (t(lang, "play"), pal.player_head, true),
            MenuAction::Daily => (t(lang, "daily"), pal.bonus, false),
            MenuAction::Challenges => (t(lang, "challenges"), pal.combo_accent, false),
            MenuAction::CustomRun => (t(lang, "custom_run"), pal.frame_portal_b, false),
            MenuAction::Records => (t(lang, "records"), pal.frame_portal_a, false),
            MenuAction::HowToPlay => (t(lang, "how_to_play"), pal.ai_head, false),
            MenuAction::Settings => (t(lang, "settings"), pal.hud_main, false),
            MenuAction::Quit => (t(lang, "quit"), pal.apple, false),
        };
        draw_ui_button(
            batch,
            rect,
            label,
            with_alpha(accent, fade),
            pal,
            rect.contains(mouse),
            game.focus_idx == i,
            primary,
            game.ui_anim.click_pulse,
            mouse,
        );
    }
}

fn draw_custom_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    batch.rect(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );

    draw_text_centered_fit(
        batch,
        t(lang, "custom_run"),
        cx,
        layout.origin_y + layout.board_h * 0.09 + slide_y * 0.5,
        (layout.board_w * 0.050).clamp(16.0, 32.0),
        layout.board_w * 0.86,
        with_alpha(pal.frame_portal_b, fade),
        true,
    );

    for (i, (mut rect, action)) in custom_buttons(game, layout).into_iter().enumerate() {
        rect.y += slide_y;
        let focused = game.focus_idx == i;
        let hovered = rect.contains(mouse);

        match action {
            CustomAction::Start | CustomAction::WatchReplay | CustomAction::Back => {
                let (label, col, primary) = match action {
                    CustomAction::Start => (t(lang, "start_run"), pal.player_head, true),
                    CustomAction::WatchReplay => {
                        (t(lang, "watch_replay"), pal.frame_portal_b, false)
                    }
                    _ => (t(lang, "back"), pal.hud_muted, false),
                };
                draw_ui_button(
                    batch,
                    rect,
                    label,
                    with_alpha(col, fade),
                    pal,
                    hovered,
                    focused,
                    primary,
                    game.ui_anim.click_pulse,
                    mouse,
                );
            }
            _ => {
                let (key, val, accent) = match action {
                    CustomAction::Mode => (
                        t(lang, "opt_mode"),
                        game_mode_label(lang, game.game_mode).to_owned(),
                        pal.combo_accent,
                    ),
                    CustomAction::Biome => (
                        t(lang, "opt_biome"),
                        biome_name(lang, game.biome.id).to_owned(),
                        pal.frame_portal_a,
                    ),
                    CustomAction::Map => (
                        t(lang, "opt_map"),
                        map_mode_label(lang, game.map_mode).to_owned(),
                        pal.frame_portal_b,
                    ),
                    CustomAction::Walls => (
                        t(lang, "opt_walls"),
                        wall_mode_label(lang, game.wall_mode).to_owned(),
                        pal.hud_main,
                    ),
                    CustomAction::Speed => (
                        t(lang, "opt_speed"),
                        speed_label(lang, game.speed_preset).to_owned(),
                        pal.bonus,
                    ),
                    CustomAction::Lasers => (
                        t(lang, "opt_lasers"),
                        on_off(lang, game.lasers_enabled).to_owned(),
                        if game.lasers_enabled {
                            pal.laser
                        } else {
                            pal.hud_muted
                        },
                    ),
                    CustomAction::Autopilot => {
                        let txt = if game.game_mode == GameMode::Local2P {
                            "---".to_owned()
                        } else {
                            on_off(lang, game.ai_enabled || game.game_mode.is_ai_spectator())
                                .to_owned()
                        };
                        (t(lang, "opt_ai"), txt, pal.ai_head)
                    }
                    CustomAction::Skin => (
                        t(lang, "opt_skin"),
                        skin_name(lang, game.save.active_skin).to_owned(),
                        pal.player_head,
                    ),
                    _ => ("", String::new(), pal.hud_main),
                };
                draw_key_value_row(
                    batch,
                    rect,
                    key,
                    &val,
                    with_alpha(accent, fade),
                    pal,
                    hovered,
                    focused,
                    fade,
                );
            }
        }
    }
}

fn draw_challenges_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    batch.rect(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );

    draw_text_centered_fit(
        batch,
        &format!(
            "{} ({}/10)",
            t(lang, "challenges"),
            game.save.completed_challenges.len()
        ),
        cx,
        layout.origin_y + layout.board_h * 0.095 + slide_y * 0.5,
        (layout.board_w * 0.048).clamp(15.0, 30.0),
        layout.board_w * 0.86,
        with_alpha(pal.combo_accent, fade),
        true,
    );

    for (mut rect, action) in challenge_buttons(game, layout) {
        rect.y += slide_y;
        match action {
            ChallengeAction::PlayChallenge(id) => {
                let def = &CHALLENGES[id as usize];
                let (title, desc) = challenge_info(lang, id);
                let cleared = game.save.completed_challenges.contains(&id);
                let focused = game.focus_idx == id as usize;
                let hovered = rect.contains(mouse);
                let active = hovered || focused;
                let accent = if cleared { pal.player_head } else { pal.bonus };

                batch.glass_panel(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    7.0,
                    if active { 2.2 } else { 1.2 },
                    with_alpha(
                        if active { accent } else { pal.panel_bg },
                        if active { 0.22 * fade } else { 0.90 * fade },
                    ),
                    with_alpha(accent.hdr(if active { 1.35 } else { 1.0 }), fade),
                    if active { 0.72 } else { 0.24 },
                );
                if focused {
                    batch.round_rect(
                        rect.x + 4.0,
                        rect.y + 5.0,
                        3.5,
                        (rect.h - 10.0).max(4.0),
                        2.0,
                        accent.hdr(1.5),
                    );
                }

                let badge = if cleared {
                    if let Some(&sec) = game.save.challenge_best_secs.get(&id) {
                        format!("* {sec:.1}S")
                    } else {
                        t(lang, "done").to_owned()
                    }
                } else {
                    biome_name(lang, def.biome).to_owned()
                };

                draw_text_fit(
                    batch,
                    &format!("#{}  {title}", id + 1),
                    rect.x + 14.0,
                    rect.y + 7.0,
                    12.0,
                    rect.w * 0.62,
                    with_alpha(if active { accent } else { pal.hud_main }, fade),
                    active,
                );
                draw_text_fit(
                    batch,
                    desc,
                    rect.x + 14.0,
                    rect.y + rect.h * 0.56,
                    9.8,
                    rect.w * 0.88,
                    with_alpha(pal.hud_muted, fade),
                    false,
                );
                draw_text_right(
                    batch,
                    &badge,
                    rect.x + rect.w - 10.0,
                    rect.y + 8.0,
                    9.8,
                    rect.w * 0.34,
                    with_alpha(
                        if cleared {
                            pal.player_head
                        } else {
                            pal.combo_accent
                        },
                        fade,
                    ),
                    cleared,
                );
            }
            ChallengeAction::ScrollUp => draw_ui_button(
                batch,
                rect,
                "^",
                with_alpha(pal.hud_main, fade),
                pal,
                rect.contains(mouse),
                false,
                false,
                game.ui_anim.click_pulse,
                mouse,
            ),
            ChallengeAction::ScrollDown => draw_ui_button(
                batch,
                rect,
                "V",
                with_alpha(pal.hud_main, fade),
                pal,
                rect.contains(mouse),
                false,
                false,
                game.ui_anim.click_pulse,
                mouse,
            ),
            ChallengeAction::Back => draw_ui_button(
                batch,
                rect,
                t(lang, "back"),
                with_alpha(pal.bonus, fade),
                pal,
                rect.contains(mouse),
                false,
                true,
                game.ui_anim.click_pulse,
                mouse,
            ),
        }
    }
}

fn draw_records_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.90).clamp(200.0, 530.0);
    let x0 = cx - panel_w * 0.5;

    batch.rect(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );
    draw_text_centered_fit(
        batch,
        t(lang, "records"),
        cx,
        layout.origin_y + layout.board_h * 0.085 + slide_y * 0.5,
        (layout.board_w * 0.048).clamp(15.0, 30.0),
        layout.board_w * 0.86,
        with_alpha(pal.bonus, fade),
        true,
    );

    let list_y = layout.origin_y + layout.board_h * 0.145 + 40.0 + slide_y;
    let foot_y = layout.origin_y + layout.board_h - 46.0 + slide_y;
    let list_h = (foot_y - 10.0 - list_y).max(140.0);

    match game.records_tab {
        RecordsTab::Scores => {
            let rows = game.save.sorted_leaderboard();
            if rows.is_empty() {
                draw_text_centered_fit(
                    batch,
                    t(lang, "no_records"),
                    cx,
                    list_y + list_h * 0.45,
                    13.5,
                    panel_w,
                    with_alpha(pal.hud_muted, fade),
                    false,
                );
            } else {
                let gap = 7.0;
                let row_h = ((list_h - gap * 4.0) / 5.0).clamp(30.0, 54.0);
                let act_w = (panel_w * 0.16).clamp(48.0, 76.0);
                let text_max_w = (panel_w - act_w * 2.0 - 24.0).max(80.0);
                for (vis, (rank, row)) in rows
                    .iter()
                    .enumerate()
                    .skip(game.records_scroll)
                    .take(5)
                    .enumerate()
                {
                    let y = list_y + vis as f32 * (row_h + gap);
                    let accent = if row.is_daily {
                        pal.bonus
                    } else if rank == 0 {
                        pal.player_head
                    } else {
                        pal.frame_portal_b
                    };
                    batch.glass_panel(
                        x0,
                        y,
                        panel_w,
                        row_h,
                        6.0,
                        1.2,
                        with_alpha(pal.panel_bg, 0.90 * fade),
                        with_alpha(accent, 0.58 * fade),
                        0.26,
                    );
                    let key_label = if row.is_daily {
                        format!("#{} DAILY {}", rank + 1, row.key)
                    } else {
                        format!("#{} {}", rank + 1, row.key)
                    };
                    let stat_label = format!(
                        "{} PTS  X{}  LEN:{}  RUNS:{}",
                        row.record.best_score,
                        row.record.max_combo.max(1),
                        row.record.best_length,
                        row.record.runs_played
                    );
                    draw_text_fit(
                        batch,
                        &key_label,
                        x0 + 9.0,
                        y + 6.0,
                        10.5,
                        text_max_w,
                        with_alpha(accent, fade),
                        false,
                    );
                    draw_text_fit(
                        batch,
                        &stat_label,
                        x0 + 9.0,
                        y + row_h * 0.56,
                        9.8,
                        text_max_w,
                        with_alpha(pal.hud_main, fade),
                        false,
                    );
                }
            }
        }
        RecordsTab::Achievements => {
            let gap = 6.0;
            let row_h = ((list_h - gap * 5.0) / 6.0).clamp(26.0, 46.0);
            for (vis, &id) in AchievementId::ALL
                .iter()
                .skip(game.records_scroll)
                .take(6)
                .enumerate()
            {
                let y = list_y + vis as f32 * (row_h + gap);
                let unlocked = game.achievement_unlocked(id);
                let (title, desc) = achievement_info(lang, id);
                let col = if unlocked { pal.bonus } else { pal.hud_muted };
                batch.glass_panel(
                    x0,
                    y,
                    panel_w,
                    row_h,
                    6.0,
                    1.2,
                    with_alpha(
                        pal.panel_bg,
                        if unlocked { 0.92 * fade } else { 0.72 * fade },
                    ),
                    with_alpha(col, if unlocked { 0.78 * fade } else { 0.30 * fade }),
                    if unlocked { 0.45 } else { 0.14 },
                );
                draw_text_fit(
                    batch,
                    &format!("{}  {title}", if unlocked { "*" } else { "-" }),
                    x0 + 10.0,
                    y + 5.0,
                    10.8,
                    panel_w - 20.0,
                    with_alpha(col, fade),
                    unlocked,
                );
                draw_text_fit(
                    batch,
                    desc,
                    x0 + 10.0,
                    y + row_h * 0.56,
                    9.2,
                    panel_w - 20.0,
                    with_alpha(
                        if unlocked {
                            pal.hud_main
                        } else {
                            pal.hud_muted
                        },
                        fade,
                    ),
                    false,
                );
            }
        }
        RecordsTab::Skins => {
            let gap = 8.0;
            let row_h = ((list_h - gap * 4.0) / 5.0).clamp(32.0, 56.0);
            for (i, &skin) in SnakeSkin::ALL.iter().enumerate() {
                let y = list_y + i as f32 * (row_h + gap);
                let unlocked = is_skin_unlocked(skin, &game.save.unlocked_achievements);
                let equipped = game.save.active_skin == skin;
                let focused = game.focus_idx == i;
                let (sh, st, _) = skin_colors(skin, pal);
                let border_col = if equipped {
                    pal.player_head
                } else if unlocked {
                    sh
                } else {
                    pal.hud_muted
                };
                batch.glass_panel(
                    x0,
                    y,
                    panel_w,
                    row_h,
                    7.0,
                    if focused || equipped { 2.0 } else { 1.1 },
                    with_alpha(pal.panel_bg, 0.90 * fade),
                    with_alpha(border_col, if unlocked { 0.80 * fade } else { 0.34 * fade }),
                    if focused { 0.60 } else { 0.22 },
                );
                // Образец материала скина
                let sw_x = x0 + 14.0;
                let sw_y = y + row_h * 0.5;
                batch.serpent_capsule(
                    vec2(sw_x + 4.0, sw_y),
                    vec2(sw_x + 34.0, sw_y),
                    8.0,
                    9.5,
                    with_alpha(st, fade),
                    with_alpha(sh, fade),
                    0.0,
                    0.2,
                    skin.material_for_biome(game.biome.id),
                );
                draw_text_fit(
                    batch,
                    skin_name(lang, skin),
                    x0 + 62.0,
                    y + 7.0,
                    11.8,
                    panel_w * 0.52,
                    with_alpha(
                        if unlocked {
                            pal.hud_main
                        } else {
                            pal.hud_muted
                        },
                        fade,
                    ),
                    equipped,
                );
                if let Some(req) = skin_unlock_requirement(skin)
                    && !unlocked
                {
                    let (req_name, _) = achievement_info(lang, req);
                    draw_text_fit(
                        batch,
                        req_name,
                        x0 + 62.0,
                        y + row_h * 0.56,
                        9.0,
                        panel_w * 0.54,
                        with_alpha(pal.hud_muted, fade),
                        false,
                    );
                }
                let tag = if equipped {
                    t(lang, "equipped")
                } else if unlocked {
                    t(lang, "equip")
                } else {
                    t(lang, "locked")
                };
                draw_text_right(
                    batch,
                    tag,
                    x0 + panel_w - 12.0,
                    y + row_h * 0.34,
                    10.2,
                    110.0,
                    with_alpha(border_col, fade),
                    equipped,
                );
            }
        }
    }

    for (mut rect, act) in records_buttons(game, layout) {
        rect.y += slide_y;
        match act {
            RecordsAction::SelectSkin(_) => {}
            RecordsAction::Tab(tab) => {
                let active_tab = game.records_tab == tab;
                let label = match tab {
                    RecordsTab::Scores => t(lang, "tab_scores"),
                    RecordsTab::Achievements => t(lang, "tab_achievements"),
                    RecordsTab::Skins => t(lang, "tab_skins"),
                };
                draw_ui_button(
                    batch,
                    rect,
                    label,
                    with_alpha(if active_tab { pal.bonus } else { pal.hud_muted }, fade),
                    pal,
                    rect.contains(mouse),
                    active_tab,
                    active_tab,
                    game.ui_anim.click_pulse,
                    mouse,
                );
            }
            RecordsAction::WatchRow(_) => draw_ui_button(
                batch,
                rect,
                t(lang, "watch"),
                with_alpha(pal.frame_portal_b, fade),
                pal,
                rect.contains(mouse),
                false,
                false,
                game.ui_anim.click_pulse,
                mouse,
            ),
            RecordsAction::RaceRow(_) => draw_ui_button(
                batch,
                rect,
                t(lang, "race"),
                with_alpha(pal.player_head, fade),
                pal,
                rect.contains(mouse),
                false,
                false,
                game.ui_anim.click_pulse,
                mouse,
            ),
            RecordsAction::ScrollUp => draw_ui_button(
                batch,
                rect,
                "^",
                with_alpha(pal.hud_main, fade),
                pal,
                rect.contains(mouse),
                false,
                false,
                game.ui_anim.click_pulse,
                mouse,
            ),
            RecordsAction::ScrollDown => draw_ui_button(
                batch,
                rect,
                "V",
                with_alpha(pal.hud_main, fade),
                pal,
                rect.contains(mouse),
                false,
                false,
                game.ui_anim.click_pulse,
                mouse,
            ),
            RecordsAction::PasteCode => draw_ui_button(
                batch,
                rect,
                t(lang, "paste_code"),
                with_alpha(pal.combo_accent, fade),
                pal,
                rect.contains(mouse),
                false,
                false,
                game.ui_anim.click_pulse,
                mouse,
            ),
            RecordsAction::Back => draw_ui_button(
                batch,
                rect,
                t(lang, "back"),
                with_alpha(pal.bonus, fade),
                pal,
                rect.contains(mouse),
                false,
                true,
                game.ui_anim.click_pulse,
                mouse,
            ),
        }
    }
}

fn draw_settings_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.86).clamp(190.0, 490.0);
    let x0 = cx - panel_w * 0.5;
    let start_y = layout.origin_y + layout.board_h * 0.18 + slide_y;
    let foot_y = layout.origin_y + layout.board_h - 46.0 + slide_y;
    let list_h = (foot_y - 12.0 - start_y).max(160.0);
    let gap = 7.0;
    let row_h = ((list_h - gap * (SETTINGS_VISIBLE_ROWS - 1) as f32)
        / SETTINGS_VISIBLE_ROWS as f32)
        .clamp(22.0, 38.0);
    let step_w = (panel_w * 0.10).clamp(28.0, 42.0);
    let val_gap = (panel_w * 0.22).clamp(62.0, 102.0);
    let right_x = x0 + panel_w;
    let val_cx = right_x - step_w - val_gap * 0.5;

    batch.rect(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );
    draw_text_centered_fit(
        batch,
        t(lang, "settings"),
        cx,
        layout.origin_y + layout.board_h * 0.10 + slide_y * 0.5,
        (layout.board_w * 0.050).clamp(16.0, 32.0),
        layout.board_w * 0.85,
        with_alpha(pal.frame_portal_b, fade),
        true,
    );

    let s = &game.save.settings;
    let row_labels = [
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
        (
            t(lang, "bg_bright"),
            format!("{}%", (s.backdrop_brightness * 100.0).round() as i32),
        ),
        (
            t(lang, "grid_alpha"),
            format!("{}%", (s.grid_opacity * 100.0).round() as i32),
        ),
        (
            t(lang, "lighting_opt"),
            on_off(lang, s.lighting_enabled).to_owned(),
        ),
        (t(lang, "postfx_opt"), s.postfx_mode.label().to_owned()),
        (
            t(lang, "reduced_motion"),
            on_off(lang, s.reduced_motion).to_owned(),
        ),
        (
            t(lang, "ghost_opt"),
            on_off(lang, s.ghost_enabled).to_owned(),
        ),
        (
            t(lang, "ghost_seed"),
            on_off(lang, s.ghost_same_seed).to_owned(),
        ),
        (t(lang, "lang_opt"), lang.code().to_owned()),
    ];

    let end = (game.settings_scroll + SETTINGS_VISIBLE_ROWS).min(SETTINGS_ROW_COUNT);
    let label_max_w = (panel_w - step_w * 2.0 - val_gap - 14.0).max(70.0);

    for (vis, row) in (game.settings_scroll..end).enumerate() {
        let y = start_y + vis as f32 * (row_h + gap);
        let focused = game.focus_idx == row;
        if focused {
            batch.round_rect(
                x0 - 6.0,
                y - 2.0,
                panel_w + 12.0,
                row_h + 4.0,
                6.0,
                with_alpha(pal.combo_accent, 0.14 * fade),
            );
        }
        draw_text_fit(
            batch,
            row_labels[row].0,
            x0 + 4.0,
            y + row_h * 0.28,
            11.8,
            label_max_w,
            with_alpha(
                if focused {
                    pal.combo_accent
                } else {
                    pal.hud_main
                },
                fade,
            ),
            focused,
        );
        if row < 6 {
            draw_text_centered_fit(
                batch,
                &row_labels[row].1,
                val_cx,
                y + row_h * 0.5,
                12.0,
                val_gap - 6.0,
                with_alpha(pal.combo_accent, fade),
                focused,
            );
        }
    }

    for (mut rect, act) in settings_buttons(game, layout) {
        rect.y += slide_y;
        let (label, col, focused, primary) = match act {
            SettingsAction::Dec(_) => ("-", pal.hud_main, false, false),
            SettingsAction::Inc(_) => ("+", pal.frame_portal_b, false, false),
            SettingsAction::Toggle(r) => {
                let c = match r {
                    6 if s.lighting_enabled => pal.player_head,
                    8 if s.reduced_motion => pal.combo_accent,
                    9 if s.ghost_enabled => pal.player_head,
                    10 if s.ghost_same_seed => pal.combo_accent,
                    7 | 11 => pal.frame_portal_b,
                    _ => pal.hud_muted,
                };
                (row_labels[r].1.as_str(), c, game.focus_idx == r, false)
            }
            SettingsAction::ScrollUp => ("^", pal.hud_main, false, false),
            SettingsAction::ScrollDown => ("V", pal.hud_main, false, false),
            SettingsAction::Back => (
                t(lang, "back"),
                pal.bonus,
                game.focus_idx >= SETTINGS_ROW_COUNT,
                true,
            ),
        };
        draw_ui_button(
            batch,
            rect,
            label,
            with_alpha(col, fade),
            pal,
            rect.contains(mouse),
            focused,
            primary,
            game.ui_anim.click_pulse,
            mouse,
        );
    }
}

fn draw_help_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    let panel_w = (layout.board_w * 0.90).clamp(190.0, 540.0);
    let x0 = cx - panel_w * 0.5;

    batch.rect(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );
    draw_text_centered_fit(
        batch,
        t(lang, "how_to_play"),
        cx,
        layout.origin_y + layout.board_h * 0.092 + slide_y * 0.5,
        (layout.board_w * 0.050).clamp(15.0, 30.0),
        layout.board_w * 0.86,
        with_alpha(pal.ai_head, fade),
        true,
    );

    let sections = help_sections(lang);
    let start_y = layout.origin_y + layout.board_h * 0.165 + slide_y;
    let end_y = layout.origin_y + layout.board_h - 62.0 + slide_y;
    let row_step = ((end_y - start_y) / sections.len().max(1) as f32).clamp(24.0, 52.0);
    let card_h = (row_step - 5.0).max(20.0);

    let accents = [
        pal.player_head,
        pal.p2_head,
        PowerUpKind::SlowMo.color(),
        pal.frame_portal_b,
        pal.combo_accent,
        pal.laser,
        pal.frame_portal_a,
        pal.bonus,
    ];

    for (i, &(head, desc)) in sections.iter().enumerate() {
        let y = start_y + i as f32 * row_step;
        let col = accents[i % accents.len()];
        batch.glass_panel(
            x0,
            y,
            panel_w,
            card_h,
            6.0,
            1.1,
            with_alpha(pal.panel_bg, 0.90 * fade),
            with_alpha(col, 0.55 * fade),
            0.24,
        );
        let tag_w = (panel_w * 0.24).clamp(64.0, 126.0);
        draw_text_fit(
            batch,
            head,
            x0 + 8.0,
            y + card_h * 0.5 - 5.0,
            10.2,
            tag_w - 8.0,
            with_alpha(col, fade),
            true,
        );
        draw_text_fit(
            batch,
            desc,
            x0 + tag_w + 6.0,
            y + card_h * 0.5 - 4.6,
            9.4,
            (panel_w - tag_w - 14.0).max(60.0),
            with_alpha(pal.hud_main, fade),
            false,
        );
    }

    for (mut rect, _) in help_buttons(layout) {
        rect.y += slide_y;
        draw_ui_button(
            batch,
            rect,
            t(lang, "back"),
            with_alpha(pal.bonus, fade),
            pal,
            rect.contains(mouse),
            true,
            true,
            game.ui_anim.click_pulse,
            mouse,
        );
    }
}

fn draw_perk_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    mouse: Vec2,
    fade: f32,
) {
    let lang = game.lang();
    let cx = layout.origin_x + layout.board_w * 0.5;
    batch.rect(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        with_alpha(pal.overlay_bg, pal.overlay_bg.a * fade),
    );
    draw_text_centered_fit(
        batch,
        &format!("WAVE {}  —  ROGUELITE", game.roguelite.wave),
        cx,
        layout.origin_y + layout.board_h * 0.11,
        (layout.board_w * 0.042).clamp(14.0, 24.0),
        layout.board_w * 0.88,
        with_alpha(pal.combo_accent, fade),
        true,
    );
    draw_text_centered_fit(
        batch,
        t(lang, "pick_perk_hint"),
        cx,
        layout.origin_y + layout.board_h * 0.175,
        10.5,
        layout.board_w * 0.86,
        with_alpha(pal.hud_muted, fade),
        false,
    );

    let cards = perk_card_rects(layout);
    for (i, &(mut rect)) in cards.iter().enumerate() {
        let card_anim = game.ui_anim.cards[i].value.clamp(0.0, 1.15);
        let card_fade = card_anim.clamp(0.0, 1.0);
        rect.y += (1.0 - card_anim) * 38.0;

        let perk = game.roguelite.offered_perks[i];
        let rarity = perk.rarity();
        let syn_hint = synergy_hint_for_perk(&game.roguelite, perk);
        let selected = i == game.roguelite.selected_offer || rect.contains(mouse);
        if selected {
            rect.y -= 6.0;
        }
        let col = perk.color();
        let rar_col = rarity.color();
        let bg = if selected {
            with_alpha(col, 0.22 * card_fade)
        } else {
            with_alpha(pal.panel_bg, 0.94 * card_fade)
        };
        let edge = with_alpha(if selected { col.hdr(1.42) } else { rar_col }, card_fade);

        batch.shadow_round_rect(
            rect.x + 3.0,
            rect.y + 6.0,
            rect.w,
            rect.h,
            8.0,
            9.0,
            with_alpha(pal.shadow_tint, 0.50 * card_fade),
        );
        batch.glass_panel(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            8.0,
            if selected { 2.6 } else { 1.4 },
            bg,
            edge,
            if selected { 0.85 } else { 0.28 },
        );

        let rcx = rect.x + rect.w * 0.5;
        let max_text_w = (rect.w - 14.0).max(40.0);

        batch.round_rect(
            rect.x + 6.0,
            rect.y + 6.0,
            rect.w - 12.0,
            18.0,
            4.0,
            with_alpha(rar_col, 0.24 * card_fade),
        );
        draw_text_centered_fit(
            batch,
            rarity_label(lang, rarity),
            rcx,
            rect.y + 15.0,
            9.0,
            max_text_w - 4.0,
            with_alpha(rar_col, card_fade),
            selected,
        );

        draw_text_centered(
            batch,
            &format!("[{}]", i + 1),
            rcx,
            rect.y + 38.0,
            (rect.h * 0.072).clamp(10.0, 15.0),
            with_alpha(col, card_fade),
            selected,
        );
        draw_text_centered_fit(
            batch,
            perk_title(lang, perk),
            rcx,
            rect.y + rect.h * 0.36,
            (rect.w * 0.095).clamp(10.0, 15.0),
            max_text_w,
            with_alpha(WHITE, card_fade),
            selected,
        );
        draw_text_centered_fit(
            batch,
            perk_reward(lang, perk),
            rcx,
            rect.y + rect.h * 0.56,
            (rect.w * 0.076).clamp(8.5, 11.8),
            max_text_w,
            with_alpha(pal.player_head, card_fade),
            false,
        );
        draw_text_centered_fit(
            batch,
            perk_risk(lang, perk),
            rcx,
            rect.y + rect.h * 0.72,
            (rect.w * 0.072).clamp(8.0, 11.2),
            max_text_w,
            with_alpha(pal.apple, card_fade),
            false,
        );

        if let Some(syn) = syn_hint {
            draw_text_centered_fit(
                batch,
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

    // Кнопка REROLL (1 раз за волну)
    let reroll_r = perk_reroll_rect(layout);
    let can_reroll = !game.roguelite.reroll_used_this_wave
        && (game.player.body.len() > 6 || game.player.score >= 30);
    let r_col = if can_reroll {
        pal.combo_accent
    } else {
        with_alpha(pal.hud_muted, 0.45)
    };
    draw_ui_button(
        batch,
        reroll_r,
        t(lang, "reroll"),
        with_alpha(r_col, fade),
        pal,
        can_reroll && reroll_r.contains(mouse),
        false,
        false,
        game.ui_anim.click_pulse,
        mouse,
    );
}

fn draw_replay_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    mouse: Vec2,
) {
    let Some(rp) = &game.replay_player else {
        return;
    };
    let lang = game.lang();
    let (btns, timeline) = replay_controls(layout);
    let panel_y = timeline.y - 10.0;

    batch.glass_panel(
        timeline.x - 10.0,
        panel_y,
        timeline.w + 20.0,
        66.0,
        8.0,
        1.5,
        with_alpha(pal.panel_bg, 0.92),
        with_alpha(pal.frame_portal_b.hdr(1.2), 0.78),
        0.35,
    );

    let prog = rp.progress(game.sim_tick);
    batch.round_rect(
        timeline.x, timeline.y, timeline.w, timeline.h, 3.0, pal.tile_b,
    );
    batch.round_rect(
        timeline.x,
        timeline.y,
        timeline.w * prog,
        timeline.h,
        3.0,
        pal.frame_portal_b.hdr(1.32),
    );
    batch.round_rect_outline(
        timeline.x,
        timeline.y,
        timeline.w,
        timeline.h,
        3.0,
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
            ReplayAction::CopyCode => t(lang, "copy_code"),
            ReplayAction::Exit => "EXIT",
        };
        draw_ui_button(
            batch,
            rect,
            label,
            pal.frame_portal_b,
            pal,
            rect.contains(mouse),
            false,
            false,
            game.ui_anim.click_pulse,
            mouse,
        );
    }
}

fn draw_gameover_summary(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &BiomePalette,
    mouse: Vec2,
    slide_y: f32,
    fade: f32,
) {
    let lang = game.lang();
    batch.rect(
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
            MatchOutcome::SoloWin
            | MatchOutcome::ChallengeWin
            | MatchOutcome::PlayerWinRivalCrash
            | MatchOutcome::P1WinP2Crash
            | MatchOutcome::ScoreWinP1
            | MatchOutcome::ScoreWinPlayer,
        ) => pal.player_head,
        Some(MatchOutcome::P2WinP1Crash | MatchOutcome::ScoreWinP2) => pal.p2_head,
        Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi) => pal.rival_head,
        Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw) => pal.bonus,
        _ => pal.apple,
    };

    draw_text_centered_fit(
        batch,
        title,
        cx,
        layout.origin_y + layout.board_h * 0.095 + slide_y * 0.5,
        (layout.board_w * 0.052).clamp(16.0, 34.0),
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
    let fsz = (layout.board_w * 0.021).clamp(9.2, 13.0);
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
            "COMBO: X{}  |  NEAR: {}",
            game.stats.max_combo.max(1),
            game.stats.near_misses
        ),
        format!(
            "FILL: {:.1}% ({}/{})",
            game.stats.peak_fill_pct,
            game.stats.max_length,
            game.open_cells_count()
        ),
        format!("AVG/APPLE: {:.2}S", game.stats.avg_sec_per_apple()),
    ];
    let right_stats = [
        format!("TIME: {:.1}S", game.stats.elapsed),
        format!(
            "BUFFS: {}  GOLD: {}  CUTS: {}",
            game.stats.powerups_collected, game.stats.bonuses_collected, game.stats.laser_severs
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
                "W:{} PERKS:{} SYN:{} REL:{}",
                game.roguelite.wave,
                game.roguelite.picked_perks.len(),
                game.roguelite.active_synergies.len(),
                game.roguelite.relics_earned
            )
        } else {
            format!(
                "PORTALS: {}  PADS: {}",
                game.stats.portals_used, game.stats.boost_pads_used
            )
        },
    ];

    for (left, right) in left_stats.iter().zip(right_stats.iter()) {
        draw_text_fit(
            batch,
            left,
            stat_x,
            y,
            fsz,
            col_max_w,
            with_alpha(pal.hud_main, fade),
            false,
        );
        draw_text_fit(
            batch,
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
    let chart_h = (btn_top - 12.0 - chart_y).clamp(0.0, 148.0);
    if chart_h >= 44.0 {
        draw_run_chart(
            batch,
            game,
            UiRect::new(chart_x, chart_y, chart_w, chart_h),
            pal,
            fade,
        );
    }

    for (i, (mut rect, action)) in btns.into_iter().enumerate() {
        rect.y += slide_y;
        let (label, col, primary) = match action {
            GameOverAction::Retry => (t(lang, "retry"), pal.player_head, true),
            GameOverAction::WatchReplay => (t(lang, "watch_replay"), pal.frame_portal_b, false),
            GameOverAction::CopyCode => (t(lang, "copy_code"), pal.combo_accent, false),
            GameOverAction::Menu => (t(lang, "menu"), pal.hud_muted, false),
        };
        draw_ui_button(
            batch,
            rect,
            label,
            with_alpha(col, fade),
            pal,
            rect.contains(mouse),
            game.focus_idx == i,
            primary,
            game.ui_anim.click_pulse,
            mouse,
        );
    }
}

fn draw_run_chart(
    batch: &mut ShapeBatch,
    game: &Game,
    rect: UiRect,
    pal: &BiomePalette,
    fade: f32,
) {
    let lang = game.lang();
    batch.glass_panel(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        6.0,
        1.2,
        with_alpha(pal.panel_bg, 0.90 * fade),
        with_alpha(pal.hud_muted, 0.50 * fade),
        0.2,
    );
    draw_text_fit(
        batch,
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
        draw_text_centered_fit(
            batch,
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
        batch.line(
            vec2(x1, sy1),
            vec2(x2, sy2),
            2.2,
            with_alpha(pal.player_head.hdr(1.25), fade),
        );

        let sp1 = rect.y + pad_t + ph * (1.0 - (samples[i].speed_cps - min_spd) / spd_span);
        let sp2 = rect.y + pad_t + ph * (1.0 - (samples[i + 1].speed_cps - min_spd) / spd_span);
        batch.line(
            vec2(x1, sp1),
            vec2(x2, sp2),
            1.6,
            with_alpha(pal.combo_accent.hdr(1.25), 0.88 * fade),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_key_value_row(
    batch: &mut ShapeBatch,
    rect: UiRect,
    key: &str,
    val: &str,
    accent: Color,
    pal: &BiomePalette,
    hovered: bool,
    focused: bool,
    fade: f32,
) {
    let active = hovered || focused;
    let radius = (rect.h * 0.24).clamp(4.0, 8.0);
    batch.glass_panel(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        radius,
        if active { 2.0 } else { 1.1 },
        with_alpha(
            if active { accent } else { pal.panel_bg },
            if active { 0.18 * fade } else { 0.88 * fade },
        ),
        with_alpha(
            if active {
                accent.hdr(1.32)
            } else {
                pal.hud_muted
            },
            if active { fade } else { 0.40 * fade },
        ),
        if active { 0.70 } else { 0.20 },
    );
    if focused {
        batch.round_rect(
            rect.x + 4.0,
            rect.y + 4.0,
            3.5,
            (rect.h - 8.0).max(4.0),
            2.0,
            accent.hdr(1.5),
        );
    }
    let sz = (rect.h * 0.42).clamp(9.0, 13.5);
    draw_text_fit(
        batch,
        key,
        rect.x + 14.0,
        rect.y + (rect.h - sz) * 0.5,
        sz,
        rect.w * 0.48,
        with_alpha(pal.hud_muted, fade),
        false,
    );
    draw_text_right(
        batch,
        val,
        rect.x + rect.w - 12.0,
        rect.y + (rect.h - sz) * 0.5,
        sz,
        rect.w * 0.46,
        accent,
        active,
    );
}
