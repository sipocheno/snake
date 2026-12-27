use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, vec2};

use crate::audio::AudioEngine;
use crate::game::{Game, SnakeEntity};
use crate::gfx::lighting::{Light2D, MAX_LIGHTS};
use crate::gfx::{DebugBlitRequest, ShapeBatch};
use crate::i18n::t;
use crate::map::{LaserBarrier, LaserState, PortalPair};
use crate::roguelite::ArenaEvent;
use crate::theme::ThemePalette;
use crate::types::{
    BoardLayout, BonusFood, BoostTile, COUNTDOWN_DURATION, Color, GRID_HEIGHT, GRID_WIDTH,
    GameMode, GameState, MAGNET_RANGE, MatchOutcome, Point, PowerUpItem, PowerUpKind, TOTAL_CELLS,
    UiRect, WHITE, WallMode, is_cardinal_adjacent, lerp_color, manhattan_dist, torus_step,
    with_alpha,
};
use crate::ui::{draw_footer, draw_hud, draw_state_overlay, draw_toast};
use crate::vector_font::{draw_vector_text, draw_vector_text_centered};

/// Собирает до 8 динамических цветных источников света (включая активные лазеры и порталы).
pub fn collect_lights(
    game: &Game,
    pal: &ThemePalette,
    p_alpha: f32,
    r_alpha: f32,
    time: f32,
    beat: f32,
) -> [Light2D; MAX_LIGHTS] {
    let mut lights = [Light2D::default(); MAX_LIGHTS];
    let beat_boost = 1.0 + beat * 0.20;

    // 0: Голова игрока
    let p_col = if game.player.phase_timer > 0.0 {
        PowerUpKind::Phase.color()
    } else if game.ai_enabled && !game.game_mode.is_ai_spectator() {
        pal.ai_head
    } else if game.player.boosting || game.player.boost_pad_timer > 0.0 {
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
        radius: if game.player.boosting || game.player.boost_pad_timer > 0.0 {
            8.8
        } else {
            7.2
        },
        intensity: (if game.player.boosting { 1.35 } else { 1.05 }) * beat_boost,
        color: p_col.hdr(1.15),
    };

    // 1: Основное яблоко
    if let Some(food) = game.food {
        let pulse = 0.86 + 0.14 * (time * 5.2).sin();
        lights[1] = Light2D {
            pos: vec2(food.x as f32 + 0.5, food.y as f32 + 0.5),
            radius: 6.4,
            intensity: 1.12 * pulse * beat_boost,
            color: pal.apple.hdr(1.15),
        };
    }

    // 2: Вторая змейка или первый портал
    if let Some(rival) = &game.rival {
        lights[2] = Light2D {
            pos: interpolated_head_grid(game, rival, r_alpha),
            radius: 7.0,
            intensity: 1.02 * beat_boost,
            color: if rival.is_human_p2 {
                pal.p2_head.hdr(1.15)
            } else {
                pal.rival_head.hdr(1.15)
            },
        };
    } else if let Some(pair) = game.map.portals.first() {
        lights[2] = Light2D {
            pos: vec2(pair.a.x as f32 + 0.5, pair.a.y as f32 + 0.5),
            radius: 5.8,
            intensity: 0.90 * beat_boost,
            color: pair.color,
        };
    }

    // 3: Золотой бонус
    if let Some(bonus) = &game.bonus_food {
        let pulse = 0.84 + 0.16 * (time * 8.0).sin();
        lights[3] = Light2D {
            pos: vec2(bonus.pos.x as f32 + 0.5, bonus.pos.y as f32 + 0.5),
            radius: 7.6,
            intensity: 1.35 * pulse,
            color: pal.bonus.hdr(1.25),
        };
    }

    // 4: Баф
    if let Some(pu) = &game.powerup {
        let pulse = 0.85 + 0.15 * (time * 6.5).sin();
        lights[4] = Light2D {
            pos: vec2(pu.pos.x as f32 + 0.5, pu.pos.y as f32 + 0.5),
            radius: 6.6,
            intensity: 1.15 * pulse,
            color: pu.kind.color().hdr(1.15),
        };
    }

    // 5: Дрон-охотник или последняя ударная волна
    if let Some(ArenaEvent::HunterDrone(drone)) = &game.arena_events.current {
        lights[5] = Light2D {
            pos: vec2(drone.pos.x as f32 + 0.5, drone.pos.y as f32 + 0.5),
            radius: 7.5,
            intensity: 1.35,
            color: pal.laser.hdr(1.25),
        };
    } else if let Some(sw) = game.fx.shockwaves.last() {
        let t = (sw.life / sw.max_life).clamp(0.0, 1.0);
        lights[5] = Light2D {
            pos: vec2(sw.pos.x + 0.5, sw.pos.y + 0.5),
            radius: 8.8,
            intensity: 1.45 * t,
            color: sw.color.hdr(1.2),
        };
    }

    // 6–7: Активные лазеры (источники света, а не тени) и второй выход портала
    let mut slot = 6usize;
    for barrier in &game.map.lasers {
        if slot >= MAX_LIGHTS {
            break;
        }
        if matches!(barrier.state, LaserState::Active)
            && let Some(&mid) = barrier.cells.get(barrier.cells.len() / 2)
        {
            lights[slot] = Light2D {
                pos: vec2(mid.x as f32 + 0.5, mid.y as f32 + 0.5),
                radius: 7.2,
                intensity: 1.25,
                color: pal.laser.hdr(1.25),
            };
            slot += 1;
        }
    }
    if slot < MAX_LIGHTS
        && let Some(pair) = game.map.portals.first()
    {
        lights[slot] = Light2D {
            pos: vec2(pair.b.x as f32 + 0.5, pair.b.y as f32 + 0.5),
            radius: 5.8,
            intensity: 0.88 * beat_boost,
            color: pair.color,
        };
        slot += 1;
    }
    if slot < MAX_LIGHTS
        && let Some(pair) = game.map.portals.get(1)
    {
        lights[slot] = Light2D {
            pos: vec2(pair.a.x as f32 + 0.5, pair.a.y as f32 + 0.5),
            radius: 5.5,
            intensity: 0.85 * beat_boost,
            color: pair.color,
        };
    }

    lights
}

/// Заполняет `hdr_batch` всеми SDF-инстансами мира и UI.
/// Возвращает `world_split` — границу между объектами внутри арены и слоем поверх маски рамки.
#[allow(clippy::too_many_arguments)]
pub fn build_scene_batch(
    game: &Game,
    audio: &AudioEngine,
    layout: &BoardLayout,
    mouse: Vec2,
    time: f32,
    beat: f32,
    hdr_batch: &mut ShapeBatch,
) -> (usize, f32, f32) {
    let pal = &game.theme.active;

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

    // 1. Интерактивная пружинная сетка
    let grid_base = lerp_color(
        pal.grid_line,
        pal.combo_accent,
        (game.theme.combo_heat * 0.35 + beat * 0.14).clamp(0.0, 1.0),
    );
    let grid_hot = lerp_color(pal.grid_hot, pal.combo_accent, game.theme.combo_heat * 0.45);
    game.spring_grid
        .emit_lines(layout, grid_base, grid_hot, |p0, p1, thick, col| {
            hdr_batch.line(p0, p1, thick, col);
        });

    // 1.5 Отладочные слои поля (гамильтонов цикл / тепловая карта flood-fill)
    if game.debug.enabled {
        draw_board_debug_layer(hdr_batch, game, layout, pal);
    }

    // 2. Скошенные препятствия, буст-плитки с шевронами, лазеры, вихревые порталы A/B, ивенты
    draw_obstacles(hdr_batch, game, layout, pal, beat);
    for &tile in &game.map.boost_tiles {
        draw_boost_tile(hdr_batch, layout, tile, pal.frame_portal_b);
    }
    for barrier in &game.map.lasers {
        draw_laser_barrier(hdr_batch, layout, barrier, pal.laser, time);
    }
    for pair in &game.map.portals {
        draw_portal(hdr_batch, layout, pair, time);
    }
    draw_arena_events(hdr_batch, game, layout, pal, time);

    // 3. Предпросмотр маршрутов AI
    if matches!(game.state, GameState::Playing | GameState::Replay) {
        if game.ai_enabled && !game.player.ai_path.is_empty() {
            draw_ai_path(hdr_batch, &game.player, layout, pal.ai_head, time);
        }
        if let Some(rival) = &game.rival
            && !rival.ai_path.is_empty()
        {
            draw_ai_path(hdr_batch, rival, layout, pal.rival_head, time);
        }
    }

    // 3.5 Полупрозрачный «призрак» лучшего забега
    if game.state == GameState::Playing && game.ghost.active && game.ghost.body.len() >= 2 {
        draw_ghost_snake(hdr_batch, game, layout, pal.hud_main);
    }

    // 4. Ударные волны (аналитический SDF shockwave)
    for sw in &game.fx.shockwaves {
        let t = (sw.life / sw.max_life).clamp(0.0, 1.0);
        let center = layout.grid_center(sw.pos.x, sw.pos.y);
        hdr_batch.shockwave(
            center,
            sw.radius * layout.cell,
            (layout.cell * 0.16 * t).max(2.0),
            with_alpha(sw.color.hdr(1.55), t * 0.85),
        );
    }

    // 5. Еда, золотой бонус и бафы
    if let Some(food) = game.food {
        draw_apple(hdr_batch, layout, food, pal, time);
    }
    if let Some(bonus) = &game.bonus_food {
        draw_bonus_food(hdr_batch, layout, bonus, pal, time);
    }
    if let Some(pu) = &game.powerup {
        draw_powerup(hdr_batch, layout, pu, time);
    }

    // 6. Дуги магнита
    if matches!(game.state, GameState::Playing | GameState::Replay) {
        draw_magnet_links(hdr_batch, game, &game.player, layout, time);
        if let Some(rival) = &game.rival {
            draw_magnet_links(hdr_batch, game, rival, layout, time);
        }
    }

    // 7. Змейки (сужающиеся SDF-капсулы с объёмным бликом и Digestive Pulse)
    if let Some(rival) = &game.rival {
        draw_snake(hdr_batch, game, rival, layout, pal, r_alpha, time);
    }
    draw_snake(hdr_batch, game, &game.player, layout, pal, p_alpha, time);

    // 8. Частицы с вытягиванием по вектору скорости
    for p in &game.fx.particles {
        let t = (p.life / p.max_life).clamp(0.0, 1.0);
        let c = layout.grid_center(p.pos.x, p.pos.y);
        let r = (p.radius * layout.cell * (0.35 + 0.65 * t)).max(1.2);
        let speed = p.vel.length();
        let col = with_alpha(p.color.hdr(1.45), t);
        if p.stretch && speed > 0.45 {
            let tail_len = (speed * layout.cell * 0.055 * t).clamp(r * 1.2, layout.cell * 0.95);
            let dir = p.vel / speed;
            let p_tail = c - dir * tail_len;
            hdr_batch.capsule_glow(
                p_tail,
                c,
                r * 0.5,
                r * 0.9,
                with_alpha(p.color.hdr(1.2), t * 0.35),
                r * 2.2,
            );
            hdr_batch.capsule(p_tail, c, r * 0.35, r, col, 0.2);
        } else {
            hdr_batch.glow_orb(c, r, r * 1.9, with_alpha(p.color.hdr(1.2), t * 0.35));
            hdr_batch.circle(c, r, col);
        }
    }

    // 9. Вспышка поля
    if game.fx.flash_alpha > 0.005 {
        hdr_batch.rect(
            layout.origin_x,
            layout.origin_y,
            layout.board_w,
            layout.board_h,
            with_alpha(game.fx.flash_color.hdr(1.25), game.fx.flash_alpha),
        );
    }

    // Граница между содержимым арены и слоем поверх маски рамки
    let world_split = hdr_batch.len();

    // 10. Светящаяся рамка арены с 120 BPM Beat Sync
    draw_board_frame(hdr_batch, game, layout, pal, time, beat);

    // 11. Индикатор направления и обратный отсчёт (`3-2-1`) перед стартом движения
    if game.state == GameState::Playing && game.countdown_timer > 0.0 {
        draw_countdown_overlay(hdr_batch, game, layout, pal, p_alpha, time);
    }

    // 12. Всплывающий текст (HDR векторный шрифт)
    for pop in &game.fx.popups {
        let t = (pop.life / pop.max_life).clamp(0.0, 1.0);
        let c = layout.grid_center(pop.pos.x, pop.pos.y);
        draw_vector_text_centered(
            hdr_batch,
            &pop.text,
            c.x,
            c.y,
            (pop.size * 0.68).clamp(10.0, 19.0),
            with_alpha(pop.color.hdr(1.25), t),
            true,
        );
    }

    // 13. HUD, футер, стеклянные оверлеи UI и всплывающие toast-уведомления
    draw_hud(hdr_batch, game, layout, pal, audio, mouse);
    draw_footer(hdr_batch, game, layout, pal, audio);
    draw_state_overlay(hdr_batch, game, layout, pal, audio, mouse);
    draw_toast(hdr_batch, game, layout, pal);

    (world_split, p_alpha, r_alpha)
}

/// Строит геометрию F2 Debug-оверлея (рисуется поверх композита без CRT/Bloom-искажений).
pub fn build_debug_overlay(
    game: &Game,
    layout: &BoardLayout,
    fps: u32,
    bloom_active: bool,
    mip_sizes: [(u32, u32); 4],
    debug_batch: &mut ShapeBatch,
) -> Option<DebugBlitRequest> {
    if !game.debug.enabled {
        return None;
    }

    let pal = &game.theme.active;
    let sw = layout.screen_w;
    let panel_w = (sw * 0.36).clamp(246.0, 310.0).min((sw - 20.0).max(200.0));
    let panel_x = (sw - panel_w - 10.0).max(10.0);
    let panel_y = 10.0;
    let panel_h = 342.0;

    debug_batch.glass_panel(
        panel_x,
        panel_y,
        panel_w,
        panel_h,
        8.0,
        1.5,
        Color::from_rgba(8, 12, 20, 228),
        with_alpha(pal.frame_portal_b, 0.85),
        0.4,
    );

    let x = panel_x + 10.0;
    let mut y = panel_y + 12.0;
    draw_vector_text(
        debug_batch,
        "DEBUG TELEMETRY [F2]",
        x,
        y,
        11.0,
        pal.combo_accent,
        false,
    );
    y += 18.0;

    let layer_name = match game.debug.board_layer {
        1 => "HAMILTON CYCLE",
        2 => "FLOOD HEATMAP",
        _ => "NONE",
    };
    let lines = [
        format!("FPS: {fps}  TICK: {}", game.sim_tick),
        format!("AI STRAT: {}", game.ai_strategy.short_label()),
        format!(
            "AI CALC: {} US  PATH: {}",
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
        draw_vector_text(debug_batch, line, x, y, 9.5, pal.hud_main, false);
        y += 15.0;
    }

    y += 6.0;
    draw_vector_text(
        debug_batch,
        "2D SDF MAP (80X80)",
        x,
        y,
        8.5,
        pal.hud_muted,
        false,
    );
    y += 13.0;
    let sdf_sz = 78.0;
    let sdf_rect = UiRect::new(x, y, sdf_sz, sdf_sz);
    debug_batch.rect_outline(
        x - 1.0,
        y - 1.0,
        sdf_sz + 2.0,
        sdf_sz + 2.0,
        1.0,
        pal.hud_muted,
    );

    let mip_x = x + sdf_sz + 10.0;
    draw_vector_text(
        debug_batch,
        "BLOOM MIPS",
        mip_x,
        y - 13.0,
        8.5,
        pal.hud_muted,
        false,
    );

    let thumb_w = ((panel_w - sdf_sz - 34.0) * 0.5).max(38.0);
    let thumb_h = 34.0;
    let mut mip_rects = [UiRect::new(0.0, 0.0, 2.0, 2.0); 4];

    if bloom_active {
        for (i, (mw, mh)) in mip_sizes.iter().enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let tx = mip_x + col * (thumb_w + 4.0);
            let ty = y + row * (thumb_h + 15.0);
            mip_rects[i] = UiRect::new(tx, ty, thumb_w, thumb_h);
            debug_batch.rect_outline(
                tx - 1.0,
                ty - 1.0,
                thumb_w + 2.0,
                thumb_h + 2.0,
                1.0,
                with_alpha(pal.hud_muted, 0.7),
            );
            draw_vector_text(
                debug_batch,
                &format!("M{i} {mw}X{mh}"),
                tx + 1.0,
                ty + thumb_h + 3.0,
                7.2,
                pal.hud_muted,
                false,
            );
        }
    } else {
        draw_vector_text(
            debug_batch,
            "POSTFX OFF",
            mip_x,
            y + 24.0,
            9.5,
            pal.apple,
            false,
        );
    }

    let foot_y = panel_y + panel_h - 16.0;
    draw_vector_text(
        debug_batch,
        &format!(
            "SEED:{:08X} PAD:{}",
            (game.rng.seed() & 0xFFFF_FFFF) as u32,
            if game.gamepad_connected { "YES" } else { "NO" }
        ),
        x,
        foot_y,
        8.5,
        pal.hud_muted,
        false,
    );

    Some(DebugBlitRequest {
        sdf_rect,
        mip_rects,
        draw_mips: bloom_active,
    })
}

fn draw_countdown_overlay(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    p_alpha: f32,
    time: f32,
) {
    let frac = (game.countdown_timer / COUNTDOWN_DURATION).clamp(0.0, 1.0);
    let step = (frac * 3.0).ceil().clamp(1.0, 3.0) as u32;
    let cx = layout.origin_x + layout.board_w * 0.5;
    let cy = layout.origin_y + layout.board_h * 0.46;

    // Стрелка-индикатор направления движения прямо перед головой игрока (и P2 в 2P Local)
    draw_direction_indicator(
        batch,
        game,
        &game.player,
        layout,
        pal.player_head,
        p_alpha,
        time,
    );
    if let Some(rival) = &game.rival
        && rival.is_human_p2
    {
        draw_direction_indicator(
            batch,
            game,
            rival,
            layout,
            pal.p2_head,
            rival.tick_progress.clamp(0.0, 1.0),
            time,
        );
    }

    // Полупрозрачный неоновый бейдж обратного отсчёта
    let pulse = 1.0 + 0.14 * ((1.0 - (frac * 3.0).fract()).powi(2));
    let badge_r = (layout.cell * 1.45 * pulse).clamp(24.0, 56.0);
    batch.circle(vec2(cx, cy), badge_r, Color::from_rgba(8, 12, 22, 185));
    batch.arc(
        vec2(cx, cy),
        badge_r,
        3.2,
        -FRAC_PI_2,
        TAU * frac,
        pal.combo_accent.hdr(1.5),
    );
    draw_vector_text_centered(
        batch,
        &step.to_string(),
        cx,
        cy,
        (badge_r * 0.92).clamp(18.0, 46.0),
        pal.combo_accent.hdr(1.65),
        true,
    );
    draw_vector_text_centered(
        batch,
        t(game.lang(), "ready"),
        cx,
        cy + badge_r + 16.0,
        11.0,
        with_alpha(pal.hud_main, 0.88),
        false,
    );
}

fn draw_direction_indicator(
    batch: &mut ShapeBatch,
    game: &Game,
    snake: &SnakeEntity,
    layout: &BoardLayout,
    color: Color,
    alpha: f32,
    time: f32,
) {
    let head_g = interpolated_head_grid(game, snake, alpha);
    let hc = vec2(
        layout.origin_x + head_g.x * layout.cell,
        layout.origin_y + head_g.y * layout.cell,
    );
    let dir = snake.planned_direction().vec2();
    let perp = vec2(-dir.y, dir.x);
    let bob = (time * 12.0).sin() * layout.cell * 0.10;
    let tip = hc + dir * (layout.cell * 1.15 + bob);
    let base = hc + dir * (layout.cell * 0.62 + bob);
    let wing = layout.cell * 0.26;
    let col = color.hdr(1.6);

    batch.line(base, tip, 3.0, col);
    batch.line(tip, base + perp * wing, 2.8, col);
    batch.line(tip, base - perp * wing, 2.8, col);
}

fn draw_boost_tile(batch: &mut ShapeBatch, layout: &BoardLayout, tile: BoostTile, col: Color) {
    let c = layout.grid_center(tile.pos.x as f32, tile.pos.y as f32);
    let half = vec2(layout.cell * 0.44, layout.cell * 0.44);
    let dir = tile.dir.vec2();
    batch.boost_tile(
        c,
        half,
        dir,
        (layout.cell * 0.14).max(2.0),
        col.hdr(1.15),
        lerp_color(col, WHITE, 0.45).hdr(1.55),
    );
}

fn draw_arena_events(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    time: f32,
) {
    let Some(ev) = &game.arena_events.current else {
        return;
    };

    match ev {
        ArenaEvent::PulseStrikes { zones, .. } => {
            for z in zones {
                if z.is_warning() {
                    let prog = 1.0 - (z.warn_timer / z.max_warn.max(0.01)).clamp(0.0, 1.0);
                    let blink = (time * (12.0 + prog * 18.0)).sin() * 0.5 + 0.5;
                    let col = lerp_color(pal.bonus, pal.laser, prog);
                    for &cell in &z.cells {
                        let rx = layout.origin_x + cell.x as f32 * layout.cell + 2.0;
                        let ry = layout.origin_y + cell.y as f32 * layout.cell + 2.0;
                        let sz = layout.cell - 4.0;
                        batch.round_rect(
                            rx,
                            ry,
                            sz,
                            sz,
                            3.0,
                            with_alpha(col.hdr(1.2), 0.15 + 0.25 * prog * blink),
                        );
                        batch.round_rect_outline(
                            rx,
                            ry,
                            sz,
                            sz,
                            3.0,
                            1.8,
                            with_alpha(col.hdr(1.4), 0.48 + 0.50 * prog),
                        );
                    }
                } else if z.is_active() {
                    let pulse = 0.85 + 0.15 * (time * 32.0).sin();
                    for &cell in &z.cells {
                        let c = layout.grid_center(cell.x as f32, cell.y as f32);
                        let rx = layout.origin_x + cell.x as f32 * layout.cell + 1.5;
                        let ry = layout.origin_y + cell.y as f32 * layout.cell + 1.5;
                        let sz = layout.cell - 3.0;
                        batch.round_rect(
                            rx,
                            ry,
                            sz,
                            sz,
                            3.0,
                            with_alpha(pal.laser.hdr(1.7), 0.65 * pulse),
                        );
                        batch.circle(
                            c,
                            layout.cell * 0.26 * pulse,
                            with_alpha(WHITE.hdr(1.8), 0.90),
                        );
                    }
                }
            }
        }
        ArenaEvent::HunterDrone(drone) => {
            let alpha = (drone.move_accum / drone.move_interval.max(0.01)).clamp(0.0, 1.0);
            let pos = if is_cardinal_adjacent(drone.prev_pos, drone.pos) {
                vec2(drone.prev_pos.x as f32, drone.prev_pos.y as f32)
                    .lerp(vec2(drone.pos.x as f32, drone.pos.y as f32), alpha)
            } else {
                vec2(drone.pos.x as f32, drone.pos.y as f32)
            };
            let c = layout.grid_center(pos.x, pos.y);
            let r = layout.cell * 0.40;
            let ttl_frac = (drone.ttl / drone.max_ttl.max(0.01)).clamp(0.0, 1.0);

            batch.glow_orb(c, r * 0.9, r * 1.4, with_alpha(pal.laser.hdr(1.4), 0.32));
            batch.circle(c, r, Color::from_rgba(22, 12, 22, 242));
            batch.circle_outline(c, r, 2.4, pal.laser.hdr(1.6));

            for k in 0..4 {
                let a = time * 6.5 + k as f32 * (TAU / 4.0);
                let dir = vec2(a.cos(), a.sin());
                batch.line(
                    c + dir * (r * 0.45),
                    c + dir * (r * 1.18),
                    2.6,
                    pal.laser.hdr(1.7),
                );
            }
            batch.circle_gloss(c, r * 0.34, WHITE.hdr(1.8), 0.5);
            batch.arc(
                c,
                r * 1.38,
                2.0,
                -FRAC_PI_2,
                TAU * ttl_frac,
                with_alpha(pal.bonus.hdr(1.4), 0.92),
            );
        }
    }
}

fn draw_board_debug_layer(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
) {
    match game.debug.board_layer {
        1 => {
            let order = &game.ai.cycle_order;
            for (i, &a) in order.iter().enumerate() {
                let b = order[(i + 1) % TOTAL_CELLS];
                if is_cardinal_adjacent(a, b) {
                    let p1 = layout.grid_center(a.x as f32, a.y as f32);
                    let p2 = layout.grid_center(b.x as f32, b.y as f32);
                    let frac = i as f32 / TOTAL_CELLS as f32;
                    let col = lerp_color(pal.frame_portal_a, pal.ai_head, frac);
                    batch.line(p1, p2, 1.4, with_alpha(col, 0.36));
                }
            }
        }
        2 => {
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
                batch.rect(
                    layout.origin_x + p.x as f32 * layout.cell + 2.0,
                    layout.origin_y + p.y as f32 * layout.cell + 2.0,
                    layout.cell - 4.0,
                    layout.cell - 4.0,
                    with_alpha(col, 0.24),
                );
            }
        }
        _ => {}
    }
}

fn draw_ghost_snake(batch: &mut ShapeBatch, game: &Game, layout: &BoardLayout, col: Color) {
    let r = layout.cell * 0.24;
    let body = &game.ghost.body;
    for i in 0..body.len().saturating_sub(1) {
        let a = body[i];
        let b = body[i + 1];
        if is_cardinal_adjacent(a, b) {
            let p1 = layout.grid_center(a.x as f32, a.y as f32);
            let p2 = layout.grid_center(b.x as f32, b.y as f32);
            batch.capsule(p1, p2, r, r, with_alpha(col, 0.22), 0.15);
        }
    }
    if let Some(&head) = body.front() {
        let c = layout.grid_center(head.x as f32, head.y as f32);
        batch.circle_outline(c, r * 1.45, 1.6, with_alpha(col.hdr(1.2), 0.52));
        draw_vector_text_centered(
            batch,
            "GHOST",
            c.x,
            c.y - r * 2.1,
            8.0,
            with_alpha(col, 0.52),
            false,
        );
    }
}

fn draw_laser_barrier(
    batch: &mut ShapeBatch,
    layout: &BoardLayout,
    barrier: &LaserBarrier,
    color: Color,
    time: f32,
) {
    for ep in [barrier.emitter_a, barrier.emitter_b] {
        if !ep.in_bounds() {
            continue;
        }
        let c = layout.grid_center(ep.x as f32, ep.y as f32);
        let r = layout.cell * 0.24;
        batch.circle(c, r, Color::from_rgba(26, 34, 48, 240));
        batch.circle_outline(c, r, 1.8, with_alpha(color.hdr(1.3), 0.90));
        batch.circle(
            c,
            r * 0.36,
            match barrier.state {
                LaserState::Active => WHITE.hdr(1.8),
                LaserState::Warning { .. } => color.hdr(1.4),
                LaserState::Off => with_alpha(color, 0.35),
            },
        );
    }

    let (Some(&first), Some(&last)) = (barrier.cells.first(), barrier.cells.last()) else {
        return;
    };
    let p1 = layout.grid_center(first.x as f32, first.y as f32);
    let p2 = layout.grid_center(last.x as f32, last.y as f32);

    match barrier.state {
        LaserState::Off => {
            batch.line(p1, p2, 1.2, with_alpha(color, 0.16));
        }
        LaserState::Warning { progress } => {
            let blink = (time * (10.0 + progress * 18.0)).sin() * 0.5 + 0.5;
            let alpha = 0.25 + 0.58 * progress * (0.4 + 0.6 * blink);
            for &cell in &barrier.cells {
                let rx = layout.origin_x + cell.x as f32 * layout.cell + 3.0;
                let ry = layout.origin_y + cell.y as f32 * layout.cell + 3.0;
                batch.round_rect_outline(
                    rx,
                    ry,
                    layout.cell - 6.0,
                    layout.cell - 6.0,
                    2.5,
                    1.5,
                    with_alpha(color.hdr(1.25), alpha * 0.78),
                );
            }
            batch.line(
                p1,
                p2,
                1.8 + progress * 2.2,
                with_alpha(color.hdr(1.45), alpha),
            );
        }
        LaserState::Active => {
            let pulse = 0.88 + 0.12 * (time * 28.0).sin();
            batch.capsule_glow(
                p1,
                p2,
                layout.cell * 0.14 * pulse,
                layout.cell * 0.14 * pulse,
                with_alpha(color.hdr(1.8), 0.42),
                layout.cell * 0.38,
            );
            batch.capsule(
                p1,
                p2,
                layout.cell * 0.14 * pulse,
                layout.cell * 0.14 * pulse,
                color.hdr(1.9),
                0.3,
            );
            batch.capsule(
                p1,
                p2,
                layout.cell * 0.055,
                layout.cell * 0.055,
                WHITE.hdr(2.2),
                0.0,
            );
        }
    }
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

fn draw_obstacles(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    beat: f32,
) {
    let pad = (layout.cell * 0.06).max(1.2);
    let radius = (layout.cell * 0.16).max(2.5);

    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let p = Point::new(x, y);
            if !game.map.is_obstacle(p) {
                continue;
            }
            let rx = layout.origin_x + x as f32 * layout.cell + pad;
            let ry = layout.origin_y + y as f32 * layout.cell + pad;
            let sz = layout.cell - pad * 2.0;

            batch.obstacle_block(
                rx,
                ry,
                sz,
                sz,
                radius,
                pal.obstacle_fill,
                pal.obstacle_edge.hdr(1.25),
                beat,
            );
        }
    }
}

fn draw_portal(batch: &mut ShapeBatch, layout: &BoardLayout, pair: &PortalPair, time: f32) {
    let r = layout.cell * 0.44;
    let pulse = 0.94 + 0.06 * (time * 5.0).sin();
    let spin = if pair.shape_id == 0 { 4.2 } else { -4.6 };
    let label_str = pair.label.to_string();

    for p in [pair.a, pair.b] {
        let c = layout.grid_center(p.x as f32, p.y as f32);
        batch.portal(
            c,
            r * pulse,
            spin,
            pair.shape_id,
            pair.color.hdr(1.55),
            WHITE.hdr(1.65),
        );
        // Читаемая буквенная метка пары (`A` / `B`) в центре вихря
        draw_vector_text_centered(
            batch,
            &label_str,
            c.x,
            c.y,
            (layout.cell * 0.34).clamp(7.5, 13.0),
            WHITE.hdr(1.5),
            true,
        );
    }
}

fn draw_powerup(batch: &mut ShapeBatch, layout: &BoardLayout, pu: &PowerUpItem, time: f32) {
    let c = layout.grid_center(pu.pos.x as f32, pu.pos.y as f32);
    let col = pu.kind.color();
    let frac = (pu.ttl / pu.max_ttl).clamp(0.0, 1.0);
    let pulse = 1.0 + 0.09 * (time * 6.5).sin();
    let r = layout.cell * 0.34 * pulse;

    batch.glow_orb(c, r * 0.9, r * 1.4, with_alpha(col.hdr(1.4), 0.30));
    batch.circle(c, r * 0.95, Color::from_rgba(14, 20, 34, 236));
    batch.circle_outline(c, r * 0.95, 2.0, col.hdr(1.45));

    match pu.kind {
        PowerUpKind::SlowMo => {
            let s = r * 0.52;
            batch.line(c + vec2(-s, -s), c + vec2(s, -s), 2.2, WHITE.hdr(1.3));
            batch.line(c + vec2(-s, s), c + vec2(s, s), 2.2, WHITE.hdr(1.3));
            batch.line(c + vec2(-s, -s), c + vec2(s, s), 2.0, col.hdr(1.5));
            batch.line(c + vec2(s, -s), c + vec2(-s, s), 2.0, col.hdr(1.5));
        }
        PowerUpKind::Phase => {
            batch.star_outline(c, r * 0.68, 0.5, 0.0, 2.2, col.hdr(1.6));
            batch.circle(c, r * 0.22, WHITE.hdr(1.6));
        }
        PowerUpKind::Scissors => {
            let s = r * 0.52;
            batch.line(c + vec2(-s, -s), c + vec2(s, s), 2.4, WHITE.hdr(1.4));
            batch.line(c + vec2(s, -s), c + vec2(-s, s), 2.4, col.hdr(1.5));
            batch.circle_outline(c + vec2(-s * 0.7, s * 0.7), r * 0.22, 1.8, col.hdr(1.4));
            batch.circle_outline(c + vec2(s * 0.7, s * 0.7), r * 0.22, 1.8, col.hdr(1.4));
        }
        PowerUpKind::Magnet => {
            let s = r * 0.48;
            batch.arc(c + vec2(0.0, s * 0.1), s, 2.8, 0.0, PI, col.hdr(1.5));
            batch.line(
                c + vec2(-s, s * 0.1),
                c + vec2(-s, -s * 0.85),
                2.8,
                col.hdr(1.5),
            );
            batch.line(
                c + vec2(s, s * 0.1),
                c + vec2(s, -s * 0.85),
                2.8,
                col.hdr(1.5),
            );
            batch.line(
                c + vec2(-s, -s * 0.55),
                c + vec2(-s, -s * 0.95),
                3.0,
                WHITE.hdr(1.6),
            );
            batch.line(
                c + vec2(s, -s * 0.55),
                c + vec2(s, -s * 0.95),
                3.0,
                WHITE.hdr(1.6),
            );
        }
    }

    batch.arc(
        c,
        layout.cell * 0.48,
        2.0,
        -FRAC_PI_2,
        TAU * frac,
        if frac < 0.25 {
            Color::from_rgba(248, 113, 113, 240).hdr(1.5)
        } else {
            with_alpha(col.hdr(1.35), 0.90)
        },
    );
}

fn draw_magnet_links(
    batch: &mut ShapeBatch,
    game: &Game,
    snake: &SnakeEntity,
    layout: &BoardLayout,
    time: f32,
) {
    if snake.magnet_timer <= 0.0 {
        return;
    }
    let head = snake.head();
    let hc = layout.grid_center(head.x as f32, head.y as f32);
    let col = PowerUpKind::Magnet.color();

    let pulse_f = (time * 3.5).fract();
    let pulse_r = layout.cell * (1.2 + 0.50 * pulse_f);
    batch.circle_outline(
        hc,
        pulse_r,
        1.6,
        with_alpha(col.hdr(1.4), (1.0 - pulse_f) * 0.62),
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
                batch.line(hc, mid, 1.8, with_alpha(col.hdr(1.5), 0.72));
                batch.line(mid, ic, 1.8, with_alpha(WHITE.hdr(1.4), 0.62));
            }
        }
    }
}

fn draw_ai_path(
    batch: &mut ShapeBatch,
    snake: &SnakeEntity,
    layout: &BoardLayout,
    base_col: Color,
    time: f32,
) {
    let head = snake.head();
    let count = snake.ai_path.len() as f32;
    let mut prev = head;

    for (i, &p) in snake.ai_path.iter().enumerate() {
        let fade = (1.0 - i as f32 / (count + 4.0)).clamp(0.14, 0.80);
        let pulse = 0.78 + 0.22 * (time * 8.0 - i as f32 * 0.45).sin();
        let c2 = layout.grid_center(p.x as f32, p.y as f32);

        if is_cardinal_adjacent(prev, p) {
            let c1 = layout.grid_center(prev.x as f32, prev.y as f32);
            batch.line(
                c1,
                c2,
                2.0,
                with_alpha(base_col.hdr(1.2), fade * 0.34 * pulse),
            );
        }
        batch.circle(
            c2,
            (layout.cell * 0.10).max(2.0),
            with_alpha(base_col.hdr(1.3), fade * 0.52 * pulse),
        );
        prev = p;
    }
}

fn draw_board_frame(
    batch: &mut ShapeBatch,
    game: &Game,
    layout: &BoardLayout,
    pal: &ThemePalette,
    time: f32,
    beat: f32,
) {
    let pulse = 0.5 + 0.5 * (time * 2.6).sin();
    let (mut base, mut glow) = if game.slowmo_timer > 0.0 {
        (
            PowerUpKind::SlowMo.color(),
            with_alpha(PowerUpKind::SlowMo.color(), 0.24),
        )
    } else if game.game_mode == GameMode::Daily {
        (
            lerp_color(pal.bonus, pal.frame_portal_b, pulse),
            with_alpha(pal.bonus, 0.22),
        )
    } else if game.game_mode == GameMode::Local2P {
        (
            lerp_color(pal.player_head, pal.p2_head, pulse),
            with_alpha(pal.p2_head, 0.20),
        )
    } else if game.game_mode == GameMode::VsAi || game.game_mode == GameMode::AiSpectator {
        (
            lerp_color(pal.player_head, pal.rival_head, pulse),
            with_alpha(pal.rival_head, 0.20),
        )
    } else if game.game_mode == GameMode::Roguelite {
        (
            lerp_color(pal.combo_accent, pal.ai_head, pulse),
            with_alpha(pal.ai_head, 0.20),
        )
    } else if game.ai_enabled {
        (
            lerp_color(pal.ai_head, pal.frame_portal_b, pulse),
            with_alpha(pal.ai_head, 0.22),
        )
    } else {
        match game.wall_mode {
            WallMode::Portal => (
                lerp_color(pal.frame_portal_a, pal.frame_portal_b, pulse),
                with_alpha(pal.frame_portal_b, 0.20),
            ),
            WallMode::Solid => (pal.frame_solid, with_alpha(pal.frame_solid, 0.20)),
        }
    };

    if game.theme.combo_heat > 0.01 {
        base = lerp_color(base, pal.combo_accent, game.theme.combo_heat * 0.55);
        glow = lerp_color(
            glow,
            with_alpha(pal.combo_accent, 0.26),
            game.theme.combo_heat * 0.6,
        );
    }

    if beat > 0.01 {
        base = lerp_color(base, WHITE, beat * 0.26);
        glow = with_alpha(glow, (glow.a + beat * 0.18).min(0.48));
    }

    let beat_expand = beat * 2.2;
    for i in 1..=3 {
        let expand = i as f32 * 3.0 + beat_expand;
        batch.round_rect_outline(
            layout.origin_x - expand,
            layout.origin_y - expand,
            layout.board_w + expand * 2.0,
            layout.board_h + expand * 2.0,
            4.0 + expand * 0.3,
            2.6 + beat * 0.8,
            with_alpha(glow.hdr(1.35), glow.a / i as f32),
        );
    }

    batch.round_rect_outline(
        layout.origin_x - 1.5,
        layout.origin_y - 1.5,
        layout.board_w + 3.0,
        layout.board_h + 3.0,
        3.0,
        2.6 + beat * 0.9,
        base.hdr(1.48),
    );
}

fn draw_apple(
    batch: &mut ShapeBatch,
    layout: &BoardLayout,
    pos: Point,
    pal: &ThemePalette,
    time: f32,
) {
    let c = layout.grid_center(pos.x as f32, pos.y as f32);
    let pulse = 1.0 + 0.08 * (time * 5.2).sin();
    let r = layout.cell * 0.36 * pulse;

    batch.glow_orb(c, r * 0.85, r * 1.5, with_alpha(pal.apple.hdr(1.6), 0.34));
    batch.circle_gloss(
        c + vec2(0.0, layout.cell * 0.02),
        r,
        pal.apple.hdr(1.48),
        0.75,
    );

    // Неоновый листик сверху яблока
    let leaf_base = vec2(c.x + r * 0.04, c.y - r * 0.82);
    let leaf_tip = vec2(c.x + r * 0.62, c.y - r * 1.20);
    batch.capsule(
        leaf_base,
        leaf_tip,
        r * 0.22,
        r * 0.08,
        pal.apple_leaf.hdr(1.35),
        0.3,
    );
}

fn draw_bonus_food(
    batch: &mut ShapeBatch,
    layout: &BoardLayout,
    bonus: &BonusFood,
    pal: &ThemePalette,
    time: f32,
) {
    let c = layout.grid_center(bonus.pos.x as f32, bonus.pos.y as f32);
    let frac = (bonus.ttl / bonus.max_ttl).clamp(0.0, 1.0);
    let pulse = 1.0 + 0.11 * (time * 8.0).sin();
    let r = layout.cell * 0.38 * pulse;
    let gold = pal.bonus;

    batch.glow_orb(c, r * 0.9, r * 1.6, with_alpha(gold.hdr(1.65), 0.36));
    batch.star(
        c,
        r * 1.18,
        0.34,
        time * 2.6,
        gold.hdr(1.65),
        pal.bonus_core.hdr(1.85),
    );
    batch.arc(
        c,
        layout.cell * 0.49,
        2.2,
        -FRAC_PI_2,
        TAU * frac,
        if frac < 0.28 {
            Color::from_rgba(248, 113, 113, 240).hdr(1.55)
        } else {
            with_alpha(gold.hdr(1.45), 0.92)
        },
    );
}

/// Вычисляет силу энергетического импульса (Digestive Pulse) в точке `t` (`0.0` = голова, `1.0` = хвост).
fn digestive_pulse_at(pulses: &[f32], t: f32) -> f32 {
    let mut best = 0.0f32;
    for &p in pulses {
        let d = (t - p).abs();
        if d < 0.14 {
            let v = (1.0 - d / 0.14).powi(2);
            if v > best {
                best = v;
            }
        }
    }
    best
}

fn draw_snake(
    batch: &mut ShapeBatch,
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
        let base = if t > 0.65 {
            let k = (t - 0.65) / 0.35;
            max_r - (max_r - min_r) * k.powf(1.35)
        } else {
            max_r
        };
        let swell = digestive_pulse_at(&snake.pulses, t);
        base * (1.0 + swell * 0.28)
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
    let fallback_dir = snake.direction.vec2();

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
        if snake.boosting || snake.boost_pad_timer > 0.0 {
            (
                lerp_color(pal.p2_head, WHITE, 0.25),
                pal.p2_tail,
                with_alpha(pal.p2_head, 0.34),
            )
        } else {
            (pal.p2_head, pal.p2_tail, pal.p2_glow)
        }
    } else if snake.is_rival {
        (pal.rival_head, pal.rival_tail, pal.rival_glow)
    } else if game.ai_enabled && !game.game_mode.is_ai_spectator() {
        (pal.ai_head, pal.ai_tail, pal.ai_glow)
    } else if snake.boosting || snake.boost_pad_timer > 0.0 {
        (pal.boost_head, pal.boost_tail, pal.boost_glow)
    } else {
        let heat = game.theme.combo_heat;
        (
            pal.player_head,
            lerp_color(pal.player_tail, pal.combo_accent, heat * 0.65),
            lerp_color(
                pal.player_glow,
                with_alpha(pal.combo_accent, 0.24),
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
        glow_col = with_alpha(PowerUpKind::Phase.color(), 0.32);
        blink
    } else {
        1.0
    };

    // Проход 1: мягкая HDR-аура (усиливается на волне Digestive Pulse)
    for &(g1, g2, r1, r2, t1, t2) in &capsules {
        let pw = digestive_pulse_at(&snake.pulses, (t1 + t2) * 0.5);
        let g_col = if pw > 0.02 {
            lerp_color(glow_col, with_alpha(WHITE, 0.45), pw * 0.72).hdr(1.35 + pw * 0.8)
        } else {
            glow_col.hdr(1.25)
        };
        batch.capsule_glow(
            layout.grid_center(g1.x, g1.y),
            layout.grid_center(g2.x, g2.y),
            r1,
            r2,
            g_col,
            layout.cell * (0.28 + pw * 0.24),
        );
    }

    // Проход 2: аналитические сужающиеся SDF-капсулы с объёмным бликом и Digestive Pulse
    let emission = if snake.boosting || snake.boost_pad_timer > 0.0 {
        1.38
    } else {
        1.18
    };
    for &(g1, g2, r1, r2, t1, t2) in &capsules {
        let pw1 = digestive_pulse_at(&snake.pulses, t1);
        let pw2 = digestive_pulse_at(&snake.pulses, t2);
        let pw_mid = (pw1 + pw2) * 0.5;
        let c1 = lerp_color(lerp_color(head_col, tail_col, t1), WHITE, pw1 * 0.62)
            .hdr(emission + pw1 * 0.75)
            .with_alpha(phase_alpha);
        let c2 = lerp_color(lerp_color(head_col, tail_col, t2), WHITE, pw2 * 0.62)
            .hdr(emission + pw2 * 0.75)
            .with_alpha(phase_alpha);
        batch.capsule_grad(
            layout.grid_center(g1.x, g1.y),
            layout.grid_center(g2.x, g2.y),
            r1,
            r2,
            c1,
            c2,
            0.52 + pw_mid * 0.75,
        );
    }

    // Голова: раздвоенный язык и глаза, следящие за целью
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
            let tongue_col = with_alpha(pal.apple.hdr(1.35), 0.94);
            batch.line(start, mid, 2.2, tongue_col);
            batch.line(mid, fork_l, 1.8, tongue_col);
            batch.line(mid, fork_r, 1.8, tongue_col);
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
            batch.circle(eye_pos, eye_r, sclera);

            if is_dead {
                let d = eye_r * 0.52;
                let xcol = Color::from_rgba(15, 23, 42, 255);
                batch.line(eye_pos + vec2(-d, -d), eye_pos + vec2(d, d), 2.0, xcol);
                batch.line(eye_pos + vec2(-d, d), eye_pos + vec2(d, -d), 2.0, xcol);
            } else {
                let pupil_pos = eye_pos + look_dir * (eye_r * 0.34);
                batch.circle(pupil_pos, pupil_r, Color::from_rgba(15, 23, 42, 255));
                batch.circle(
                    pupil_pos - vec2(pupil_r * 0.28, pupil_r * 0.28),
                    pupil_r * 0.28,
                    WHITE,
                );
            }
        }
    }
}
