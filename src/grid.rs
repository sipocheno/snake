use glam::{Vec2, vec2};

use crate::types::{BoardLayout, Color, GRID_HEIGHT, GRID_WIDTH, lerp_color, with_alpha};

const SUBDIV: usize = 2;
const COLS: usize = GRID_WIDTH as usize * SUBDIV + 1;
const ROWS: usize = GRID_HEIGHT as usize * SUBDIV + 1;
const NODE_COUNT: usize = COLS * ROWS;

const K_ANCHOR: f32 = 54.0;
const K_SPRING: f32 = 42.0;
const DAMPING: f32 = 5.6;
const MAX_DISPLACEMENT: f32 = 1.05;
const SLEEP_EPS_SQ: f32 = 1.0e-5;

struct SpringNode {
    pos: Vec2,
    vel: Vec2,
    anchor: Vec2,
    inv_mass: f32,
}

pub struct SpringGrid {
    nodes: Vec<SpringNode>,
    forces: Vec<Vec2>,
    disp_cache: Vec<f32>,
    active: bool,
}

impl Default for SpringGrid {
    fn default() -> Self {
        Self::new()
    }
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
            disp_cache: vec![0.0; NODE_COUNT],
            active: false,
        }
    }

    pub fn reset(&mut self) {
        for n in &mut self.nodes {
            n.pos = n.anchor;
            n.vel = Vec2::ZERO;
        }
        self.disp_cache.fill(0.0);
        self.active = false;
    }

    pub fn apply_explosive_force(&mut self, center: Vec2, force: f32, radius: f32) {
        let r2 = radius * radius;
        let mut touched = false;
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
                touched = true;
            }
        }
        if touched {
            self.active = true;
        }
    }

    pub fn apply_directional_force(&mut self, center: Vec2, dir_force: Vec2, radius: f32) {
        let r2 = radius * radius;
        let mut touched = false;
        for n in &mut self.nodes {
            if n.inv_mass == 0.0 {
                continue;
            }
            let d2 = (n.pos - center).length_squared();
            if d2 < r2 {
                let falloff = (1.0 - d2.sqrt() / radius).powf(1.3);
                n.vel += dir_force * (falloff * n.inv_mass);
                touched = true;
            }
        }
        if touched {
            self.active = true;
        }
    }

    pub fn update(&mut self, dt: f32) {
        if !self.active {
            return;
        }

        let dt = dt.min(0.033);
        let sub_dt = dt * 0.5;
        let rest = 1.0 / SUBDIV as f32;
        let mut max_motion_sq = 0.0f32;

        for _ in 0..2 {
            self.forces.fill(Vec2::ZERO);

            for (i, n) in self.nodes.iter().enumerate() {
                if n.inv_mass > 0.0 {
                    self.forces[i] += (n.anchor - n.pos) * K_ANCHOR;
                }
            }

            for r in 0..ROWS {
                let row_base = r * COLS;
                for c in 0..COLS {
                    let i = row_base + c;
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

            let damp = (-DAMPING * sub_dt).exp();
            max_motion_sq = 0.0;
            for (i, n) in self.nodes.iter_mut().enumerate() {
                if n.inv_mass == 0.0 {
                    continue;
                }
                n.vel += self.forces[i] * (n.inv_mass * sub_dt);
                n.vel *= damp;
                n.pos += n.vel * sub_dt;

                let offset = n.pos - n.anchor;
                let off_sq = offset.length_squared();
                if off_sq > MAX_DISPLACEMENT * MAX_DISPLACEMENT {
                    n.pos = n.anchor + offset.normalize() * MAX_DISPLACEMENT;
                    n.vel *= 0.6;
                    max_motion_sq = max_motion_sq.max(MAX_DISPLACEMENT * MAX_DISPLACEMENT);
                } else {
                    max_motion_sq = max_motion_sq.max(off_sq + n.vel.length_squared() * 0.04);
                }
            }
        }

        if max_motion_sq < SLEEP_EPS_SQ {
            self.reset();
        } else {
            for (i, n) in self.nodes.iter().enumerate() {
                let d2 = (n.pos - n.anchor).length_squared();
                self.disp_cache[i] = if d2 > SLEEP_EPS_SQ { d2.sqrt() } else { 0.0 };
            }
        }
    }

    pub fn emit_lines(
        &self,
        layout: &BoardLayout,
        base_col: Color,
        hot_col: Color,
        mut draw_seg: impl FnMut(Vec2, Vec2, f32, Color),
    ) {
        if base_col.a <= 0.005 && !self.active {
            return;
        }
        if !self.active {
            for r in 0..=GRID_HEIGHT {
                let y = layout.origin_y + r as f32 * layout.cell;
                draw_seg(
                    vec2(layout.origin_x, y),
                    vec2(layout.origin_x + layout.board_w, y),
                    1.0,
                    base_col,
                );
            }
            for c in 0..=GRID_WIDTH {
                let x = layout.origin_x + c as f32 * layout.cell;
                draw_seg(
                    vec2(x, layout.origin_y),
                    vec2(x, layout.origin_y + layout.board_h),
                    1.0,
                    base_col,
                );
            }
            return;
        }

        let to_screen = |p: Vec2| -> Vec2 {
            vec2(
                layout.origin_x + p.x * layout.cell,
                layout.origin_y + p.y * layout.cell,
            )
        };

        for r in (0..ROWS).step_by(SUBDIV) {
            let row_base = r * COLS;
            let row_disturbed = (0..COLS).any(|c| self.disp_cache[row_base + c] > 0.0);
            if !row_disturbed {
                if base_col.a > 0.005 {
                    let p1 = to_screen(self.nodes[row_base].anchor);
                    let p2 = to_screen(self.nodes[row_base + COLS - 1].anchor);
                    draw_seg(p1, p2, 1.0, base_col);
                }
                continue;
            }
            for c in 0..COLS - 1 {
                let i = row_base + c;
                emit_spring_segment(
                    &self.nodes[i],
                    &self.nodes[i + 1],
                    self.disp_cache[i],
                    self.disp_cache[i + 1],
                    to_screen,
                    base_col,
                    hot_col,
                    &mut draw_seg,
                );
            }
        }

        for c in (0..COLS).step_by(SUBDIV) {
            let col_disturbed = (0..ROWS).any(|r| self.disp_cache[r * COLS + c] > 0.0);
            if !col_disturbed {
                if base_col.a > 0.005 {
                    let p1 = to_screen(self.nodes[c].anchor);
                    let p2 = to_screen(self.nodes[(ROWS - 1) * COLS + c].anchor);
                    draw_seg(p1, p2, 1.0, base_col);
                }
                continue;
            }
            for r in 0..ROWS - 1 {
                let i = r * COLS + c;
                let j = (r + 1) * COLS + c;
                emit_spring_segment(
                    &self.nodes[i],
                    &self.nodes[j],
                    self.disp_cache[i],
                    self.disp_cache[j],
                    to_screen,
                    base_col,
                    hot_col,
                    &mut draw_seg,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_spring_segment(
    a: &SpringNode,
    b: &SpringNode,
    da: f32,
    db: f32,
    to_screen: impl Fn(Vec2) -> Vec2,
    base_col: Color,
    hot_col: Color,
    draw_seg: &mut impl FnMut(Vec2, Vec2, f32, Color),
) {
    let disp = (da + db) * 0.5;
    let p1 = to_screen(a.pos);
    let p2 = to_screen(b.pos);

    if disp <= 0.0001 {
        if base_col.a > 0.005 {
            draw_seg(p1, p2, 1.0, base_col);
        }
        return;
    }

    let energy = (disp * 2.5).clamp(0.0, 1.0);
    let col = lerp_color(
        base_col,
        with_alpha(
            hot_col.hdr(1.0 + energy * 0.75),
            (base_col.a + 0.58 * energy).min(0.92),
        ),
        energy,
    );
    let thickness = 1.0 + energy * 1.4;
    draw_seg(p1, p2, thickness, col);
}
