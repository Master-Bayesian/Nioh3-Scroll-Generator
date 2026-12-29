//! Exact factor elimination for the Studio trial's nine modifier groups.
//! No damage model, player data, learned weights or game code is embedded here.
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[cfg(feature = "audit")]
pub mod audit;
mod catalog;
mod factors;
pub mod exact;
mod reduce;
#[cfg(test)]
mod tests;

use catalog::Catalog;
use reduce::Budget;
pub const SLOTS: [usize; 13] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 22, 23];
const ALL: u16 = (1 << SLOTS.len()) - 1;
const MAX_ROWS: usize = 8192;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Line {
    pub id: u16,
    pub group: u16,
    pub value: u32,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Item {
    pub item: u16,
    pub level: u16,
    pub plus: u16,
    pub enhanced: bool,
    pub mask: u16,
    pub lines: Vec<Line>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Pool {
    pub current: [Option<u16>; 30],
    pub rows: Vec<Item>,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Error {
    BadProjection,
    NoWeapon,
    Budget,
    InvalidCatalog,
    Incomplete,
}
type Result<T> = std::result::Result<T, Error>;

/// The exact solver and its fallback must see the same scoring operands.
/// Respect the signed record for numeric axes. Preserve the raw bits of
/// non-scoring metadata, including set markers and requirement reducers.
pub fn modifier_value(group: u16, value: i32) -> Option<u32> {
    if Stats::axis(group).is_some() && !(0..=1_000_000).contains(&value) {
        None
    } else {
        Some(u32::from_le_bytes(value.to_le_bytes()))
    }
}

/// The two damage groups share a coordinate because all three objectives use
/// only their sum. Keep distinct f32 operands for the two melee Ki groups.
/// Each coordinate fits in u32 because `pruning_u64` rejects any axis > 1_000_000.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Stats([u32; 8]);
impl Stats {
    #[inline]
    fn axis(group: u16) -> Option<usize> {
        match group {
            0xaf2c | 0xeb7a => Some(0),
            0x30a6 => Some(1),
            0xbe59 => Some(2),
            0x0fb2 => Some(3),
            0x0bf9 => Some(4),
            0x5592 => Some(5),
            0x4298 => Some(6),
            0xe947 => Some(7),
            _ => None,
        }
    }
    fn lines_u64(row: &Item) -> [u64; 8] {
        let mut stats = [0u64; 8];
        for l in &row.lines {
            if let Some(i) = Self::axis(l.group) {
                stats[i] += u64::from(l.value);
            }
        }
        stats
    }
    fn from_checked_u64(raw: [u64; 8]) -> Result<Self> {
        let mut out = [0u32; 8];
        for i in 0..8 {
            if raw[i] > 1_000_000 {
                return Err(Error::Budget);
            }
            out[i] = raw[i] as u32;
        }
        Ok(Self(out))
    }
    #[inline]
    fn plus(mut self, rhs: Self) -> Self {
        for i in 0..8 {
            self.0[i] += rhs.0[i];
        }
        self
    }
    #[inline]
    fn join_upper(mut self, rhs: Self) -> Self {
        for i in 0..8 {
            if i == 5 {
                self.0[i] = self.0[i].min(rhs.0[i]);
            } else {
                self.0[i] = self.0[i].max(rhs.0[i]);
            }
        }
        self
    }
    #[inline]
    fn active_mask(self) -> u8 {
        let mut mask = 0u8;
        for i in 0..8 {
            if self.0[i] != 0 {
                mask |= 1 << i;
            }
        }
        mask
    }
    #[inline]
    fn factor(self) -> f32 {
        Self::factor_from(|i| (f64::from(self.0[i]) / 1000.0) as f32)
    }
    #[inline]
    fn factor_from(v: impl Fn(usize) -> f32) -> f32 {
        let mut rate = 1.0 - (v(1) + v(2));
        rate *= 1.0 - v(3);
        rate *= 1.0 - v(4);
        rate *= 1.0 + v(5);
        rate *= 1.0 - v(6);
        rate *= 1.0 - v(7);
        rate.max(0.1)
    }
    /// Exact product of all cost terms whose axes receive no further additions.
    /// Sound for strict dominance in `Pruning::Strict` because total f32
    /// multiplication rounding across the 5 products is < 10 * 2^-24 (~6e-7).
    #[inline]
    fn closed_prod(self, open_axes: u8) -> f64 {
        let v = |i: usize| (f64::from(self.0[i]) / 1000.0) as f32;
        let mut prod = 1.0f64;
        if open_axes & ((1 << 1) | (1 << 2)) == 0 {
            prod *= f64::from(1.0f32 - (v(1) + v(2)));
        }
        if open_axes & (1 << 3) == 0 {
            prod *= f64::from(1.0f32 - v(3));
        }
        if open_axes & (1 << 4) == 0 {
            prod *= f64::from(1.0f32 - v(4));
        }
        if open_axes & (1 << 5) == 0 {
            prod *= f64::from(1.0f32 + v(5));
        }
        if open_axes & (1 << 6) == 0 {
            prod *= f64::from(1.0f32 - v(6));
        }
        if open_axes & (1 << 7) == 0 {
            prod *= f64::from(1.0f32 - v(7));
        }
        prod
    }
    fn pruning_u64(raw: [u64; 8], total: u64) -> Result<Pruning> {
        if raw.iter().any(|&v| v > 1_000_000) {
            return Err(Error::Budget);
        }
        // The worst real product for total reduction <= 1.2 and each
        // reduction <= 0.8 is 0.2 * 0.6. A unit step is separated by
        // >= 0.00006, well above the f32 error. See the proof in the contract.
        if total <= 1200
            && raw[5] <= 1000
            && raw[1] + raw[2] <= 800
            && [3, 4, 6, 7].iter().all(|&i| raw[i] <= 800)
        {
            return Ok(Pruning::Strict);
        }
        // At most one factor may go negative. In that case the final lower
        // clamp is constant there. Otherwise keep exact-vector merges only.
        let mut overflow = usize::from(raw[1] + raw[2] >= 1000);
        for i in [3, 4, 6, 7] {
            overflow += usize::from(raw[i] >= 1000);
        }
        Ok(if overflow <= 1 {
            Pruning::Monotone
        } else {
            Pruning::Equal
        })
    }
    #[inline]
    fn no_worse(self, rhs: Self) -> bool {
        self.0[0] >= rhs.0[0]
            && self.0[1] >= rhs.0[1]
            && self.0[2] >= rhs.0[2]
            && self.0[3] >= rhs.0[3]
            && self.0[4] >= rhs.0[4]
            && self.0[5] <= rhs.0[5]
            && self.0[6] >= rhs.0[6]
            && self.0[7] >= rhs.0[7]
    }
    #[inline]
    fn no_worse_on_open(self, rhs: Self, open_axes: u8) -> bool {
        if self.0[0] < rhs.0[0] {
            return false;
        }
        if open_axes & ((1 << 1) | (1 << 2)) != 0 && (self.0[1] < rhs.0[1] || self.0[2] < rhs.0[2])
        {
            return false;
        }
        if open_axes & (1 << 3) != 0 && self.0[3] < rhs.0[3] {
            return false;
        }
        if open_axes & (1 << 4) != 0 && self.0[4] < rhs.0[4] {
            return false;
        }
        if open_axes & (1 << 5) != 0 && self.0[5] > rhs.0[5] {
            return false;
        }
        if open_axes & (1 << 6) != 0 && self.0[6] < rhs.0[6] {
            return false;
        }
        if open_axes & (1 << 7) != 0 && self.0[7] < rhs.0[7] {
            return false;
        }
        true
    }
    #[inline]
    fn safe_monotone(self) -> bool {
        let mut overflow = usize::from(self.0[1] + self.0[2] >= 1000);
        for i in [3, 4, 6, 7] {
            overflow += usize::from(self.0[i] >= 1000);
        }
        overflow <= 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pruning {
    Equal,
    Monotone,
    Strict,
}

#[derive(Clone, Copy, Debug, Default)]
struct State {
    stats: Stats,
    // Zero means absent. Nonzero values are one-based local indices.
    picks: [u16; 13],
    saved: i16,
    levels: u32,
}
impl State {
    #[inline]
    fn add(&mut self, pool: &Pool, slot: usize, id: u16, stats: Stats) {
        let item = &pool.rows[id as usize];
        self.picks[slot] = id + 1;
        self.saved += match pool.current[SLOTS[slot]] {
            Some(old) if old == id => 1,
            Some(_) => 0,
            None => -1,
        };
        self.levels += u32::from(item.level) + u32::from(item.plus);
        self.stats = self.stats.plus(stats);
    }
    #[inline]
    fn merge(self, other: Self) -> Self {
        Self {
            stats: self.stats.plus(other.stats),
            saved: self.saved + other.saved,
            levels: self.levels + other.levels,
            picks: std::array::from_fn(|i| self.picks[i] | other.picks[i]),
        }
    }
    #[inline]
    fn tie(&self, other: &Self) -> Ordering {
        self.saved
            .cmp(&other.saved)
            .then_with(|| self.levels.cmp(&other.levels))
            .then_with(|| other.picks.cmp(&self.picks))
    }
    #[inline]
    fn dominates(&self, other: &Self, rule: Pruning) -> bool {
        // Same mask, same fixed hand and same reduction flag. A common suffix
        // preserves tie order. Do not discard a tie winner at the 10% floor.
        if rule != Pruning::Equal && self.stats.no_worse(other.stats) {
            self.stats.0[0] > other.stats.0[0]
                || (rule == Pruning::Strict && self.stats != other.stats)
                || self.tie(other) != Ordering::Less
        } else {
            self.stats == other.stats && self.tie(other) != Ordering::Less
        }
    }
    #[inline]
    fn dominates_projected(
        &self,
        self_cp: f64,
        other: &Self,
        other_cp: f64,
        rule: Pruning,
        open_axes: u8,
    ) -> bool {
        if rule == Pruning::Strict {
            if open_axes & 0xfe == 0 {
                if self.stats.0[0] < other.stats.0[0] {
                    return false;
                }
                let fa = self.stats.factor();
                let fb = other.stats.factor();
                if fa > fb {
                    return false;
                }
                return self.stats.0[0] > other.stats.0[0]
                    || fa < fb
                    || self.tie(other) != Ordering::Less;
            }
            if !self.stats.no_worse_on_open(other.stats, open_axes) {
                return false;
            }
            if self.stats.no_worse(other.stats) {
                return self.stats.0[0] > other.stats.0[0]
                    || self.stats != other.stats
                    || self.tie(other) != Ordering::Less;
            }
            // Conservative 1e-5 margin (> 16x the worst-case 5-multiply f32 error)
            // proves strict separation in f32 for every completion of open axes.
            self_cp < other_cp * (1.0 - 1e-5)
        } else {
            self.dominates(other, rule)
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Goal {
    Balanced,
    Damage,
    Economy,
}
const GOALS: [Goal; 3] = [Goal::Balanced, Goal::Damage, Goal::Economy];
#[derive(Debug, Clone, Copy)]
struct Final {
    state: State,
    factor: f32,
    balance: f64,
}
impl Final {
    #[inline]
    fn new(state: State) -> Self {
        let factor = state.stats.factor();
        Self {
            balance: (1000.0 + f64::from(state.stats.0[0])) / f64::from(factor),
            factor,
            state,
        }
    }
    #[inline]
    fn compare(&self, other: &Self, goal: Goal) -> Ordering {
        match goal {
            Goal::Balanced => Ordering::Equal,
            Goal::Damage => self.state.stats.0[0].cmp(&other.state.stats.0[0]),
            Goal::Economy => other.factor.total_cmp(&self.factor),
        }
        .then_with(|| self.balance.total_cmp(&other.balance))
        .then_with(|| self.state.tie(&other.state))
    }
}

#[derive(Debug, Default)]
struct Winners {
    count: u128,
    best: [Option<Final>; 3],
}
impl Winners {
    #[inline]
    fn offer(&mut self, state: State) {
        #[cfg(feature = "audit")]
        audit::observe(state.stats);
        let candidate = Final::new(state);
        for (slot, goal) in self.best.iter_mut().zip(GOALS) {
            if slot.is_none_or(|prev| candidate.compare(&prev, goal).is_gt()) {
                *slot = Some(candidate);
            }
        }
    }
    #[inline]
    fn thresholds(&self) -> Option<(f64, u32, f32)> {
        let [Some(bal), Some(dmg), Some(eco)] = self.best else {
            return None;
        };
        Some((bal.balance, dmg.state.stats.0[0], eco.factor))
    }
    fn finish(self, weapon: u16) -> Result<Hand> {
        let [Some(a), Some(b), Some(c)] = self.best else {
            return Err(Error::Incomplete);
        };
        Ok(Hand {
            weapon,
            count: self.count.to_string(),
            goals: [a, b, c].map(|v| Witness {
                picks: v.state.picks.map(|id| id.checked_sub(1)),
                bonus: u64::from(v.state.stats.0[0]),
                factor_bits: v.factor.to_bits(),
            }),
        })
    }
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Witness {
    pub picks: [Option<u16>; 13],
    pub bonus: u64,
    pub factor_bits: u32,
}
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Hand {
    pub weapon: u16,
    pub count: String,
    pub goals: [Witness; 3],
}
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub covered: String,
    pub hands: Vec<Hand>,
    /// Full objective evaluations including greedy seeds. May revisit a layout.
    pub evaluated: u64,
    pub extensions: u64,
    pub peak: u64,
}

fn target_masks(pool: &Pool) -> Result<(Vec<u16>, u128, Vec<u16>)> {
    if pool.rows.len() > MAX_ROWS
        || pool
            .current
            .iter()
            .flatten()
            .any(|&id| id as usize >= pool.rows.len())
    {
        return Err(Error::BadProjection);
    }
    let mut counts = [0u128; 13];
    let mut hands = vec![];
    for (id, row) in pool.rows.iter().enumerate() {
        let mask = row.mask;
        if row.lines.len() > 7
            || mask & !ALL != 0
            || !(mask == 0
                || mask == 1
                || mask == 3
                || mask == 768
                || mask == 6144
                || (mask.count_ones() == 1 && (4..=128).contains(&mask))
                || mask == 1024)
        {
            return Err(Error::BadProjection);
        }
        if mask & 6144 != 0 && pool.current[24..].contains(&Some(id as u16)) {
            return Err(Error::BadProjection);
        }
        if mask & 2 != 0 {
            hands.push(id as u16);
        }
        for (i, n) in counts.iter_mut().enumerate() {
            *n += u128::from(mask >> i & 1);
        }
    }
    if hands.len() > 512 {
        return Err(Error::Budget);
    }
    if hands.is_empty() {
        return Err(Error::NoWeapon);
    }
    let mut mask = 2;
    let mut per_hand = (counts[0] - 1).max(1);
    if counts[0] > 1 {
        mask |= 1;
    }
    for slot in [2, 3, 4, 5, 6, 7, 10] {
        if counts[slot] > 0 {
            mask |= 1 << slot;
            per_hand = per_hand.checked_mul(counts[slot]).ok_or(Error::Budget)?;
        }
    }
    let mut masks = vec![mask];
    for i in [8, 11] {
        match counts[i] {
            0 => (),
            1 => {
                let n = masks.len();
                for j in 0..n {
                    masks.push(masks[j] | (2 << i));
                    masks[j] |= 1 << i;
                }
                per_hand = per_hand.checked_mul(2).ok_or(Error::Budget)?;
            }
            n => {
                for m in &mut masks {
                    *m |= 3 << i;
                }
                per_hand = per_hand.checked_mul(n * (n - 1)).ok_or(Error::Budget)?;
            }
        }
    }
    Ok((masks, per_hand, hands))
}

/// Either account for every candidate in the stated search domain or report
/// why no certificate can be issued. No partially explored winner is returned.
pub fn solve(pool: &Pool) -> Result<Report> {
    static CATALOG: OnceLock<Result<Catalog>> = OnceLock::new();
    let catalog = CATALOG
        .get_or_init(Catalog::load)
        .as_ref()
        .map_err(|e| *e)?;
    solve_with(pool, catalog, Budget::default())
}

fn solve_with(pool: &Pool, catalog: &Catalog, mut work: Budget) -> Result<Report> {
    let (masks, per_hand, ids) = target_masks(pool)?;
    let covered = per_hand
        .checked_mul(ids.len() as u128)
        .ok_or(Error::Budget)?;
    let mut winners: BTreeMap<u16, Winners> = BTreeMap::new();
    let fixed_u64 = catalog.fixed_u64(pool);
    let fixed = Stats::from_checked_u64(fixed_u64)?;
    let prep = factors::prepare(pool, catalog, fixed_u64)?;
    // Solve discount=true first when reducing items exist: it typically finds
    // tighter incumbents that prune the entire discount=false search space.
    let discounts: &[bool] = if prep.possible_discount {
        &[true, false]
    } else {
        &[false]
    };
    let mut cached_yang: Option<(Pruning, factors::Factor)> = None;
    for &discount in discounts {
        let groups =
            factors::build_factors(&prep, pool, catalog, discount, &mut cached_yang, &mut work)?;
        reduce::combine(&groups, &masks, fixed, discount, &mut winners, &mut work)?;
    }
    let mut hands = Vec::with_capacity(ids.len());
    for id in ids {
        let result = winners.remove(&id).ok_or(Error::Incomplete)?;
        if result.count != per_hand {
            return Err(Error::Incomplete);
        }
        hands.push(result.finish(id)?);
    }
    if !winners.is_empty() {
        return Err(Error::Incomplete);
    }
    Ok(Report {
        covered: covered.to_string(),
        hands,
        evaluated: work.evaluated,
        extensions: work.extensions,
        peak: work.peak,
    })
}
