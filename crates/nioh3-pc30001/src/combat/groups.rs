//! Ordered accumulation, per-style tier checks and the one-piece reduction.
use super::{item::Stats, tables::Tables, Issue, Result};
use crate::{
    catalog::{long, word},
    Resources,
};
use std::collections::HashMap;

pub(super) const REQUIREMENTS: [u16; 7] = [0xf8b5, 0xecc5, 0x4329, 0x3711, 0x89de, 0x35be, 0xb51b];
pub const REDUCTION: u16 = 0x38ba;
pub const BOTH_SPIRITS: u16 = 0x8508;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Value {
    raw: u32,
    extra: u16,
}
impl Value {
    fn add(&mut self, key: u16, raw: u32, maximum: bool, cap: u32) -> Result<()> {
        if key == REDUCTION {
            self.raw = self.raw.max(raw);
        } else if maximum {
            self.raw = self.raw.max(raw);
            self.extra = self.extra.checked_add(1).ok_or(Issue::Range)?;
        } else {
            self.raw = self.raw.checked_add(raw).ok_or(Issue::Range)?.min(cap);
        }
        self.raw
            .checked_add(u32::from(self.extra))
            .ok_or(Issue::Range)?;
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Groups {
    values: HashMap<u16, Value>,
    order: Vec<u16>,
}

impl Groups {
    pub(super) fn omit(&mut self, key: u16) {
        self.values.remove(&key);
        self.order.retain(|&k| k != key);
    }
    pub fn get(&self, key: u16) -> u32 {
        self.lookup(key).unwrap_or(0)
    }
    pub fn lookup(&self, key: u16) -> Option<u32> {
        self.values.get(&key).map(|v| v.raw + u32::from(v.extra))
    }
    pub fn rows(&self) -> impl Iterator<Item = (u16, u32, u16)> + '_ {
        self.order.iter().map(|k| {
            let v = self.values[k];
            (*k, v.raw, v.extra)
        })
    }
    pub(super) fn add(&mut self, r: &Resources, stats: &Stats, key: u16, raw: u32) -> Result<()> {
        if key == 0 {
            return Ok(());
        }
        let row = r.group(key).map_err(|_| Issue::UnknownItem)?;
        if let Some(i) = REQUIREMENTS.iter().position(|&x| x == key) {
            if stats[i] < raw {
                return Ok(());
            }
        }
        let cap = long(row, 4);
        let cap = if cap as i32 >= 0 { cap } else { u32::MAX };
        if let Some(v) = self.values.get_mut(&key) {
            v.add(key, raw, row[80] & 4 != 0, cap)?;
        } else if self.order.len() < 256 {
            self.order.push(key);
            self.values.insert(
                key,
                Value {
                    raw: raw.min(cap),
                    extra: 0,
                },
            );
        }
        Ok(())
    }
    pub fn collect(&mut self, r: &Resources, stats: &Stats, lines: &[(u16, u32)]) -> Result<()> {
        for &(key, raw) in lines {
            self.add(r, stats, key, raw)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Pieces {
    pub side: u16,
    pub levels: [u16; 7],
    pub plus: [bool; 7],
}

impl Pieces {
    pub fn count(&self) -> u32 {
        self.levels.iter().filter(|&&x| x != 0).count() as u32
    }
    pub fn enhanced(&self) -> u32 {
        self.plus.iter().filter(|&&x| x).count() as u32
    }
    fn add(&mut self, entry: &[u8; 220], item: u16, lv: u16, plus: bool) {
        if lv == 0 {
            return;
        }
        if long(entry, 16) != 0 {
            if let Some(i) = (0..7).find(|&i| word(entry, 24 + 4 * i) == item) {
                if self.levels[i] < lv {
                    self.levels[i] = lv;
                    self.plus[i] |= plus;
                }
            }
        } else {
            self.levels[6] = lv;
            self.levels.sort_unstable_by(|a, b| b.cmp(a));
        }
    }
    fn level(&self, threshold: u32, reduced: u32) -> usize {
        let n = threshold.saturating_sub(reduced).min(self.count()).max(1) as usize;
        let mut values = self.levels;
        values.sort_unstable_by(|a, b| b.cmp(a));
        values[..n].iter().map(|&x| usize::from(x)).sum::<usize>() / n
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TierId {
    pub side: u16,
    pub slot: u8,
    pub foreign: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LockedSet {
    pub side: u16,
    pub threshold: u32,
    pub plus_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reward {
    pub id: TierId,
    pub threshold: u32,
    pub plus_only: bool,
    pub key: u16,
    pub raw: u32,
}

/// Remove a single source during replay without changing any physical item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Omission {
    #[default]
    None,
    Tier(TierId),
    ActiveReduction,
}
#[derive(Clone, Debug, Default)]
pub struct WornSets {
    pub pieces: Vec<Pieces>,
    pub reduction: bool,
}
impl WornSets {
    /// Preserve tier eligibility, including enhanced tiers. Its numeric value
    /// can change with the average level of the qualifying members.
    pub fn preserves(&self, required: &[Reward]) -> bool {
        let credit = u32::from(self.reduction);
        required.iter().all(|t| {
            self.pieces.iter().any(|row| {
                if row.side != t.id.side || row.count() == 0 {
                    return false;
                }
                let n = if t.plus_only {
                    row.enhanced()
                } else {
                    row.count()
                };
                n + credit >= t.threshold
            })
        })
    }
    /// Exact hard-constraint satisfaction for user-locked sets/Graces.
    pub fn satisfies_locked(&self, locked: &[LockedSet]) -> bool {
        let credit = u32::from(self.reduction);
        locked.iter().all(|req| {
            self.pieces.iter().any(|row| {
                if row.side != req.side || row.count() == 0 {
                    return false;
                }
                let n = if req.plus_only {
                    row.enhanced()
                } else {
                    row.count()
                };
                n + credit >= req.threshold
            })
        })
    }
    pub(super) fn add(
        &mut self,
        t: &Tables,
        side: u16,
        item: u16,
        lv: u16,
        plus: bool,
    ) -> Result<()> {
        let Some(entry) = t.set(side) else {
            return Ok(());
        };
        if let Some(row) = self.pieces.iter_mut().find(|x| x.side == side) {
            row.add(entry, item, lv, plus);
        } else if self.pieces.len() < 20 {
            let mut row = Pieces {
                side,
                ..Pieces::default()
            };
            row.add(entry, item, lv, plus);
            self.pieces.push(row);
        } else {
            return Err(Issue::Range);
        }
        Ok(())
    }
    pub fn rewards(&self, t: &Tables, foreign: bool) -> Result<Vec<Reward>> {
        let mut rewards = Vec::new();
        self.visit(t, foreign, |reward| {
            rewards.push(reward);
            Ok(false)
        })?;
        Ok(rewards)
    }
    pub(super) fn visit(
        &self,
        t: &Tables,
        foreign: bool,
        mut emit: impl FnMut(Reward) -> Result<bool>,
    ) -> Result<bool> {
        let mut repeat = false;
        let reduced = u32::from(self.reduction);
        for row in &self.pieces {
            let count = row.count();
            if count + reduced <= 1 || count == 0 {
                continue;
            }
            let entry = t.set(row.side).ok_or(Issue::Layout)?;
            for off in (52..220).step_by(24) {
                let key = word(entry, off + 8);
                if key == 0 {
                    continue;
                }
                let threshold = long(entry, off);
                let flags = long(entry, off + 4);
                if foreign && flags & 2 == 0 {
                    continue;
                }
                let n = if flags & 1 != 0 {
                    row.enhanced()
                } else {
                    count
                };
                if n + reduced < threshold {
                    continue;
                }
                let level = row.level(threshold, reduced).min(500);
                let col = long(entry, off + 12) as usize;
                if col >= 5 {
                    return Err(Issue::Layout);
                }
                let rate = word(t.set_levels.row(level).map_err(|_| Issue::Layout)?, col * 2);
                let base = i64::from(long(entry, off + 16) as i32);
                let slope = i64::from(long(entry, off + 20) as i32);
                let amount = base + (slope * i64::from(rate)) / 1000;
                let raw = u32::try_from(amount).map_err(|_| Issue::Range)?;
                repeat |= emit(Reward {
                    id: TierId {
                        side: row.side,
                        slot: ((off - 52) / 24) as u8,
                        foreign,
                    },
                    threshold,
                    plus_only: flags & 1 != 0,
                    key,
                    raw,
                })?;
            }
        }
        Ok(repeat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_preserved_tier_requires_the_same_side_and_member_grade() {
        let id = TierId {
            side: 42,
            slot: 0,
            foreign: false,
        };
        let mut t = Reward {
            id,
            threshold: 3,
            plus_only: true,
            key: 13,
            raw: 1,
        };
        let mut set = WornSets {
            pieces: vec![Pieces {
                side: 42,
                levels: [90, 90, 0, 0, 0, 0, 0],
                plus: [true, false, false, false, false, false, false],
            }],
            reduction: true,
        };
        assert!(!set.preserves(&[t]));
        set.pieces[0].plus[1] = true;
        assert!(set.preserves(&[t]));
        set.reduction = false;
        assert!(!set.preserves(&[t]));
        set.pieces[0].levels[2] = 90;
        t.plus_only = false;
        assert!(set.preserves(&[t]));
        t.id.side = 7;
        assert!(!set.preserves(&[t]));
    }
    #[test]
    fn one_reduction_and_distinct_duplicate_semantics() -> Result<()> {
        let mut v = Value { raw: 11, extra: 0 };
        v.add(REDUCTION, 10, true, 99)?;
        assert_eq!((v.raw, v.extra), (11, 0));
        v.add(0xf2ca, 10, true, 99)?;
        assert_eq!((v.raw, v.extra), (11, 1));
        let mut c = Value { raw: 750, extra: 0 };
        c.add(0xec, 80, false, 800)?;
        assert_eq!(c.raw, 800);
        Ok(())
    }
    #[test]
    fn plus_state_follows_only_a_strictly_better_duplicate() {
        let mut entry = [0; 220];
        entry[16] = 1;
        entry[24] = 4;
        let mut pieces = Pieces::default();
        for (lv, flag) in [(120, false), (120, true), (119, true)] {
            pieces.add(&entry, 4, lv, flag);
        }
        assert_eq!(pieces.enhanced(), 0);
        pieces.add(&entry, 4, 121, true);
        pieces.add(&entry, 4, 123, false);
        assert_eq!(
            (pieces.enhanced(), pieces.count(), pieces.level(2, 1)),
            (1, 1, 123)
        );
    }
    #[test]
    fn eighth_grace_does_not_keep_the_maximum_of_eight() {
        let mut pieces = Pieces::default();
        for lv in [150, 175, 184, 185, 180, 170, 133, 10] {
            pieces.add(&[0; 220], 1, lv, true);
        }
        assert_eq!(pieces.levels, [185, 184, 180, 175, 170, 150, 10]);
        assert_eq!(pieces.level(4, 1), 183);
        assert_eq!(pieces.enhanced(), 0);
    }
}
