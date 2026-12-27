use macroquad::prelude::*;

use crate::theme::ThemePalette;
use crate::types::{BoardLayout, ThemeId};

const VERTEX_SHADER: &str = r#"#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;

varying vec2 uv;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
}
"#;

const FRAGMENT_SHADER: &str = r#"#version 100
precision highp float;

varying vec2 uv;

uniform vec4 u_uv_rect;
uniform float u_time;
uniform float u_theme;
uniform float u_heat;
uniform float u_beat;
uniform vec3 u_bg;
uniform vec3 u_accent;
uniform vec3 u_accent2;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

void main() {
    vec2 suv = u_uv_rect.xy + uv * u_uv_rect.zw;
    vec2 c = suv * 2.0 - 1.0;
    float pulse = 0.08 + u_heat * 0.16 + u_beat * 0.14;
    vec3 col = u_bg;

    if (u_theme < 0.5) {
        // CyberNeon: перспективная сетка кибер-горизонта + мягкое свечение
        float horizon = 0.52;
        float dy = abs(suv.y - horizon) + 0.055;
        vec2 gp = vec2((suv.x - 0.5) / dy * 1.65, 1.15 / dy + u_time * (0.85 + u_heat * 0.8));
        vec2 g = abs(fract(gp - 0.5) - 0.5);
        float line = smoothstep(0.08, 0.0, min(g.x, g.y));
        float glow = exp(-abs(suv.y - horizon) * 6.5);
        col += mix(u_accent, u_accent2, suv.x) * line * (0.11 + pulse * 0.42) * smoothstep(0.02, 0.28, dy);
        col += u_accent2 * glow * (0.10 + u_beat * 0.10 + u_heat * 0.08);
    } else if (u_theme < 1.5) {
        // Synthwave: ретро-волны горизонта и полосы заката
        float wave = sin(suv.x * 12.0 + u_time * 1.4) * 0.025 + sin(suv.x * 26.0 - u_time * 2.2) * 0.012;
        float band = smoothstep(0.018, 0.0, abs(fract((suv.y + wave) * 9.0 - u_time * 0.18) - 0.5));
        float sun_d = length(vec2((suv.x - 0.5) * 1.2, suv.y - 0.28));
        float sun = smoothstep(0.36, 0.12, sun_d) * (0.55 + 0.45 * sin(suv.y * 85.0));
        col += u_accent * band * (0.09 + pulse * 0.35);
        col += mix(u_accent, u_accent2, suv.y) * sun * (0.14 + u_beat * 0.10);
    } else if (u_theme < 2.5) {
        // Matrix: процедурный цифровой дождь
        float cols = 38.0;
        float col_id = floor(suv.x * cols);
        float speed = 0.35 + hash21(vec2(col_id, 1.0)) * 0.85 + u_heat * 0.35;
        float drop = fract(suv.y * 1.5 - u_time * speed + hash21(vec2(col_id, 7.3)));
        float cell_y = floor((suv.y * 28.0) - u_time * speed * 14.0);
        float glyph = step(0.45, hash21(vec2(col_id, cell_y)));
        float trail = pow(1.0 - drop, 4.5) * glyph;
        float head = smoothstep(0.06, 0.0, drop);
        float x_mask = smoothstep(0.48, 0.12, abs(fract(suv.x * cols) - 0.5));
        col += u_accent * trail * x_mask * (0.20 + pulse * 0.55);
        col += u_accent2 * head * x_mask * (0.18 + u_beat * 0.16);
    } else if (u_theme < 3.5) {
        // Gruvbox: тёплые топографические волны
        float v = sin(c.x * 5.0 + u_time * 0.55) * cos(c.y * 5.0 - u_time * 0.42);
        float contour = smoothstep(0.08, 0.0, abs(fract(v * 3.5 + u_heat * 0.8) - 0.5));
        float rad = exp(-dot(c, c) * 0.9);
        col += mix(u_accent, u_accent2, 0.5 + 0.5 * v) * contour * (0.09 + pulse * 0.30);
        col += u_accent * rad * (0.06 + u_beat * 0.06);
    } else {
        // GameBoy: матричная ЖК-сетка с диагональным переливом
        vec2 px = fract(suv * vec2(72.0, 72.0));
        float dot_m = smoothstep(0.14, 0.0, min(px.x, px.y));
        float sweep = 0.5 + 0.5 * sin((suv.x + suv.y) * 14.0 - u_time * 2.0);
        col += u_accent * dot_m * (0.06 + sweep * 0.06 + u_beat * 0.05);
    }

    // Мягкая виньетка к краям окна
    float vig = 1.0 - smoothstep(0.55, 1.38, length(c)) * 0.34;
    gl_FragColor = vec4(col * vig, 1.0);
}
"#;

pub struct Backdrop {
    white_tex: Texture2D,
    material: Option<Material>,
}

impl Default for Backdrop {
    fn default() -> Self {
        Self::new()
    }
}

impl Backdrop {
    pub fn new() -> Self {
        let img = Image::gen_image_color(2, 2, WHITE);
        let white_tex = Texture2D::from_image(&img);
        white_tex.set_filter(FilterMode::Linear);

        let material = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX_SHADER,
                fragment: FRAGMENT_SHADER,
            },
            MaterialParams {
                uniforms: vec![
                    UniformDesc::new("u_uv_rect", UniformType::Float4),
                    UniformDesc::new("u_time", UniformType::Float1),
                    UniformDesc::new("u_theme", UniformType::Float1),
                    UniformDesc::new("u_heat", UniformType::Float1),
                    UniformDesc::new("u_beat", UniformType::Float1),
                    UniformDesc::new("u_bg", UniformType::Float3),
                    UniformDesc::new("u_accent", UniformType::Float3),
                    UniformDesc::new("u_accent2", UniformType::Float3),
                ],
                ..Default::default()
            },
        )
        .ok();

        Self {
            white_tex,
            material,
        }
    }

    pub fn draw_fullscreen(
        &self,
        theme: ThemeId,
        pal: &ThemePalette,
        time: f32,
        combo_heat: f32,
        beat: f32,
    ) {
        let sw = screen_width().max(1.0);
        let sh = screen_height().max(1.0);
        self.draw_rect(
            Rect::new(0.0, 0.0, sw, sh),
            sw,
            sh,
            theme,
            pal,
            time,
            combo_heat,
            beat,
        );
    }

    /// Бесшовно перерисовывает 4 области вокруг игрового поля, маскируя выступающие за рамку сегменты.
    pub fn draw_border_mask(
        &self,
        layout: &BoardLayout,
        theme: ThemeId,
        pal: &ThemePalette,
        time: f32,
        combo_heat: f32,
        beat: f32,
    ) {
        let sw = screen_width().max(1.0);
        let sh = screen_height().max(1.0);
        let m = 48.0;
        let strips = [
            Rect::new(-m, -m, sw + m * 2.0, layout.origin_y + m),
            Rect::new(
                -m,
                layout.origin_y + layout.board_h,
                sw + m * 2.0,
                sh - (layout.origin_y + layout.board_h) + m,
            ),
            Rect::new(-m, layout.origin_y, layout.origin_x + m, layout.board_h),
            Rect::new(
                layout.origin_x + layout.board_w,
                layout.origin_y,
                sw - (layout.origin_x + layout.board_w) + m,
                layout.board_h,
            ),
        ];
        for r in strips {
            if r.w > 0.0 && r.h > 0.0 {
                self.draw_rect(r, sw, sh, theme, pal, time, combo_heat, beat);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_rect(
        &self,
        rect: Rect,
        sw: f32,
        sh: f32,
        theme: ThemeId,
        pal: &ThemePalette,
        time: f32,
        combo_heat: f32,
        beat: f32,
    ) {
        let Some(mat) = &self.material else {
            draw_rectangle(rect.x, rect.y, rect.w, rect.h, pal.bg);
            return;
        };

        let uv_rect = vec4(rect.x / sw, rect.y / sh, rect.w / sw, rect.h / sh);
        mat.set_uniform("u_uv_rect", uv_rect);
        mat.set_uniform("u_time", time);
        mat.set_uniform("u_theme", theme.index() as f32);
        mat.set_uniform("u_heat", combo_heat);
        mat.set_uniform("u_beat", beat);
        mat.set_uniform("u_bg", vec3(pal.bg.r, pal.bg.g, pal.bg.b));
        mat.set_uniform(
            "u_accent",
            vec3(
                pal.frame_portal_a.r,
                pal.frame_portal_a.g,
                pal.frame_portal_a.b,
            ),
        );
        mat.set_uniform(
            "u_accent2",
            vec3(pal.combo_accent.r, pal.combo_accent.g, pal.combo_accent.b),
        );

        gl_use_material(mat);
        draw_texture_ex(
            &self.white_tex,
            rect.x,
            rect.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(rect.w, rect.h)),
                ..Default::default()
            },
        );
        gl_use_default_material();
    }
}
