use std::f32::consts::TAU;

use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound};

pub struct AudioBank {
    pub eat: Option<Sound>,
    pub bonus: Option<Sound>,
    pub turn: Option<Sound>,
    pub crash: Option<Sound>,
    pub win: Option<Sound>,
    pub toggle: Option<Sound>,
    pub muted: bool,
}

impl AudioBank {
    pub async fn init(muted: bool) -> Self {
        let eat = load_sound_from_bytes(&synth_eat_wav()).await.ok();
        let bonus = load_sound_from_bytes(&synth_bonus_wav()).await.ok();
        let turn = load_sound_from_bytes(&synth_turn_wav()).await.ok();
        let crash = load_sound_from_bytes(&synth_crash_wav()).await.ok();
        let win = load_sound_from_bytes(&synth_win_wav()).await.ok();
        let toggle = load_sound_from_bytes(&synth_toggle_wav()).await.ok();
        Self {
            eat,
            bonus,
            turn,
            crash,
            win,
            toggle,
            muted,
        }
    }

    pub fn play(&self, sound: &Option<Sound>, volume: f32) {
        if self.muted {
            return;
        }
        if let Some(snd) = sound {
            play_sound(
                snd,
                PlaySoundParams {
                    looped: false,
                    volume,
                },
            );
        }
    }
}

fn encode_wav_mono_i16(sample_rate: u32, samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let val = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        buf.extend_from_slice(&val.to_le_bytes());
    }
    buf
}

fn synth_eat_wav() -> Vec<u8> {
    let sr = 44_100u32;
    let dur = 0.14;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let prog = t / dur;
        let freq = if prog < 0.45 { 540.0 } else { 810.0 };
        phase += TAU * freq / sr as f32;
        let env = (1.0 - prog).powf(1.6) * (t / 0.008).min(1.0);
        let wave = phase.sin() * 0.75 + (phase * 2.0).sin() * 0.25;
        out.push(wave * env * 0.52);
    }
    encode_wav_mono_i16(sr, &out)
}

fn synth_bonus_wav() -> Vec<u8> {
    let sr = 44_100u32;
    let notes = [523.25f32, 659.25, 783.99, 1046.50];
    let note_dur = 0.075;
    let total = (sr as f32 * note_dur * notes.len() as f32) as usize;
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
            out[pos] += s * env * 0.4;
        }
    }
    encode_wav_mono_i16(sr, &out)
}

fn synth_turn_wav() -> Vec<u8> {
    let sr = 44_100u32;
    let dur = 0.032;
    let n = (sr as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let env = (1.0 - t / dur).powf(2.2);
        let freq = 260.0 + (t / dur) * 90.0;
        out.push((TAU * freq * t).sin() * env * 0.28);
    }
    encode_wav_mono_i16(sr, &out)
}

fn synth_toggle_wav() -> Vec<u8> {
    let sr = 44_100u32;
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
    encode_wav_mono_i16(sr, &out)
}

fn synth_crash_wav() -> Vec<u8> {
    let sr = 44_100u32;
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
        out.push(tone * env * 0.5);
    }
    encode_wav_mono_i16(sr, &out)
}

fn synth_win_wav() -> Vec<u8> {
    let sr = 44_100u32;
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
            out[pos] += s * env * 0.4;
        }
    }
    encode_wav_mono_i16(sr, &out)
}
