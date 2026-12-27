use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use web_time::{SystemTime, UNIX_EPOCH};

static SEED_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Детерминированный кроссплатформенный PRNG для геймплея, генерации карт и реплеев.
#[derive(Clone, Debug)]
pub struct DetRng {
    inner: fastrand::Rng,
    seed: u64,
}

impl DetRng {
    pub fn from_seed(seed: u64) -> Self {
        let non_zero = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self {
            inner: fastrand::Rng::with_seed(non_zero),
            seed: non_zero,
        }
    }

    pub fn from_time_seed() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0x1234_5678_9ABC_DEF0, |d| d.as_nanos() as u64);
        let salt = SEED_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mixed = splitmix64(nanos ^ salt.wrapping_mul(0xA076_1D64_78BD_642F));
        Self::from_seed(mixed)
    }

    pub const fn seed(&self) -> u64 {
        self.seed
    }

    pub fn usize(&mut self, range: Range<usize>) -> usize {
        if range.start >= range.end {
            return range.start;
        }
        self.inner.usize(range)
    }

    pub fn i32(&mut self, range: Range<i32>) -> i32 {
        if range.start >= range.end {
            return range.start;
        }
        self.inner.i32(range)
    }

    pub fn f32(&mut self) -> f32 {
        self.inner.f32()
    }

    pub fn f32_range(&mut self, min: f32, max: f32) -> f32 {
        min + self.inner.f32() * (max - min)
    }

    pub fn bool(&mut self) -> bool {
        self.inner.bool()
    }

    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        self.inner.shuffle(slice);
    }
}

const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
