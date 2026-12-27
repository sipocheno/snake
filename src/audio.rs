use std::f32::consts::{FRAC_PI_2, PI, TAU};

use macroquad::audio::{
    PlaySoundParams, Sound, load_sound_from_bytes, play_sound, set_sound_volume, stop_sound,
};

use crate::types::GRID_WIDTH;

/// 3 панорамных стерео-варианта: Left (-0.72), Center (0.0), Right (+0.72)
const PAN_BUCKETS: [f32; 3] = [-0.72, 0.0, 0.72];

/// Восходящая пентатоника C-мажор на 8 шагов комбо (C5..E6).
const PENTATONIC_HZ: [f32; 8] = [
    523.25, 587.33, 659.25, 783.99, 880.00, 1046.50, 1174.66, 1318.51,
];

/// Длительность бесшовного синтвейв-лупа при 120 BPM (4 такта = 16 долей).
const MUSIC_LOOP_DUR: f32 = 8.0;
const BEAT_DUR: f32 = 0.5;

pub struct StereoSfx {
    buckets: [Option<Sound>; 3],
}

impl StereoSfx {
    async fn from_mono(sample_rate: u32, samples: &[f32]) -> Self {
        let mut buckets: [Option<Sound>; 3] = [None, None, None];
        for (i, &pan) in PAN_BUCKETS.iter().enumerate() {
            let wav = encode_wav_stereo_i16(sample_rate, samples, pan);
            buckets[i] = load_sound_from_bytes(&wav).await.ok();
        }
        Self { buckets }
    }

    fn pick(&self, pan: f32) -> &Option<Sound> {
        let idx = if pan < -0.25 {
            0
        } else if pan > 0.25 {
            2
        } else {
            1
        };
        &self.buckets[idx]
    }
}

pub struct MusicLayers {
    bass: Option<Sound>,
    drums: Option<Sound>,
    lead: Option<Sound>,
    muffled: Option<Sound>,
    started: bool,
    bass_vol: f32,
    drums_vol: f32,
    lead_vol: f32,
    muffled_vol: f32,
    clock: f32,
    beat_pulse: f32,
}

pub struct AudioBank {
    pub eat_combo: Vec<StereoSfx>,
    pub bonus: StereoSfx,
    pub powerup: StereoSfx,
    pub portal: StereoSfx,
    pub scissors: StereoSfx,
    pub slowmo: Option<Sound>,
    pub turn: Option<Sound>,
    pub crash: StereoSfx,
    pub win: Option<Sound>,
    pub toggle: Option<Sound>,
    pub laser_warn: StereoSfx,
    pub laser_on: StereoSfx,
    pub laser_off: StereoSfx,
    pub near_miss: StereoSfx,
    pub boost_pad: StereoSfx,
    pub perk: Option<Sound>,
    pub synergy: Option<Sound>,
    pub music: MusicLayers,
    pub muted: bool,
    pub music_enabled: bool,
    pub sfx_volume: f32,
    pub music_volume: f32,
}

impl AudioBank {
    pub async fn init(
        muted: bool,
        music_enabled: bool,
        sfx_volume: f32,
        music_volume: f32,
    ) -> Self {
        let sr = 44_100u32;

        let mut eat_combo = Vec::with_capacity(PENTATONIC_HZ.len());
        for (step, &freq) in PENTATONIC_HZ.iter().enumerate() {
            let samples = synth_eat_note(sr, freq, step);
            eat_combo.push(StereoSfx::from_mono(sr, &samples).await);
        }

        let bonus = StereoSfx::from_mono(sr, &synth_bonus_samples(sr)).await;
        let powerup = StereoSfx::from_mono(sr, &synth_powerup_samples(sr)).await;
        let portal = StereoSfx::from_mono(sr, &synth_portal_samples(sr)).await;
        let scissors = StereoSfx::from_mono(sr, &synth_scissors_samples(sr)).await;
        let crash = StereoSfx::from_mono(sr, &synth_crash_samples(sr)).await;
        let laser_warn = StereoSfx::from_mono(sr, &synth_laser_warn_samples(sr)).await;
        let laser_on = StereoSfx::from_mono(sr, &synth_laser_on_samples(sr)).await;
        let laser_off = StereoSfx::from_mono(sr, &synth_laser_off_samples(sr)).await;
        let near_miss = StereoSfx::from_mono(sr, &synth_near_miss_samples(sr)).await;
        let boost_pad = StereoSfx::from_mono(sr, &synth_boost_pad_samples(sr)).await;

        let slowmo =
            load_sound_from_bytes(&encode_wav_stereo_i16(sr, &synth_slowmo_samples(sr), 0.0))
                .await
                .ok();
        let turn = load_sound_from_bytes(&encode_wav_stereo_i16(sr, &synth_turn_samples(sr), 0.0))
            .await
            .ok();
        let win = load_sound_from_bytes(&encode_wav_stereo_i16(sr, &synth_win_samples(sr), 0.0))
            .await
            .ok();
        let toggle =
            load_sound_from_bytes(&encode_wav_stereo_i16(sr, &synth_toggle_samples(sr), 0.0))
                .await
                .ok();
        let perk = load_sound_from_bytes(&encode_wav_stereo_i16(sr, &synth_perk_samples(sr), 0.0))
            .await
            .ok();
        let synergy =
            load_sound_from_bytes(&encode_wav_stereo_i16(sr, &synth_synergy_samples(sr), 0.0))
                .await
                .ok();

        let music_sr = 22_050u32;
        let (bass_wav, drums_wav, lead_wav, muffled_wav) = synth_synthwave_layers(music_sr);
        let music = MusicLayers {
            bass: load_sound_from_bytes(&bass_wav).await.ok(),
            drums: load_sound_from_bytes(&drums_wav).await.ok(),
            lead: load_sound_from_bytes(&lead_wav).await.ok(),
            muffled: load_sound_from_bytes(&muffled_wav).await.ok(),
            started: false,
            bass_vol: 0.0,
            drums_vol: 0.0,
            lead_vol: 0.0,
            muffled_vol: 0.0,
            clock: 0.0,
            beat_pulse: 0.0,
        };

        Self {
            eat_combo,
            bonus,
            powerup,
            portal,
            scissors,
            slowmo,
            turn,
            crash,
            win,
            toggle,
            laser_warn,
            laser_on,
            laser_off,
            near_miss,
            boost_pad,
            perk,
            synergy,
            music,
            muted,
            music_enabled,
            sfx_volume: sfx_volume.clamp(0.0, 1.0),
            music_volume: music_volume.clamp(0.0, 1.0),
        }
    }

    pub fn pan_from_grid_x(grid_x: i32) -> f32 {
        let norm = (grid_x as f32 + 0.5) / GRID_WIDTH as f32;
        (norm * 2.0 - 1.0).clamp(-1.0, 1.0)
    }

    /// Возвращает синхронизированный с бочкой синтвейва (120 BPM) импульс в диапазоне `0.0..=1.0`.
    pub fn beat_pulse(&self) -> f32 {
        self.music.beat_pulse
    }

    pub fn play(&self, sound: &Option<Sound>, volume: f32) {
        if self.muted || self.sfx_volume <= 0.001 {
            return;
        }
        let v = (volume * self.sfx_volume).clamp(0.0, 1.0);
        if let Some(snd) = sound {
            play_sound(
                snd,
                PlaySoundParams {
                    looped: false,
                    volume: v,
                },
            );
        }
    }

    pub fn play_panned(&self, sfx: &StereoSfx, pan: f32, volume: f32) {
        if self.muted || self.sfx_volume <= 0.001 {
            return;
        }
        self.play(sfx.pick(pan), volume);
    }

    pub fn play_eat_combo(&self, combo: u32, grid_x: i32, volume: f32) {
        if self.muted || self.eat_combo.is_empty() {
            return;
        }
        let idx = (combo.saturating_sub(1) as usize).min(self.eat_combo.len() - 1);
        let pan = Self::pan_from_grid_x(grid_x);
        self.play_panned(&self.eat_combo[idx], pan, volume);
    }

    pub fn ensure_music_started(&mut self) {
        if self.music.started || self.muted || !self.music_enabled || self.music_volume <= 0.001 {
            return;
        }
        let mut any_started = false;
        for layer in [
            &self.music.bass,
            &self.music.drums,
            &self.music.lead,
            &self.music.muffled,
        ] {
            if let Some(snd) = layer {
                play_sound(
                    snd,
                    PlaySoundParams {
                        looped: true,
                        volume: 0.0,
                    },
                );
                any_started = true;
            }
        }
        if any_started {
            self.music.started = true;
            self.music.clock = 0.0;
        }
    }

    pub fn stop_music(&mut self) {
        if !self.music.started {
            self.music.beat_pulse = 0.0;
            return;
        }
        for layer in [
            &self.music.bass,
            &self.music.drums,
            &self.music.lead,
            &self.music.muffled,
        ] {
            if let Some(snd) = layer {
                stop_sound(snd);
            }
        }
        self.music.started = false;
        self.music.bass_vol = 0.0;
        self.music.drums_vol = 0.0;
        self.music.lead_vol = 0.0;
        self.music.muffled_vol = 0.0;
        self.music.beat_pulse = 0.0;
    }

    /// Адаптивное сведение 3 сухих слоёв синтвейва и приглушённого low-pass микса (пауза / выбор перка / Slow-Mo).
    pub fn update_music(
        &mut self,
        dt: f32,
        is_playing: bool,
        is_muffled: bool,
        combo_heat: f32,
        speed_norm: f32,
        slowmo: f32,
    ) {
        if self.muted || !self.music_enabled || self.music_volume <= 0.001 {
            if self.music.started {
                self.stop_music();
            }
            self.music.beat_pulse = 0.0;
            return;
        }
        if !self.music.started {
            self.music.beat_pulse = 0.0;
            return;
        }

        self.music.clock = (self.music.clock + dt).rem_euclid(MUSIC_LOOP_DUR);
        let beat_phase = self.music.clock % BEAT_DUR;
        let raw_kick = (-beat_phase * 10.5).exp();

        // Плавный кроссфейд между сухим и low-pass приглушённым миксом
        let muffle_ratio = if is_muffled {
            0.94
        } else if !is_playing {
            0.68
        } else {
            (slowmo * 0.84).clamp(0.0, 0.88)
        };
        let dry_mix = 1.0 - muffle_ratio;
        let master = self.music_volume;

        let target_bass = 0.17 * dry_mix * master;
        let target_drums = if is_playing {
            (0.07 + speed_norm * 0.10 + combo_heat * 0.08) * dry_mix * master
        } else {
            0.0
        };
        let target_lead = if is_playing {
            (combo_heat * 0.14 + (speed_norm - 0.32).max(0.0) * 0.08) * dry_mix * master
        } else {
            0.0
        };
        let target_muffled = (if is_playing { 0.24 } else { 0.17 }) * muffle_ratio * master;

        let blend = 1.0 - (-dt * 5.2).exp();
        self.music.bass_vol += (target_bass - self.music.bass_vol) * blend;
        self.music.drums_vol += (target_drums - self.music.drums_vol) * blend;
        self.music.lead_vol += (target_lead - self.music.lead_vol) * blend;
        self.music.muffled_vol += (target_muffled - self.music.muffled_vol) * blend;

        // Пульсация визуала пропорциональна присутствию ударного/басового микса
        let energy_scale = ((self.music.drums_vol * 2.8 + self.music.bass_vol * 1.8)
            / master.max(0.05))
        .clamp(0.18, 1.0);
        self.music.beat_pulse = raw_kick * energy_scale * (1.0 - muffle_ratio * 0.65);

        if let Some(snd) = &self.music.bass {
            set_sound_volume(snd, self.music.bass_vol.clamp(0.0, 0.40));
        }
        if let Some(snd) = &self.music.drums {
            set_sound_volume(snd, self.music.drums_vol.clamp(0.0, 0.40));
        }
        if let Some(snd) = &self.music.lead {
            set_sound_volume(snd, self.music.lead_vol.clamp(0.0, 0.40));
        }
        if let Some(snd) = &self.music.muffled {
            set_sound_volume(snd, self.music.muffled_vol.clamp(0.0, 0.40));
        }
    }
}

fn soft_clip(x: f32) -> f32 {
    x.tanh()
}

/// 2-канальный 16-битный PCM WAV с constant-power стереопанорамой.
fn encode_wav_stereo_i16(sample_rate: u32, mono: &[f32], pan: f32) -> Vec<u8> {
    let angle = ((pan.clamp(-1.0, 1.0) + 1.0) * 0.5) * FRAC_PI_2;
    let gain_l = angle.cos();
    let gain_r = angle.sin();
    let mut stereo = Vec::with_capacity(mono.len());
    for &s in mono {
        stereo.push((s * gain_l, s * gain_r));
    }
    encode_wav_stereo_pairs_i16(sample_rate, &stereo)
}

fn encode_wav_stereo_pairs_i16(sample_rate: u32, stereo: &[(f32, f32)]) -> Vec<u8> {
    let channels: u16 = 2;
    let bits: u16 = 16;
    let block_align = channels * (bits / 8);
    let byte_rate = sample_rate * block_align as u32;
    let data_bytes = (stereo.len() * block_align as usize) as u32;

    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    for &(l, r) in stereo {
        let li = (l.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        let ri = (r.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        buf.extend_from_slice(&li.to_le_bytes());
        buf.extend_from_slice(&ri.to_le_bytes());
    }
    buf
}

fn synth_eat_note(sr: u32, base_freq: f32, step: usize) -> Vec<f32> {
    let dur = 0.16;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let sparkle = (step as f32 / 7.0).clamp(0.0, 1.0);

    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let freq = if prog < 0.36 {
            base_freq
        } else {
            base_freq * 1.12246
        };
        phase += TAU * freq / sr as f32;
        let env = (1.0 - prog).powf(1.55) * (t / 0.006).min(1.0);
        let wave = phase.sin() * 0.68
            + (phase * 2.0).sin() * (0.22 + 0.10 * sparkle)
            + (phase * 3.0).sin() * (0.06 + 0.08 * sparkle);
        out.push(soft_clip(wave * env * 0.56));
    }
    out
}

fn synth_bonus_samples(sr: u32) -> Vec<f32> {
    let notes = [523.25f32, 659.25, 783.99, 1046.50];
    let note_dur = 0.075;
    let total = (sr as f32 * (note_dur * notes.len() as f32 + 0.18)) as usize;
    let mut out = vec![0.0f32; total];
    for (idx, &freq) in notes.iter().enumerate() {
        let start = (idx as f32 * note_dur * sr as f32) as usize;
        let len = (0.18 * sr as f32) as usize;
        for j in 0..len {
            let pos = start + j;
            if pos >= total {
                break;
            }
            let t = j as f32 / sr as f32;
            let env = (-t * 14.0).exp() * (t / 0.005).min(1.0);
            let s = (TAU * freq * t).sin() * 0.7 + (TAU * freq * 2.0 * t).sin() * 0.3;
            out[pos] += s * env * 0.42;
        }
    }
    for s in &mut out {
        *s = soft_clip(*s);
    }
    out
}

fn synth_powerup_samples(sr: u32) -> Vec<f32> {
    let notes = [440.0f32, 554.37, 659.25, 880.0];
    let step = 0.055;
    let total = (sr as f32 * (step * notes.len() as f32 + 0.22)) as usize;
    let mut out = vec![0.0f32; total];
    for (idx, &freq) in notes.iter().enumerate() {
        let start = (idx as f32 * step * sr as f32) as usize;
        let len = (0.20 * sr as f32) as usize;
        for j in 0..len {
            let pos = start + j;
            if pos >= total {
                break;
            }
            let t = j as f32 / sr as f32;
            let env = (-t * 12.0).exp() * (t / 0.005).min(1.0);
            let s = (TAU * freq * t).sin() * 0.65 + (TAU * freq * 3.0 * t).sin() * 0.2;
            out[pos] += s * env * 0.44;
        }
    }
    for s in &mut out {
        *s = soft_clip(*s);
    }
    out
}

fn synth_portal_samples(sr: u32) -> Vec<f32> {
    let dur = 0.20;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let freq = 260.0 + 680.0 * (prog * PI).sin();
        phase += TAU * freq / sr as f32;
        let env = (prog * PI).sin().powf(0.8);
        let wave = phase.sin() * 0.7 + (phase * 1.5).sin() * 0.3;
        out.push(wave * env * 0.44);
    }
    out
}

fn synth_scissors_samples(sr: u32) -> Vec<f32> {
    let dur = 0.14;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut lfsr: u32 = 0xBEEF;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let bit = (lfsr ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
        lfsr = (lfsr >> 1) | (bit << 15);
        let noise = ((lfsr & 0xFF) as f32 / 127.5) - 1.0;

        let pulse1 = (-(t * 55.0)).exp();
        let pulse2 = if t > 0.055 {
            (-((t - 0.055) * 60.0)).exp()
        } else {
            0.0
        };
        let env = (pulse1 + pulse2).min(1.0);
        let ring = (TAU * 1950.0 * t).sin() * 0.5 + (TAU * 2850.0 * t).sin() * 0.3;
        out.push(soft_clip((ring + noise * 0.35) * env * 0.44));
    }
    out
}

fn synth_slowmo_samples(sr: u32) -> Vec<f32> {
    let dur = 0.34;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let freq = 520.0 * (0.28f32).powf(prog);
        phase += TAU * freq / sr as f32;
        let env = (1.0 - prog).powf(1.2) * (t / 0.01).min(1.0);
        out.push((phase.sin() * 0.75 + (phase * 0.5).sin() * 0.25) * env * 0.48);
    }
    out
}

fn synth_turn_samples(sr: u32) -> Vec<f32> {
    let dur = 0.032;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let env = (1.0 - t / dur).powf(2.2) * (t / 0.002).min(1.0);
        let freq = 260.0 + (t / dur) * 90.0;
        phase += TAU * freq / sr as f32;
        out.push(phase.sin() * env * 0.28);
    }
    out
}

fn synth_toggle_samples(sr: u32) -> Vec<f32> {
    let dur = 0.09;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let freq = 420.0 + prog * 360.0;
        phase += TAU * freq / sr as f32;
        let env = (1.0 - prog).powf(1.8) * (t / 0.006).min(1.0);
        out.push(phase.sin() * env * 0.35);
    }
    out
}

fn synth_perk_samples(sr: u32) -> Vec<f32> {
    let notes = [329.63f32, 440.0, 523.25, 659.25, 880.0];
    let step = 0.06;
    let total = (sr as f32 * (step * notes.len() as f32 + 0.28)) as usize;
    let mut out = vec![0.0f32; total];
    for (idx, &freq) in notes.iter().enumerate() {
        let start = (idx as f32 * step * sr as f32) as usize;
        let len = (0.24 * sr as f32) as usize;
        for j in 0..len {
            let pos = start + j;
            if pos >= total {
                break;
            }
            let t = j as f32 / sr as f32;
            let env = (-t * 9.0).exp() * (t / 0.006).min(1.0);
            let s = (TAU * freq * t).sin() * 0.6 + (TAU * freq * 2.0 * t).sin() * 0.25;
            out[pos] += s * env * 0.38;
        }
    }
    for s in &mut out {
        *s = soft_clip(*s);
    }
    out
}

/// Яркий переливчатый аккорд для редких перков и синергий.
fn synth_synergy_samples(sr: u32) -> Vec<f32> {
    let notes = [523.25f32, 659.25, 783.99, 987.77, 1318.51, 1567.98];
    let step = 0.05;
    let total = (sr as f32 * (step * notes.len() as f32 + 0.42)) as usize;
    let mut out = vec![0.0f32; total];
    for (idx, &freq) in notes.iter().enumerate() {
        let start = (idx as f32 * step * sr as f32) as usize;
        let len = (0.38 * sr as f32) as usize;
        for j in 0..len {
            let pos = start + j;
            if pos >= total {
                break;
            }
            let t = j as f32 / sr as f32;
            let env = (-t * 6.0).exp() * (t / 0.008).min(1.0);
            let s = (TAU * freq * t).sin() * 0.55
                + (TAU * freq * 1.5 * t).sin() * 0.25
                + (TAU * freq * 2.0 * t).sin() * 0.18;
            out[pos] += s * env * 0.34;
        }
    }
    for s in &mut out {
        *s = soft_clip(*s);
    }
    out
}

/// Короткий искровой щелчок Near-Miss при опасном проходе вплотную к препятствию.
fn synth_near_miss_samples(sr: u32) -> Vec<f32> {
    let dur = 0.085;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut lfsr: u32 = 0x7713;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let bit = (lfsr ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
        lfsr = (lfsr >> 1) | (bit << 15);
        let noise = ((lfsr & 0xFF) as f32 / 127.5) - 1.0;

        let freq = 1480.0 + prog * 1350.0;
        phase += TAU * freq / sr as f32;
        let env = (-t * 36.0).exp() * (t / 0.002).min(1.0);
        let sig = phase.sin() * 0.55 + (phase * 1.5).sin() * 0.25 + noise * 0.30;
        out.push(soft_clip(sig * env * 0.45));
    }
    out
}

/// Резкий плазменный импульс включения лазера.
fn synth_laser_on_samples(sr: u32) -> Vec<f32> {
    let dur = 0.18;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut lfsr: u32 = 0x4F2A;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let bit = (lfsr ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
        lfsr = (lfsr >> 1) | (bit << 15);
        let noise = ((lfsr & 0xFF) as f32 / 127.5) - 1.0;

        let freq = 180.0 + (1.0 - prog).powf(2.0) * 1100.0;
        phase += TAU * freq / sr as f32;
        let env = (1.0 - prog).powf(1.3) * (t / 0.004).min(1.0);
        let buzz = (phase.sin() * 0.65 + (phase * 3.0).sin() * 0.25) + noise * 0.22;
        out.push(soft_clip(buzz * env * 0.44));
    }
    out
}

/// Мягкое затухание при выключении лазера.
fn synth_laser_off_samples(sr: u32) -> Vec<f32> {
    let dur = 0.15;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let freq = 520.0 * (1.0 - prog * 0.72);
        phase += TAU * freq / sr as f32;
        let env = (1.0 - prog).powf(1.6) * (t / 0.005).min(1.0);
        out.push((phase.sin() * 0.7 + (phase * 0.5).sin() * 0.3) * env * 0.30);
    }
    out
}

/// Ускоряющий свип при проезде по буст-плитке.
fn synth_boost_pad_samples(sr: u32) -> Vec<f32> {
    let dur = 0.14;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let freq = 340.0 + prog * prog * 980.0;
        phase += TAU * freq / sr as f32;
        let env = (1.0 - prog).powf(1.1) * (t / 0.005).min(1.0);
        out.push(soft_clip(
            (phase.sin() * 0.68 + (phase * 2.0).sin() * 0.24) * env * 0.42,
        ));
    }
    out
}

fn synth_laser_warn_samples(sr: u32) -> Vec<f32> {
    let dur = 0.16;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let env = (1.0 - prog).powf(1.3) * (t / 0.005).min(1.0);
        let s = (TAU * 920.0 * t).sin() * 0.5 + (TAU * 1380.0 * t).sin() * 0.3;
        out.push(s * env * 0.24);
    }
    out
}

fn synth_crash_samples(sr: u32) -> Vec<f32> {
    let dur = 0.38;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut lfsr: u32 = 0xACE1;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let freq = 220.0 * (1.0 - prog * 0.78);
        phase += TAU * freq / sr as f32;

        let bit = (lfsr ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
        lfsr = (lfsr >> 1) | (bit << 15);
        let noise = ((lfsr & 0xFF) as f32 / 127.5) - 1.0;

        let env = (1.0 - prog).powf(1.4);
        let tone =
            (phase.sin() * 0.65 + (phase * 0.5).sin().signum() * 0.2) + noise * 0.25 * (1.0 - prog);
        out.push(soft_clip(tone * env * 0.52));
    }
    out
}

fn synth_win_samples(sr: u32) -> Vec<f32> {
    let notes = [523.25f32, 659.25, 783.99, 1046.50, 1318.51];
    let step = 0.095;
    let total = (sr as f32 * (step * notes.len() as f32 + 0.35)) as usize;
    let mut out = vec![0.0f32; total];
    for (idx, &freq) in notes.iter().enumerate() {
        let start = (idx as f32 * step * sr as f32) as usize;
        let len = (0.35 * sr as f32) as usize;
        for j in 0..len {
            let pos = start + j;
            if pos >= total {
                break;
            }
            let t = j as f32 / sr as f32;
            let env = (-t * 6.5).exp() * (t / 0.008).min(1.0);
            let s = (TAU * freq * t).sin() * 0.65 + (TAU * freq * 1.5 * t).sin() * 0.2;
            out[pos] += s * env * 0.42;
        }
    }
    for s in &mut out {
        *s = soft_clip(*s);
    }
    out
}

/// Двухкаскадный бесшовный low-pass фильтр (~380 Гц) для «подводного» микса в паузе/Slow-Mo.
fn apply_seamless_lowpass(sr: u32, input: &[(f32, f32)], cutoff_hz: f32) -> Vec<(f32, f32)> {
    let dt = 1.0 / sr as f32;
    let rc = 1.0 / (TAU * cutoff_hz);
    let alpha = dt / (rc + dt);

    let mut l1 = 0.0f32;
    let mut r1 = 0.0f32;
    let mut l2 = 0.0f32;
    let mut r2 = 0.0f32;

    // Прогреваем фильтр на хвосте лупа, чтобы на границе 8с -> 0с не было скачка фазы/уровня
    let warmup = (sr as usize / 4).min(input.len());
    for &(xl, xr) in &input[input.len() - warmup..] {
        l1 += alpha * (xl - l1);
        r1 += alpha * (xr - r1);
        l2 += alpha * (l1 - l2);
        r2 += alpha * (r1 - r2);
    }

    let mut out = Vec::with_capacity(input.len());
    for &(xl, xr) in input {
        l1 += alpha * (xl - l1);
        r1 += alpha * (xr - r1);
        l2 += alpha * (l1 - l2);
        r2 += alpha * (r1 - r2);
        out.push((soft_clip(l2 * 1.35), soft_clip(r2 * 1.35)));
    }
    out
}

/// Процедурный синтез 3 сухих и 1 приглушённой (low-pass) бесшовных стерео-дорожек синтвейва (120 BPM, 8.0с).
fn synth_synthwave_layers(sr: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let total = (sr as f32 * MUSIC_LOOP_DUR) as usize;
    let step_dur = 0.125f32;
    let eighth_dur = 0.25f32;
    let beat_dur = BEAT_DUR;

    let chords: [f32; 4] = [110.0, 87.31, 130.81, 98.0];
    let lead_seq: [[f32; 8]; 4] = [
        [440.0, 523.25, 659.25, 523.25, 783.99, 659.25, 523.25, 440.0],
        [349.23, 440.0, 523.25, 440.0, 659.25, 523.25, 440.0, 349.23],
        [
            523.25, 659.25, 783.99, 659.25, 1046.5, 783.99, 659.25, 523.25,
        ],
        [392.0, 493.88, 587.33, 493.88, 783.99, 587.33, 493.88, 392.0],
    ];

    let mut bass_st = Vec::with_capacity(total);
    let mut drums_st = Vec::with_capacity(total);
    let mut lead_st = Vec::with_capacity(total);
    let mut full_mix = Vec::with_capacity(total);

    let mut bass_ph = 0.0f32;
    let mut bass_sub_ph = 0.0f32;
    let mut kick_ph = 0.0f32;
    let mut snare_ph = 0.0f32;
    let mut lead_ph_l = 0.0f32;
    let mut lead_ph_r = 0.0f32;
    let mut prev_step16 = usize::MAX;
    let mut prev_beat = usize::MAX;
    let mut prev_step8 = usize::MAX;
    let mut lfsr: u32 = 0xC0DE;

    for i in 0..total {
        let t = i as f32 / sr as f32;
        let step16 = ((t / step_dur) as usize).min(63);
        let bar = (step16 / 16).min(3);

        if step16 != prev_step16 {
            bass_ph = 0.0;
            bass_sub_ph = 0.0;
            prev_step16 = step16;
        }
        let in_step = (t - step16 as f32 * step_dur).max(0.0);
        let rem_step = (step_dur - in_step).max(0.0);
        let root = chords[bar];
        let bass_freq = if step16 % 4 == 3 { root * 2.0 } else { root };
        bass_ph = (bass_ph + bass_freq / sr as f32).fract();
        bass_sub_ph = (bass_sub_ph + (root * 0.5) / sr as f32).fract();
        let saw = bass_ph * 2.0 - 1.0;
        let env_b =
            (-in_step * 18.0).exp() * (in_step / 0.004).min(1.0) * (rem_step / 0.006).min(1.0);
        let b_sig = soft_clip((saw * 0.32 + (bass_sub_ph * TAU).sin() * 0.55) * env_b * 0.65);
        let b_width = (t * 0.5 * TAU).sin() * 0.06;
        let b_pair = (b_sig * (1.0 - b_width), b_sig * (1.0 + b_width));
        bass_st.push(b_pair);

        let bit = (lfsr ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
        lfsr = (lfsr >> 1) | (bit << 15);
        let noise = ((lfsr & 0xFF) as f32 / 127.5) - 1.0;

        let beat_idx = ((t / beat_dur) as usize).min(15);
        if beat_idx != prev_beat {
            kick_ph = 0.0;
            snare_ph = 0.0;
            prev_beat = beat_idx;
        }
        let beat_t = (t - beat_idx as f32 * beat_dur).max(0.0);
        let beat_rem = (beat_dur - beat_t).max(0.0);
        let beat_fade = (beat_t / 0.002).min(1.0) * (beat_rem / 0.006).min(1.0);

        let kick_freq = 128.0 * (-beat_t * 28.0).exp() + 42.0;
        kick_ph += TAU * kick_freq / sr as f32;
        let kick = kick_ph.sin() * (-beat_t * 14.0).exp() * beat_fade * 0.66;

        snare_ph += TAU * 190.0 / sr as f32;
        let snare = if beat_idx % 2 == 1 {
            (noise * 0.58 + snare_ph.sin() * 0.28) * (-beat_t * 16.0).exp() * beat_fade * 0.46
        } else {
            0.0
        };

        let step8 = ((t / eighth_dur) as usize).min(31);
        let in_eighth = (t - step8 as f32 * eighth_dur).max(0.0);
        let rem_eighth = (eighth_dur - in_eighth).max(0.0);
        let hat = noise
            * (-in_eighth * 58.0).exp()
            * (in_eighth / 0.0015).min(1.0)
            * (rem_eighth / 0.004).min(1.0)
            * 0.18;

        let d_pair = (
            soft_clip((kick + snare * 0.92 + hat * 1.15) * 0.85),
            soft_clip((kick + snare * 1.08 + hat * 0.85) * 0.85),
        );
        drums_st.push(d_pair);

        if step8 != prev_step8 {
            lead_ph_l = 0.0;
            lead_ph_r = 0.0;
            prev_step8 = step8;
        }
        let l_freq = lead_seq[bar][step8 % 8];
        lead_ph_l += TAU * (l_freq * 0.997) / sr as f32;
        lead_ph_r += TAU * (l_freq * 1.003) / sr as f32;
        let env_l =
            (-in_eighth * 9.5).exp() * (in_eighth / 0.008).min(1.0) * (rem_eighth / 0.008).min(1.0);
        let l_pair = (
            soft_clip((lead_ph_l.sin() * 0.65 + (lead_ph_l * 2.0).sin() * 0.2) * env_l * 0.55),
            soft_clip((lead_ph_r.sin() * 0.65 + (lead_ph_r * 2.0).sin() * 0.2) * env_l * 0.55),
        );
        lead_st.push(l_pair);

        full_mix.push((
            b_pair.0 * 0.62 + d_pair.0 * 0.40 + l_pair.0 * 0.34,
            b_pair.1 * 0.62 + d_pair.1 * 0.40 + l_pair.1 * 0.34,
        ));
    }

    let muffled_st = apply_seamless_lowpass(sr, &full_mix, 360.0);

    (
        encode_wav_stereo_pairs_i16(sr, &bass_st),
        encode_wav_stereo_pairs_i16(sr, &drums_st),
        encode_wav_stereo_pairs_i16(sr, &lead_st),
        encode_wav_stereo_pairs_i16(sr, &muffled_st),
    )
}
