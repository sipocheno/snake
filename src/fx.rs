use std::f32::consts::TAU;

use glam::{Vec2, vec2};

use crate::types::{Color, WHITE, lerp_color};

const MAX_PARTICLES: usize = 640;

pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub radius: f32,
    pub life: f32,
    pub max_life: f32,
    pub color: Color,
    pub stretch: bool,
}

pub struct Shockwave {
    pub pos: Vec2,
    pub radius: f32,
    pub max_radius: f32,
    pub life: f32,
    pub max_life: f32,
    pub color: Color,
}

pub struct FloatingText {
    pub pos: Vec2,
    pub text: String,
    pub life: f32,
    pub max_life: f32,
    pub color: Color,
    pub size: f32,
}

pub struct FxSystem {
    pub particles: Vec<Particle>,
    pub shockwaves: Vec<Shockwave>,
    pub popups: Vec<FloatingText>,
    pub shake: f32,
    pub flash_alpha: f32,
    pub flash_color: Color,
    /// Отдельный визуальный PRNG, чтобы FX никогда не влиял на детерминизм симуляции.
    rng: fastrand::Rng,
}

impl Default for FxSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl FxSystem {
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(192),
            shockwaves: Vec::with_capacity(16),
            popups: Vec::with_capacity(24),
            shake: 0.0,
            flash_alpha: 0.0,
            flash_color: WHITE,
            rng: fastrand::Rng::with_seed(0x517C_C1B7_2722_0A95),
        }
    }

    fn rand_range(&mut self, min: f32, max: f32) -> f32 {
        min + self.rng.f32() * (max - min)
    }

    pub fn spawn_burst(&mut self, pos: Vec2, count: usize, color: Color, max_speed: f32) {
        let room = MAX_PARTICLES.saturating_sub(self.particles.len());
        for _ in 0..count.min(room) {
            let angle = self.rand_range(0.0, TAU);
            let speed = self.rand_range(0.8, max_speed);
            let life = self.rand_range(0.28, 0.64);
            let radius = self.rand_range(0.07, 0.18);
            let tint = self.rand_range(0.0, 0.38);
            self.particles.push(Particle {
                pos,
                vel: vec2(angle.cos() * speed, angle.sin() * speed),
                radius,
                life,
                max_life: life,
                color: lerp_color(color, WHITE, tint),
                stretch: true,
            });
        }
    }

    pub fn spawn_directional_sparks(
        &mut self,
        pos: Vec2,
        dir: Vec2,
        count: usize,
        color: Color,
        max_speed: f32,
    ) {
        let room = MAX_PARTICLES.saturating_sub(self.particles.len());
        let base_angle = dir.y.atan2(dir.x);
        for _ in 0..count.min(room) {
            let angle = base_angle + self.rand_range(-0.65, 0.65);
            let speed = self.rand_range(1.4, max_speed);
            let life = self.rand_range(0.22, 0.46);
            let radius = self.rand_range(0.06, 0.14);
            let tint = self.rand_range(0.15, 0.5);
            self.particles.push(Particle {
                pos,
                vel: vec2(angle.cos() * speed, angle.sin() * speed),
                radius,
                life,
                max_life: life,
                color: lerp_color(color, WHITE, tint),
                stretch: true,
            });
        }
    }

    pub fn spawn_trail(&mut self, pos: Vec2, color: Color) {
        if self.particles.len() >= MAX_PARTICLES {
            return;
        }
        let ox = self.rand_range(-0.18, 0.18);
        let oy = self.rand_range(-0.18, 0.18);
        let vx = self.rand_range(-1.1, 1.1);
        let vy = self.rand_range(-1.1, 1.1);
        let radius = self.rand_range(0.07, 0.15);
        self.particles.push(Particle {
            pos: pos + vec2(ox, oy),
            vel: vec2(vx, vy),
            radius,
            life: 0.28,
            max_life: 0.28,
            color,
            stretch: false,
        });
    }

    pub fn spawn_shockwave(&mut self, pos: Vec2, max_radius: f32, life: f32, color: Color) {
        self.shockwaves.push(Shockwave {
            pos,
            radius: 0.22,
            max_radius,
            life,
            max_life: life,
            color,
        });
    }

    pub fn spawn_popup(&mut self, pos: Vec2, text: String, life: f32, color: Color, size: f32) {
        self.popups.push(FloatingText {
            pos,
            text,
            life,
            max_life: life,
            color,
            size,
        });
    }

    pub fn add_shake(&mut self, amount: f32, max_shake: f32) {
        self.shake = (self.shake + amount).min(max_shake);
    }

    pub fn trigger_flash(&mut self, color: Color, alpha: f32) {
        self.flash_color = color;
        self.flash_alpha = alpha;
    }

    pub fn shake_offset(&mut self) -> Vec2 {
        if self.shake > 0.1 {
            let s = self.shake;
            vec2(self.rand_range(-s, s), self.rand_range(-s, s))
        } else {
            Vec2::ZERO
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.shake = (self.shake - dt * 28.0).max(0.0);
        self.flash_alpha = (self.flash_alpha - dt * 1.45).max(0.0);

        for p in &mut self.particles {
            p.pos += p.vel * dt;
            p.vel *= (1.0 - 3.2 * dt).max(0.0);
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);

        for sw in &mut self.shockwaves {
            sw.life -= dt;
            let prog = 1.0 - (sw.life / sw.max_life).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - prog).powi(3);
            sw.radius = 0.22 + (sw.max_radius - 0.22) * eased;
        }
        self.shockwaves.retain(|sw| sw.life > 0.0);

        for pop in &mut self.popups {
            pop.pos.y -= 1.35 * dt;
            pop.life -= dt;
        }
        self.popups.retain(|pop| pop.life > 0.0);
    }
}
