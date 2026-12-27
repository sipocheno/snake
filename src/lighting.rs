use macroquad::prelude::*;

use crate::map::GameMap;
use crate::theme::ThemePalette;
use crate::types::{BoardLayout, GRID_HEIGHT, GRID_WIDTH, TOTAL_CELLS};

const SDF_SCALE: usize = 4;
const SDF_W: usize = GRID_WIDTH as usize * SDF_SCALE;
const SDF_H: usize = GRID_HEIGHT as usize * SDF_SCALE;

pub const MAX_LIGHTS: usize = 6;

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

uniform sampler2D Texture;
uniform vec3 u_tile_a;
uniform vec3 u_tile_b;
uniform vec3 u_ambient;
uniform float u_has_obstacles;

uniform vec4 u_l0_geom;
uniform vec3 u_l0_col;
uniform vec4 u_l1_geom;
uniform vec3 u_l1_col;
uniform vec4 u_l2_geom;
uniform vec3 u_l2_col;
uniform vec4 u_l3_geom;
uniform vec3 u_l3_col;
uniform vec4 u_l4_geom;
uniform vec3 u_l4_col;
uniform vec4 u_l5_geom;
uniform vec3 u_l5_col;

float sample_sdf(vec2 gp) {
    // Точный clamp по половине текселя 80x80 (0.5 / 80.0 = 0.00625)
    vec2 suv = clamp(gp / vec2(20.0, 20.0), vec2(0.00625), vec2(0.99375));
    float enc = texture2D(Texture, suv).r;
    return enc * 10.0 - 2.0;
}

float cast_shadow(vec2 ro, vec2 light_pos) {
    vec2 to_light = light_pos - ro;
    float max_dist = length(to_light);
    if (max_dist < 0.08) {
        return 1.0;
    }
    vec2 rd = to_light / max_dist;
    float t = 0.14;
    float shadow = 1.0;

    for (int i = 0; i < 24; i++) {
        if (t >= max_dist - 0.14) {
            break;
        }
        float d = sample_sdf(ro + rd * t);
        if (d < 0.015) {
            return 0.07;
        }
        shadow = min(shadow, clamp(5.5 * d / t, 0.07, 1.0));
        t += max(d * 0.86, 0.09);
    }
    return shadow;
}

vec3 eval_light(vec2 gp, vec4 geom, vec3 lcol) {
    float intensity = geom.w;
    if (intensity <= 0.001) {
        return vec3(0.0);
    }
    float radius = max(geom.z, 0.001);
    float dist = length(geom.xy - gp);
    if (dist >= radius) {
        return vec3(0.0);
    }

    float norm = 1.0 - dist / radius;
    float atten = norm * norm;
    float shadow = 1.0;
    if (u_has_obstacles > 0.5) {
        shadow = cast_shadow(gp, geom.xy);
    }
    return lcol * (atten * intensity * shadow);
}

void main() {
    vec2 gp = uv * vec2(20.0, 20.0);
    vec2 cell = floor(gp);
    float chk = mod(cell.x + cell.y, 2.0);
    vec3 albedo = mix(u_tile_a, u_tile_b, chk);

    float d_here = sample_sdf(gp);
    if (u_has_obstacles > 0.5 && d_here <= 0.0) {
        gl_FragColor = vec4(albedo * 0.45, 1.0);
        return;
    }

    float ao = 1.0;
    if (u_has_obstacles > 0.5) {
        ao = smoothstep(0.0, 0.72, d_here) * 0.40 + 0.60;
    }

    vec3 light = u_ambient * ao;
    light += eval_light(gp, u_l0_geom, u_l0_col);
    light += eval_light(gp, u_l1_geom, u_l1_col);
    light += eval_light(gp, u_l2_geom, u_l2_col);
    light += eval_light(gp, u_l3_geom, u_l3_col);
    light += eval_light(gp, u_l4_geom, u_l4_col);
    light += eval_light(gp, u_l5_geom, u_l5_col);

    vec3 col = albedo * (vec3(0.70) + light * 0.95) + light * 0.24;
    gl_FragColor = vec4(col, 1.0);
}
"#;

#[derive(Clone, Copy, Debug)]
pub struct Light2D {
    pub pos: Vec2,
    pub radius: f32,
    pub intensity: f32,
    pub color: Color,
}

impl Default for Light2D {
    fn default() -> Self {
        Self {
            pos: Vec2::ZERO,
            radius: 1.0,
            intensity: 0.0,
            color: BLACK,
        }
    }
}

pub struct Lighting2D {
    sdf_tex: Texture2D,
    has_obstacles: bool,
    synced_version: u64,
    last_obstacles: [bool; TOTAL_CELLS],
    material: Option<Material>,
}

impl Lighting2D {
    pub fn new(map: &GameMap, map_version: u64) -> Self {
        let (img, has_obstacles) = bake_sdf_image(&map.obstacles);
        let sdf_tex = Texture2D::from_image(&img);
        sdf_tex.set_filter(FilterMode::Linear);
        let material = compile_lighting_material();
        Self {
            sdf_tex,
            has_obstacles,
            synced_version: map_version,
            last_obstacles: map.obstacles,
            material,
        }
    }

    /// Обновляет SDF-текстуру на месте только при реальном изменении твёрдых препятствий
    /// (активные лазеры являются источниками света, а не глухими теневыми блоками).
    pub fn sync_map(&mut self, map: &GameMap, map_version: u64) {
        if map_version != self.synced_version {
            self.synced_version = map_version;
            if map.obstacles != self.last_obstacles {
                let (img, has_obs) = bake_sdf_image(&map.obstacles);
                self.sdf_tex.update(&img);
                self.has_obstacles = has_obs;
                self.last_obstacles = map.obstacles;
            }
        }
    }

    pub fn sdf_texture(&self) -> &Texture2D {
        &self.sdf_tex
    }

    pub fn draw_lit_floor(
        &self,
        layout: &BoardLayout,
        palette: &ThemePalette,
        lights: &[Light2D; MAX_LIGHTS],
        enabled: bool,
    ) {
        let Some(mat) = &self.material else {
            draw_plain_checkerboard(layout, palette);
            return;
        };
        if !enabled {
            draw_plain_checkerboard(layout, palette);
            return;
        }

        mat.set_uniform("u_tile_a", to_vec3(palette.tile_a));
        mat.set_uniform("u_tile_b", to_vec3(palette.tile_b));
        mat.set_uniform("u_ambient", to_vec3(palette.ambient_light));
        mat.set_uniform(
            "u_has_obstacles",
            if self.has_obstacles { 1.0f32 } else { 0.0f32 },
        );

        let geom_names = [
            "u_l0_geom",
            "u_l1_geom",
            "u_l2_geom",
            "u_l3_geom",
            "u_l4_geom",
            "u_l5_geom",
        ];
        let col_names = [
            "u_l0_col", "u_l1_col", "u_l2_col", "u_l3_col", "u_l4_col", "u_l5_col",
        ];

        for ((l, geom_name), col_name) in lights.iter().zip(geom_names).zip(col_names) {
            mat.set_uniform(geom_name, vec4(l.pos.x, l.pos.y, l.radius, l.intensity));
            mat.set_uniform(col_name, to_vec3(l.color));
        }

        gl_use_material(mat);
        draw_texture_ex(
            &self.sdf_tex,
            layout.origin_x,
            layout.origin_y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(layout.board_w, layout.board_h)),
                ..Default::default()
            },
        );
        gl_use_default_material();
    }
}

fn compile_lighting_material() -> Option<Material> {
    let mut uniforms = vec![
        UniformDesc::new("u_tile_a", UniformType::Float3),
        UniformDesc::new("u_tile_b", UniformType::Float3),
        UniformDesc::new("u_ambient", UniformType::Float3),
        UniformDesc::new("u_has_obstacles", UniformType::Float1),
    ];

    for i in 0..MAX_LIGHTS {
        uniforms.push(UniformDesc::new(
            &format!("u_l{i}_geom"),
            UniformType::Float4,
        ));
        uniforms.push(UniformDesc::new(
            &format!("u_l{i}_col"),
            UniformType::Float3,
        ));
    }

    load_material(
        ShaderSource::Glsl {
            vertex: VERTEX_SHADER,
            fragment: FRAGMENT_SHADER,
        },
        MaterialParams {
            uniforms,
            ..Default::default()
        },
    )
    .ok()
}

fn bake_sdf_image(obstacles: &[bool; TOTAL_CELLS]) -> (Image, bool) {
    let mut obs_centers: Vec<(f32, f32)> = Vec::new();
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let idx = (y * GRID_WIDTH + x) as usize;
            if obstacles[idx] {
                obs_centers.push((x as f32 + 0.5, y as f32 + 0.5));
            }
        }
    }

    let mut img = Image::gen_image_color(SDF_W as u16, SDF_H as u16, WHITE);
    let has_obstacles = !obs_centers.is_empty();

    if has_obstacles {
        let inv_scale = 1.0 / SDF_SCALE as f32;
        for py in 0..SDF_H {
            let gy = (py as f32 + 0.5) * inv_scale;
            for px in 0..SDF_W {
                let gx = (px as f32 + 0.5) * inv_scale;
                let mut min_sd = 100.0f32;

                for &(cx, cy) in &obs_centers {
                    let dx = (gx - cx).abs() - 0.5;
                    let dy = (gy - cy).abs() - 0.5;
                    let outside = vec2(dx.max(0.0), dy.max(0.0)).length();
                    let inside = dx.max(dy).min(0.0);
                    let sd = outside + inside;
                    if sd < min_sd {
                        min_sd = sd;
                    }
                }

                let enc = ((min_sd + 2.0) / 10.0).clamp(0.0, 1.0);
                img.set_pixel(px as u32, py as u32, Color::new(enc, enc, enc, 1.0));
            }
        }
    }

    (img, has_obstacles)
}

fn draw_plain_checkerboard(layout: &BoardLayout, palette: &ThemePalette) {
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let c = if (x + y) % 2 == 0 {
                palette.tile_a
            } else {
                palette.tile_b
            };
            draw_rectangle(
                layout.origin_x + x as f32 * layout.cell,
                layout.origin_y + y as f32 * layout.cell,
                layout.cell,
                layout.cell,
                c,
            );
        }
    }
}

fn to_vec3(c: Color) -> Vec3 {
    vec3(c.r, c.g, c.b)
}
