use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use ringbuf::traits::{Consumer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use crate::types::GRID_WIDTH;

/// Восходящая пентатоника C-мажор на 8 шагов комбо (C5..E6).
const PENTATONIC_HZ: [f32; 8] = [
    523.25, 587.33, 659.25, 783.99, 880.00, 1046.50, 1174.66, 1318.51,
];

/// Длительность 4-тактового цикла при 120 BPM (16 долей = 8.0 с).
const MUSIC_LOOP_DUR: f32 = 8.0;
const BEAT_DUR: f32 = 0.5;
const STEP8_DUR: f32 = 0.25;
const STEP16_DUR: f32 = 0.125;

const MAX_VOICES: usize = 24;

#[derive(Clone, Copy, Debug)]
pub enum SfxKind {
    EatCombo { step: u8 },
    Bonus,
    PowerUp,
    Portal,
    Scissors,
    SlowMo,
    Turn,
    Crash,
    Win,
    Toggle,
    LaserWarn,
    LaserOn,
    LaserOff,
    NearMiss,
    BoostPad,
    Perk,
    Synergy,
    UiClick,
    UiHover,
    CountdownTick,
    CountdownGo,
}

#[derive(Clone, Copy, Debug)]
struct MusicMixParams {
    music_active: bool,
    bass_target: f32,
    drums_target: f32,
    lead_target: f32,
    cutoff_hz: f32,
    resonance_q: f32,
    sfx_master: f32,
    muted: bool,
}

#[derive(Clone, Copy, Debug)]
enum AudioCmd {
    PlaySfx {
        kind: SfxKind,
        pan: f32,
        volume: f32,
    },
    UpdateMix(MusicMixParams),
}

/// Безусловно устойчивый на любой частоте дискретизации TPT State-Variable Filter (Cytomic).
#[derive(Clone, Copy, Debug, Default)]
struct SvfLowPass {
    ic1eq: f32,
    ic2eq: f32,
}

impl SvfLowPass {
    #[inline]
    fn process(&mut self, input: f32, cutoff_hz: f32, q: f32, sr: f32) -> f32 {
        let fc = cutoff_hz.clamp(60.0, sr * 0.42);
        let g = (PI * fc / sr).tan();
        let k = 1.0 / q.max(0.5);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;

        let v3 = input - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;
        v2
    }
}

#[derive(Clone, Copy, Debug)]
struct SfxVoice {
    active: bool,
    kind: SfxKind,
    age: f32,
    duration: f32,
    phase_a: f32,
    phase_b: f32,
    gain_l: f32,
    gain_r: f32,
    lfsr: u32,
}

impl Default for SfxVoice {
    fn default() -> Self {
        Self {
            active: false,
            kind: SfxKind::Toggle,
            age: 0.0,
            duration: 0.0,
            phase_a: 0.0,
            phase_b: 0.0,
            gain_l: 0.0,
            gain_r: 0.0,
            lfsr: 0xACE1,
        }
    }
}

impl SfxVoice {
    fn start(&mut self, kind: SfxKind, pan: f32, volume: f32, seed: u32) {
        let angle = ((pan.clamp(-1.0, 1.0) + 1.0) * 0.5) * FRAC_PI_2;
        let vol = volume.clamp(0.0, 1.5);
        self.active = true;
        self.kind = kind;
        self.age = 0.0;
        self.duration = sfx_duration(kind);
        self.phase_a = 0.0;
        self.phase_b = 0.0;
        self.gain_l = angle.cos() * vol;
        self.gain_r = angle.sin() * vol;
        self.lfsr = if seed == 0 { 0xACE1 } else { seed };
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        let bit = (self.lfsr ^ (self.lfsr >> 2) ^ (self.lfsr >> 3) ^ (self.lfsr >> 5)) & 1;
        self.lfsr = (self.lfsr >> 1) | (bit << 15);
        ((self.lfsr & 0xFF) as f32 / 127.5) - 1.0
    }

    #[inline]
    fn sample(&mut self, dt: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let t = self.age;
        if t >= self.duration {
            self.active = false;
            return (0.0, 0.0);
        }
        let prog = (t / self.duration.max(0.0001)).clamp(0.0, 1.0);
        self.age += dt;

        let mono = match self.kind {
            SfxKind::EatCombo { step } => {
                let idx = (step as usize).min(PENTATONIC_HZ.len() - 1);
                let base_freq = PENTATONIC_HZ[idx];
                let sparkle = idx as f32 / 7.0;
                let freq = if prog < 0.36 {
                    base_freq
                } else {
                    base_freq * 1.12246
                };
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (1.0 - prog).powf(1.55) * (t / 0.005).min(1.0);
                let wave = self.phase_a.sin() * 0.68
                    + (self.phase_a * 2.0).sin() * (0.22 + 0.10 * sparkle)
                    + (self.phase_a * 3.0).sin() * (0.06 + 0.08 * sparkle);
                soft_clip(wave * env * 0.62)
            }
            SfxKind::Bonus => {
                let notes = [523.25f32, 659.25, 783.99, 1046.50];
                let step = 0.072;
                let mut acc = 0.0f32;
                for (i, &freq) in notes.iter().enumerate() {
                    let lt = t - i as f32 * step;
                    if lt >= 0.0 && lt < 0.22 {
                        let env = (-lt * 13.5).exp() * (lt / 0.004).min(1.0);
                        acc += ((TAU * freq * lt).sin() * 0.7
                            + (TAU * freq * 2.0 * lt).sin() * 0.3)
                            * env
                            * 0.44;
                    }
                }
                soft_clip(acc)
            }
            SfxKind::PowerUp => {
                let notes = [440.0f32, 554.37, 659.25, 880.0];
                let step = 0.052;
                let mut acc = 0.0f32;
                for (i, &freq) in notes.iter().enumerate() {
                    let lt = t - i as f32 * step;
                    if lt >= 0.0 && lt < 0.22 {
                        let env = (-lt * 12.0).exp() * (lt / 0.004).min(1.0);
                        acc += ((TAU * freq * lt).sin() * 0.65
                            + (TAU * freq * 3.0 * lt).sin() * 0.22)
                            * env
                            * 0.45;
                    }
                }
                soft_clip(acc)
            }
            SfxKind::Portal => {
                let freq = 260.0 + 700.0 * (prog * PI).sin();
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (prog * PI).sin().powf(0.8);
                let wave = self.phase_a.sin() * 0.7 + (self.phase_a * 1.5).sin() * 0.3;
                wave * env * 0.48
            }
            SfxKind::Scissors => {
                let noise = self.next_noise();
                let pulse1 = (-t * 55.0).exp();
                let pulse2 = if t > 0.055 {
                    (-((t - 0.055) * 60.0)).exp()
                } else {
                    0.0
                };
                let env = (pulse1 + pulse2).min(1.0);
                let ring = (TAU * 1950.0 * t).sin() * 0.5 + (TAU * 2850.0 * t).sin() * 0.3;
                soft_clip((ring + noise * 0.35) * env * 0.46)
            }
            SfxKind::SlowMo => {
                let freq = 540.0 * 0.26f32.powf(prog);
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (1.0 - prog).powf(1.2) * (t / 0.008).min(1.0);
                (self.phase_a.sin() * 0.75 + (self.phase_a * 0.5).sin() * 0.25) * env * 0.52
            }
            SfxKind::Turn => {
                let freq = 260.0 + prog * 95.0;
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (1.0 - prog).powf(2.2) * (t / 0.002).min(1.0);
                self.phase_a.sin() * env * 0.32
            }
            SfxKind::Crash => {
                let freq = 220.0 * (1.0 - prog * 0.78);
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let noise = self.next_noise();
                let env = (1.0 - prog).powf(1.4);
                let tone = self.phase_a.sin() * 0.65
                    + (self.phase_a * 0.5).sin().signum() * 0.20
                    + noise * 0.28 * (1.0 - prog);
                soft_clip(tone * env * 0.58)
            }
            SfxKind::Win => {
                let notes = [523.25f32, 659.25, 783.99, 1046.50, 1318.51];
                let step = 0.092;
                let mut acc = 0.0f32;
                for (i, &freq) in notes.iter().enumerate() {
                    let lt = t - i as f32 * step;
                    if lt >= 0.0 && lt < 0.36 {
                        let env = (-lt * 6.5).exp() * (lt / 0.006).min(1.0);
                        acc += ((TAU * freq * lt).sin() * 0.65
                            + (TAU * freq * 1.5 * lt).sin() * 0.22)
                            * env
                            * 0.42;
                    }
                }
                soft_clip(acc)
            }
            SfxKind::Toggle => {
                let freq = 420.0 + prog * 360.0;
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (1.0 - prog).powf(1.8) * (t / 0.005).min(1.0);
                self.phase_a.sin() * env * 0.38
            }
            SfxKind::LaserWarn => {
                let env = (1.0 - prog).powf(1.3) * (t / 0.004).min(1.0);
                let s = (TAU * 920.0 * t).sin() * 0.55 + (TAU * 1380.0 * t).sin() * 0.32;
                s * env * 0.28
            }
            SfxKind::LaserOn => {
                let noise = self.next_noise();
                let freq = 180.0 + (1.0 - prog).powf(2.0) * 1120.0;
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (1.0 - prog).powf(1.3) * (t / 0.004).min(1.0);
                let buzz =
                    self.phase_a.sin() * 0.65 + (self.phase_a * 3.0).sin() * 0.25 + noise * 0.22;
                soft_clip(buzz * env * 0.48)
            }
            SfxKind::LaserOff => {
                let freq = 520.0 * (1.0 - prog * 0.72);
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (1.0 - prog).powf(1.6) * (t / 0.004).min(1.0);
                (self.phase_a.sin() * 0.7 + (self.phase_a * 0.5).sin() * 0.3) * env * 0.34
            }
            SfxKind::NearMiss => {
                let noise = self.next_noise();
                let freq = 1480.0 + prog * 1380.0;
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (-t * 36.0).exp() * (t / 0.002).min(1.0);
                let sig =
                    self.phase_a.sin() * 0.55 + (self.phase_a * 1.5).sin() * 0.25 + noise * 0.32;
                soft_clip(sig * env * 0.50)
            }
            SfxKind::BoostPad => {
                let freq = 340.0 + prog * prog * 1020.0;
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (1.0 - prog).powf(1.1) * (t / 0.004).min(1.0);
                soft_clip(
                    (self.phase_a.sin() * 0.68 + (self.phase_a * 2.0).sin() * 0.24) * env * 0.46,
                )
            }
            SfxKind::Perk => {
                let notes = [329.63f32, 440.0, 523.25, 659.25, 880.0];
                let step = 0.056;
                let mut acc = 0.0f32;
                for (i, &freq) in notes.iter().enumerate() {
                    let lt = t - i as f32 * step;
                    if lt >= 0.0 && lt < 0.24 {
                        let env = (-lt * 9.0).exp() * (lt / 0.005).min(1.0);
                        acc += ((TAU * freq * lt).sin() * 0.6
                            + (TAU * freq * 2.0 * lt).sin() * 0.26)
                            * env
                            * 0.40;
                    }
                }
                soft_clip(acc)
            }
            SfxKind::Synergy => {
                let notes = [523.25f32, 659.25, 783.99, 987.77, 1318.51, 1567.98];
                let step = 0.048;
                let mut acc = 0.0f32;
                for (i, &freq) in notes.iter().enumerate() {
                    let lt = t - i as f32 * step;
                    if lt >= 0.0 && lt < 0.38 {
                        let env = (-lt * 6.0).exp() * (lt / 0.006).min(1.0);
                        acc += ((TAU * freq * lt).sin() * 0.55
                            + (TAU * freq * 1.5 * lt).sin() * 0.25
                            + (TAU * freq * 2.0 * lt).sin() * 0.20)
                            * env
                            * 0.36;
                    }
                }
                soft_clip(acc)
            }
            SfxKind::UiClick => {
                let freq = 620.0 + (1.0 - prog) * 320.0;
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (-t * 62.0).exp() * (t / 0.0015).min(1.0);
                (self.phase_a.sin() * 0.72 + (self.phase_a * 2.0).sin() * 0.22) * env * 0.34
            }
            SfxKind::UiHover => {
                let freq = 920.0 + prog * 180.0;
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (-t * 95.0).exp() * (t / 0.0015).min(1.0);
                self.phase_a.sin() * env * 0.16
            }
            SfxKind::CountdownTick => {
                let freq = 587.33;
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (-t * 24.0).exp() * (t / 0.003).min(1.0);
                (self.phase_a.sin() * 0.75 + (self.phase_a * 2.0).sin() * 0.2) * env * 0.36
            }
            SfxKind::CountdownGo => {
                let freq = 880.0 + prog * 220.0;
                self.phase_a = wrap_tau(self.phase_a + TAU * freq * dt);
                let env = (-t * 14.0).exp() * (t / 0.003).min(1.0);
                (self.phase_a.sin() * 0.70 + (self.phase_a * 2.0).sin() * 0.25) * env * 0.44
            }
        };

        (mono * self.gain_l, mono * self.gain_r)
    }
}

const fn sfx_duration(kind: SfxKind) -> f32 {
    match kind {
        SfxKind::EatCombo { .. } => 0.16,
        SfxKind::Bonus => 0.48,
        SfxKind::PowerUp => 0.42,
        SfxKind::Portal => 0.20,
        SfxKind::Scissors => 0.15,
        SfxKind::SlowMo => 0.34,
        SfxKind::Turn => 0.032,
        SfxKind::Crash => 0.38,
        SfxKind::Win => 0.78,
        SfxKind::Toggle => 0.09,
        SfxKind::LaserWarn => 0.16,
        SfxKind::LaserOn => 0.18,
        SfxKind::LaserOff => 0.15,
        SfxKind::NearMiss => 0.085,
        SfxKind::BoostPad => 0.14,
        SfxKind::Perk => 0.50,
        SfxKind::Synergy => 0.66,
        SfxKind::UiClick => 0.045,
        SfxKind::UiHover => 0.028,
        SfxKind::CountdownTick => 0.10,
        SfxKind::CountdownGo => 0.18,
    }
}

/// Полностью lock-free реалтайм DSP-движок, работающий в аудиопотоке без аллокаций.
struct DspCore {
    sr: f32,
    dt: f32,
    cmd_cons: HeapCons<AudioCmd>,
    beat_pulse_bits: Arc<AtomicU32>,

    // Сглаженные параметры микса и SVF low-pass фильтра
    mix: MusicMixParams,
    bass_vol: f32,
    drums_vol: f32,
    lead_vol: f32,
    cutoff_hz: f32,
    sfx_master: f32,
    mute_gain: f32,

    // Осцилляторы и состояние 120 BPM синтвейв-синтезатора
    music_clock: f32,
    bass_ph: f32,
    bass_sub_ph: f32,
    kick_ph: f32,
    snare_ph: f32,
    lead_ph_l: f32,
    lead_ph_r: f32,
    prev_step16: usize,
    prev_beat: usize,
    prev_step8: usize,
    prev_noise: f32,
    lfsr: u32,
    lpf_l: SvfLowPass,
    lpf_r: SvfLowPass,

    // Полифонический пул SFX-голосов
    voices: [SfxVoice; MAX_VOICES],
    next_voice: usize,
    seed_seq: u32,
}

impl DspCore {
    fn new(sr: f32, cmd_cons: HeapCons<AudioCmd>, beat_pulse_bits: Arc<AtomicU32>) -> Self {
        Self {
            sr: sr.max(8_000.0),
            dt: 1.0 / sr.max(8_000.0),
            cmd_cons,
            beat_pulse_bits,
            mix: MusicMixParams {
                music_active: false,
                bass_target: 0.0,
                drums_target: 0.0,
                lead_target: 0.0,
                cutoff_hz: 14_000.0,
                resonance_q: 0.85,
                sfx_master: 0.85,
                muted: false,
            },
            bass_vol: 0.0,
            drums_vol: 0.0,
            lead_vol: 0.0,
            cutoff_hz: 14_000.0,
            sfx_master: 0.85,
            mute_gain: 1.0,
            music_clock: 0.0,
            bass_ph: 0.0,
            bass_sub_ph: 0.0,
            kick_ph: 0.0,
            snare_ph: 0.0,
            lead_ph_l: 0.0,
            lead_ph_r: 0.0,
            prev_step16: usize::MAX,
            prev_beat: usize::MAX,
            prev_step8: usize::MAX,
            prev_noise: 0.0,
            lfsr: 0xC0DE_517C,
            lpf_l: SvfLowPass::default(),
            lpf_r: SvfLowPass::default(),
            voices: [SfxVoice::default(); MAX_VOICES],
            next_voice: 0,
            seed_seq: 1,
        }
    }

    fn drain_commands(&mut self) {
        while let Some(cmd) = self.cmd_cons.try_pop() {
            match cmd {
                AudioCmd::PlaySfx { kind, pan, volume } => {
                    let idx = self
                        .voices
                        .iter()
                        .position(|v| !v.active)
                        .unwrap_or_else(|| {
                            let i = self.next_voice % MAX_VOICES;
                            self.next_voice = self.next_voice.wrapping_add(1);
                            i
                        });
                    self.seed_seq = self
                        .seed_seq
                        .wrapping_mul(1_664_525)
                        .wrapping_add(1_013_904_223);
                    self.voices[idx].start(kind, pan, volume, self.seed_seq);
                }
                AudioCmd::UpdateMix(m) => {
                    self.mix = m;
                }
            }
        }
    }

    #[inline]
    fn next_music_noise(&mut self) -> f32 {
        let bit = (self.lfsr ^ (self.lfsr >> 2) ^ (self.lfsr >> 3) ^ (self.lfsr >> 5)) & 1;
        self.lfsr = (self.lfsr >> 1) | (bit << 15);
        ((self.lfsr & 0xFF) as f32 / 127.5) - 1.0
    }

    fn render_stereo_frame(&mut self) -> (f32, f32) {
        const CHORDS: [f32; 4] = [110.0, 87.31, 130.81, 98.0];
        const LEAD_SEQ: [[f32; 8]; 4] = [
            [440.0, 523.25, 659.25, 523.25, 783.99, 659.25, 523.25, 440.0],
            [349.23, 440.0, 523.25, 440.0, 659.25, 523.25, 440.0, 349.23],
            [
                523.25, 659.25, 783.99, 659.25, 1046.5, 783.99, 659.25, 523.25,
            ],
            [392.0, 493.88, 587.33, 493.88, 783.99, 587.33, 493.88, 392.0],
        ];

        // Плавное сглаживание всех гейнов и среза фильтра (исключает щелчки)
        let gain_smooth = 1.0 - (-self.dt * 14.0).exp();
        let cut_smooth = 1.0 - (-self.dt * 9.5).exp();
        let active_mul = if self.mix.music_active { 1.0 } else { 0.0 };

        self.bass_vol += (self.mix.bass_target * active_mul - self.bass_vol) * gain_smooth;
        self.drums_vol += (self.mix.drums_target * active_mul - self.drums_vol) * gain_smooth;
        self.lead_vol += (self.mix.lead_target * active_mul - self.lead_vol) * gain_smooth;
        self.sfx_master += (self.mix.sfx_master - self.sfx_master) * gain_smooth;
        let target_mute = if self.mix.muted { 0.0 } else { 1.0 };
        self.mute_gain += (target_mute - self.mute_gain) * gain_smooth;
        self.cutoff_hz += (self.mix.cutoff_hz - self.cutoff_hz) * cut_smooth;

        let mut mus_l = 0.0f32;
        let mut mus_r = 0.0f32;

        let any_music = self.bass_vol + self.drums_vol + self.lead_vol > 0.0002;
        if any_music || self.mix.music_active {
            let t = self.music_clock;
            self.music_clock += self.dt;
            if self.music_clock >= MUSIC_LOOP_DUR {
                self.music_clock -= MUSIC_LOOP_DUR;
            }

            let step16 = ((t / STEP16_DUR) as usize).min(63);
            let bar = (step16 / 16).min(3);

            // Слой 1: бас-арпеджио (пила + саб-синус)
            if step16 != self.prev_step16 {
                self.bass_ph = 0.0;
                self.bass_sub_ph = 0.0;
                self.prev_step16 = step16;
            }
            let in_step = (t - step16 as f32 * STEP16_DUR).max(0.0);
            let rem_step = (STEP16_DUR - in_step).max(0.0);
            let root = CHORDS[bar];
            let bass_freq = if step16 % 4 == 3 { root * 2.0 } else { root };
            self.bass_ph = (self.bass_ph + bass_freq * self.dt).fract();
            self.bass_sub_ph = (self.bass_sub_ph + (root * 0.5) * self.dt).fract();
            let saw = self.bass_ph * 2.0 - 1.0;
            let env_b =
                (-in_step * 18.0).exp() * (in_step / 0.004).min(1.0) * (rem_step / 0.006).min(1.0);
            let b_sig =
                soft_clip((saw * 0.34 + (self.bass_sub_ph * TAU).sin() * 0.56) * env_b * 0.68);
            let b_width = (t * 0.5 * TAU).sin() * 0.06;
            mus_l += b_sig * (1.0 - b_width) * self.bass_vol;
            mus_r += b_sig * (1.0 + b_width) * self.bass_vol;

            // Слой 2: фазово-интегрированные ударные (бочка, снейр, хэт)
            let noise = self.next_music_noise();
            let hp_noise = noise - self.prev_noise * 0.72;
            self.prev_noise = noise;

            let beat_idx = ((t / BEAT_DUR) as usize).min(15);
            if beat_idx != self.prev_beat {
                self.kick_ph = 0.0;
                self.snare_ph = 0.0;
                self.prev_beat = beat_idx;
            }
            let beat_t = (t - beat_idx as f32 * BEAT_DUR).max(0.0);
            let beat_rem = (BEAT_DUR - beat_t).max(0.0);
            let beat_fade = (beat_t / 0.002).min(1.0) * (beat_rem / 0.006).min(1.0);

            let kick_freq = 132.0 * (-beat_t * 28.0).exp() + 42.0;
            self.kick_ph = wrap_tau(self.kick_ph + TAU * kick_freq * self.dt);
            let kick = self.kick_ph.sin() * (-beat_t * 14.0).exp() * beat_fade * 0.72;

            self.snare_ph = wrap_tau(self.snare_ph + TAU * 190.0 * self.dt);
            let snare = if beat_idx % 2 == 1 {
                (noise * 0.58 + self.snare_ph.sin() * 0.28)
                    * (-beat_t * 16.0).exp()
                    * beat_fade
                    * 0.48
            } else {
                0.0
            };

            let step8 = ((t / STEP8_DUR) as usize).min(31);
            let in_eighth = (t - step8 as f32 * STEP8_DUR).max(0.0);
            let rem_eighth = (STEP8_DUR - in_eighth).max(0.0);
            let hat = hp_noise
                * (-in_eighth * 62.0).exp()
                * (in_eighth / 0.0015).min(1.0)
                * (rem_eighth / 0.004).min(1.0)
                * 0.16;

            mus_l += soft_clip((kick + snare * 0.92 + hat * 1.15) * 0.88) * self.drums_vol;
            mus_r += soft_clip((kick + snare * 1.08 + hat * 0.85) * 0.88) * self.drums_vol;

            // Слой 3: стерео-детюн лид
            if step8 != self.prev_step8 {
                self.lead_ph_l = 0.0;
                self.lead_ph_r = 0.0;
                self.prev_step8 = step8;
            }
            let l_freq = LEAD_SEQ[bar][step8 % 8];
            self.lead_ph_l = wrap_tau(self.lead_ph_l + TAU * (l_freq * 0.9965) * self.dt);
            self.lead_ph_r = wrap_tau(self.lead_ph_r + TAU * (l_freq * 1.0035) * self.dt);
            let env_l = (-in_eighth * 9.5).exp()
                * (in_eighth / 0.008).min(1.0)
                * (rem_eighth / 0.008).min(1.0);
            let l_l = soft_clip(
                (self.lead_ph_l.sin() * 0.65 + (self.lead_ph_l * 2.0).sin() * 0.22) * env_l * 0.58,
            );
            let l_r = soft_clip(
                (self.lead_ph_r.sin() * 0.65 + (self.lead_ph_r * 2.0).sin() * 0.22) * env_l * 0.58,
            );
            mus_l += l_l * self.lead_vol;
            mus_r += l_r * self.lead_vol;

            // Резонансный low-pass SVF-фильтр (мягкий «подводный» срез при паузе / перках / Slow-Mo)
            let makeup = if self.cutoff_hz < 1_500.0 {
                1.0 + (1.0 - (self.cutoff_hz - 320.0).max(0.0) / 1_180.0) * 0.28
            } else {
                1.0
            };
            mus_l = self
                .lpf_l
                .process(mus_l, self.cutoff_hz, self.mix.resonance_q, self.sr)
                * makeup;
            mus_r = self
                .lpf_r
                .process(mus_r, self.cutoff_hz, self.mix.resonance_q, self.sr)
                * makeup;
        }

        // Полифонический SFX-микс
        let mut sfx_l = 0.0f32;
        let mut sfx_r = 0.0f32;
        for voice in &mut self.voices {
            if voice.active {
                let (vl, vr) = voice.sample(self.dt);
                sfx_l += vl;
                sfx_r += vr;
            }
        }
        sfx_l *= self.sfx_master;
        sfx_r *= self.sfx_master;

        let out_l = soft_clip((mus_l + sfx_l) * self.mute_gain);
        let out_r = soft_clip((mus_r + sfx_r) * self.mute_gain);
        (out_l, out_r)
    }

    fn process_buffer<T>(&mut self, data: &mut [T], channels: usize)
    where
        T: SizedSample + FromSample<f32>,
    {
        self.drain_commands();
        let ch = channels.max(1);
        for frame in data.chunks_mut(ch) {
            let (l, r) = self.render_stereo_frame();
            if ch == 1 {
                frame[0] = T::from_sample((l + r) * 0.5);
            } else {
                frame[0] = T::from_sample(l);
                frame[1] = T::from_sample(r);
                for extra in frame.iter_mut().skip(2) {
                    *extra = T::from_sample(0.0);
                }
            }
        }

        // Обновляем точный Beat Sync (120 BPM) для рендера через AtomicU32
        let pulse = if self.mute_gain > 0.01 && self.mix.music_active {
            let beat_phase = self.music_clock % BEAT_DUR;
            let raw_kick = (-beat_phase * 10.5).exp();
            let open_ratio = ((self.cutoff_hz - 350.0) / 6_000.0).clamp(0.28, 1.0);
            let energy = ((self.drums_vol * 2.8 + self.bass_vol * 1.9) * 1.35).clamp(0.18, 1.0);
            (raw_kick * energy * open_ratio).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.beat_pulse_bits
            .store(pulse.to_bits(), Ordering::Relaxed);
    }
}

pub struct AudioEngine {
    _stream: Option<Stream>,
    cmd_prod: Option<HeapProd<AudioCmd>>,
    beat_pulse_bits: Arc<AtomicU32>,
    stream_online: bool,
    music_started: bool,
    fallback_clock: f32,

    pub muted: bool,
    pub music_enabled: bool,
    pub sfx_volume: f32,
    pub music_volume: f32,
}

impl AudioEngine {
    pub fn init(muted: bool, music_enabled: bool, sfx_volume: f32, music_volume: f32) -> Self {
        let beat_pulse_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let mut engine = Self {
            _stream: None,
            cmd_prod: None,
            beat_pulse_bits,
            stream_online: false,
            music_started: false,
            fallback_clock: 0.0,
            muted,
            music_enabled,
            sfx_volume: sfx_volume.clamp(0.0, 1.0),
            music_volume: music_volume.clamp(0.0, 1.0),
        };
        #[cfg(not(target_arch = "wasm32"))]
        engine.try_open_stream();
        engine
    }

    /// Открывает нативный аудиопоток `cpal` (на WASM вызывается лениво после первого жеста игрока).
    pub fn try_open_stream(&mut self) {
        if self.stream_online {
            return;
        }
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            return;
        };
        let Ok(supported) = device.default_output_config() else {
            return;
        };
        let sample_format = supported.sample_format();
        let stream_config: StreamConfig = supported.into();
        let channels = stream_config.channels as usize;
        let sample_rate = stream_config.sample_rate as f32;

        let rb = HeapRb::<AudioCmd>::new(256);
        let (prod, cons) = rb.split();
        let mut dsp = DspCore::new(sample_rate, cons, Arc::clone(&self.beat_pulse_bits));

        let err_fn = |_err| {};
        let stream_res = match sample_format {
            SampleFormat::F32 => device.build_output_stream(
                stream_config,
                move |data: &mut [f32], _| dsp.process_buffer(data, channels),
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                stream_config,
                move |data: &mut [i16], _| dsp.process_buffer(data, channels),
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_output_stream(
                stream_config,
                move |data: &mut [u16], _| dsp.process_buffer(data, channels),
                err_fn,
                None,
            ),
            SampleFormat::I32 => device.build_output_stream(
                stream_config,
                move |data: &mut [i32], _| dsp.process_buffer(data, channels),
                err_fn,
                None,
            ),
            SampleFormat::F64 => device.build_output_stream(
                stream_config,
                move |data: &mut [f64], _| dsp.process_buffer(data, channels),
                err_fn,
                None,
            ),
            _ => return,
        };

        if let Ok(stream) = stream_res
            && stream.play().is_ok()
        {
            self._stream = Some(stream);
            self.cmd_prod = Some(prod);
            self.stream_online = true;
        }
    }

    pub fn pan_from_grid_x(grid_x: i32) -> f32 {
        let norm = (grid_x as f32 + 0.5) / GRID_WIDTH as f32;
        (norm * 2.0 - 1.0).clamp(-1.0, 1.0)
    }

    /// Синхронизированный с бочкой синтвейва (120 BPM) импульс в диапазоне `0.0..=1.0`.
    pub fn beat_pulse(&self) -> f32 {
        f32::from_bits(self.beat_pulse_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    pub fn ensure_music_started(&mut self) {
        self.try_open_stream();
        if !self.muted && self.music_enabled && self.music_volume > 0.001 {
            self.music_started = true;
        }
    }

    pub fn stop_music(&mut self) {
        self.music_started = false;
        self.send_cmd(AudioCmd::UpdateMix(MusicMixParams {
            music_active: false,
            bass_target: 0.0,
            drums_target: 0.0,
            lead_target: 0.0,
            cutoff_hz: 14_000.0,
            resonance_q: 0.85,
            sfx_master: self.sfx_volume,
            muted: self.muted,
        }));
    }

    pub fn play(&mut self, kind: SfxKind, volume: f32) {
        self.play_panned(kind, 0.0, volume);
    }

    pub fn play_panned(&mut self, kind: SfxKind, pan: f32, volume: f32) {
        if self.muted || self.sfx_volume <= 0.001 {
            return;
        }
        self.try_open_stream();
        self.send_cmd(AudioCmd::PlaySfx {
            kind,
            pan: pan.clamp(-1.0, 1.0),
            volume: volume.clamp(0.0, 1.5),
        });
    }

    pub fn play_eat_combo(&mut self, combo: u32, grid_x: i32, volume: f32) {
        let step = combo.saturating_sub(1).min(7) as u8;
        self.play_panned(
            SfxKind::EatCombo { step },
            Self::pan_from_grid_x(grid_x),
            volume,
        );
    }

    /// Передаёт в реалтайм DSP целевые уровни 3 слоёв синтвейва и частоту среза SVF-фильтра.
    pub fn update_music(
        &mut self,
        dt: f32,
        is_playing: bool,
        is_muffled: bool,
        combo_heat: f32,
        speed_norm: f32,
        slowmo: f32,
    ) {
        let music_active =
            self.music_started && !self.muted && self.music_enabled && self.music_volume > 0.001;
        let master = self.music_volume.clamp(0.0, 1.0);

        let bass_target = if music_active { 0.24 * master } else { 0.0 };
        let drums_target = if music_active && is_playing {
            (0.11 + speed_norm * 0.13 + combo_heat * 0.10) * master
        } else if music_active {
            0.05 * master
        } else {
            0.0
        };
        let lead_target = if music_active && is_playing {
            (combo_heat * 0.18 + (speed_norm - 0.28).max(0.0) * 0.10) * master
        } else {
            0.0
        };

        // Плавная цель среза low-pass фильтра: ~350 Гц в паузе/перках/настройках/Slow-Mo
        let cutoff_hz = if is_muffled {
            350.0
        } else if !is_playing {
            950.0
        } else if slowmo > 0.01 {
            let t = slowmo.clamp(0.0, 1.0);
            14_000.0 * (350.0f32 / 14_000.0).powf(t)
        } else {
            (11_500.0 + combo_heat * 3_500.0).clamp(8_000.0, 15_500.0)
        };
        let resonance_q = if is_muffled || slowmo > 0.1 {
            1.15
        } else {
            0.80
        };

        self.send_cmd(AudioCmd::UpdateMix(MusicMixParams {
            music_active,
            bass_target,
            drums_target,
            lead_target,
            cutoff_hz,
            resonance_q,
            sfx_master: self.sfx_volume,
            muted: self.muted,
        }));

        // Фоллбэк-часы Beat Sync на случай отсутствия аудиоустройства
        if !self.stream_online {
            if music_active {
                self.fallback_clock = (self.fallback_clock + dt).rem_euclid(MUSIC_LOOP_DUR);
                let beat_phase = self.fallback_clock % BEAT_DUR;
                let pulse = (-beat_phase * 10.5).exp() * if is_muffled { 0.35 } else { 0.90 };
                self.beat_pulse_bits
                    .store(pulse.to_bits(), Ordering::Relaxed);
            } else {
                self.beat_pulse_bits
                    .store(0.0f32.to_bits(), Ordering::Relaxed);
            }
        }
    }

    fn send_cmd(&mut self, cmd: AudioCmd) {
        if let Some(prod) = &mut self.cmd_prod {
            let _ = prod.try_push(cmd);
        }
    }
}

#[inline]
fn soft_clip(x: f32) -> f32 {
    x.tanh()
}

#[inline]
fn wrap_tau(p: f32) -> f32 {
    if p >= TAU { p - TAU } else { p }
}
