//! Search contract. A plan is a physical row for each of the eleven slots of
//! the active page and two Yang slots. The opposite page and Yin are immutable.
use super::{
    rank::{Goal, Line},
    Issue, Result,
};
use nioh3_water::exact::Proof;
use std::{collections::HashMap, thread};

pub const EMPTY: u16 = u16::MAX;
pub const SLOTS: usize = 13;
pub type Plan = [u16; SLOTS];
pub(super) const PAIRS: [(usize, usize); 3] = [(0, 1), (8, 9), (11, 12)];
#[derive(Clone, Copy, Debug, Default)]
pub struct Mark {
    pub side: u16,
    /// The row can be the attacking weapon for this request.
    pub attacks: bool,
    /// Zero for a Grace. A named set counts the same table member just once.
    pub member: u16,
    /// Active only when new Yang cores must have distinct item types.
    pub core_kind: Option<u16>,
    pub plus: bool,
    pub reduced: bool,
}
#[derive(Clone, Debug)]
pub struct Domain {
    pub base: Plan,
    pub slots: [Vec<u16>; SLOTS],
    pub marks: Vec<Mark>,
    /// True when solving Pure Bare-Handed (`0x3C2E`, families 16..=17), where the attacking
    /// melee hand must be `EMPTY` while the offhand melee slot may hold any weapon or `EMPTY`.
    pub bare_handed: bool,
}
impl Domain {
    pub(super) fn mark(&self, id: u16) -> Mark {
        if id == EMPTY {
            Mark::default()
        } else {
            self.marks[usize::from(id)]
        }
    }
    pub(super) fn compatible_cores(&self, p: &Plan) -> bool {
        p[11..] == self.base[11..]
            || self
                .mark(p[11])
                .core_kind
                .is_none_or(|k| Some(k) != self.mark(p[12]).core_kind)
    }
    pub fn valid(&self, p: &Plan) -> bool {
        self.slots
            .iter()
            .zip(p)
            .all(|(q, id)| q.binary_search(id).is_ok())
            && PAIRS
                .into_iter()
                .all(|(i, j)| p[i] == EMPTY || p[i] != p[j])
            && self.compatible_cores(p)
    }
    pub(super) fn check(&self) -> Result<()> {
        if self.marks.len() >= usize::from(EMPTY)
            || self
                .base
                .iter()
                .any(|&id| id != EMPTY && usize::from(id) >= self.marks.len())
            || !self.valid(&self.base)
        {
            return Err(Issue::Eligibility);
        }
        for q in &self.slots {
            if q.windows(2).any(|w| w[0] >= w[1])
                || q.iter()
                    .any(|&x| x != EMPTY && usize::from(x) >= self.marks.len())
            {
                return Err(Issue::Conflict);
            }
        }
        Ok(())
    }
    pub(super) fn pair_count(&self, i: usize, j: usize) -> u128 {
        let a = &self.slots[i];
        let b = &self.slots[j];
        if i == 11 && self.marks.iter().any(|v| v.core_kind.is_some()) {
            // Count ordered pairs by type without allocating the Cartesian product.
            let key = |id| {
                self.mark(id)
                    .core_kind
                    .map_or(u32::from(id), |k| 65536 + u32::from(k))
            };
            let mut right = HashMap::new();
            for &id in b.iter().filter(|&&id| id != EMPTY) {
                *right.entry(key(id)).or_insert(0u128) += 1;
            }
            let blocked: u128 = a
                .iter()
                .filter(|&&id| id != EMPTY)
                .map(|&id| right.get(&key(id)).copied().unwrap_or(0))
                .sum();
            let [x, y] = [self.base[i], self.base[j]];
            // Always allow the unchanged original pair. Never allow a repeated physical row.
            let original = x != EMPTY && y != EMPTY && x != y && key(x) == key(y);
            return a.len() as u128 * b.len() as u128 - blocked + u128::from(original);
        }
        let duplicate = a
            .iter()
            .filter(|&&x| x != EMPTY && b.binary_search(&x).is_ok())
            .count();
        a.len() as u128 * b.len() as u128 - duplicate as u128
    }
    pub(super) fn hands(&self) -> Vec<(usize, u16)> {
        if self.bare_handed {
            return (0..2)
                .filter(|&hand| self.slots[hand].binary_search(&EMPTY).is_ok())
                .map(|hand| (hand, EMPTY))
                .collect();
        }
        (0..2)
            .flat_map(|hand| {
                self.slots[hand]
                    .iter()
                    .copied()
                    .filter(|&id| self.mark(id).attacks)
                    .map(move |id| (hand, id))
            })
            .collect()
    }
    /// Count (physical assignment, attacking position). Both positions can
    /// attack with the same equipment, without changing a single item.
    pub fn volume(&self) -> Option<u128> {
        let pair = self
            .hands()
            .into_iter()
            .map(|(i, x)| {
                let other = &self.slots[1 - i];
                let dup = usize::from(x != EMPTY && other.binary_search(&x).is_ok());
                (other.len() - dup) as u128
            })
            .sum();
        let sizes = [pair, self.pair_count(8, 9), self.pair_count(11, 12)]
            .into_iter()
            .chain([2, 3, 4, 5, 6, 7, 10].map(|i| self.slots[i].len() as u128));
        sizes.into_iter().try_fold(1u128, u128::checked_mul)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    pub key: Plan,
    pub hand: usize,
    pub line: Line,
    pub changes: u8,
}
impl Pick {
    pub(super) fn checked(key: Plan, base: Plan, hand: usize, line: Line) -> Self {
        let changes = key.iter().zip(base).filter(|(a, b)| **a != *b).count() as u8;
        Self {
            key,
            hand,
            line,
            changes,
        }
    }
    #[inline]
    pub(super) fn score(self) -> u32 {
        self.line.six
    }
    pub(super) fn improve(&mut self, p: Pick) {
        let better = match p.score().cmp(&self.score()) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => match p.changes.cmp(&self.changes) {
                std::cmp::Ordering::Less => true,
                std::cmp::Ordering::Greater => false,
                std::cmp::Ordering::Equal => (p.hand, p.key) < (self.hand, self.key),
            },
        };
        if better {
            *self = p;
        }
    }
}
fn offer(slot: &mut Option<Pick>, p: Pick) {
    match slot {
        Some(existing) => existing.improve(p),
        None => *slot = Some(p),
    }
}
#[derive(Clone, Debug)]
pub struct Leads {
    pub goal: Goal,
    pub best: Pick,
    pub same_gear: Option<Pick>,
    pub same_cores: Option<Pick>,
    pub minimal: Pick,
    pub same_sets: Option<Pick>,
}
#[derive(Clone, Debug)]
pub struct Report {
    pub base: Pick,
    pub base_feasible: bool,
    pub leads: Vec<Leads>,
    pub volume: u128,
    pub proof: Proof,
    pub diagrams: usize,
    pub nodes: usize,
    pub branches: u64,
    pub sides: usize,
}
#[derive(Clone, Copy, Debug)]
pub struct Execution {
    pub threads: usize,
    pub max_nodes: usize,
    pub max_work: u64,
    pub max_states: usize,
}
impl Default for Execution {
    fn default() -> Self {
        Self {
            threads: thread::available_parallelism()
                .map_or(1, usize::from)
                .min(6),
            max_nodes: 250_000,
            max_work: 50_000_000,
            max_states: 250_000,
        }
    }
}

#[derive(Clone)]
pub(super) struct Winners {
    pub base: Pick,
    pub page: Option<Pick>,
    pub cores: Option<Pick>,
    pub tiers: Option<Pick>,
    pub at_most: [Option<Pick>; SLOTS + 1],
}
impl Winners {
    pub fn new(base: Pick, base_feasible: bool) -> Self {
        let init = base_feasible.then_some(base);
        Self {
            base,
            page: init,
            cores: init,
            tiers: init,
            at_most: [init; SLOTS + 1],
        }
    }
    #[inline]
    pub fn best(&self) -> Option<Pick> {
        self.at_most[SLOTS]
    }
    pub fn record(&mut self, p: Pick) {
        for v in &mut self.at_most[p.changes as usize..] {
            offer(v, p);
        }
        if p.hand == self.base.hand && p.key[..11] == self.base.key[..11] {
            offer(&mut self.page, p);
        }
        if p.key[11..] == self.base.key[11..] {
            offer(&mut self.cores, p);
        }
        if !p.line.lost_tiers {
            offer(&mut self.tiers, p);
        }
    }
    pub fn combine(&mut self, w: &Self) {
        for (p, c) in self.at_most.iter_mut().zip(w.at_most) {
            if let Some(c) = c {
                offer(p, c);
            }
        }
        if let Some(c) = w.page {
            offer(&mut self.page, c);
        }
        if let Some(c) = w.cores {
            offer(&mut self.cores, c);
        }
        if let Some(c) = w.tiers {
            offer(&mut self.tiers, c);
        }
    }
    pub fn leads(&self) -> Result<Leads> {
        let best = self.best().ok_or(Issue::Infeasible)?;
        let minimal = self
            .at_most
            .iter()
            .flatten()
            .copied()
            .find(|p| near(p.score(), best.score()))
            .unwrap_or(best);
        Ok(Leads {
            goal: Goal::Opening,
            best,
            minimal,
            same_gear: self.page,
            same_cores: self.cores,
            same_sets: self.tiers,
        })
    }
    /// An improvement in any displayed objective keeps the branch alive.
    /// The 99% threshold can only rise. A better or equal result with at
    /// most the minimum possible changes dominates all its descendants.
    #[inline]
    pub fn needed(&self, upper: u32, gear: u32, yang: u32, lost: bool) -> bool {
        let Some(best_pick) = self.best() else {
            return true;
        };
        let best = best_pick.score();
        let changes = gear + yang;
        let improves = |slot: Option<Pick>| match slot {
            None => true,
            Some(p) => upper > p.score() || upper == p.score() && changes < u32::from(p.changes),
        };
        let improves_at_most = match self.at_most[changes as usize] {
            None => true,
            Some(p) => upper > p.score(),
        };
        improves(Some(best_pick))
            || (!lost && improves(self.tiers))
            || (gear == 0 && improves(self.page))
            || (yang == 0 && improves(self.cores))
            || (near(upper, best) && improves_at_most)
    }
}
fn near(score: u32, best: u32) -> bool {
    u64::from(score) * 100 >= u64::from(best) * 99
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blank(n: usize) -> Domain {
        Domain {
            base: [EMPTY; SLOTS],
            slots: std::array::from_fn(|_| vec![EMPTY]),
            marks: vec![Mark::default(); n],
            bare_handed: false,
        }
    }
    #[test]
    fn typed_pair_count_includes_the_original_exception() {
        let mut d = blank(5);
        d.slots[0] = vec![4];
        d.base[0] = 4;
        d.marks[4].attacks = true;
        for (i, k) in [12, 12, 12, 25].into_iter().enumerate() {
            d.marks[i].core_kind = Some(k);
        }
        d.slots[11] = vec![0, 1, 2, 3];
        d.slots[12] = vec![0, 1, 2, 3];
        d.base[11] = 0;
        d.base[12] = 1;
        assert_eq!(d.volume(), Some(7));
        d.base[12] = 3;
        assert_eq!(d.volume(), Some(6));
        d.slots[11].push(EMPTY);
        d.slots[12].push(EMPTY);
        assert_eq!(d.volume(), Some(15));
    }
    #[test]
    fn the_same_rows_can_attack_from_either_position() {
        let mut d = blank(3);
        d.marks[0].attacks = true;
        d.marks[1].attacks = true;
        d.slots[0] = vec![0, 1, 2, EMPTY];
        d.slots[1] = vec![0, 1, 2, EMPTY];
        assert_eq!(d.volume(), Some(12));
        d.slots[0] = vec![0];
        d.slots[1] = vec![1];
        assert_eq!(d.volume(), Some(2));
        d.marks[1].attacks = false;
        assert_eq!(d.volume(), Some(1));
    }
    #[test]
    fn remaining_alternatives_and_rising_threshold() {
        let b = [EMPTY; SLOTS];
        let row = |n: usize, damage: u32| {
            let mut key = b;
            key[..n].fill(1);
            Pick::checked(
                key,
                b,
                0,
                Line {
                    six: damage,
                    lost_tiers: n > 1,
                    ..Line::default()
                },
            )
        };
        let mut w = Winners::new(row(0, 10), true);
        w.record(row(3, 100));
        w.record(row(2, 99));
        assert_eq!(w.leads().map(|l| l.minimal.changes), Ok(2));
        w.record(row(4, 101));
        assert_eq!(w.leads().map(|l| l.minimal.changes), Ok(3));
        assert!(w.needed(60, 1, 1, false));
        assert!(!w.needed(60, 1, 1, true));
        assert!(w.needed(100, 1, 1, true));
    }
}
