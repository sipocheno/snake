use std::f32::consts::TAU;

use macroquad::prelude::*;

use crate::audio::AudioBank;
use crate::game::Game;
use crate::types::{
    BoardLayout, BonusFood, COMBO_WINDOW, GRID_HEIGHT, GRID_WIDTH, GameState, Point, WallMode,
    lerp_color, torus_step, with_alpha,
};

pub const BG_COLOR: Color = Color::from_rgba(12, 16, 24, 255);

pub fn draw_game(game: &Game, audio: &AudioBank) {
    let time = get_time() as f32;
    let layout = BoardLayout::compute(game.fx.shake_offset());

    // 1. Шахматное поле
    let tile_a = Color::from_rgba(18, 24, 36, 255);
    let tile_b = Color::from_rgba(22, 29, 43, 255);
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let c = if (x + y) % 2 == 0 { tile_a } else { tile_b };
            draw_rectangle(
                layout.origin_x + x as f32 * layout.cell,
                layout.origin_y + y as f32 * layout.cell,
                layout.cell,
                layout.cell,
                c,
            );
        }
    }

    // 2. Предпросмотр маршрута AI
    if game.ai_enabled && !game.ai_path.is_empty() && game.state == GameState::Playing {
        draw_ai_path(game, &layout, time);
    }

    // 3. Ударные волны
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

    // 4. Еда и золотой бонус
    if let Some(food) = game.food {
        draw_apple(&layout, food, time);
    }
    if let Some(bonus) = &game.bonus_food {
        draw_bonus_food(&layout, bonus, time);
    }

    // 5. Плавная интерполированная змейка
    let alpha = match game.state {
        GameState::Playing | GameState::Paused => game.tick_progress.clamp(0.0, 1.0),
        GameState::Menu | GameState::GameOver | GameState::Won => 1.0,
    };
    draw_snake(game, &layout, alpha, time);

    // 6. Частицы
    for p in &game.fx.particles {
        let t = (p.life / p.max_life).clamp(0.0, 1.0);
        let c = layout.grid_center(p.pos.x, p.pos.y);
        let r = p.radius * layout.cell * (0.35 + 0.65 * t);
        draw_circle(c.x, c.y, r * 1.75, with_alpha(p.color, t * 0.25));
        draw_circle(c.x, c.y, r, with_alpha(p.color, t));
    }

    // 7. Вспышка поля
    if game.fx.flash_alpha > 0.005 {
        draw_rectangle(
            layout.origin_x,
            layout.origin_y,
            layout.board_w,
            layout.board_h,
            with_alpha(game.fx.flash_color, game.fx.flash_alpha),
        );
    }

    // 8. Маска вокруг поля — чисто обрезает проход змейки через портальные стенки
    let sw = screen_width();
    let sh = screen_height();
    let m = 48.0;
    draw_rectangle(-m, -m, sw + m * 2.0, layout.origin_y + m, BG_COLOR);
    draw_rectangle(
        -m,
        layout.origin_y + layout.board_h,
        sw + m * 2.0,
        sh - (layout.origin_y + layout.board_h) + m,
        BG_COLOR,
    );
    draw_rectangle(
        -m,
        layout.origin_y,
        layout.origin_x + m,
        layout.board_h,
        BG_COLOR,
    );
    draw_rectangle(
        layout.origin_x + layout.board_w,
        layout.origin_y,
        sw - (layout.origin_x + layout.board_w) + m,
        layout.board_h,
        BG_COLOR,
    );

    // 9. Светящаяся рамка
    draw_board_frame(game, &layout, time);

    // 10. Всплывающие очки
    for pop in &game.fx.popups {
        let t = (pop.life / pop.max_life).clamp(0.0, 1.0);
        let c = layout.grid_center(pop.pos.x, pop.pos.y);
        draw_centered_text(&pop.text, c.x, c.y, pop.size, with_alpha(pop.color, t));
    }

    // 11. Верхний HUD и нижняя строка подсказок
    draw_hud(game, &layout, audio);
    draw_footer(game, &layout, audio);

    // 12. Оверлеи состояний
    draw_state_overlay(game, &layout, audio);
}

fn draw_ai_path(game: &Game, layout: &BoardLayout, time: f32) {
    let Some(&head) = game.snake.front() else {
        return;
    };
    let count = game.ai_path.len() as f32;
    let base_col = Color::from_rgba(167, 139, 250, 255);
    let mut prev = head;

    for (i, &p) in game.ai_path.iter().enumerate() {
        let fade = (1.0 - i as f32 / (count + 4.0)).clamp(0.15, 0.85);
        let pulse = 0.78 + 0.22 * (time * 8.0 - i as f32 * 0.45).sin();
        let c2 = layout.grid_center(p.x as f32, p.y as f32);

        if (prev.x - p.x).abs() <= 1 && (prev.y - p.y).abs() <= 1 {
            let c1 = layout.grid_center(prev.x as f32, prev.y as f32);
            draw_line(
                c1.x,
                c1.y,
                c2.x,
                c2.y,
                2.0,
                with_alpha(base_col, fade * 0.35 * pulse),
            );
        }

        draw_circle(
            c2.x,
            c2.y,
            (layout.cell * 0.11).max(2.0),
            with_alpha(base_col, fade * 0.55 * pulse),
        );
        prev = p;
    }
}

fn draw_board_frame(game: &Game, layout: &BoardLayout, time: f32) {
    let (base, glow) = if game.ai_enabled {
        let pulse = 0.5 + 0.5 * (time * 3.0).sin();
        (
            lerp_color(
                Color::from_rgba(139, 92, 246, 235),
                Color::from_rgba(56, 189, 248, 235),
                pulse,
            ),
            Color::from_rgba(139, 92, 246, 40),
        )
    } else {
        match game.wall_mode {
            WallMode::Portal => {
                let pulse = 0.5 + 0.5 * (time * 2.4).sin();
                (
                    lerp_color(
                        Color::from_rgba(45, 212, 191, 225),
                        Color::from_rgba(56, 189, 248, 225),
                        pulse,
                    ),
                    Color::from_rgba(56, 189, 248, 36),
                )
            }
            WallMode::Solid => (
                Color::from_rgba(244, 63, 94, 220),
                Color::from_rgba(244, 63, 94, 36),
            ),
        }
    };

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

fn draw_apple(layout: &BoardLayout, pos: Point, time: f32) {
    let c = layout.grid_center(pos.x as f32, pos.y as f32);
    let pulse = 1.0 + 0.08 * (time * 5.2).sin();
    let r = layout.cell * 0.36 * pulse;

    draw_circle(c.x, c.y, r * 1.9, Color::from_rgba(244, 63, 94, 30));
    draw_circle(c.x, c.y, r * 1.35, Color::from_rgba(244, 63, 94, 55));
    draw_circle(
        c.x,
        c.y + layout.cell * 0.02,
        r,
        Color::from_rgba(244, 63, 94, 255),
    );
    draw_circle(
        c.x - r * 0.25,
        c.y - r * 0.25,
        r * 0.30,
        Color::from_rgba(255, 220, 230, 220),
    );

    let leaf_base = vec2(c.x + r * 0.05, c.y - r * 0.85);
    let leaf_tip = vec2(c.x + r * 0.65, c.y - r * 1.25);
    let leaf_mid = vec2(c.x + r * 0.45, c.y - r * 0.72);
    draw_triangle(
        leaf_base,
        leaf_tip,
        leaf_mid,
        Color::from_rgba(74, 222, 128, 255),
    );
}

fn draw_bonus_food(layout: &BoardLayout, bonus: &BonusFood, time: f32) {
    let c = layout.grid_center(bonus.pos.x as f32, bonus.pos.y as f32);
    let frac = (bonus.ttl / bonus.max_ttl).clamp(0.0, 1.0);
    let pulse = 1.0 + 0.11 * (time * 8.0).sin();
    let r = layout.cell * 0.34 * pulse;

    let gold = Color::from_rgba(251, 191, 36, 255);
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
            Color::from_rgba(254, 240, 138, 255),
        );
    }
    draw_circle(c.x, c.y, r * 0.55, Color::from_rgba(255, 251, 235, 245));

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

fn draw_snake(game: &Game, layout: &BoardLayout, alpha: f32, time: f32) {
    let len = game.snake.len();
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

    // 1. Уходящий кончик хвоста
    if let Some(old_tail) = game.popped_tail {
        let last = *game.snake.back().expect("snake non-empty");
        let (dx, dy) = torus_step(old_tail, last);
        let wrapped = (last.x - old_tail.x).abs() > 1 || (last.y - old_tail.y).abs() > 1;
        let t_tip = 1.0;
        let t_joint = ((len - 1) as f32 / denom).clamp(0.0, 1.0);
        let r_tip = radius_at(t_tip);
        let r_joint = radius_at(t_joint);

        if !wrapped {
            let p1 = vec2(
                old_tail.x as f32 + dx as f32 * alpha,
                old_tail.y as f32 + dy as f32 * alpha,
            );
            let p2 = vec2(last.x as f32, last.y as f32);
            capsules.push((p1, p2, r_tip, r_joint, t_tip, t_joint));
        } else {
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

    // 2. Внутренние сегменты тела
    for i in (1..len - 1).rev() {
        let from = game.snake[i + 1];
        let to = game.snake[i];
        let (dx, dy) = torus_step(from, to);
        let wrapped = (to.x - from.x).abs() > 1 || (to.y - from.y).abs() > 1;

        let t1 = ((i + 1) as f32 - alpha).clamp(0.0, denom) / denom;
        let t2 = (i as f32 - alpha).clamp(0.0, denom) / denom;
        let r1 = radius_at(t1);
        let r2 = radius_at(t2);

        if !wrapped {
            capsules.push((
                vec2(from.x as f32, from.y as f32),
                vec2(to.x as f32, to.y as f32),
                r1,
                r2,
                t1,
                t2,
            ));
        } else {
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

    // 3. Головной сегмент
    let neck = game.snake[1];
    let head = game.snake[0];
    let (hdx, hdy) = torus_step(neck, head);
    let head_wrapped = (head.x - neck.x).abs() > 1 || (head.y - neck.y).abs() > 1;
    let t_neck = (1.0 - alpha).clamp(0.0, 1.0) / denom;
    let r_neck = radius_at(t_neck);
    let r_head = max_r * 1.05;

    let mut head_positions = Vec::with_capacity(2);
    if !head_wrapped {
        let p1 = vec2(neck.x as f32, neck.y as f32);
        let p2 = vec2(
            neck.x as f32 + hdx as f32 * alpha,
            neck.y as f32 + hdy as f32 * alpha,
        );
        capsules.push((p1, p2, r_neck, r_head, t_neck, 0.0));
        head_positions.push(p2);
    } else {
        let p1a = vec2(neck.x as f32, neck.y as f32);
        let p2a = vec2(
            neck.x as f32 + hdx as f32 * alpha,
            neck.y as f32 + hdy as f32 * alpha,
        );
        capsules.push((p1a, p2a, r_neck, r_head, t_neck, 0.0));
        head_positions.push(p2a);

        let p1b = vec2(head.x as f32 - hdx as f32, head.y as f32 - hdy as f32);
        let p2b = vec2(
            head.x as f32 - hdx as f32 * (1.0 - alpha),
            head.y as f32 - hdy as f32 * (1.0 - alpha),
        );
        capsules.push((p1b, p2b, r_neck, r_head, t_neck, 0.0));
        head_positions.push(p2b);
    }

    let (head_col, tail_col, glow_col) = if game.ai_enabled {
        (
            Color::from_rgba(192, 132, 252, 255),
            Color::from_rgba(56, 189, 248, 255),
            Color::from_rgba(167, 139, 250, 42),
        )
    } else if game.boosting {
        (
            Color::from_rgba(56, 189, 248, 255),
            Color::from_rgba(14, 116, 144, 255),
            Color::from_rgba(56, 189, 248, 42),
        )
    } else if game.combo >= 4 {
        (
            Color::from_rgba(52, 211, 153, 255),
            Color::from_rgba(245, 158, 11, 255),
            Color::from_rgba(251, 191, 36, 36),
        )
    } else {
        (
            Color::from_rgba(52, 211, 153, 255),
            Color::from_rgba(13, 148, 136, 255),
            Color::from_rgba(16, 185, 129, 32),
        )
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
        let col = lerp_color(head_col, tail_col, (t1 + t2) * 0.5);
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
        let a = (1.0 - (t1 + t2) * 0.4) * 0.25;
        draw_tapered_capsule(
            layout.grid_center(g1.x, g1.y) + highlight_offset,
            layout.grid_center(g2.x, g2.y) + highlight_offset,
            r1 * 0.36,
            r2 * 0.36,
            with_alpha(WHITE, a),
        );
    }

    let dir_vec = vec2(hdx as f32, hdy as f32).normalize_or_zero();
    let perp_vec = vec2(-dir_vec.y, dir_vec.x);

    let food_target = game
        .bonus_food
        .as_ref()
        .map(|b| vec2(b.pos.x as f32, b.pos.y as f32))
        .or_else(|| game.food.map(|f| vec2(f.x as f32, f.y as f32)));

    for hpos in head_positions {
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
            let tongue_col = Color::from_rgba(251, 113, 133, 240);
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
        for sign in [-1.0f32, 1.0] {
            let eye_pos = hc + dir_vec * (r_head * 0.28) + perp_vec * (sign * r_head * 0.52);
            draw_circle(
                eye_pos.x,
                eye_pos.y,
                eye_r,
                Color::from_rgba(241, 245, 249, 255),
            );

            if game.state == GameState::GameOver {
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

fn draw_hud(game: &Game, layout: &BoardLayout, audio: &AudioBank) {
    let text_main = Color::from_rgba(241, 245, 249, 255);
    let text_muted = Color::from_rgba(148, 163, 184, 255);
    let top_y = (layout.origin_y - 20.0).max(34.0);

    draw_text(
        &format!("SCORE  {}", game.score),
        layout.origin_x,
        top_y,
        28.0,
        text_main,
    );

    let cx = layout.origin_x + layout.board_w / 2.0;
    if game.combo >= 2 && game.combo_timer > 0.0 {
        let bar_w = 116.0;
        let bar_h = 5.0;
        let frac = (game.combo_timer / COMBO_WINDOW).clamp(0.0, 1.0);
        let col = if game.combo >= 4 {
            Color::from_rgba(251, 191, 36, 255)
        } else {
            Color::from_rgba(52, 211, 153, 255)
        };

        draw_centered_text(
            &format!("COMBO x{}", game.combo),
            cx,
            top_y - 10.0,
            22.0,
            col,
        );
        draw_rectangle(
            cx - bar_w / 2.0,
            top_y + 4.0,
            bar_w,
            bar_h,
            Color::from_rgba(30, 41, 59, 255),
        );
        draw_rectangle(cx - bar_w / 2.0, top_y + 4.0, bar_w * frac, bar_h, col);
    } else {
        let ai_badge = if game.ai_enabled { "  |  AI AUTO" } else { "" };
        let mode_tag = format!(
            "{}  |  {}{}",
            game.speed_preset.label(),
            game.wall_mode.short_label(),
            ai_badge
        );
        let col = if game.ai_enabled {
            Color::from_rgba(192, 132, 252, 240)
        } else {
            Color::from_rgba(100, 116, 139, 255)
        };
        draw_centered_text(&mode_tag, cx, top_y - 6.0, 18.0, col);
    }

    let mute_tag = if audio.muted { " [MUTE]" } else { "" };
    let best_label = format!("BEST  {}{}", game.best_score, mute_tag);
    let dims = measure_text(&best_label, None, 26, 1.0);
    draw_text(
        &best_label,
        layout.origin_x + layout.board_w - dims.width,
        top_y,
        26.0,
        text_muted,
    );
}

fn draw_footer(game: &Game, layout: &BoardLayout, audio: &AudioBank) {
    let cx = layout.origin_x + layout.board_w / 2.0;
    let y = (layout.origin_y + layout.board_h + 24.0).min(screen_height() - 10.0);
    let boost_hint = if game.ai_enabled {
        "[SHIFT] 3.5x FAST"
    } else {
        "[SHIFT] BOOST"
    };
    let line = format!(
        "[B] AI: {}   |   [F] FX: {}   |   {}   |   [M] SOUND: {}",
        if game.ai_enabled { "ON" } else { "OFF" },
        game.postfx_mode.label(),
        boost_hint,
        if audio.muted { "OFF" } else { "ON" }
    );
    draw_centered_text(&line, cx, y, 16.0, Color::from_rgba(120, 135, 160, 220));
}

fn draw_state_overlay(game: &Game, layout: &BoardLayout, audio: &AudioBank) {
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
                Color::from_rgba(10, 14, 22, 204),
            );
            draw_centered_text(
                "NEON SNAKE",
                cx,
                cy - 110.0,
                50.0,
                Color::from_rgba(52, 211, 153, 255),
            );
            draw_centered_text(
                &format!("[1/2/3]  SPEED: {}", game.speed_preset.label()),
                cx,
                cy - 42.0,
                22.0,
                Color::from_rgba(226, 232, 240, 255),
            );
            draw_centered_text(
                &format!("[TAB]    WALLS: {}", game.wall_mode.label()),
                cx,
                cy - 8.0,
                22.0,
                if game.wall_mode == WallMode::Portal {
                    Color::from_rgba(56, 189, 248, 255)
                } else {
                    Color::from_rgba(251, 113, 133, 255)
                },
            );
            draw_centered_text(
                &format!(
                    "[B]      AUTOPILOT: {}",
                    if game.ai_enabled { "ON" } else { "OFF" }
                ),
                cx,
                cy + 26.0,
                22.0,
                if game.ai_enabled {
                    Color::from_rgba(192, 132, 252, 255)
                } else {
                    Color::from_rgba(148, 163, 184, 255)
                },
            );
            draw_centered_text(
                &format!("[F]      POST-FX: {}", game.postfx_mode.label()),
                cx,
                cy + 60.0,
                22.0,
                Color::from_rgba(94, 234, 212, 255),
            );
            draw_centered_text(
                &format!("[M]      SOUND: {}", if audio.muted { "OFF" } else { "ON" }),
                cx,
                cy + 94.0,
                22.0,
                Color::from_rgba(148, 163, 184, 255),
            );
            draw_centered_text(
                "PRESS SPACE OR ENTER TO PLAY",
                cx,
                cy + 148.0,
                24.0,
                Color::from_rgba(250, 204, 21, 255),
            );
        }
        GameState::Paused => {
            draw_simple_overlay(
                layout,
                "PAUSED",
                "SPACE / P - resume   |   R - restart   |   TAB - menu",
                Color::from_rgba(250, 204, 21, 255),
            );
        }
        GameState::GameOver => {
            draw_simple_overlay(
                layout,
                "GAME OVER",
                &format!(
                    "SCORE: {}   |   SPACE / R - retry   |   TAB - menu",
                    game.score
                ),
                Color::from_rgba(248, 113, 113, 255),
            );
        }
        GameState::Won => {
            draw_simple_overlay(
                layout,
                "PERFECT VICTORY!",
                &format!("FINAL SCORE: {}   |   SPACE - play again", game.score),
                Color::from_rgba(52, 211, 153, 255),
            );
        }
    }
}

fn draw_simple_overlay(layout: &BoardLayout, title: &str, subtitle: &str, title_color: Color) {
    draw_rectangle(
        layout.origin_x,
        layout.origin_y,
        layout.board_w,
        layout.board_h,
        Color::from_rgba(10, 14, 22, 198),
    );
    let cx = layout.origin_x + layout.board_w / 2.0;
    let cy = layout.origin_y + layout.board_h / 2.0;

    draw_centered_text(title, cx, cy - 20.0, 46.0, title_color);
    draw_centered_text(
        subtitle,
        cx,
        cy + 28.0,
        20.0,
        Color::from_rgba(226, 232, 240, 255),
    );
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
    let steps = ((frac * 36.0).ceil() as usize).max(2);
    let start_angle = -TAU / 4.0;
    let sweep = TAU * frac;

    let mut prev = vec2(
        cx + radius * start_angle.cos(),
        cy + radius * start_angle.sin(),
    );
    for i in 1..=steps {
        let a = start_angle + sweep * (i as f32 / steps as f32);
        let curr = vec2(cx + radius * a.cos(), cy + radius * a.sin());
        draw_line(prev.x, prev.y, curr.x, curr.y, thickness, color);
        prev = curr;
    }
}
