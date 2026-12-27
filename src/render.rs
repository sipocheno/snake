use std::f32::consts::TAU;

use macroquad::prelude::*;

use crate::audio::AudioBank;
use crate::game::{Game, SnakeEntity};
use crate::input::mouse_pos_vec2;
use crate::lighting::{Light2D, Lighting2D, MAX_LIGHTS};
use crate::map::{LaserBarrier, LaserState, PortalPair};
use crate::postfx::PostFx;
use crate::theme::ThemePalette;
use crate::types::{
    BoardLayout, BonusFood, GRID_HEIGHT, GRID_WIDTH, GameMode, GameState, MAGNET_RANGE,
    MatchOutcome, Point, PowerUpItem, PowerUpKind, TOTAL_CELLS, UiRect, WallMode,
    is_cardinal_adjacent, lerp_color, manhattan_dist, torus_step, with_alpha,
};
use crate::vector_font::{draw_vector_text, draw_vector_text_centered, measure_vector_text};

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
    Lighting,
    PostFx,
    Music,
    WatchReplay,
    Play,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    Resume,
    Restart,
    Menu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GameOverAction {
    Retry,
    WatchReplay,
    Menu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ReplayAction {
    Rewind,
    PlayPause,
    Forward,
    Speed,
    Exit,
}

pub fn menu_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, MenuAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let btn_w = (layout.board_w * 0.80).clamp(150.0, 460.0);

    // Строго вписываем все 10 строк (8 опций + ряд тумблеров + PLAY) в свободный диапазон ниже заголовка
    let start_y = layout.origin_y + layout.board_h * 0.22;
    let bottom_pad = (layout.board_h * 0.03).clamp(8.0, 18.0);
    let avail_h = (layout.origin_y + layout.board_h - bottom_pad - start_y).max(150.0);

    // Пропорция: 9 * row_h + 1.35 * row_h (PLAY) + 10.2 * gap = avail_h
    let gap = (avail_h * 0.015).clamp(3.0, 7.0);
    let row_h = ((avail_h - gap * 10.6) / 10.35).clamp(14.0, 31.0);
    let play_h = (row_h * 1.35).clamp(20.0, 44.0);

    let rows = [
        MenuAction::Mode,
        MenuAction::Map,
        MenuAction::Lasers,
        MenuAction::Theme,
        MenuAction::Speed,
        MenuAction::Walls,
        MenuAction::Autopilot,
        MenuAction::AiStrategy,
    ];

    let mut out = Vec::with_capacity(14);
    for (i, act) in rows.into_iter().enumerate() {
        let y = start_y + i as f32 * (row_h + gap);
        out.push((UiRect::new(cx - btn_w * 0.5, y, btn_w, row_h), act));
    }

    // Нижняя тройка переключателей (SDF, FX, MUSIC)
    let toggle_y = start_y + rows.len() as f32 * (row_h + gap) + gap * 0.4;
    let inner_gap = 6.0;
    let third_w = (btn_w - inner_gap * 2.0) / 3.0;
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

    // Кнопка PLAY и опциональная WATCH REPLAY
    let play_y = toggle_y + row_h + gap * 1.6;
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

pub fn perk_card_rects(layout: &BoardLayout) -> [UiRect; 3] {
    let pad = (layout.board_w * 0.035).clamp(8.0, 20.0);
    let gap = (layout.board_w * 0.022).clamp(6.0, 14.0);
    let card_w = ((layout.board_w - pad * 2.0 - gap * 2.0) / 3.0).max(52.0);
    let card_h = (layout.board_h * 0.44).clamp(130.0, 250.0);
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

pub fn pause_buttons(layout: &BoardLayout) -> [(UiRect, PauseAction); 3] {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let cy = layout.origin_y + layout.board_h * 0.5;
    let w = (layout.board_w * 0.52).clamp(140.0, 260.0);
    let h = (layout.board_h * 0.065).clamp(26.0, 38.0);
    let step = h + 10.0;
    [
        (UiRect::new(cx - w * 0.5, cy, w, h), PauseAction::Resume),
        (
            UiRect::new(cx - w * 0.5, cy + step, w, h),
            PauseAction::Restart,
        ),
        (
            UiRect::new(cx - w * 0.5, cy + step * 2.0, w, h),
            PauseAction::Menu,
        ),
    ]
}

pub fn gameover_buttons(game: &Game, layout: &BoardLayout) -> Vec<(UiRect, GameOverAction)> {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let h = (layout.board_h * 0.065).clamp(26.0, 36.0);
    let y = layout.origin_y + layout.board_h - h - 16.0;
    let total_w = (layout.board_w * 0.86).min(480.0);
    let gap = 8.0;

    if game.last_replay.is_some() {
        let bw = (total_w - gap * 2.0) / 3.0;
        let x0 = cx - total_w * 0.5;
        vec![
            (UiRect::new(x0, y, bw, h), GameOverAction::Retry),
            (
                UiRect::new(x0 + bw + gap, y, bw, h),
                GameOverAction::WatchReplay,
            ),
            (
                UiRect::new(x0 + (bw + gap) * 2.0, y, bw, h),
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

pub fn replay_controls(layout: &BoardLayout) -> ([(UiRect, ReplayAction); 5], UiRect) {
    let bar_w = (layout.board_w * 0.90).min(520.0);
    let bar_x = layout.origin_x + (layout.board_w - bar_w) * 0.5;
    let bar_y = layout.origin_y + layout.board_h - 58.0;
    let timeline = UiRect::new(bar_x, bar_y, bar_w, 12.0);

    let btn_y = bar_y + 18.0;
    let gap = 6.0;
    let bw = (bar_w - gap * 4.0) / 5.0;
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
            ReplayAction::Exit,
        ),
    ];

    (btns, timeline)
}

pub fn draw_game(game: &Game, audio: &AudioBank, lighting: &Lighting2D) {
    let time = get_time() as f32;
    let pal = &game.theme.active;
    let bg = game.theme.dynamic_bg();
    let layout = BoardLayout::compute(game.shake_offset);

    let p_alpha = match game.state {
        GameState::Playing | GameState::Paused | GameState::PerkSelect | GameState::Replay => {
            game.player.tick_progress.clamp(0.0, 1.0)
        }
        _ => 1.0,
    };
    let r_alpha = game.rival.as_ref().map_or(1.0, |r| match game.state {
        GameState::Playing | GameState::Paused | GameState::PerkSelect | GameState::Replay => {
            r.tick_progress.clamp(0.0, 1.0)
        }
        _ => 1.0,
    });

    // 1. Динамически освещённый пол с 2D SDF-тенями
    let lights = collect_lights(game, pal, p_alpha, r_alpha, time);
    lighting.draw_lit_floor(&layout, pal, &lights, game.lighting_enabled);

    // 2. Интерактивная пружинная сетка
    let grid_base = lerp_color(
        pal.grid_line,
        pal.combo_accent,
        game.theme.combo_heat * 0.35,
    );
    let grid_hot = lerp_color(pal.grid_hot, pal.combo_accent, game.theme.combo_heat * 0.45);
    game.spring_grid.draw(&layout, grid_base, grid_hot);

    // 2.5 Отладочные слои поля (гамильтонов цикл / тепловая карта flood-fill)
    if game.debug.enabled {
        draw_board_debug_layer(game, &layout, pal);
    }

    // 3. Препятствия, лазерные барьеры и парные порталы
    draw_obstacles(game, &layout, pal);
    for barrier in &game.map.lasers {
        draw_laser_barrier(&layout, barrier, pal.laser, time);
    }
    for pair in &game.map.portals {
        draw_portal(&layout, pair, time);
    }

    // 4. Предпросмотр маршрутов AI
    if matches!(game.state, GameState::Playing | GameState::Replay) {
        if game.ai_enabled && !game.player.ai_path.is_empty() {
            draw_ai_path(&game.player, &layout, pal.ai_head, time);
        }
        if let Some(rival) = &game.rival
            && !rival.ai_path.is_empty()
        {
            draw_ai_path(rival, &layout, pal.rival_head, time);
        }
    }

    // 4.5 Полупрозрачный «призрак» лучшего забега
    if game.state == GameState::Playing && game.ghost.active && game.ghost.body.len() >= 2 {
        draw_ghost_snake(game, &layout, pal.hud_main);
    }

    // 5. Ударные волны
    for sw in &game.fx.shockwaves {
        let t = (sw.life / sw.max_life).clamp(0.0, 1.0);
        let center = layout.grid_center(sw.pos.x, sw.pos.y);
        draw_circle_lines(
            center.x,
            center.y,
            sw.radius * layout.cell,
            (3.0 * t).max(1.0),
            with_alpha(sw.color, t * 0.78),
        );
    }

    // 6. Еда, бонус и бафы
    if let Some(food) = game.food {
        draw_apple(&layout, food, pal, time);
    }
    if let Some(bonus) = &game.bonus_food {
        draw_bonus_food(&layout, bonus, pal, time);
    }
    if let Some(pu) = &game.powerup {
        draw_powerup(&layout, pu, time);
    }

    // 7. Дуги магнита
    if matches!(game.state, GameState::Playing | GameState::Replay) {
        draw_magnet_links(game, &game.player, &layout, time);
        if let Some(rival) = &game.rival {
            draw_magnet_links(game, rival, &layout, time);
        }
    }

    // 8. Змейки
    if let Some(rival) = &game.rival {
        draw_snake(game, rival, &layout, pal, r_alpha, time);
    }
    draw_snake(game, &game.player, &layout, pal, p_alpha, time);

    // 9. Частицы
    for p in &game.fx.particles {
        let t = (p.life / p.max_life).clamp(0.0, 1.0);
        let c = layout.grid_center(p.pos.x, p.pos.y);
        let r = p.radius * layout.cell * (0.35 + 0.65 * t);
        draw_circle(c.x, c.y, r * 1.75, with_alpha(p.color, t * 0.25));
        draw_circle(c.x, c.y, r, with_alpha(p.color, t));
    }

    // 10. Вспышка поля
    if game.fx.flash_alpha > 0.005 {
        draw_rectangle(
            layout.origin_x,
            layout.origin_y,
            layout.board_w,
            layout.board_h,
            with_alpha(game.fx.flash_color, game.fx.flash_alpha),
        );
    }

    // 11. Внешняя маска поля под фон темы
    let sw = screen_width();
    let sh = screen_height();
    let m = 48.0;
    draw_rectangle(-m, -m, sw + m * 2.0, layout.origin_y + m, bg);
    draw_rectangle(
        -m,
        layout.origin_y + layout.board_h,
        sw + m * 2.0,
        sh - (layout.origin_y + layout.board_h) + m,
        bg,
    );
    draw_rectangle(-m, layout.origin_y, layout.origin_x + m, layout.board_h, bg);
    draw_rectangle(
        layout.origin_x + layout.board_w,
        layout.origin_y,
        sw - (layout.origin_x + layout.board_w) + m,
        layout.board_h,
        bg,
    );

    // 12. Светящаяся рамка
    draw_board_frame(game, &layout, pal, time);

    // 13. Всплывающий текст (векторный шрифт для яркого Bloom)
    for pop in &game.fx.popups {
        let t = (pop.life / pop.max_life).clamp(0.0, 1.0);
        let c = layout.grid_center(pop.pos.x, pop.pos.y);
        draw_vector_text_centered(
            &pop.text,
            c.x,
            c.y,
            (pop.size * 0.72).clamp(11.0, 20.0),
            with_alpha(pop.color, t),
            true,
        );
    }

    // 14. HUD, футер и оверлеи
    draw_hud(game, &layout, pal, audio);
    draw_footer(game, &layout, pal, audio);
    draw_state_overlay(game, &layout, pal, audio);
}

/// Отладочный F2-оверлей рисуется поверх PostFx, чтобы миниатюры Bloom и SDF были чёткими.
pub fn draw_debug_overlay(game: &Game, lighting: &Lighting2D, postfx: &PostFx) {
    if !game.debug.enabled {
        return;
    }
    let pal = &game.theme.active;
    let sw = screen_width();
    let panel_w = (sw * 0.36).clamp(242.0, 305.0).min((sw - 20.0).max(200.0));
    let panel_x = (sw - panel_w - 10.0).max(10.0);
    let panel_y = 10.0;
    let panel_h = 338.0;

    draw_rectangle(
        panel_x,
        panel_y,
        panel_w,
        panel_h,
        Color::from_rgba(8, 12, 20, 224),
    );
    draw_rectangle_lines(
        panel_x,
        panel_y,
        panel_w,
        panel_h,
        1.5,
        with_alpha(pal.frame_portal_b, 0.85),
    );

    let x = panel_x + 10.0;
    let mut y = panel_y + 20.0;
    draw_text("DEBUG TELEMETRY [F2]", x, y, 16.0, pal.combo_accent);
    y += 18.0;

    let layer_name = match game.debug.board_layer {
        1 => "HAMILTON CYCLE",
        2 => "FLOOD HEATMAP",
        _ => "NONE",
    };
    let lines = [
        format!("FPS: {}   TICK: {}", get_fps(), game.sim_tick),
        format!("AI STRAT: {}", game.ai_strategy.short_label()),
        format!(
            "AI CALC: {} us   PATH: {}",
            game.ai.telemetry.last_calc_us, game.ai.telemetry.path_len
        ),
        format!(
            "AVG STEPS/APPLE: {:.1}",
            game.ai.telemetry.avg_steps_per_apple()
        ),
        format!("CYCLE MUTATIONS: {}", game.ai.telemetry.cycle_mutations),
        format!("[F3] LAYER: {layer_name}"),
    ];
    for line in &lines {
        draw_text(line, x, y, 14.0, pal.hud_main);
        y += 16.0;
    }

    // Миниатюра 2D SDF-карты
    y += 6.0;
    draw_text("2D SDF MAP (80x80)", x, y, 12.5, pal.hud_muted);
    y += 6.0;
    let sdf_sz = 76.0;
    draw_texture_ex(
        lighting.sdf_texture(),
        x,
        y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(sdf_sz, sdf_sz)),
            ..Default::default()
        },
    );
    draw_rectangle_lines(x, y, sdf_sz, sdf_sz, 1.0, pal.hud_muted);

    // Миниатюры пирамиды Dual Kawase Bloom
    let mip_x = x + sdf_sz + 10.0;
    draw_text("BLOOM MIPS", mip_x, y + 10.0, 12.5, pal.hud_muted);
    if postfx.is_bloom_active() {
        let mips = postfx.debug_mip_textures();
        let thumb_w = ((panel_w - sdf_sz - 34.0) * 0.5).max(38.0);
        let thumb_h = 34.0;
        for (i, (tex, mw, mh)) in mips.iter().take(4).enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let tx = mip_x + col * (thumb_w + 4.0);
            let ty = y + 16.0 + row * (thumb_h + 14.0);
            draw_texture_ex(
                tex,
                tx,
                ty,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(thumb_w, thumb_h)),
                    ..Default::default()
                },
            );
            draw_rectangle_lines(
                tx,
                ty,
                thumb_w,
                thumb_h,
                1.0,
                with_alpha(pal.hud_muted, 0.7),
            );
            draw_text(
                &format!("M{i} {mw}x{mh}"),
                tx + 1.0,
                ty + thumb_h + 10.0,
                10.5,
                pal.hud_muted,
            );
        }
    } else {
        draw_text("POSTFX OFF", mip_x, y + 36.0, 13.0, pal.apple);
    }

    // Строка сида и статуса геймпада
    let foot_y = panel_y + panel_h - 12.0;
    draw_text(
        &format!(
            "SEED:{:08X}  PAD:{}",
            (game.rng.seed() & 0xFFFF_FFFF) as u32,
            if game.gamepad_connected { "YES" } else { "NO" }
        ),
        x,
        foot_y,
        12.0,
        pal.hud_muted,
    );
}

fn draw_board_debug_layer(game: &Game, layout: &BoardLayout, pal: &ThemePalette) {
    match game.debug.board_layer {
        1 => {
            // Визуализация текущего (мутирующего) гамильтонова цикла
            let order = &game.ai.cycle_order;
            for (i, &a) in order.iter().enumerate() {
                let b = order[(i + 1) % TOTAL_CELLS];
                if is_cardinal_adjacent(a, b) {
                    let p1 = layout.grid_center(a.x as f32, a.y as f32);
                    let p2 = layout.grid_center(b.x as f32, b.y as f32);
                    let frac = i as f32 / TOTAL_CELLS as f32;
                    let col = lerp_color(pal.frame_portal_a, pal.ai_head, frac);
                    draw_line(p1.x, p1.y, p2.x, p2.y, 1.4, with_alpha(col, 0.34));
                }
            }
        }
        2 => {
            // Тепловая карта flood-fill от головы игрока
            let max_d = game
                .ai
                .last_heatmap
                .iter()
                .copied()
                .max()
                .unwrap_or(1)
                .max(1) as f32;
            for (idx, &d) in game.ai.last_heatmap.iter().enumerate() {
                if d == 0 {
                    continue;
                }
                let p = Point::from_index(idx);
                let t = (d as f32 / max_d).clamp(0.0, 1.0);
                let col = lerp_color(pal.player_head, pal.apple, t);
                draw_rectangle(
                    layout.origin_x + p.x as f32 * layout.cell + 2.0,
                    layout.origin_y + p.y as f32 * layout.cell + 2.0,
                    layout.cell - 4.0,
                    layout.cell - 4.0,
                    with_alpha(col, 0.22),
                );
            }
        }
        _ => {}
    }
}

fn draw_ghost_snake(game: &Game, layout: &BoardLayout, col: Color) {
    let r = layout.cell * 0.26;
    let body = &game.ghost.body;
    for i in 0..body.len().saturating_sub(1) {
        let a = body[i];
        let b = body[i + 1];
        if is_cardinal_adjacent(a, b) {
            let p1 = layout.grid_center(a.x as f32, a.y as f32);
            let p2 = layout.grid_center(b.x as f32, b.y as f32);
            draw_line(p1.x, p1.y, p2.x, p2.y, r * 1.4, with_alpha(col, 0.16));
        }
    }
    if let Some(&head) = body.front() {
        let c = layout.grid_center(head.x as f32, head.y as f32);
        draw_circle_lines(c.x, c.y, r * 1.35, 1.6, with_alpha(col, 0.42));
        draw_text(
            "GHOST",
            c.x - 16.0,
            c.y - r * 1.6,
            11.0,
            with_alpha(col, 0.42),
        );
    }
}

fn draw_laser_barrier(layout: &BoardLayout, barrier: &LaserBarrier, color: Color, time: f32) {
    // Рисуем эмиттеры на концах луча
    for ep in [barrier.emitter_a, barrier.emitter_b] {
        if !ep.in_bounds() {
            continue;
        }
        let c = layout.grid_center(ep.x as f32, ep.y as f32);
        let r = layout.cell * 0.22;
        draw_circle(c.x, c.y, r, Color::from_rgba(30, 38, 52, 235));
        draw_circle_lines(c.x, c.y, r, 1.8, with_alpha(color, 0.85));
    }

    let (Some(&first), Some(&last)) = (barrier.cells.first(), barrier.cells.last()) else {
        return;
    };
    let p1 = layout.grid_center(first.x as f32, first.y as f32);
    let p2 = layout.grid_center(last.x as f32, last.y as f32);

    match barrier.state {
        LaserState::Off => {
            draw_line(p1.x, p1.y, p2.x, p2.y, 1.0, with_alpha(color, 0.14));
        }
        LaserState::Warning { progress } => {
            let blink = (time * (10.0 + progress * 18.0)).sin() * 0.5 + 0.5;
            let alpha = 0.25 + 0.55 * progress * (0.4 + 0.6 * blink);
            for &cell in &barrier.cells {
                let rx = layout.origin_x + cell.x as f32 * layout.cell + 3.0;
                let ry = layout.origin_y + cell.y as f32 * layout.cell + 3.0;
                draw_rectangle_lines(
                    rx,
                    ry,
                    layout.cell - 6.0,
                    layout.cell - 6.0,
                    1.5,
                    with_alpha(color, alpha * 0.75),
                );
            }
            draw_line(
                p1.x,
                p1.y,
                p2.x,
                p2.y,
                1.8 + progress * 2.0,
                with_alpha(color, alpha),
            );
        }
        LaserState::Active => {
            let pulse = 0.88 + 0.12 * (time * 28.0).sin();
            draw_line(
                p1.x,
                p1.y,
                p2.x,
                p2.y,
                layout.cell * 0.52 * pulse,
                with_alpha(color, 0.28),
            );
            draw_line(
                p1.x,
                p1.y,
                p2.x,
                p2.y,
                layout.cell * 0.26 * pulse,
                with_alpha(color, 0.92),
            );
            draw_line(
                p1.x,
                p1.y,
                p2.x,
                p2.y,
                layout.cell * 0.10,
                with_alpha(WHITE, 0.96),
            );
        }
    }
}

fn collect_lights(
    game: &Game,
    pal: &ThemePalette,
    p_alpha: f32,
    r_alpha: f32,
    time: f32,
) -> [Light2D; MAX_LIGHTS] {
    let mut lights = [Light2D::default(); MAX_LIGHTS];

    let p_col = if game.player.phase_timer > 0.0 {
        PowerUpKind::Phase.color()
    } else if game.ai_enabled {
        pal.ai_head
    } else if game.player.boosting {
        pal.boost_head
    } else {
        lerp_color(
            pal.player_head,
            pal.combo_accent,
            game.theme.combo_heat * 0.45,
        )
    };
    lights[0] = Light2D {
        pos: interpolated_head_grid(game, &game.player, p_alpha),
        radius: if game.player.boosting { 8.5 } else { 7.0 },
        intensity: if game.player.boosting { 1.25 } else { 0.95 },
        color: p_col,
    };

    if let Some(food) = game.food {
        let pulse = 0.85 + 0.15 * (time * 5.2).sin();
        lights[1] = Light2D {
            pos: vec2(food.x as f32 + 0.5, food.y as f32 + 0.5),
            radius: 6.2,
            intensity: 1.05 * pulse,
            color: pal.apple,
        };
    }

    if let Some(rival) = &game.rival {
        lights[2] = Light2D {
            pos: interpolated_head_grid(game, rival, r_alpha),
            radius: 6.8,
            intensity: 0.92,
            color: if rival.is_human_p2 {
                pal.p2_head
            } else {
                pal.rival_head
            },
        };
    } else if let Some(pair) = game.map.portals.first() {
        lights[2] = Light2D {
            pos: vec2(pair.a.x as f32 + 0.5, pair.a.y as f32 + 0.5),
            radius: 5.5,
            intensity: 0.82,
            color: pair.color,
        };
    }

    if let Some(bonus) = &game.bonus_food {
        let pulse = 0.82 + 0.18 * (time * 8.0).sin();
        lights[3] = Light2D {
            pos: vec2(bonus.pos.x as f32 + 0.5, bonus.pos.y as f32 + 0.5),
            radius: 7.4,
            intensity: 1.25 * pulse,
            color: pal.bonus,
        };
    }

    if let Some(pu) = &game.powerup {
        let pulse = 0.84 + 0.16 * (time * 6.5).sin();
        lights[4] = Light2D {
            pos: vec2(pu.pos.x as f32 + 0.5, pu.pos.y as f32 + 0.5),
            radius: 6.4,
            intensity: 1.05 * pulse,
            color: pu.kind.color(),
        };
    }

    if let Some(sw) = game.fx.shockwaves.last() {
        let t = (sw.life / sw.max_life).clamp(0.0, 1.0);
        lights[5] = Light2D {
            pos: vec2(sw.pos.x + 0.5, sw.pos.y + 0.5),
            radius: 8.5,
            intensity: 1.35 * t,
            color: sw.color,
        };
    } else if let Some(active_laser) = game
        .map
        .lasers
        .iter()
        .find(|b| matches!(b.state, LaserState::Active))
    {
        if let Some(&mid) = active_laser.cells.get(active_laser.cells.len() / 2) {
            lights[5] = Light2D {
                pos: vec2(mid.x as f32 + 0.5, mid.y as f32 + 0.5),
                radius: 6.5,
                intensity: 1.05,
                color: pal.laser,
            };
        }
    } else if let Some(pair) = game.map.portals.last() {
        lights[5] = Light2D {
            pos: vec2(pair.b.x as f32 + 0.5, pair.b.y as f32 + 0.5),
            radius: 5.5,
            intensity: 0.82,
            color: pair.color,
        };
    }

    lights
}

fn interpolated_head_grid(game: &Game, snake: &SnakeEntity, alpha: f32) -> Vec2 {
    if snake.body.len() < 2 {
        let h = snake.head();
        return vec2(h.x as f32 + 0.5, h.y as f32 + 0.5);
    }
    let head = snake.body[0];
    let neck = snake.body[1];

    if is_cardinal_adjacent(neck, head) {
        vec2(
            neck.x as f32 + (head.x - neck.x) as f32 * alpha + 0.5,
            neck.y as f32 + (head.y - neck.y) as f32 * alpha + 0.5,
        )
    } else if let Some((entry, exit, _)) = game.map.portal_entry_for_jump(neck, head) {
        if alpha < 0.5 {
            vec2(neck.x as f32, neck.y as f32)
                .lerp(vec2(entry.x as f32, entry.y as f32), alpha * 2.0)
                + vec2(0.5, 0.5)
        } else {
            vec2(exit.x as f32 + 0.5, exit.y as f32 + 0.5)
        }
    } else {
        vec2(head.x as f32 + 0.5, head.y as f32 + 0.5)
    }
}

fn draw_obstacles(game: &Game, layout: &BoardLayout, pal: &ThemePalette) {
    let pad = (layout.cell * 0.08).max(1.5);

    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let p = Point::new(x, y);
            if !game.map.is_obstacle(p) {
                continue;
            }
            let rx = layout.origin_x + x as f32 * layout.cell + pad;
            let ry = layout.origin_y + y as f32 * layout.cell + pad;
            let sz = layout.cell - pad * 2.0;

            draw_rectangle(rx, ry, sz, sz, pal.obstacle_fill);
            draw_rectangle_lines(rx, ry, sz, sz, 2.0, pal.obstacle_edge);
            draw_line(
                rx + 4.0,
                ry + 4.0,
                rx + sz - 4.0,
                ry + sz - 4.0,
                1.2,
                pal.obstacle_inner,
            );
            draw_line(
                rx + sz - 4.0,
                ry + 4.0,
                rx + 4.0,
                ry + sz - 4.0,
                1.2,
                pal.obstacle_inner,
            );
        }
    }
}

fn draw_portal(layout: &BoardLayout, pair: &PortalPair, time: f32) {
    for p in [pair.a, pair.b] {
        let c = layout.grid_center(p.x as f32, p.y as f32);
        let r = layout.cell * 0.42;
        let pulse = 0.92 + 0.08 * (time * 5.0).sin();

        draw_circle(c.x, c.y, r * 1.45 * pulse, with_alpha(pair.color, 0.16));
        draw_circle(c.x, c.y, r * 0.72, Color::from_rgba(10, 14, 24, 240));
        draw_circle_lines(c.x, c.y, r * pulse, 2.5, with_alpha(pair.color, 0.92));

        for k in 0..2 {
            let base_a = time * 3.2 + k as f32 * (TAU / 2.0);
            draw_arc_segment(
                c.x,
                c.y,
                r * 0.65,
                base_a,
                base_a + 1.5,
                2.0,
                with_alpha(WHITE, 0.85),
            );
            let orb = c + vec2(base_a.cos(), base_a.sin()) * (r * 0.95);
            draw_circle(orb.x, orb.y, (layout.cell * 0.07).max(1.8), WHITE);
        }
    }
}

fn draw_powerup(layout: &BoardLayout, pu: &PowerUpItem, time: f32) {
    let c = layout.grid_center(pu.pos.x as f32, pu.pos.y as f32);
    let col = pu.kind.color();
    let frac = (pu.ttl / pu.max_ttl).clamp(0.0, 1.0);
    let pulse = 1.0 + 0.09 * (time * 6.5).sin();
    let r = layout.cell * 0.34 * pulse;

    draw_circle(c.x, c.y, r * 1.9, with_alpha(col, 0.18));
    draw_circle(c.x, c.y, r * 1.2, with_alpha(col, 0.25));
    draw_circle(c.x, c.y, r * 0.95, Color::from_rgba(15, 22, 36, 235));
    draw_circle_lines(c.x, c.y, r * 0.95, 2.0, col);

    match pu.kind {
        PowerUpKind::SlowMo => {
            let s = r * 0.56;
            draw_triangle(c, c + vec2(-s, -s), c + vec2(s, -s), col);
            draw_triangle(c, c + vec2(-s, s), c + vec2(s, s), with_alpha(WHITE, 0.9));
            draw_line(c.x - s, c.y - s, c.x + s, c.y - s, 2.0, WHITE);
            draw_line(c.x - s, c.y + s, c.x + s, c.y + s, 2.0, WHITE);
        }
        PowerUpKind::Phase => {
            let s = r * 0.65;
            let pts = [
                c + vec2(0.0, -s),
                c + vec2(s, 0.0),
                c + vec2(0.0, s),
                c + vec2(-s, 0.0),
            ];
            for i in 0..4 {
                draw_line(
                    pts[i].x,
                    pts[i].y,
                    pts[(i + 1) % 4].x,
                    pts[(i + 1) % 4].y,
                    2.2,
                    col,
                );
            }
            draw_circle(c.x, c.y, r * 0.24, WHITE);
        }
        PowerUpKind::Scissors => {
            let s = r * 0.55;
            draw_line(c.x - s, c.y - s, c.x + s, c.y + s, 2.5, WHITE);
            draw_line(c.x + s, c.y - s, c.x - s, c.y + s, 2.5, col);
            draw_circle_lines(c.x - s * 0.7, c.y + s * 0.7, r * 0.22, 1.8, col);
            draw_circle_lines(c.x + s * 0.7, c.y + s * 0.7, r * 0.22, 1.8, col);
        }
        PowerUpKind::Magnet => {
            let s = r * 0.48;
            draw_arc_segment(c.x, c.y + s * 0.1, s, 0.0, std::f32::consts::PI, 3.0, col);
            draw_line(c.x - s, c.y + s * 0.1, c.x - s, c.y - s * 0.85, 3.0, col);
            draw_line(c.x + s, c.y + s * 0.1, c.x + s, c.y - s * 0.85, 3.0, col);
            draw_line(c.x - s, c.y - s * 0.55, c.x - s, c.y - s * 0.95, 3.2, WHITE);
            draw_line(c.x + s, c.y - s * 0.55, c.x + s, c.y - s * 0.95, 3.2, WHITE);
        }
    }

    draw_ring_arc(
        c.x,
        c.y,
        layout.cell * 0.48,
        2.0,
        frac,
        if frac < 0.25 {
            Color::from_rgba(248, 113, 113, 230)
        } else {
            with_alpha(col, 0.88)
        },
    );
}

fn draw_magnet_links(game: &Game, snake: &SnakeEntity, layout: &BoardLayout, time: f32) {
    if snake.magnet_timer <= 0.0 {
        return;
    }
    let head = snake.head();
    let hc = layout.grid_center(head.x as f32, head.y as f32);
    let col = PowerUpKind::Magnet.color();

    let pulse_r = layout.cell * (1.2 + 0.45 * (time * 3.5).fract());
    draw_circle_lines(
        hc.x,
        hc.y,
        pulse_r,
        1.6,
        with_alpha(col, (1.0 - (time * 3.5).fract()) * 0.55),
    );

    for item in [game.food, game.bonus_food.as_ref().map(|b| b.pos)]
        .into_iter()
        .flatten()
    {
        if manhattan_dist(head, item, game.wall_mode) <= MAGNET_RANGE {
            let ic = layout.grid_center(item.x as f32, item.y as f32);
            if (ic - hc).length() < layout.cell * (MAGNET_RANGE as f32 + 1.5) {
                let mid =
                    (hc + ic) * 0.5 + vec2((time * 18.0).sin() * 6.0, (time * 18.0).cos() * 6.0);
                draw_line(hc.x, hc.y, mid.x, mid.y, 1.8, with_alpha(col, 0.65));
                draw_line(mid.x, mid.y, ic.x, ic.y, 1.8, with_alpha(WHITE, 0.55));
            }
        }
    }
}

fn draw_ai_path(snake: &SnakeEntity, layout: &BoardLayout, base_col: Color, time: f32) {
    let head = snake.head();
    let count = snake.ai_path.len() as f32;
    let mut prev = head;

    for (i, &p) in snake.ai_path.iter().enumerate() {
        let fade = (1.0 - i as f32 / (count + 4.0)).clamp(0.14, 0.80);
        let pulse = 0.78 + 0.22 * (time * 8.0 - i as f32 * 0.45).sin();
        let c2 = layout.grid_center(p.x as f32, p.y as f32);

        if is_cardinal_adjacent(prev, p) {
            let c1 = layout.grid_center(prev.x as f32, prev.y as f32);
            draw_line(
                c1.x,
                c1.y,
                c2.x,
                c2.y,
                2.0,
                with_alpha(base_col, fade * 0.32 * pulse),
            );
        }
        draw_circle(
            c2.x,
            c2.y,
            (layout.cell * 0.10).max(2.0),
            with_alpha(base_col, fade * 0.50 * pulse),
        );
        prev = p;
    }
}

fn draw_board_frame(game: &Game, layout: &BoardLayout, pal: &ThemePalette, time: f32) {
    let pulse = 0.5 + 0.5 * (time * 2.6).sin();
    let (mut base, mut glow) = if game.slowmo_timer > 0.0 {
        (
            PowerUpKind::SlowMo.color(),
            with_alpha(PowerUpKind::SlowMo.color(), 0.20),
        )
    } else if game.game_mode == GameMode::Local2P {
        (
            lerp_color(pal.player_head, pal.p2_head, pulse),
            with_alpha(pal.p2_head, 0.16),
        )
    } else if game.game_mode == GameMode::VsAi {
        (
            lerp_color(pal.player_head, pal.rival_head, pulse),
            with_alpha(pal.rival_head, 0.15),
        )
    } else if game.game_mode == GameMode::Roguelite {
        (
            lerp_color(pal.combo_accent, pal.ai_head, pulse),
            with_alpha(pal.ai_head, 0.16),
        )
    } else if game.ai_enabled {
        (
            lerp_color(pal.ai_head, pal.frame_portal_b, pulse),
            with_alpha(pal.ai_head, 0.17),
        )
    } else {
        match game.wall_mode {
            WallMode::Portal => (
                lerp_color(pal.frame_portal_a, pal.frame_portal_b, pulse),
                with_alpha(pal.frame_portal_b, 0.15),
            ),
            WallMode::Solid => (pal.frame_solid, with_alpha(pal.frame_solid, 0.15)),
        }
    };

    if game.theme.combo_heat > 0.01 {
        base = lerp_color(base, pal.combo_accent, game.theme.combo_heat * 0.55);
        glow = lerp_color(
            glow,
            with_alpha(pal.combo_accent, 0.22),
            game.theme.combo_heat * 0.6,
        );
    }

    for i in 1..=3 {
        let expand = i as f32 * 3.0;
        draw_rectangle_lines(
            layout.origin_x - expand,
            layout.origin_y - expand,
            layout.board_w + expand * 2.0,
            layout.board_h + expand * 2.0,
            2.5,
            with_alpha(glow, glow.a / i as f32),
        );
    }

    draw_rectangle_lines(
        layout.origin_x - 1.5,
        layout.origin_y - 1.5,
        layout.board_w + 3.0,
        layout.board_h + 3.0,
        2.5,
        base,
    );
}

fn draw_apple(layout: &BoardLayout, pos: Point, pal: &ThemePalette, time: f32) {
    let c = layout.grid_center(pos.x as f32, pos.y as f32);
    let pulse = 1.0 + 0.08 * (time * 5.2).sin();
    let r = layout.cell * 0.36 * pulse;

    draw_circle(c.x, c.y, r * 1.9, with_alpha(pal.apple, 0.12));
    draw_circle(c.x, c.y, r * 1.35, with_alpha(pal.apple, 0.22));
    draw_circle(c.x, c.y + layout.cell * 0.02, r, pal.apple);
    draw_circle(
        c.x - r * 0.25,
        c.y - r * 0.25,
        r * 0.30,
        lerp_color(pal.apple, WHITE, 0.72),
    );

    let leaf_base = vec2(c.x + r * 0.05, c.y - r * 0.85);
    let leaf_tip = vec2(c.x + r * 0.65, c.y - r * 1.25);
    let leaf_mid = vec2(c.x + r * 0.45, c.y - r * 0.72);
    draw_triangle(leaf_base, leaf_tip, leaf_mid, pal.apple_leaf);
}

fn draw_bonus_food(layout: &BoardLayout, bonus: &BonusFood, pal: &ThemePalette, time: f32) {
    let c = layout.grid_center(bonus.pos.x as f32, bonus.pos.y as f32);
    let frac = (bonus.ttl / bonus.max_ttl).clamp(0.0, 1.0);
    let pulse = 1.0 + 0.11 * (time * 8.0).sin();
    let r = layout.cell * 0.34 * pulse;

    let gold = pal.bonus;
    draw_circle(c.x, c.y, r * 2.1, with_alpha(gold, 0.22));
    draw_circle(c.x, c.y, r * 1.4, with_alpha(gold, 0.38));

    let rot = time * 2.8;
    for k in 0..4 {
        let a1 = rot + k as f32 * (TAU / 4.0);
        let a2 = a1 + TAU / 8.0;
        let a3 = a1 - TAU / 8.0;
        draw_triangle(
            c,
            c + vec2(a1.cos(), a1.sin()) * (r * 1.25),
            c + vec2(a2.cos(), a2.sin()) * (r * 0.55),
            gold,
        );
        draw_triangle(
            c,
            c + vec2(a1.cos(), a1.sin()) * (r * 1.25),
            c + vec2(a3.cos(), a3.sin()) * (r * 0.55),
            lerp_color(gold, WHITE, 0.45),
        );
    }
    draw_circle(c.x, c.y, r * 0.55, pal.bonus_core);

    draw_ring_arc(
        c.x,
        c.y,
        layout.cell * 0.48,
        2.2,
        frac,
        if frac < 0.28 {
            Color::from_rgba(248, 113, 113, 235)
        } else {
            with_alpha(gold, 0.92)
        },
    );
}

fn draw_snake(
    game: &Game,
    snake: &SnakeEntity,
    layout: &BoardLayout,
    pal: &ThemePalette,
    alpha: f32,
    time: f32,
) {
    let len = snake.body.len();
    if len < 2 {
        return;
    }

    let mut capsules: Vec<(Vec2, Vec2, f32, f32, f32, f32)> = Vec::with_capacity(len + 4);
    let max_r = layout.cell * 0.42;
    let min_r = layout.cell * 0.21;

    let radius_at = |t: f32| -> f32 {
        if t > 0.65 {
            let k = (t - 0.65) / 0.35;
            max_r - (max_r - min_r) * k.powf(1.35)
        } else {
            max_r
        }
    };

    let denom = len as f32;

    if let (Some(old_tail), Some(&last)) = (snake.popped_tail, snake.body.back()) {
        let t_tip = 1.0;
        let t_joint = ((len - 1) as f32 / denom).clamp(0.0, 1.0);
        let r_tip = radius_at(t_tip);
        let r_joint = radius_at(t_joint);

        if is_cardinal_adjacent(old_tail, last) {
            let (dx, dy) = (last.x - old_tail.x, last.y - old_tail.y);
            let p1 = vec2(
                old_tail.x as f32 + dx as f32 * alpha,
                old_tail.y as f32 + dy as f32 * alpha,
            );
            let p2 = vec2(last.x as f32, last.y as f32);
            capsules.push((p1, p2, r_tip, r_joint, t_tip, t_joint));
        } else if let Some((entry, _, _)) = game.map.portal_entry_for_jump(old_tail, last) {
            let p1 = vec2(old_tail.x as f32, old_tail.y as f32)
                .lerp(vec2(entry.x as f32, entry.y as f32), alpha);
            let p2 = vec2(entry.x as f32, entry.y as f32);
            capsules.push((
                p1,
                p2,
                r_tip * (1.0 - alpha * 0.5),
                r_joint * (1.0 - alpha * 0.35),
                t_tip,
                t_joint,
            ));
        } else {
            let (dx, dy) = torus_step(old_tail, last);
            if dx.abs() + dy.abs() == 1 {
                let p1a = vec2(
                    old_tail.x as f32 + dx as f32 * alpha,
                    old_tail.y as f32 + dy as f32 * alpha,
                );
                let p2a = vec2(old_tail.x as f32 + dx as f32, old_tail.y as f32 + dy as f32);
                capsules.push((p1a, p2a, r_tip, r_joint, t_tip, t_joint));

                let p1b = vec2(
                    last.x as f32 - dx as f32 * (1.0 - alpha),
                    last.y as f32 - dy as f32 * (1.0 - alpha),
                );
                let p2b = vec2(last.x as f32, last.y as f32);
                capsules.push((p1b, p2b, r_tip, r_joint, t_tip, t_joint));
            }
        }
    }

    for i in (1..len - 1).rev() {
        let from = snake.body[i + 1];
        let to = snake.body[i];
        let t1 = ((i + 1) as f32 - alpha).clamp(0.0, denom) / denom;
        let t2 = (i as f32 - alpha).clamp(0.0, denom) / denom;
        let r1 = radius_at(t1);
        let r2 = radius_at(t2);

        if is_cardinal_adjacent(from, to) {
            capsules.push((
                vec2(from.x as f32, from.y as f32),
                vec2(to.x as f32, to.y as f32),
                r1,
                r2,
                t1,
                t2,
            ));
        } else if let Some((entry, _, _)) = game.map.portal_entry_for_jump(from, to) {
            capsules.push((
                vec2(from.x as f32, from.y as f32),
                vec2(entry.x as f32, entry.y as f32),
                r1,
                r2,
                t1,
                t2,
            ));
        } else {
            let (dx, dy) = torus_step(from, to);
            if dx.abs() + dy.abs() == 1 {
                capsules.push((
                    vec2(from.x as f32, from.y as f32),
                    vec2(from.x as f32 + dx as f32, from.y as f32 + dy as f32),
                    r1,
                    r2,
                    t1,
                    t2,
                ));
                capsules.push((
                    vec2(to.x as f32 - dx as f32, to.y as f32 - dy as f32),
                    vec2(to.x as f32, to.y as f32),
                    r1,
                    r2,
                    t1,
                    t2,
                ));
            }
        }
    }

    let neck = snake.body[1];
    let head = snake.body[0];
    let t_neck = (1.0 - alpha).clamp(0.0, 1.0) / denom;
    let r_neck = radius_at(t_neck);
    let r_head = max_r * 1.05;

    let mut head_positions: Vec<(Vec2, Vec2)> = Vec::with_capacity(2);
    let fallback_dir = {
        let (dx, dy) = snake.direction.delta();
        vec2(dx as f32, dy as f32)
    };

    if is_cardinal_adjacent(neck, head) {
        let (dx, dy) = (head.x - neck.x, head.y - neck.y);
        let p1 = vec2(neck.x as f32, neck.y as f32);
        let p2 = vec2(
            neck.x as f32 + dx as f32 * alpha,
            neck.y as f32 + dy as f32 * alpha,
        );
        capsules.push((p1, p2, r_neck, r_head, t_neck, 0.0));
        head_positions.push((p2, vec2(dx as f32, dy as f32)));
    } else if let Some((entry, exit, _)) = game.map.portal_entry_for_jump(neck, head) {
        let p_neck = vec2(neck.x as f32, neck.y as f32);
        let p_entry = vec2(entry.x as f32, entry.y as f32);
        let p_exit = vec2(exit.x as f32, exit.y as f32);

        if alpha < 0.5 {
            let t_in = alpha * 2.0;
            let p_in = p_neck.lerp(p_entry, t_in);
            capsules.push((
                p_neck,
                p_in,
                r_neck,
                r_head * (1.0 - 0.35 * t_in),
                t_neck,
                0.0,
            ));
            let enter_dir = (p_entry - p_neck).normalize_or_zero();
            head_positions.push((p_in, enter_dir));
        } else {
            let t_out = (alpha - 0.5) * 2.0;
            capsules.push((p_neck, p_entry, r_neck, r_neck * 0.72, t_neck, 0.0));
            let emerge_r = r_head * (0.45 + 0.55 * t_out);
            capsules.push((p_exit, p_exit, emerge_r, emerge_r, 0.0, 0.0));
            head_positions.push((p_exit, fallback_dir));
        }
    } else {
        let (hdx, hdy) = torus_step(neck, head);
        if hdx.abs() + hdy.abs() == 1 {
            let dvec = vec2(hdx as f32, hdy as f32);
            let p1a = vec2(neck.x as f32, neck.y as f32);
            let p2a = vec2(
                neck.x as f32 + hdx as f32 * alpha,
                neck.y as f32 + hdy as f32 * alpha,
            );
            capsules.push((p1a, p2a, r_neck, r_head, t_neck, 0.0));
            head_positions.push((p2a, dvec));

            let p1b = vec2(head.x as f32 - hdx as f32, head.y as f32 - hdy as f32);
            let p2b = vec2(
                head.x as f32 - hdx as f32 * (1.0 - alpha),
                head.y as f32 - hdy as f32 * (1.0 - alpha),
            );
            capsules.push((p1b, p2b, r_neck, r_head, t_neck, 0.0));
            head_positions.push((p2b, dvec));
        } else {
            let p = vec2(head.x as f32, head.y as f32);
            capsules.push((p, p, r_head, r_head, 0.0, 0.0));
            head_positions.push((p, fallback_dir));
        }
    }

    let (mut head_col, mut tail_col, mut glow_col) = if snake.is_human_p2 {
        if snake.boosting {
            (
                lerp_color(pal.p2_head, WHITE, 0.25),
                pal.p2_tail,
                with_alpha(pal.p2_head, 0.28),
            )
        } else {
            (pal.p2_head, pal.p2_tail, pal.p2_glow)
        }
    } else if snake.is_rival {
        (pal.rival_head, pal.rival_tail, pal.rival_glow)
    } else if game.ai_enabled {
        (pal.ai_head, pal.ai_tail, pal.ai_glow)
    } else if snake.boosting {
        (pal.boost_head, pal.boost_tail, pal.boost_glow)
    } else {
        let heat = game.theme.combo_heat;
        (
            pal.player_head,
            lerp_color(pal.player_tail, pal.combo_accent, heat * 0.65),
            lerp_color(
                pal.player_glow,
                with_alpha(pal.combo_accent, 0.18),
                heat * 0.7,
            ),
        )
    };

    let phase_alpha = if snake.phase_timer > 0.0 {
        let blink = if snake.phase_timer < 1.3 {
            if ((time * 14.0) as i32) % 2 == 0 {
                0.78
            } else {
                0.34
            }
        } else {
            0.52
        };
        head_col = lerp_color(head_col, PowerUpKind::Phase.color(), 0.45);
        tail_col = lerp_color(tail_col, PowerUpKind::Phase.color(), 0.35);
        glow_col = with_alpha(PowerUpKind::Phase.color(), 0.28);
        blink
    } else {
        1.0
    };

    for &(g1, g2, r1, r2, _, _) in &capsules {
        draw_tapered_capsule(
            layout.grid_center(g1.x, g1.y),
            layout.grid_center(g2.x, g2.y),
            r1 * 1.28,
            r2 * 1.28,
            glow_col,
        );
    }

    for &(g1, g2, r1, r2, t1, t2) in &capsules {
        let col = with_alpha(lerp_color(head_col, tail_col, (t1 + t2) * 0.5), phase_alpha);
        draw_tapered_capsule(
            layout.grid_center(g1.x, g1.y),
            layout.grid_center(g2.x, g2.y),
            r1,
            r2,
            col,
        );
    }

    let highlight_offset = vec2(-layout.cell * 0.06, -layout.cell * 0.08);
    for &(g1, g2, r1, r2, t1, t2) in &capsules {
        let a = (1.0 - (t1 + t2) * 0.4) * 0.25 * phase_alpha;
        draw_tapered_capsule(
            layout.grid_center(g1.x, g1.y) + highlight_offset,
            layout.grid_center(g2.x, g2.y) + highlight_offset,
            r1 * 0.36,
            r2 * 0.36,
            with_alpha(WHITE, a),
        );
    }

    let food_target = game
        .bonus_food
        .as_ref()
        .map(|b| vec2(b.pos.x as f32, b.pos.y as f32))
        .or_else(|| game.food.map(|f| vec2(f.x as f32, f.y as f32)));

    let is_dead = match game.outcome {
        Some(
            MatchOutcome::SoloCrash | MatchOutcome::AiWinPlayerCrash | MatchOutcome::P2WinP1Crash,
        ) => !snake.is_rival,
        Some(MatchOutcome::PlayerWinRivalCrash | MatchOutcome::P1WinP2Crash) => snake.is_rival,
        Some(MatchOutcome::DrawHeadOn) => true,
        _ => false,
    };

    for (hpos, dir_vec) in head_positions {
        let dir_vec = dir_vec.normalize_or_zero();
        let perp_vec = vec2(-dir_vec.y, dir_vec.x);
        let hc = layout.grid_center(hpos.x, hpos.y);

        let near_food = food_target.is_some_and(|ft| (ft - hpos).length() < 3.4);
        let show_tongue = matches!(game.state, GameState::Playing | GameState::Replay)
            && (near_food || (time * 3.8).sin() > 0.78);
        if show_tongue {
            let flick = 0.75 + 0.25 * (time * 26.0).sin();
            let start = hc + dir_vec * (r_head * 0.85);
            let mid = start + dir_vec * (layout.cell * 0.28 * flick);
            let fork_l = mid + (dir_vec * 0.65 + perp_vec * 0.55) * (layout.cell * 0.14);
            let fork_r = mid + (dir_vec * 0.65 - perp_vec * 0.55) * (layout.cell * 0.14);
            let tongue_col = with_alpha(pal.apple, 0.94);
            draw_line(start.x, start.y, mid.x, mid.y, 2.2, tongue_col);
            draw_line(mid.x, mid.y, fork_l.x, fork_l.y, 1.8, tongue_col);
            draw_line(mid.x, mid.y, fork_r.x, fork_r.y, 1.8, tongue_col);
        }

        let look_dir = food_target
            .map(|ft| (ft - hpos).normalize_or_zero())
            .filter(|v| v.length_squared() > 0.001)
            .unwrap_or(dir_vec);

        let eye_r = (layout.cell * 0.14).max(2.6);
        let pupil_r = eye_r * 0.54;
        let sclera = if snake.is_rival && !snake.is_human_p2 {
            Color::from_rgba(254, 240, 138, 255)
        } else {
            pal.hud_main
        };

        for sign in [-1.0f32, 1.0] {
            let eye_pos = hc + dir_vec * (r_head * 0.28) + perp_vec * (sign * r_head * 0.52);
            draw_circle(eye_pos.x, eye_pos.y, eye_r, sclera);

            if is_dead {
                let d = eye_r * 0.52;
                let xcol = Color::from_rgba(15, 23, 42, 255);
                draw_line(
                    eye_pos.x - d,
                    eye_pos.y - d,
                    eye_pos.x + d,
                    eye_pos.y + d,
                    2.0,
                    xcol,
                );
                draw_line(
                    eye_pos.x - d,
                    eye_pos.y + d,
                    eye_pos.x + d,
                    eye_pos.y - d,
                    2.0,
                    xcol,
                );
            } else {
                let pupil_pos = eye_pos + look_dir * (eye_r * 0.34);
                draw_circle(
                    pupil_pos.x,
                    pupil_pos.y,
                    pupil_r,
                    Color::from_rgba(15, 23, 42, 255),
                );
                draw_circle(
                    pupil_pos.x - pupil_r * 0.28,
                    pupil_pos.y - pupil_r * 0.28,
                    pupil_r * 0.28,
                    WHITE,
                );
            }
        }
    }
}

fn draw_hud(game: &Game, layout: &BoardLayout, pal: &ThemePalette, audio: &AudioBank) {
    let scale = (layout.board_w / 620.0).clamp(0.62, 1.08);
    let score_sz = (18.0 * scale).clamp(11.0, 20.0);
    let top_y = (layout.origin_y - 58.0).max(10.0);
    let cx = layout.origin_x + layout.board_w * 0.5;

    if let Some(rival) = &game.rival {
        let p_label = if game.game_mode == GameMode::Local2P {
            "P1"
        } else if game.ai_enabled {
            "AI-1"
        } else {
            "YOU"
        };
        draw_vector_text(
            &format!("{p_label} {}", game.player.score),
            layout.origin_x,
            top_y,
            score_sz,
            pal.player_head,
            true,
        );

        let r_tag = if rival.is_human_p2 { "P2" } else { "AI" };
        let r_str = format!("{r_tag} {}", rival.score);
        let rw = measure_vector_text(&r_str, score_sz);
        draw_vector_text(
            &r_str,
            layout.origin_x + layout.board_w - rw,
            top_y,
            score_sz,
            if rival.is_human_p2 {
                pal.p2_head
            } else {
                pal.rival_head
            },
            true,
        );
    } else {
        draw_vector_text(
            &format!("SCORE {}", game.player.score),
            layout.origin_x,
            top_y,
            score_sz,
            pal.hud_main,
            true,
        );

        let best = game.current_mode_best().max(game.player.score);
        let mute_tag = if audio.muted { " MUTE" } else { "" };
        let best_str = format!("BEST {best}{mute_tag}");
        let bw = measure_vector_text(&best_str, score_sz * 0.84);
        draw_vector_text(
            &best_str,
            layout.origin_x + layout.board_w - bw,
            top_y + 2.0,
            score_sz * 0.84,
            pal.hud_muted,
            false,
        );
    }

    // Центр HUD: комбо, волна Roguelite или тег режима (строго выше строки бафов)
    if game.player.combo >= 2 && game.player.combo_timer > 0.0 {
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
            top_y + 8.0,
            (16.0 * scale).clamp(11.0, 18.0),
            col,
            true,
        );
        draw_rectangle(cx - bar_w * 0.5, top_y + 20.0, bar_w, bar_h, pal.tile_b);
        draw_rectangle(cx - bar_w * 0.5, top_y + 20.0, bar_w * frac, bar_h, col);
    } else {
        let center_text = if game.state == GameState::Replay {
            "REPLAY".to_owned()
        } else if game.game_mode == GameMode::Roguelite {
            format!(
                "WAVE {} | x{:.1}",
                game.roguelite.wave, game.roguelite.score_mult
            )
        } else if game.game_mode == GameMode::VsAi {
            format!("VS AI | WINS {}", game.save.vs_ai_wins)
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
        draw_centered_text_fit(
            &center_text,
            cx,
            top_y + 10.0,
            (15.5 * scale).clamp(11.0, 16.5),
            layout.board_w * 0.40,
            pal.hud_muted,
        );
    }

    // Адаптивная строка активных бафов с гарантированным зазором ниже полосы комбо
    let mut buffs: Vec<(String, Color)> = Vec::new();
    if game.slowmo_timer > 0.0 {
        buffs.push((
            format!("SLOW {:.1}s", game.slowmo_timer),
            PowerUpKind::SlowMo.color(),
        ));
    }
    if game.player.phase_timer > 0.0 {
        buffs.push((
            format!("PHASE {:.1}s", game.player.phase_timer),
            PowerUpKind::Phase.color(),
        ));
    }
    if game.player.magnet_timer > 0.0 {
        buffs.push((
            format!("MAG {:.1}s", game.player.magnet_timer),
            PowerUpKind::Magnet.color(),
        ));
    }
    if let Some(r) = &game.rival
        && r.is_human_p2
        && r.phase_timer > 0.0
    {
        buffs.push((format!("P2 PH {:.1}s", r.phase_timer), pal.p2_head));
    }

    if !buffs.is_empty() {
        let buff_y = (layout.origin_y - 12.0).max(top_y + 36.0);
        let spacing = (layout.board_w / buffs.len().max(1) as f32).min(124.0);
        let start_x = cx - ((buffs.len() as f32 - 1.0) * spacing) * 0.5;
        let bsize = (14.5 * scale).clamp(10.5, 15.5);
        for (i, (text, col)) in buffs.iter().enumerate() {
            draw_centered_text_fit(
                text,
                start_x + i as f32 * spacing,
                buff_y,
                bsize,
                spacing - 6.0,
                *col,
            );
        }
    }
}

fn draw_footer(game: &Game, layout: &BoardLayout, pal: &ThemePalette, audio: &AudioBank) {
    let cx = layout.origin_x + layout.board_w * 0.5;
    let y = (layout.origin_y + layout.board_h + 22.0).min(screen_height() - 10.0);

    let line = if layout.board_w < 460.0 {
        format!(
            "[T]{} [F]{} [N]{} [F2]DBG [K]MUS",
            game.theme.id.label(),
            game.postfx_mode.label(),
            game.ai_strategy.short_label()
        )
    } else {
        format!(
            "[T] {}  |  [L] SDF:{}  |  [F] {}  |  [N] {}  |  [K] MUS:{}  |  [F2] DBG",
            game.theme.id.label(),
            if game.lighting_enabled { "ON" } else { "OFF" },
            game.postfx_mode.label(),
            game.ai_strategy.short_label(),
            if audio.music_enabled && !audio.muted {
                "ON"
            } else {
                "OFF"
            }
        )
    };

    let fsize = (layout.board_w / 46.0).clamp(11.0, 15.0);
    draw_centered_text_fit(
        &line,
        cx,
        y,
        fsize,
        layout.board_w + 20.0,
        with_alpha(pal.hud_muted, 0.85),
    );
}

fn draw_state_overlay(game: &Game, layout: &BoardLayout, pal: &ThemePalette, audio: &AudioBank) {
    let mouse = mouse_pos_vec2();
    let cx = layout.origin_x + layout.board_w * 0.5;
    let cy = layout.origin_y + layout.board_h * 0.5;

    match game.state {
        GameState::Playing => {}
        GameState::Menu => {
            draw_rectangle(
                layout.origin_x,
                layout.origin_y,
                layout.board_w,
                layout.board_h,
                pal.overlay_bg,
            );
            let title_sz = (layout.board_w * 0.066).clamp(18.0, 42.0);
            draw_vector_text_centered(
                "NEON SNAKE",
                cx,
                layout.origin_y + layout.board_h * 0.095,
                title_sz,
                pal.player_head,
                true,
            );

            let best = game.current_mode_best();
            draw_centered_text_fit(
                &format!("MODE RECORD: {best}"),
                cx,
                layout.origin_y + layout.board_h * 0.17,
                (layout.board_w * 0.025).clamp(11.0, 16.0),
                layout.board_w * 0.8,
                pal.bonus,
            );

            for (rect, action) in menu_buttons(game, layout) {
                let hovered = rect.contains(mouse);
                let (label, accent) = match action {
                    MenuAction::Mode => (
                        format!("[V] MODE: {}", game.game_mode.label()),
                        match game.game_mode {
                            GameMode::VsAi => pal.rival_head,
                            GameMode::Local2P => pal.p2_head,
                            GameMode::Roguelite => pal.combo_accent,
                            GameMode::Solo => pal.player_head,
                        },
                    ),
                    MenuAction::Map => (
                        format!("[G] MAP: {}", game.map_mode.label()),
                        pal.frame_portal_b,
                    ),
                    MenuAction::Lasers => (
                        format!(
                            "[X] LASERS: {}",
                            if game.lasers_enabled { "ON" } else { "OFF" }
                        ),
                        if game.lasers_enabled {
                            pal.laser
                        } else {
                            pal.hud_muted
                        },
                    ),
                    MenuAction::Theme => (
                        format!("[T] THEME: {}", game.theme.id.label()),
                        pal.combo_accent,
                    ),
                    MenuAction::Speed => (
                        format!("[1/2/3] SPEED: {}", game.speed_preset.label()),
                        pal.hud_main,
                    ),
                    MenuAction::Walls => (
                        format!("[TAB] WALLS: {}", game.wall_mode.label()),
                        if game.wall_mode == WallMode::Portal {
                            pal.frame_portal_a
                        } else {
                            pal.frame_solid
                        },
                    ),
                    MenuAction::Autopilot => (
                        if game.game_mode == GameMode::Local2P {
                            "[B] AUTOPILOT: N/A IN 2P".to_owned()
                        } else {
                            format!(
                                "[B] AUTOPILOT: {}",
                                if game.ai_enabled { "ON" } else { "OFF" }
                            )
                        },
                        if game.ai_enabled {
                            pal.ai_head
                        } else {
                            pal.hud_muted
                        },
                    ),
                    MenuAction::AiStrategy => (
                        format!("[N] AI ALGO: {}", game.ai_strategy.label()),
                        pal.ai_head,
                    ),
                    MenuAction::Lighting => (
                        format!(
                            "[L] SDF: {}",
                            if game.lighting_enabled { "ON" } else { "OFF" }
                        ),
                        pal.hud_main,
                    ),
                    MenuAction::PostFx => {
                        (format!("[F] {}", game.postfx_mode.label()), pal.hud_main)
                    }
                    MenuAction::Music => (
                        format!(
                            "[K] MUS: {}",
                            if audio.music_enabled && !audio.muted {
                                "ON"
                            } else {
                                "OFF"
                            }
                        ),
                        pal.hud_main,
                    ),
                    MenuAction::WatchReplay => ("[W] REPLAY".to_owned(), pal.frame_portal_b),
                    MenuAction::Play => ("PLAY [SPACE]".to_owned(), pal.bonus),
                };

                let is_primary = matches!(action, MenuAction::Play);
                draw_ui_button(rect, &label, accent, pal, hovered, is_primary);
            }
        }
        GameState::PerkSelect => {
            draw_rectangle(
                layout.origin_x,
                layout.origin_y,
                layout.board_w,
                layout.board_h,
                pal.overlay_bg,
            );
            draw_vector_text_centered(
                &format!("WAVE {} - PICK PERK", game.roguelite.wave),
                cx,
                layout.origin_y + layout.board_h * 0.14,
                (layout.board_w * 0.042).clamp(14.0, 26.0),
                pal.combo_accent,
                true,
            );
            draw_centered_text_fit(
                "CLICK OR PRESS [1 / 2 / 3]",
                cx,
                layout.origin_y + layout.board_h * 0.22,
                15.0,
                layout.board_w * 0.85,
                pal.hud_muted,
            );

            let cards = perk_card_rects(layout);
            for (i, &rect) in cards.iter().enumerate() {
                let perk = game.roguelite.offered_perks[i];
                let selected = i == game.roguelite.selected_offer || rect.contains(mouse);
                let col = perk.color();
                let bg = if selected {
                    with_alpha(col, 0.22)
                } else {
                    Color::from_rgba(16, 22, 34, 232)
                };
                draw_rectangle(rect.x, rect.y, rect.w, rect.h, bg);
                draw_rectangle_lines(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    if selected { 3.0 } else { 1.5 },
                    if selected { col } else { with_alpha(col, 0.55) },
                );

                let rcx = rect.x + rect.w * 0.5;
                let max_text_w = (rect.w - 12.0).max(40.0);
                draw_vector_text_centered(
                    &format!("[{}]", i + 1),
                    rcx,
                    rect.y + 22.0,
                    (rect.h * 0.08).clamp(11.0, 16.0),
                    col,
                    selected,
                );
                let title_base = (rect.w * 0.095).clamp(10.0, 15.0);
                let title_w = measure_vector_text(perk.title(), title_base);
                let title_sz = if title_w > max_text_w && title_w > 0.0 {
                    (title_base * (max_text_w / title_w)).max(8.0)
                } else {
                    title_base
                };
                draw_vector_text_centered(
                    perk.title(),
                    rcx,
                    rect.y + rect.h * 0.34,
                    title_sz,
                    WHITE,
                    selected,
                );
                draw_centered_text_fit(
                    perk.reward_text(),
                    rcx,
                    rect.y + rect.h * 0.58,
                    (rect.w * 0.09).clamp(10.0, 14.0),
                    max_text_w,
                    pal.player_head,
                );
                draw_centered_text_fit(
                    perk.risk_text(),
                    rcx,
                    rect.y + rect.h * 0.76,
                    (rect.w * 0.086).clamp(10.0, 13.5),
                    max_text_w,
                    pal.apple,
                );
            }
        }
        GameState::Paused => {
            draw_rectangle(
                layout.origin_x,
                layout.origin_y,
                layout.board_w,
                layout.board_h,
                pal.overlay_bg,
            );
            draw_vector_text_centered(
                "PAUSED",
                cx,
                cy - (layout.board_h * 0.11).clamp(36.0, 62.0),
                (layout.board_w * 0.068).clamp(22.0, 42.0),
                pal.bonus,
                true,
            );
            for (rect, action) in pause_buttons(layout) {
                let (label, col) = match action {
                    PauseAction::Resume => ("RESUME [SPACE]", pal.player_head),
                    PauseAction::Restart => ("RESTART [R]", pal.frame_portal_b),
                    PauseAction::Menu => ("MENU [TAB]", pal.hud_muted),
                };
                draw_ui_button(rect, label, col, pal, rect.contains(mouse), false);
            }
        }
        GameState::Replay => {
            if let Some(rp) = &game.replay_player {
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

                // Полоса перемотки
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
                        ReplayAction::Exit => "EXIT",
                    };
                    draw_ui_button(
                        rect,
                        label,
                        pal.frame_portal_b,
                        pal,
                        rect.contains(mouse),
                        false,
                    );
                }
            }
        }
        GameState::GameOver | GameState::Won => {
            draw_gameover_summary(game, layout, pal, mouse);
        }
    }
}

fn draw_gameover_summary(game: &Game, layout: &BoardLayout, pal: &ThemePalette, mouse: Vec2) {
    draw_rectangle(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        pal.overlay_bg,
    );

    let cx = layout.origin_x + layout.board_w * 0.5;
    let (title, title_col) = match game.outcome {
        Some(MatchOutcome::SoloWin) => ("PERFECT VICTORY!", pal.player_head),
        Some(MatchOutcome::PlayerWinRivalCrash) => ("YOU WIN!", pal.player_head),
        Some(MatchOutcome::P1WinP2Crash | MatchOutcome::ScoreWinP1) => {
            ("P1 WINS!", pal.player_head)
        }
        Some(MatchOutcome::P2WinP1Crash | MatchOutcome::ScoreWinP2) => ("P2 WINS!", pal.p2_head),
        Some(MatchOutcome::ScoreWinPlayer) => ("WIN BY SCORE!", pal.player_head),
        Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi) => {
            ("AI WINS!", pal.rival_head)
        }
        Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw) => ("DRAW!", pal.bonus),
        _ => ("GAME OVER", pal.apple),
    };

    let title_sz = (layout.board_w * 0.056).clamp(16.0, 36.0);
    draw_vector_text_centered(
        title,
        cx,
        layout.origin_y + layout.board_h * 0.10,
        title_sz,
        title_col,
        true,
    );

    let rec = game.save.record_for(&game.current_mode_key());
    let stat_x = layout.origin_x + layout.board_w * 0.07;
    let col2_x = layout.origin_x + layout.board_w * 0.53;
    let col_max_w = layout.board_w * 0.43;
    let mut y = layout.origin_y + layout.board_h * 0.21;
    let fsz = (layout.board_w * 0.027).clamp(11.5, 17.0);
    let line_h = fsz + 7.0;

    let left_stats = [
        format!("SCORE: {} (BEST {})", game.player.score, rec.best_score),
        format!(
            "MAX COMBO: x{} (BEST x{})",
            game.stats.max_combo.max(1),
            rec.max_combo.max(1)
        ),
        format!("PEAK FILL: {:.1}%", game.stats.peak_fill_pct),
        format!("AVG / APPLE: {:.2}s", game.stats.avg_sec_per_apple()),
    ];
    let right_stats = [
        format!("TIME: {:.1}s", game.stats.elapsed),
        format!(
            "BUFFS: {}  BONUSES: {}",
            game.stats.powerups_collected, game.stats.bonuses_collected
        ),
        format!("RUNS: {}  WINS: {}", rec.runs_played, rec.wins),
        if let Some(rival) = &game.rival {
            format!(
                "{} SCORE: {}",
                if rival.is_human_p2 { "P2" } else { "AI" },
                rival.score
            )
        } else if game.game_mode == GameMode::Roguelite {
            format!(
                "WAVE: {}  PERKS: {}",
                game.roguelite.wave,
                game.roguelite.picked_perks.len()
            )
        } else {
            format!("MAX LEN: {}", game.stats.max_length)
        },
    ];

    for (left, right) in left_stats.iter().zip(right_stats.iter()) {
        draw_text_fit(left, stat_x, y, fsz, col_max_w, pal.hud_main);
        draw_text_fit(right, col2_x, y, fsz, col_max_w, pal.hud_muted);
        y += line_h;
    }

    let btns = gameover_buttons(game, layout);
    let btn_top = btns
        .first()
        .map_or(layout.origin_y + layout.board_h - 52.0, |(r, _)| r.y);

    // Мини-график динамики очков и скорости забега (строго между статистикой и кнопками)
    let chart_x = stat_x;
    let chart_y = y + 6.0;
    let chart_w = layout.board_w * 0.86;
    let chart_h = (btn_top - 12.0 - chart_y).clamp(0.0, 150.0);
    if chart_h >= 44.0 {
        draw_run_chart(game, UiRect::new(chart_x, chart_y, chart_w, chart_h), pal);
    }

    for (rect, action) in btns {
        let (label, col, primary) = match action {
            GameOverAction::Retry => ("RETRY [SPACE]", pal.player_head, true),
            GameOverAction::WatchReplay => ("REPLAY [W]", pal.frame_portal_b, false),
            GameOverAction::Menu => ("MENU [TAB]", pal.hud_muted, false),
        };
        draw_ui_button(rect, label, col, pal, rect.contains(mouse), primary);
    }
}

fn draw_run_chart(game: &Game, rect: UiRect, pal: &ThemePalette) {
    draw_rectangle(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        Color::from_rgba(12, 16, 26, 210),
    );
    draw_rectangle_lines(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        1.2,
        with_alpha(pal.hud_muted, 0.5),
    );
    draw_text_fit(
        "SCORE (GREEN) / SPEED (CYAN)",
        rect.x + 8.0,
        rect.y + 14.0,
        12.0,
        rect.w - 16.0,
        pal.hud_muted,
    );

    let samples = &game.stats.samples;
    if samples.len() < 2 {
        draw_centered_text_fit(
            "NOT ENOUGH DATA",
            rect.x + rect.w * 0.5,
            rect.y + rect.h * 0.58,
            13.0,
            rect.w - 16.0,
            pal.hud_muted,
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
        draw_line(x1, sy1, x2, sy2, 2.2, pal.player_head);

        let sp1 = rect.y + pad_t + ph * (1.0 - (samples[i].speed_cps - min_spd) / spd_span);
        let sp2 = rect.y + pad_t + ph * (1.0 - (samples[i + 1].speed_cps - min_spd) / spd_span);
        draw_line(x1, sp1, x2, sp2, 1.6, with_alpha(pal.frame_portal_b, 0.85));
    }
}

fn draw_ui_button(
    rect: UiRect,
    label: &str,
    accent: Color,
    pal: &ThemePalette,
    hovered: bool,
    primary: bool,
) {
    let fill = if hovered {
        with_alpha(accent, if primary { 0.34 } else { 0.22 })
    } else if primary {
        with_alpha(accent, 0.16)
    } else {
        Color::from_rgba(16, 22, 34, 196)
    };
    let border = if hovered || primary {
        accent
    } else {
        with_alpha(pal.hud_muted, 0.40)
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
        pal.hud_main
    };
    let max_w = (rect.w - 10.0).max(24.0);
    if primary {
        let base_sz = (rect.h * 0.44).clamp(10.0, 18.0);
        let w = measure_vector_text(label, base_sz);
        let sz = if w > max_w && w > 0.0 {
            (base_sz * (max_w / w)).max(8.0)
        } else {
            base_sz
        };
        draw_vector_text_centered(
            label,
            rect.x + rect.w * 0.5,
            rect.y + rect.h * 0.5,
            sz,
            text_col,
            hovered,
        );
    } else {
        let fsz = (rect.h * 0.62).clamp(10.5, 17.5);
        draw_centered_text_fit(
            label,
            rect.x + rect.w * 0.5,
            rect.y + rect.h * 0.5,
            fsz,
            max_w,
            text_col,
        );
    }
}

fn fit_font_size(text: &str, desired: f32, max_w: f32) -> f32 {
    let dims = measure_text(text, None, desired.max(8.0) as u16, 1.0);
    if dims.width > max_w && dims.width > 1.0 {
        (desired * (max_w / dims.width)).clamp(8.0, desired)
    } else {
        desired
    }
}

fn draw_text_fit(text: &str, x: f32, y: f32, desired_size: f32, max_w: f32, color: Color) {
    let sz = fit_font_size(text, desired_size, max_w);
    draw_text(text, x, y, sz, color);
}

fn draw_centered_text_fit(
    text: &str,
    center_x: f32,
    center_y: f32,
    desired_size: f32,
    max_w: f32,
    color: Color,
) {
    let sz = fit_font_size(text, desired_size, max_w);
    let dims = measure_text(text, None, sz as u16, 1.0);
    draw_text(
        text,
        center_x - dims.width * 0.5,
        center_y + dims.height * 0.35,
        sz,
        color,
    );
}

fn draw_tapered_capsule(p1: Vec2, p2: Vec2, r1: f32, r2: f32, color: Color) {
    draw_circle(p1.x, p1.y, r1, color);
    draw_circle(p2.x, p2.y, r2, color);

    let dir = p2 - p1;
    let len = dir.length();
    if len > 0.01 {
        let perp = vec2(-dir.y / len, dir.x / len);
        let v1 = p1 + perp * r1;
        let v2 = p1 - perp * r1;
        let v3 = p2 - perp * r2;
        let v4 = p2 + perp * r2;
        draw_triangle(v1, v2, v3, color);
        draw_triangle(v1, v3, v4, color);
    }
}

fn draw_ring_arc(cx: f32, cy: f32, radius: f32, thickness: f32, frac: f32, color: Color) {
    let frac = frac.clamp(0.0, 1.0);
    let start_angle = -TAU / 4.0;
    draw_arc_segment(
        cx,
        cy,
        radius,
        start_angle,
        start_angle + TAU * frac,
        thickness,
        color,
    );
}

fn draw_arc_segment(
    cx: f32,
    cy: f32,
    radius: f32,
    start_a: f32,
    end_a: f32,
    thickness: f32,
    color: Color,
) {
    let sweep = end_a - start_a;
    let steps = ((sweep.abs() / TAU * 36.0).ceil() as usize).max(2);
    let mut prev = vec2(cx + radius * start_a.cos(), cy + radius * start_a.sin());
    for i in 1..=steps {
        let a = start_a + sweep * (i as f32 / steps as f32);
        let curr = vec2(cx + radius * a.cos(), cy + radius * a.sin());
        draw_line(prev.x, prev.y, curr.x, curr.y, thickness, color);
        prev = curr;
    }
}
