//! Ordinary actor fields read by the controlled contact and paid-route evaluators.
use super::{equipment::Assembly, profile::Actor, Issue, Result};
use crate::{catalog::word, Resources};

const DEFENSE: [(u16, u16); 7] = [
    (0xdcbd, 0x6498),
    (0xb00a, 0x8d7e),
    (0x39b8, 0x14fd),
    (0x24ee, 0x3b50),
    (0xe5b9, 0x52f6),
    (0x09b1, 0x13d0),
    (0x8997, 0x5be3),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vitals {
    pub hp: u32,
    pub ki: u32,
    pub defense: u32,
    pub capacity: u32,
    pub agility: u32,
    pub toughness: u32,
    /// Native PC 3.1.1.0 toughness grade (`0xA76FB4`): `0 = AA`, `1 = A`, `2 = B`, `3 = C`.
    pub toughness_grade: u8,
}

/// Verified PC 3.1.1.0 toughness grade classifier (`0xA76FB4` / `0x1C50D1E`):
/// `0 (AA)` iff `unlocked (0x4329) && toughness >= 320`, `1 (A)` iff `>= 260`,
/// `2 (B)` iff `>= 130`, `3 (C)` otherwise.
pub const fn toughness_grade(toughness: u32, unlocked: bool) -> u8 {
    if unlocked && toughness >= 320 {
        0
    } else if toughness >= 260 {
        1
    } else if toughness >= 130 {
        2
    } else {
        3
    }
}

pub fn agility(weight: u32, capacity: u32, boost: u32, unlocked: bool) -> u32 {
    if weight > capacity {
        return 0;
    }
    if capacity == 0 {
        return 100;
    }
    let ratio = 1000 * u64::from(weight) / u64::from(capacity);
    let base: u32 = match ratio {
        0..=200 if unlocked => 0,
        0..=300 => 1,
        301..=700 => 2,
        _ => 3,
    };
    [100, 80, 50, 20][base.saturating_sub(boost).max(u32::from(!unlocked)) as usize]
}
pub(super) fn grade(r: &Resources, key: u16, x: u32, v: u32) -> Result<f32> {
    let y = r
        .bonus_value(
            key,
            i32::try_from(x).map_err(|_| Issue::Range)?,
            v.min(255) as u16,
        )
        .map_err(|_| Issue::Growth)?;
    if y.is_finite() {
        Ok(y)
    } else {
        Err(Issue::Range)
    }
}

impl Assembly {
    pub fn vitals(&self, r: &Resources, actor: &Actor) -> Result<Vitals> {
        let field = |n: u32, column| -> Result<u32> {
            let row = r
                .challenge_control
                .row(n.clamp(1, 999) as usize)
                .map_err(|_| Issue::Growth)?;
            Ok(u32::from(word(row, column)))
        };
        let g = &self.groups;
        let a = actor.attributes;
        let st = field(a[2], 12)?;
        let health_bonus = match g.lookup(0x5d3a) {
            Some(level) => (grade(r, 0xfa3e, 1, level)? * 0.01 * st as f32) as u32,
            None => 0,
        };
        let plus = |values: &[u32]| {
            values
                .iter()
                .try_fold(0u32, |v, &x| v.checked_add(x).ok_or(Issue::Range))
        };
        let hp = plus(&[
            field(actor.level, 0)?,
            field(a[0], 2)?,
            st,
            health_bonus,
            g.get(0xb1b6),
            g.get(0x0860),
        ])?;
        let ki = plus(&[field(a[1], 4)?, g.get(0x7f69)])?;
        let mut defense = plus(&[self.defense, g.get(0x4bb6), g.get(0xda05), g.get(0x1880)])?;
        for ((key, curve), stat) in DEFENSE.into_iter().zip(a) {
            if let Some(tier) = g.lookup(key) {
                defense = plus(&[defense, grade(r, curve, stat, tier)? as u32])?;
            }
        }
        let base = field(a[2], if self.style == 0 { 8 } else { 10 })?;
        let capacity = plus(&[base, (base as f32 * g.get(0xb3fe) as f32 * 0.001) as u32])?;
        // Native 0x1CB72E4 grants +1 agility tier (BANK+0x668) when 0xE63F is active and all 5 armor pieces are red armor.
        let boost = u32::from(self.red_count == 5 && g.lookup(0xe63f).is_some());
        let unlocked = g.lookup(0x4329).is_some();
        let agility = agility(self.weight, capacity, boost, unlocked);
        let toughness = plus(&[self.toughness, g.get(0xecc1)])?;
        let toughness_grade = toughness_grade(toughness, unlocked);
        Ok(Vitals {
            hp,
            ki,
            defense,
            capacity,
            agility,
            toughness,
            toughness_grade,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overload_precedes_ratio_and_tiers() {
        assert_eq!(agility(1502, 1501, 1, true), 0);
        assert_eq!(agility(301, 1001, 0, false), 80);
        assert_eq!(agility(301, 1000, 0, false), 50);
        assert_eq!(agility(301, 1000, 1, false), 80);
        assert_eq!(agility(200, 1000, 0, true), 100);
        assert_eq!(agility(0, 0, 0, false), 100);
        assert_eq!(toughness_grade(129, false), 3);
        assert_eq!(toughness_grade(130, false), 2);
        assert_eq!(toughness_grade(259, false), 2);
        assert_eq!(toughness_grade(260, false), 1);
        assert_eq!(toughness_grade(400, false), 1);
        assert_eq!(toughness_grade(319, true), 1);
        assert_eq!(toughness_grade(320, true), 0);
    }
}
