//! Independent PC 3.1.1.0 contact arithmetic. Each operation rounds to binary32.
//! Do not fuse the interpolation, combine successive pools or round the HP total.
use super::{Issue, Result};
use crate::{
    catalog::{long, word},
    resources::float,
    Resources,
};

pub const REFERENCE_DEFENSE: u32 = 2636;
pub const TRAINING_DEFENSE_741_4: u32 = 2733;
pub const TRAINING_DEFENSE_741_0: u32 = 2773;
pub const ENDGAME_DEFENSE_146_50: u32 = 4771;

/// Evaluate a 1D linear/step curve in `ord 228` (`r.system_params`, 12 bytes/row)
/// matching native binary32 interpolation (`curves.py::interp(..., matrix=False)`).
pub fn linear_curve(r: &Resources, key: u16, x: f32) -> Result<f32> {
    if !x.is_finite() {
        return Err(Issue::Range);
    }
    let mut pts: Vec<(i32, f32, u8)> = r
        .system_params
        .rows()
        .iter()
        .filter(|row| word(row.as_slice(), 8) == key)
        .map(|row| (long(row, 0) as i32, float(row, 4), row[10]))
        .collect();
    if pts.is_empty() || pts.iter().any(|(_, y, _)| !y.is_finite()) {
        return Err(Issue::Growth);
    }
    pts.sort_by_key(|p| p.0);
    let j = pts.partition_point(|&(a, _, _)| (a as f32) <= x);
    if j == 0 {
        return Ok(pts[0].1);
    }
    if j >= pts.len() || pts[j].2 == 0 {
        return Ok(pts[j - 1].1);
    }
    let (a, y0, _) = pts[j - 1];
    let (b, y1, _) = pts[j];
    if b <= a {
        return Ok(y0);
    }
    let t = ((x - a as f32) / (b as f32 - a as f32)).clamp(0.0, 1.0);
    Ok(y0 + t * (y1 - y0))
}

#[derive(Clone, Debug)]
pub struct Correction {
    curve: Vec<(f32, f32)>,
    above: [f32; 3],
    below: [f32; 3],
}

/// IEEE-754 binary32 next representable float toward `+inf`.
#[inline]
pub(super) fn next_up_f32(x: f32) -> f32 {
    if x.is_nan() || x == f32::INFINITY {
        return x;
    }
    if x == 0.0 {
        return f32::from_bits(1);
    }
    let bits = x.to_bits();
    if x > 0.0 {
        f32::from_bits(bits + 1)
    } else {
        f32::from_bits(bits - 1)
    }
}

/// IEEE-754 binary32 next representable float toward `-inf`.
#[inline]
pub(super) fn next_down_f32(x: f32) -> f32 {
    if x.is_nan() || x == f32::NEG_INFINITY {
        return x;
    }
    if x == 0.0 {
        return f32::from_bits(0x8000_0001);
    }
    let bits = x.to_bits();
    if x > 0.0 {
        f32::from_bits(bits - 1)
    } else {
        f32::from_bits(bits + 1)
    }
}

impl Correction {
    pub fn read(r: &Resources) -> Result<Self> {
        let mut curve: Vec<_> = r
            .system_params
            .rows()
            .iter()
            .filter(|x| word(x.as_slice(), 8) == 0x7982)
            .map(|row| ((long(row, 0) as i32) as f32, float(row, 4)))
            .collect();
        curve.sort_by(|a, b| a.0.total_cmp(&b.0));
        if curve.len() < 2
            || curve.iter().any(|(_, y)| !y.is_finite() || *y < 0.0)
            || curve.windows(2).any(|pair| pair[0].0 >= pair[1].0)
        {
            return Err(Issue::Growth);
        }
        let param = |key| r.param(key).map_err(|_| Issue::Growth);
        let above = [param(0xfc65)?, param(0xb6e6)?, param(0x206e)?];
        let below = [param(0x411)?, param(0x1822)?, param(0xff18)?];
        for [first, repeat, ratio] in [above, below] {
            if !first.is_finite()
                || !repeat.is_finite()
                || first < 0.0
                || repeat < 0.0
                || !(0.0..1.0).contains(&ratio)
            {
                return Err(Issue::Growth);
            }
        }
        Ok(Self {
            curve,
            above,
            below,
        })
    }
    pub fn coefficient(&self, attack: u32) -> f32 {
        let x = attack as f32;
        let index = self.curve.partition_point(|(a, _)| *a < x);
        if index == 0 {
            return self.curve[0].1;
        }
        let (a, b) = self.curve[index - 1];
        match self.curve.get(index) {
            Some(&(_, d)) if a <= 0.0 && b <= 0.0 => d,
            Some(&(c, d)) => b + ((x - a) / (c - a)) * (d - b),
            None => b,
        }
    }
    pub fn correct(&self, base: f32, attack: u32, defense: u32) -> Result<f32> {
        if !base.is_finite() || base < 0.0 {
            return Err(Issue::Range);
        }
        let [first, repeat, ratio] = if attack > defense {
            self.above
        } else {
            self.below
        };
        let mut block = first * base;
        let mut remaining = ((attack as f32) - (defense as f32)).abs();
        let mut amount = 0.0f32;
        for _ in 0..512 {
            if remaining < 1.0 {
                break;
            }
            if remaining <= block {
                amount += remaining;
                remaining = 0.0;
                break;
            }
            amount += block;
            remaining = (remaining - block) * ratio;
            block = repeat * base;
        }
        if remaining >= 1.0 || !amount.is_finite() {
            return Err(Issue::Range);
        }
        Ok(if defense > attack {
            base - amount
        } else {
            base + amount
        })
    }
    /// Provably sound upper bound on `self.correct(base, attack, defense)` over ALL
    /// `base` in `[b_lo, b_hi]` (with `0.0 <= b_lo <= b_hi`).
    ///
    /// Because the native recurrence truncates when `remaining < 1.0`, a larger `base`
    /// can drop `remaining` just below `1.0` one iteration earlier and yield strictly
    /// lower corrected damage (see AUDIT.md F4: imbue 439 -> 108 vs 440 -> 107).
    /// This directed-interval recurrence propagates `(r_hi, amount_hi)` using `block_lo`
    /// for the continuing residual and `min(r_hi, block_hi)` for each step gain, with
    /// outward IEEE-754 binary32 rounding at every step.
    pub fn correct_upper_interval(
        &self,
        b_lo: f32,
        b_hi: f32,
        attack: u32,
        defense: u32,
    ) -> Result<f32> {
        if !b_lo.is_finite() || !b_hi.is_finite() || b_lo < 0.0 || b_lo > b_hi {
            return Err(Issue::Range);
        }
        if b_lo == b_hi {
            return self.correct(b_hi, attack, defense);
        }
        if defense >= attack {
            // In the `below` branch every iteration adds a nonnegative step to `amount`
            // and returns `base - amount <= base <= b_hi`.
            return Ok(b_hi);
        }
        let [first, repeat, ratio] = self.above;
        let mut block_lo = next_down_f32(first * b_lo).max(0.0);
        let mut block_hi = next_up_f32(first * b_hi);
        let mut r_hi = ((attack as f32) - (defense as f32)).abs();
        let mut amount_hi = 0.0f32;
        for _ in 0..512 {
            if r_hi < 1.0 {
                break;
            }
            if r_hi <= block_lo {
                amount_hi = next_up_f32(amount_hi + r_hi);
                r_hi = 0.0;
                break;
            }
            let step_hi = r_hi.min(block_hi);
            amount_hi = next_up_f32(amount_hi + step_hi);
            let diff_hi = if r_hi > block_lo {
                next_up_f32(r_hi - block_lo)
            } else {
                0.0
            };
            r_hi = next_up_f32(diff_hi * ratio);
            block_lo = next_down_f32(repeat * b_lo).max(0.0);
            block_hi = next_up_f32(repeat * b_hi);
        }
        if r_hi >= 1.0 || !amount_hi.is_finite() {
            // Unconditionally sound fallback: channel cap (999_999) bounds all legal hits.
            return Ok(f32::INFINITY);
        }
        Ok(next_up_f32(b_hi + amount_hi))
    }
    /// Ordinary, non-alternate physical path, before status and equipment pools.
    pub fn physical(&self, motion: u16, attack: u32, defense: u32) -> Result<f32> {
        let initial = (f32::from(motion) * 0.01) * 500.0;
        self.correct(initial * self.coefficient(attack), attack, defense)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Factors {
    pub up: f32,
    pub down: f32,
}
impl Default for Factors {
    fn default() -> Self {
        Self { up: 1.0, down: 1.0 }
    }
}
impl Factors {
    pub fn push(&mut self, x: f32) -> Result<()> {
        if !x.is_finite() || x < 0.0 {
            return Err(Issue::Range);
        }
        if x >= 1.0 {
            self.up += x - 1.0;
        } else {
            self.down *= x;
        }
        Ok(())
    }
    pub fn value(self) -> f32 {
        self.up * self.down
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Channel {
    pub raw: f32,
    pub initial: Factors,
    pub equipment: Factors,
    pub final_pool: Factors,
    pub skill: f32,
    pub packet: f32,
    pub minimum: bool,
    pub cap: u32,
}
impl Channel {
    pub fn settle(self) -> Result<u32> {
        let mut last = self.final_pool;
        last.push(self.skill)?;
        last.push(self.packet)?;
        let value = ((self.raw * self.initial.value()) * self.equipment.value()) * last.value();
        channel_hp(value, self.minimum, self.cap)
    }
}

pub fn channel_hp(value: f32, allow_min: bool, cap: u32) -> Result<u32> {
    if !value.is_finite() || cap == 0 {
        return Err(Issue::Range);
    }
    if value < 1.0 {
        return Ok(u32::from(allow_min));
    }
    Ok((value as u32).min(cap))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub physical: u32,
    pub element: u32,
}
impl Hit {
    pub fn settle(physical: Channel, element: Channel) -> Result<Self> {
        Ok(Self {
            physical: physical.settle()?,
            element: element.settle()?,
        })
    }
    pub fn total(self) -> u64 {
        u64::from(self.physical) + u64::from(self.element)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_component_has_its_own_minimum_and_truncation() -> Result<()> {
        let base = Channel {
            raw: 228.0058,
            initial: Factors::default(),
            equipment: Factors::default(),
            final_pool: Factors::default(),
            skill: 1.0,
            packet: 1.0,
            minimum: true,
            cap: 999999,
        };
        let second = Channel {
            raw: 0.8584863,
            ..base
        };
        let observed = Hit::settle(base, second)?;
        assert_eq!(
            observed,
            Hit {
                physical: 228,
                element: 1
            }
        );
        assert_eq!(observed.total(), 229);
        assert_eq!(
            Hit::settle(
                base,
                Channel {
                    minimum: false,
                    ..second
                }
            )?
            .element,
            0
        );
        assert_eq!(channel_hp(1234567.0, false, 999999)?, 999999);
        assert_eq!(channel_hp(f32::NAN, false, 999999), Err(Issue::Range));
        Ok(())
    }
    #[test]
    fn interpolation_and_both_sides_of_the_gap_are_ordered() -> Result<()> {
        let engine = Correction {
            curve: vec![(2631.0, 4.431), (2633.0, 4.433)],
            above: [0.2, 0.1, 0.5],
            below: [0.4, 0.1, 0.25],
        };
        assert_eq!(engine.coefficient(50), 4.431);
        assert_eq!(engine.coefficient(9000), 4.433);
        assert_eq!(engine.correct(100.0, 1000, 1000)?, 100.0);
        assert_eq!(engine.correct(100.0, 1030, 1000)?, 125.0);
        assert_eq!(engine.correct(100.0, 970, 1000)?, 70.0);
        assert_eq!(engine.correct(100.0, 920, 1000)?, 50.0);
        Ok(())
    }
    #[test]
    fn excesses_add_and_reductions_multiply() -> Result<()> {
        let mut factors = Factors::default();
        for x in [1.25, 0.25, 1.5, 0.5] {
            factors.push(x)?;
        }
        assert_eq!(factors.value(), 1.75 * 0.125);
        assert_eq!(factors.push(f32::INFINITY), Err(Issue::Range));
        Ok(())
    }
    /// AUDIT.md F4 regression witnesses: verify that `correct_upper_interval` strictly
    /// encloses the non-monotonic `remaining < 1.0` cutoff at BOTH published witnesses
    /// (`imbue 439 -> 108` vs `440 -> 107`, and `imbue 162 -> 109` vs `163 -> 108`).
    #[test]
    fn correct_upper_interval_encloses_f4_non_monotone_imbue_witnesses() -> Result<()> {
        let engine = Correction {
            curve: vec![(100.0, 1.0), (2632.0, 4.432)],
            above: [0.10, 0.05, 0.80],
            below: [0.05, 0.05, 0.70],
        };
        // Witness 1: motion=1, attack=2632, defense=2621, coef=4.432, imbue in [439, 440]
        let base1 = |imbue: u32| ((1.0f32 * 0.01) * 500.0) * (imbue as f32 * 0.01) * 4.432;
        let r439 = engine.correct(base1(439), 2632, 2621)?;
        let r440 = engine.correct(base1(440), 2632, 2621)?;
        assert_eq!(r439 as u32, 108);
        assert_eq!(r440 as u32, 107);
        let u1 = engine.correct_upper_interval(base1(439), base1(440), 2632, 2621)?;
        assert!(
            u1 >= r439 && u1 >= r440,
            "u1={u1} must enclose 439 ({r439}) & 440 ({r440})"
        );
        let u1_wide = engine.correct_upper_interval(base1(1), base1(440), 2632, 2621)?;
        assert!(u1_wide >= r439 && u1_wide >= r440);
        // Witness 2: motion=12, attack=100, defense=89, coef=1.0, mult=1.01, imbue in [162, 163]
        let base2 = |imbue: u32| ((12.0f32 * 0.01) * 500.0) * (imbue as f32 * 0.01) * 1.0;
        let r162 = engine.correct(base2(162), 100, 89)?;
        let r163 = engine.correct(base2(163), 100, 89)?;
        assert_eq!((r162 * 1.01) as u32, 109);
        assert_eq!((r163 * 1.01) as u32, 108);
        let u2 = engine.correct_upper_interval(base2(162), base2(163), 100, 89)?;
        assert!(
            u2 >= r162 && u2 >= r163,
            "u2={u2} must enclose 162 ({r162}) & 163 ({r163})"
        );
        assert!((u2 * 1.01) as u32 >= 109);
        Ok(())
    }
}
