use macroquad::prelude::*;

use crate::types::{BoardLayout, GRID_HEIGHT, GRID_WIDTH, lerp_color, with_alpha};

const SUBDIV: usize = 2;
const COLS: usize = GRID_WIDTH as usize * SUBDIV + 1;
const ROWS: usize = GRID_HEIGHT as usize * SUBDIV + 1;
const NODE_COUNT: usize = COLS * ROWS;

const K_ANCHOR: f32 = 54.0;
const K_SPRING: f32 = 42.0;
const DAMPING: f32 = 5.6;
const MAX_DISPLACEMENT: f32 = 1.05;

struct SpringNode {
    pos: Vec2,
    vel: Vec2,
    anchor: Vec2,
    inv_mass: f32,
}

pub struct SpringGrid {
    nodes: Vec<SpringNode>,
    forces: Vec<Vec2>,
}

impl SpringGrid {
    pub fn new() -> Self {
        let mut nodes = Vec::with_capacity(NODE_COUNT);
        let step = 1.0 / SUBDIV as f32;

        for r in 0..ROWS {
            for c in 0..COLS {
                let p = vec2(c as f32 * step, r as f32 * step);
                let is_border = r == 0 || r == ROWS - 1 || c == 0 || c == COLS - 1;
                nodes.push(SpringNode {
                    pos: p,
                    vel: Vec2::ZERO,
                    anchor: p,
                    inv_mass: if is_border { 0.0 } else { 1.0 },
                });
            }
        }

        Self {
            nodes,
            forces: vec![Vec2::ZERO; NODE_COUNT],
        }
    }

    pub fn reset(&mut self) {
        for n in &mut self.nodes {
            n.pos = n.anchor;
            n.vel = Vec2::ZERO;
        }
    }

    /// Радиальный импульс в координатах сетки `[0..20]`.
    /// Положительный `force` — взрыв наружу, отрицательный — втягивание (портал).
    pub fn apply_explosive_force(&mut self, center: Vec2, force: f32, radius: f32) {
        let r2 = radius * radius;
        for n in &mut self.nodes {
            if n.inv_mass == 0.0 {
                continue;
            }
            let diff = n.pos - center;
            let d2 = diff.length_squared();
            if d2 < r2 && d2 > 0.0001 {
                let dist = d2.sqrt();
                let falloff = (1.0 - dist / radius).powf(1.4);
                let impulse = (diff / dist) * (force * falloff);
                n.vel += impulse * n.inv_mass;
            }
        }
    }

    /// Направленная волна (кильватер за головой и ускорением змейки).
    pub fn apply_directional_force(&mut self, center: Vec2, dir_force: Vec2, radius: f32) {
        let r2 = radius * radius;
        for n in &mut self.nodes {
            if n.inv_mass == 0.0 {
                continue;
            }
            let d2 = (n.pos - center).length_squared();
            if d2 < r2 {
                let falloff = (1.0 - d2.sqrt() / radius).powf(1.3);
                n.vel += dir_force * (falloff * n.inv_mass);
            }
        }
    }

    pub fn update(&mut self, dt: f32) {
        let dt = dt.min(0.033);
        let sub_dt = dt * 0.5;
        let rest = 1.0 / SUBDIV as f32;

        for _ in 0..2 {
            self.forces.fill(Vec2::ZERO);

            // 1. Возврат к узлу покоя
            for (i, n) in self.nodes.iter().enumerate() {
                if n.inv_mass > 0.0 {
                    self.forces[i] += (n.anchor - n.pos) * K_ANCHOR;
                }
            }

            // 2. Структурные пружины (горизонтальные и вертикальные)
            for r in 0..ROWS {
                for c in 0..COLS {
                    let i = r * COLS + c;
                    if c + 1 < COLS {
                        let j = i + 1;
                        let delta = self.nodes[j].pos - self.nodes[i].pos;
                        let f = (delta - vec2(rest, 0.0)) * K_SPRING;
                        self.forces[i] += f;
                        self.forces[j] -= f;
                    }
                    if r + 1 < ROWS {
                        let j = i + COLS;
                        let delta = self.nodes[j].pos - self.nodes[i].pos;
                        let f = (delta - vec2(0.0, rest)) * K_SPRING;
                        self.forces[i] += f;
                        self.forces[j] -= f;
                    }
                }
            }

            // 3. Интегрирование с экспоненциальным затуханием
            let damp = (-DAMPING * sub_dt).exp();
            for (i, n) in self.nodes.iter_mut().enumerate() {
                if n.inv_mass == 0.0 {
                    continue;
                }
                n.vel += self.forces[i] * (n.inv_mass * sub_dt);
                n.vel *= damp;
                n.pos += n.vel * sub_dt;

                let offset = n.pos - n.anchor;
                if offset.length_squared() > MAX_DISPLACEMENT * MAX_DISPLACEMENT {
                    n.pos = n.anchor + offset.normalize() * MAX_DISPLACEMENT;
                    n.vel *= 0.6;
                }
            }
        }
    }

    pub fn draw(&self, layout: &BoardLayout, base_col: Color, hot_col: Color) {
        let to_screen = |p: Vec2| -> Vec2 {
            vec2(
                layout.origin_x + p.x * layout.cell,
                layout.origin_y + p.y * layout.cell,
            )
        };

        // Горизонтальные линии по границам клеток с плавным изгибом через подузлы
        for r in (0..ROWS).step_by(SUBDIV) {
            for c in 0..COLS - 1 {
                let a = &self.nodes[r * COLS + c];
                let b = &self.nodes[r * COLS + c + 1];
                draw_spring_segment(a, b, to_screen, base_col, hot_col);
            }
        }

        // Вертикальные линии по границам клеток
        for c in (0..COLS).step_by(SUBDIV) {
            for r in 0..ROWS - 1 {
                let a = &self.nodes[r * COLS + c];
                let b = &self.nodes[(r + 1) * COLS + c];
                draw_spring_segment(a, b, to_screen, base_col, hot_col);
            }
        }
    }
}

fn draw_spring_segment(
    a: &SpringNode,
    b: &SpringNode,
    to_screen: impl Fn(Vec2) -> Vec2,
    base_col: Color,
    hot_col: Color,
) {
    let disp = ((a.pos - a.anchor).length() + (b.pos - b.anchor).length()) * 0.5;
    let energy = (disp * 2.6).clamp(0.0, 1.0);

    let col = lerp_color(
        base_col,
        with_alpha(hot_col, (base_col.a + 0.65 * energy).min(0.95)),
        energy,
    );
    let thickness = 1.0 + energy * 1.4;
    let p1 = to_screen(a.pos);
    let p2 = to_screen(b.pos);
    draw_line(p1.x, p1.y, p2.x, p2.y, thickness, col);
}
