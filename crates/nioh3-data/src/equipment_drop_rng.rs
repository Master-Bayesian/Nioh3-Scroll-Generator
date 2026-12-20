//! Shared parent-stream operations used by original loot routines 0x9EBBBC and 0x6271DC.
use nioh3_domain::rng::{LcgStream, A_INV};

pub(crate) fn scaled(high: u16, width: u32) -> u32 {
    (f32::from(high) / 65536.0 * width as f32) as u32
}

pub(crate) fn draw(rng: &mut LcgStream, width: u32) -> u32 {
    scaled(rng.u16(), width)
}

pub(crate) fn bin(mut ticket: u32, weights: &[u32]) -> Option<usize> {
    weights.iter().position(|&weight| {
        if ticket < weight {
            return true;
        }
        ticket -= weight;
        false
    })
}

/// Every completion of the stored high half is considered. The starting state
/// and all intervening decisions are checked by the caller's forward transition.
pub(crate) fn find_origin(
    seed: u16,
    lengths: &[u8],
    low_halves: std::ops::RangeInclusive<u16>,
    mut accepts: impl FnMut(u32, u32) -> bool,
) -> Option<u32> {
    let first = (u32::from(seed) << 16) | u32::from(*low_halves.start());
    for &length in lengths {
        let mut start = first;
        let mut stride = 1u32;
        for _ in 0..length {
            start = start.wrapping_sub(1).wrapping_mul(A_INV);
            stride = stride.wrapping_mul(A_INV);
        }
        for low in low_halves.clone() {
            if accepts(start, (u32::from(seed) << 16) | u32::from(low)) {
                return Some(start);
            }
            start = start.wrapping_add(stride);
        }
    }
    None
}

#[derive(Clone, Copy)]
pub(crate) struct Reinforcement {
    pub base: f32,
    pub initial_cap: u16,
    pub absolute_cap: u16,
    pub offset: f32,
    pub half_width: f32,
    pub correction: bool,
    pub statistic: u16,
}

impl Reinforcement {
    /// A successful +3 trial skips both progress rolls. A nonpositive progress
    /// adjustment still advances the parent twice when the rank guard is open.
    pub fn roll(self, rng: &mut LcgStream, weights: &[u32; 6]) -> Option<u16> {
        const EDGES: [f32; 6] = [-1.5, -0.9, -0.3, 0.3, 0.9, 1.5];
        let bucket = bin(draw(rng, 10000), &weights[..5])?;
        let delta =
            f32::from(rng.u16()) / 65535.0 * (EDGES[bucket + 1] - EDGES[bucket]) + EDGES[bucket];
        let initial = ((self.base + delta) as u16).min(self.initial_cap);
        if initial > 5 && draw(rng, 10000) < weights[5] {
            return Some(initial.saturating_add(3).min(self.initial_cap));
        }
        if !self.correction {
            return Some(initial);
        }
        let center = (f32::from(self.statistic) - f32::from(self.absolute_cap) + 6.0 + self.offset)
            .clamp(self.offset, self.offset + 5.0);
        let span = 2.0 * self.half_width;
        let mut jitter = 0.0;
        for _ in 0..2 {
            jitter += (span - draw(rng, 10000) as f32 / 10000.0 * span) - self.half_width;
        }
        let extra = jitter + center;
        if extra <= 0.0 {
            return Some(initial);
        }
        let increased = initial
            .saturating_add(extra.round() as u16)
            .min(self.absolute_cap);
        Some(
            increased.min(
                self.absolute_cap
                    .saturating_sub(5)
                    .max(self.statistic.saturating_add(1)),
            ),
        )
    }
}
