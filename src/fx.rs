use std::f32::consts::TAU;

use glam::{Vec2, vec2};

use crate::types::{BiomeId, Color, GRID_HEIGHT, GRID_WIDTH, WHITE, lerp_color, with_alpha};

const MAX_PARTICLES: usize = 720;
const MAX_AMBIENT: usize = 64;

pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub radius: f32,
    pub life: f32,
    pub max_life: f32,
    pub color: Color,
    pub stretch: bool,
    pub ambient: bool,
}

pub struct Shockwave {
    pub pos: Vec2,
    pub radius: f32,
    pub max_radius: f32,
    pub life: f32,
    pub max_life: f32,
    pub color: Color,
    pub refract: f32,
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
    ambient_accum: f32,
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
            particles: Vec::with_capacity(256),
            shockwaves: Vec::with_capacity(16),
            popups: Vec::with_capacity(24),
            shake: 0.0,
            flash_alpha: 0.0,
            flash_color: WHITE,
            ambient_accum: 0.0,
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
            let speed = self.rand_range(0.9, max_speed);
            let life = self.rand_range(0.28, 0.68);
            let radius = self.rand_range(0.07, 0.18);
            let tint = self.rand_range(0.0, 0.36);
            self.particles.push(Particle {
                pos,
                vel: vec2(angle.cos() * speed, angle.sin() * speed),
                radius,
                life,
                max_life: life,
                color: lerp_color(color, WHITE, tint),
                stretch: true,
                ambient: false,
            });
        }
    }

    /// Эффект рассыпания сегмента змейки в искры и осколки (для смерти и отсечения хвоста лазером).
    pub fn spawn_shatter_segment(&mut self, pos: Vec2, primary: Color, spark: Color) {
        let room = MAX_PARTICLES.saturating_sub(self.particles.len());
        let count = 14usize.min(room);
        for i in 0..count {
            let angle = self.rand_range(0.0, TAU);
            let speed = self.rand_range(1.6, 5.4);
            let life = self.rand_range(0.32, 0.72);
            let is_spark = i % 2 == 0;
            let radius = if is_spark {
                self.rand_range(0.06, 0.13)
            } else {
                self.rand_range(0.11, 0.21)
            };
            let base = if is_spark { spark } else { primary };
            let tint = self.rand_range(0.08, 0.42);
            let jitter = vec2(self.rand_range(-0.22, 0.22), self.rand_range(-0.22, 0.22));
            self.particles.push(Particle {
                pos: pos + jitter,
                vel: vec2(angle.cos() * speed, angle.sin() * speed),
                radius,
                life,
                max_life: life,
                color: lerp_color(base, WHITE, tint),
                stretch: is_spark,
                ambient: false,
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
            let life = self.rand_range(0.22, 0.48);
            let radius = self.rand_range(0.06, 0.14);
            let tint = self.rand_range(0.15, 0.48);
            self.particles.push(Particle {
                pos,
                vel: vec2(angle.cos() * speed, angle.sin() * speed),
                radius,
                life,
                max_life: life,
                color: lerp_color(color, WHITE, tint),
                stretch: true,
                ambient: false,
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
            life: 0.30,
            max_life: 0.30,
            color,
            stretch: false,
            ambient: false,
        });
    }

    /// Атмосферные биомные частицы (лепестки/светлячки, золотая пыль, угли, планктон, звёздная пыль).
    pub fn spawn_ambient_step(
        &mut self,
        dt: f32,
        biome: BiomeId,
        accent: Color,
        warm: Color,
        reduced_motion: bool,
    ) {
        if reduced_motion {
            return;
        }
        self.ambient_accum += dt;
        let interval = match biome {
            BiomeId::ObsidianForge => 0.11,
            BiomeId::AbyssalBiolume => 0.14,
            BiomeId::KintsugiInk => 0.16,
            BiomeId::JadeSanctuary => 0.18,
            BiomeId::AstralClockwork => 0.16,
        };
        if self.ambient_accum < interval {
            return;
        }
        self.ambient_accum -= interval;

        let ambient_count = self.particles.iter().filter(|p| p.ambient).count();
        if ambient_count >= MAX_AMBIENT || self.particles.len() >= MAX_PARTICLES {
            return;
        }

        let x = self.rand_range(0.2, GRID_WIDTH as f32 - 0.2);
        let y = self.rand_range(0.2, GRID_HEIGHT as f32 - 0.2);
        let (vel, radius, life, col, stretch) = match biome {
            BiomeId::JadeSanctuary => (
                vec2(self.rand_range(-0.35, 0.35), self.rand_range(-0.45, -0.12)),
                self.rand_range(0.045, 0.085),
                self.rand_range(1.6, 2.8),
                with_alpha(lerp_color(warm, accent, self.rand_range(0.0, 0.4)), 0.55),
                false,
            ),
            BiomeId::KintsugiInk => (
                vec2(self.rand_range(-0.28, 0.28), self.rand_range(-0.35, 0.25)),
                self.rand_range(0.04, 0.075),
                self.rand_range(1.5, 2.6),
                with_alpha(warm, 0.60),
                false,
            ),
            BiomeId::ObsidianForge => (
                vec2(self.rand_range(-0.55, 0.55), self.rand_range(-1.35, -0.45)),
                self.rand_range(0.045, 0.095),
                self.rand_range(0.9, 1.8),
                with_alpha(lerp_color(warm, accent, self.rand_range(0.0, 0.5)), 0.72),
                true,
            ),
            BiomeId::AbyssalBiolume => (
                vec2(self.rand_range(-0.32, 0.32), self.rand_range(-0.38, -0.08)),
                self.rand_range(0.04, 0.08),
                self.rand_range(1.8, 3.2),
                with_alpha(accent, 0.58),
                false,
            ),
            BiomeId::AstralClockwork => (
                vec2(self.rand_range(-0.22, 0.22), self.rand_range(-0.22, 0.22)),
                self.rand_range(0.035, 0.075),
                self.rand_range(1.6, 2.9),
                with_alpha(lerp_color(warm, WHITE, 0.35), 0.58),
                false,
            ),
        };

        self.particles.push(Particle {
            pos: vec2(x, y),
            vel,
            radius,
            life,
            max_life: life,
            color: col,
            stretch,
            ambient: true,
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
            refract: 1.0,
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

    pub fn add_shake(&mut self, amount: f32, max_shake: f32, reduced_motion: bool) {
        if reduced_motion {
            return;
        }
        self.shake = (self.shake + amount).min(max_shake);
    }

    pub fn trigger_flash(&mut self, color: Color, alpha: f32, reduced_motion: bool) {
        if reduced_motion {
            return;
        }
        self.flash_color = color;
        self.flash_alpha = alpha;
    }

    pub fn shake_offset(&mut self, reduced_motion: bool) -> Vec2 {
        if reduced_motion || self.shake <= 0.1 {
            Vec2::ZERO
        } else {
            let s = self.shake;
            vec2(self.rand_range(-s, s), self.rand_range(-s, s))
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.shake = (self.shake - dt * 28.0).max(0.0);
        self.flash_alpha = (self.flash_alpha - dt * 1.65).max(0.0);

        for p in &mut self.particles {
            p.pos += p.vel * dt;
            if !p.ambient {
                p.vel *= (1.0 - 3.2 * dt).max(0.0);
            }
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
            pop.pos.y -= 1.25 * dt;
            pop.life -= dt;
        }
        self.popups.retain(|pop| pop.life > 0.0);
    }
}
