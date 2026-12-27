use std::f32::consts::TAU;

use macroquad::prelude::*;

use crate::audio::AudioBank;
use crate::game::{Game, SnakeEntity};
use crate::lighting::{Light2D, Lighting2D, MAX_LIGHTS};
use crate::map::PortalPair;
use crate::theme::ThemePalette;
use crate::types::{
    BoardLayout, BonusFood, COMBO_WINDOW, GRID_HEIGHT, GRID_WIDTH, GameMode, GameState,
    MAGNET_RANGE, MatchOutcome, Point, PowerUpItem, PowerUpKind, WallMode, is_cardinal_adjacent,
    lerp_color, manhattan_dist, torus_step, with_alpha,
};

pub fn draw_game(game: &Game, audio: &AudioBank, lighting: &Lighting2D) {
    let time = get_time() as f32;
    let pal = &game.theme.active;
    let bg = game.theme.dynamic_bg();
    let layout = BoardLayout::compute(game.fx.shake_offset());

    let p_alpha = match game.state {
        GameState::Playing | GameState::Paused => game.player.tick_progress.clamp(0.0, 1.0),
        _ => 1.0,
    };
    let r_alpha = game.rival.as_ref().map_or(1.0, |r| match game.state {
        GameState::Playing | GameState::Paused => r.tick_progress.clamp(0.0, 1.0),
        _ => 1.0,
    });

    // 1. Динамически освещённый пол с 2D SDF-тенями от стен
    let lights = collect_lights(game, pal, p_alpha, r_alpha, time);
    lighting.draw_lit_floor(&layout, pal, &lights, game.lighting_enabled);

    // 2. Интерактивная пружинная сетка (Geometry Wars)
    let grid_base = lerp_color(
        pal.grid_line,
        pal.combo_accent,
        game.theme.combo_heat * 0.35,
    );
    let grid_hot = lerp_color(pal.grid_hot, pal.combo_accent, game.theme.combo_heat * 0.45);
    game.spring_grid.draw(&layout, grid_base, grid_hot);

    // 3. Процедурные препятствия и парные порталы
    draw_obstacles(game, &layout, pal);
    for pair in &game.map.portals {
        draw_portal(&layout, pair, time);
    }

    // 4. Предпросмотр маршрутов AI
    if game.state == GameState::Playing {
        if game.ai_enabled && !game.player.ai_path.is_empty() {
            draw_ai_path(&game.player, &layout, pal.ai_head, time);
        }
        if let Some(rival) = &game.rival {
            if !rival.ai_path.is_empty() {
                draw_ai_path(rival, &layout, pal.rival_head, time);
            }
        }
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

    // 6. Еда, золотой бонус и тактические модификаторы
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
    if game.state == GameState::Playing {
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

    // 11. Внешняя маска поля под текущий фон темы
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

    // 13. Всплывающий текст
    for pop in &game.fx.popups {
        let t = (pop.life / pop.max_life).clamp(0.0, 1.0);
        let c = layout.grid_center(pop.pos.x, pop.pos.y);
        draw_centered_text(&pop.text, c.x, c.y, pop.size, with_alpha(pop.color, t));
    }

    // 14. HUD, футер и оверлеи
    draw_hud(game, &layout, pal, audio);
    draw_footer(game, &layout, pal, audio);
    draw_state_overlay(game, &layout, pal, audio);
}

fn collect_lights(
    game: &Game,
    pal: &ThemePalette,
    p_alpha: f32,
    r_alpha: f32,
    time: f32,
) -> [Light2D; MAX_LIGHTS] {
    let mut lights = [Light2D::default(); MAX_LIGHTS];

    // 0: Голова игрока (плавно интерполированная)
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

    // 1: Обычное яблоко
    if let Some(food) = game.food {
        let pulse = 0.85 + 0.15 * (time * 5.2).sin();
        lights[1] = Light2D {
            pos: vec2(food.x as f32 + 0.5, food.y as f32 + 0.5),
            radius: 6.2,
            intensity: 1.05 * pulse,
            color: pal.apple,
        };
    }

    // 2: Голова соперника (в VsAi) или золотой бонус
    if let Some(rival) = &game.rival {
        lights[2] = Light2D {
            pos: interpolated_head_grid(game, rival, r_alpha),
            radius: 6.8,
            intensity: 0.92,
            color: pal.rival_head,
        };
    } else if let Some(pair) = game.map.portals.first() {
        lights[2] = Light2D {
            pos: vec2(pair.a.x as f32 + 0.5, pair.a.y as f32 + 0.5),
            radius: 5.5,
            intensity: 0.82,
            color: pair.color,
        };
    }

    // 3: Золотой бонус
    if let Some(bonus) = &game.bonus_food {
        let pulse = 0.82 + 0.18 * (time * 8.0).sin();
        lights[3] = Light2D {
            pos: vec2(bonus.pos.x as f32 + 0.5, bonus.pos.y as f32 + 0.5),
            radius: 7.4,
            intensity: 1.25 * pulse,
            color: pal.bonus,
        };
    }

    // 4: Тактический модификатор
    if let Some(pu) = &game.powerup {
        let pulse = 0.84 + 0.16 * (time * 6.5).sin();
        lights[4] = Light2D {
            pos: vec2(pu.pos.x as f32 + 0.5, pu.pos.y as f32 + 0.5),
            radius: 6.4,
            intensity: 1.05 * pulse,
            color: pu.kind.color(),
        };
    }

    // 5: Вспышка последней ударной волны или второй портал
    if let Some(sw) = game.fx.shockwaves.last() {
        let t = (sw.life / sw.max_life).clamp(0.0, 1.0);
        lights[5] = Light2D {
            pos: vec2(sw.pos.x + 0.5, sw.pos.y + 0.5),
            radius: 8.5,
            intensity: 1.35 * t,
            color: sw.color,
        };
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
        if alpha < 0.45 {
            vec2(neck.x as f32, neck.y as f32).lerp(vec2(entry.x as f32, entry.y as f32), alpha)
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
    } else if game.game_mode == GameMode::VsAi {
        (
            lerp_color(pal.player_head, pal.rival_head, pulse),
            with_alpha(pal.rival_head, 0.15),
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

    if let Some(old_tail) = snake.popped_tail {
        let last = *snake.body.back().expect("snake non-empty");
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
            capsules.push((p1, p2, r_tip, r_joint, t_tip, t_joint));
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
        let p_in = p_neck.lerp(p_entry, alpha);
        capsules.push((
            p_neck,
            p_in,
            r_neck,
            r_head * (1.0 - 0.25 * alpha),
            t_neck,
            0.0,
        ));

        let p_exit = vec2(exit.x as f32, exit.y as f32);
        let emerge_r = r_head * (0.35 + 0.65 * alpha);
        capsules.push((p_exit, p_exit, emerge_r, emerge_r, 0.0, 0.0));

        let enter_dir = (p_entry - p_neck).normalize_or_zero();
        if alpha < 0.45 {
            head_positions.push((p_in, enter_dir));
        } else {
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

    let (mut head_col, mut tail_col, mut glow_col) = if snake.is_rival {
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
        Some(MatchOutcome::SoloCrash | MatchOutcome::AiWinPlayerCrash) => !snake.is_rival,
        Some(MatchOutcome::PlayerWinRivalCrash) => snake.is_rival,
        Some(MatchOutcome::DrawHeadOn) => true,
        _ => false,
    };

    for (hpos, dir_vec) in head_positions {
        let dir_vec = dir_vec.normalize_or_zero();
        let perp_vec = vec2(-dir_vec.y, dir_vec.x);
        let hc = layout.grid_center(hpos.x, hpos.y);

        let near_food = food_target.is_some_and(|ft| (ft - hpos).length() < 3.4);
        let show_tongue =
            game.state == GameState::Playing && (near_food || (time * 3.8).sin() > 0.78);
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
        let sclera = if snake.is_rival {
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
    let top_y = (layout.origin_y - 30.0).max(28.0);
    let cx = layout.origin_x + layout.board_w / 2.0;

    if let Some(rival) = &game.rival {
        let p_label = if game.ai_enabled { "AI-1" } else { "YOU" };
        draw_text(
            &format!("{p_label}  {}", game.player.score),
            layout.origin_x,
            top_y,
            28.0,
            pal.player_head,
        );

        let r_label = format!("AI  {}", rival.score);
        let r_dims = measure_text(&r_label, None, 28, 1.0);
        draw_text(
            &r_label,
            layout.origin_x + layout.board_w - r_dims.width,
            top_y,
            28.0,
            pal.rival_head,
        );
    } else {
        draw_text(
            &format!("SCORE  {}", game.player.score),
            layout.origin_x,
            top_y,
            28.0,
            pal.hud_main,
        );

        let mute_tag = if audio.muted { " [MUTE]" } else { "" };
        let best_label = format!("BEST  {}{}", game.best_score, mute_tag);
        let dims = measure_text(&best_label, None, 26, 1.0);
        draw_text(
            &best_label,
            layout.origin_x + layout.board_w - dims.width,
            top_y,
            26.0,
            pal.hud_muted,
        );
    }

    if game.player.combo >= 2 && game.player.combo_timer > 0.0 {
        let bar_w = 116.0;
        let bar_h = 5.0;
        let frac = (game.player.combo_timer / COMBO_WINDOW).clamp(0.0, 1.0);
        let col = if game.player.combo >= 4 {
            pal.combo_accent
        } else {
            pal.player_head
        };
        draw_centered_text(
            &format!("COMBO x{}", game.player.combo),
            cx,
            top_y - 10.0,
            22.0,
            col,
        );
        draw_rectangle(cx - bar_w / 2.0, top_y + 3.0, bar_w, bar_h, pal.tile_b);
        draw_rectangle(cx - bar_w / 2.0, top_y + 3.0, bar_w * frac, bar_h, col);
    } else {
        let center_text = if game.game_mode == GameMode::VsAi {
            format!("VS AI  |  WINS: {}", game.vs_ai_wins)
        } else {
            let ai_tag = if game.ai_enabled { " | AI" } else { "" };
            format!(
                "{} | {}{}",
                game.theme.id.label(),
                game.wall_mode.short_label(),
                ai_tag
            )
        };
        draw_centered_text(&center_text, cx, top_y - 6.0, 17.0, pal.hud_muted);
    }

    let mut buffs: Vec<(String, Color)> = Vec::new();
    if game.slowmo_timer > 0.0 {
        buffs.push((
            format!("SLOW-MO {:.1}s", game.slowmo_timer),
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
            format!("MAGNET {:.1}s", game.player.magnet_timer),
            PowerUpKind::Magnet.color(),
        ));
    }

    if !buffs.is_empty() {
        let buff_y = (layout.origin_y - 10.0).max(52.0);
        let spacing = 136.0;
        let start_x = cx - ((buffs.len() as f32 - 1.0) * spacing) / 2.0;
        for (i, (text, col)) in buffs.iter().enumerate() {
            draw_centered_text(text, start_x + i as f32 * spacing, buff_y, 17.0, *col);
        }
    }
}

fn draw_footer(game: &Game, layout: &BoardLayout, pal: &ThemePalette, audio: &AudioBank) {
    let cx = layout.origin_x + layout.board_w / 2.0;
    let y = (layout.origin_y + layout.board_h + 24.0).min(screen_height() - 10.0);
    let line = format!(
        "[T] {}  |  [L] SDF: {}  |  [F] {}  |  [B] AI: {}  |  [M] {}",
        game.theme.id.label(),
        if game.lighting_enabled { "ON" } else { "OFF" },
        game.postfx_mode.label(),
        if game.ai_enabled { "ON" } else { "OFF" },
        if audio.muted { "MUTE" } else { "SND" }
    );
    draw_centered_text(&line, cx, y, 15.0, with_alpha(pal.hud_muted, 0.85));
}

fn draw_state_overlay(game: &Game, layout: &BoardLayout, pal: &ThemePalette, audio: &AudioBank) {
    let cx = layout.origin_x + layout.board_w / 2.0;
    let cy = layout.origin_y + layout.board_h / 2.0;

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
            draw_centered_text("NEON SNAKE", cx, cy - 160.0, 50.0, pal.player_head);
            draw_centered_text(
                &format!("[V]      MODE: {}", game.game_mode.label()),
                cx,
                cy - 92.0,
                21.0,
                if game.game_mode == GameMode::VsAi {
                    pal.rival_head
                } else {
                    pal.player_head
                },
            );
            draw_centered_text(
                &format!("[G]      MAP: {}", game.map_mode.label()),
                cx,
                cy - 60.0,
                21.0,
                pal.frame_portal_b,
            );
            draw_centered_text(
                &format!("[T]      THEME: {}", game.theme.id.label()),
                cx,
                cy - 28.0,
                21.0,
                pal.combo_accent,
            );
            draw_centered_text(
                &format!("[1/2/3]  SPEED: {}", game.speed_preset.label()),
                cx,
                cy + 4.0,
                21.0,
                pal.hud_main,
            );
            draw_centered_text(
                &format!("[TAB]    WALLS: {}", game.wall_mode.label()),
                cx,
                cy + 36.0,
                21.0,
                if game.wall_mode == WallMode::Portal {
                    pal.frame_portal_a
                } else {
                    pal.frame_solid
                },
            );
            draw_centered_text(
                &format!(
                    "[B]      AUTOPILOT: {}",
                    if game.ai_enabled { "ON" } else { "OFF" }
                ),
                cx,
                cy + 68.0,
                21.0,
                if game.ai_enabled {
                    pal.ai_head
                } else {
                    pal.hud_muted
                },
            );
            draw_centered_text(
                &format!(
                    "[L] SDF LIGHT: {}  |  [F] FX: {}  |  [M] SND: {}",
                    if game.lighting_enabled { "ON" } else { "OFF" },
                    game.postfx_mode.label(),
                    if audio.muted { "OFF" } else { "ON" }
                ),
                cx,
                cy + 102.0,
                18.0,
                pal.hud_muted,
            );
            draw_centered_text(
                "PRESS SPACE OR ENTER TO PLAY",
                cx,
                cy + 156.0,
                24.0,
                pal.bonus,
            );
        }
        GameState::Paused => {
            draw_simple_overlay(
                layout,
                pal,
                "PAUSED",
                "SPACE / P - resume   |   R - restart   |   TAB - menu",
                pal.bonus,
            );
        }
        GameState::GameOver | GameState::Won => {
            let (title, title_col) = match game.outcome {
                Some(MatchOutcome::SoloWin) => ("PERFECT VICTORY!", pal.player_head),
                Some(MatchOutcome::PlayerWinRivalCrash) => {
                    ("YOU WIN! RIVAL CRASHED", pal.player_head)
                }
                Some(MatchOutcome::ScoreWinPlayer) => ("YOU WIN BY SCORE!", pal.player_head),
                Some(MatchOutcome::AiWinPlayerCrash) => ("AI WINS!", pal.rival_head),
                Some(MatchOutcome::ScoreWinAi) => ("AI WINS BY SCORE!", pal.rival_head),
                Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw) => ("DRAW!", pal.bonus),
                _ => ("GAME OVER", pal.apple),
            };

            let sub = if let Some(rival) = &game.rival {
                format!(
                    "YOU: {}  vs  AI: {}   |   SPACE - rematch   |   TAB - menu",
                    game.player.score, rival.score
                )
            } else {
                format!(
                    "SCORE: {}   |   SPACE / R - retry   |   TAB - menu",
                    game.player.score
                )
            };

            draw_simple_overlay(layout, pal, title, &sub, title_col);
        }
    }
}

fn draw_simple_overlay(
    layout: &BoardLayout,
    pal: &ThemePalette,
    title: &str,
    subtitle: &str,
    title_color: Color,
) {
    draw_rectangle(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        pal.overlay_bg,
    );
    let cx = layout.origin_x + layout.board_w / 2.0;
    let cy = layout.origin_y + layout.board_h / 2.0;

    draw_centered_text(title, cx, cy - 20.0, 42.0, title_color);
    draw_centered_text(subtitle, cx, cy + 28.0, 19.0, pal.hud_main);
}

fn draw_centered_text(text: &str, center_x: f32, center_y: f32, font_size: f32, color: Color) {
    let dims = measure_text(text, None, font_size as u16, 1.0);
    draw_text(
        text,
        center_x - dims.width / 2.0,
        center_y + dims.height / 2.0,
        font_size,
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
