use std::f32::consts::TAU;

use macroquad::prelude::*;

use crate::types::lerp_color;

pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub radius: f32,
    pub life: f32,
    pub max_life: f32,
    pub color: Color,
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
}

impl FxSystem {
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(128),
            shockwaves: Vec::with_capacity(8),
            popups: Vec::with_capacity(16),
            shake: 0.0,
            flash_alpha: 0.0,
            flash_color: WHITE,
        }
    }

    pub fn spawn_burst(&mut self, pos: Vec2, count: usize, color: Color, max_speed: f32) {
        for _ in 0..count {
            let angle = rand::gen_range(0.0, TAU);
            let speed = rand::gen_range(0.6, max_speed);
            let life = rand::gen_range(0.28, 0.62);
            self.particles.push(Particle {
                pos,
                vel: vec2(angle.cos() * speed, angle.sin() * speed),
                radius: rand::gen_range(0.08, 0.20),
                life,
                max_life: life,
                color: lerp_color(color, WHITE, rand::gen_range(0.0, 0.35)),
            });
        }
    }

    pub fn spawn_trail(&mut self, pos: Vec2, color: Color) {
        self.particles.push(Particle {
            pos: pos + vec2(rand::gen_range(-0.18, 0.18), rand::gen_range(-0.18, 0.18)),
            vel: vec2(rand::gen_range(-0.9, 0.9), rand::gen_range(-0.9, 0.9)),
            radius: rand::gen_range(0.08, 0.16),
            life: 0.28,
            max_life: 0.28,
            color,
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

    pub fn shake_offset(&self) -> Vec2 {
        if self.shake > 0.1 {
            vec2(
                rand::gen_range(-self.shake, self.shake),
                rand::gen_range(-self.shake, self.shake),
            )
        } else {
            Vec2::ZERO
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.shake = (self.shake - dt * 28.0).max(0.0);
        self.flash_alpha = (self.flash_alpha - dt * 1.4).max(0.0);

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
