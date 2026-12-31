//! Enclose the positive side of the two outgoing pools. The exact evaluator
//! still runs the game's ordered binary32 operations on each surviving witness.
//! A grade with multiple sources uses max(raw) + multiplicity - 1. Retain
//! both operands, including a present source whose raw value is zero.
use super::{
    contact::BY_ATTRIBUTE,
    equipment::Assembly,
    hit::linear_curve,
    partition::{
        Axis, Hull, Value, ATK_ARMED, ATK_UNARMED, COAT, COUPLED_HI, COUPLED_LO, ELEMENTAL, FLAT,
        LINEAR, RATE, RED, TOTAL_RATE, WEIGHT,
    },
    search::Engine,
    vitals::{agility, grade},
    Issue, Result,
};
use crate::{
    catalog::{long, word},
    Resources,
};
const UNIT: f64 = 100000.0;
const PER_RAW: u32 = 100;
pub(super) const LAMBDA_HI: u32 = 40;
pub(super) const LAMBDA_LO: u32 = 15;
fn ceiling(v: f32) -> Result<u32> {
    let n = (f64::from(v) * UNIT).ceil();
    if !n.is_finite() || n > f64::from(u32::MAX / 512) {
        return Err(Issue::Range);
    }
    Ok(n.max(0.0) as u32)
}
fn rating(n: u32) -> f32 {
    if n == u32::MAX {
        f32::INFINITY
    } else {
        n as f32 * 0.00001
    }
}
fn group(axes: &[Axis], k: u16) -> Option<Axis> {
    axes.iter().copied().find(|a| a.key == k)
}
#[derive(Clone, Copy)]
pub(super) struct Read {
    axis: Option<Axis>,
    base: Option<u32>,
}
impl Read {
    pub fn new(a: &Assembly, axes: &[Axis], k: u16) -> Self {
        Self {
            axis: group(axes, k),
            base: a.groups.lookup(k),
        }
    }
    #[inline]
    pub fn raw(self, v: &Value) -> Option<u32> {
        match self.axis {
            Some(x) => x.get(v),
            None => self.base,
        }
    }
    #[inline]
    pub fn get(self, v: &Value) -> u32 {
        self.raw(v).unwrap_or(0)
    }
    pub fn possible(self) -> bool {
        self.axis.is_some() || self.base.is_some()
    }
}
struct Stat {
    axis: Axis,
    /// Entry zero is absence. Index d>0 represents rank d-1.
    upper: [u32; 20],
    incremental: [u32; 20],
    initial: u32,
}
impl Stat {
    fn new(r: &Resources, axis: Axis, curve: u16, x: u32, scale: f32) -> Result<Self> {
        if axis.count.is_none()
            || r.bonus_rows(curve)
                .iter()
                .any(|row| !(1..=18).contains(&word(row, 82)))
        {
            return Err(Issue::Layout);
        }
        let mut upper = [0u32; 20];
        for rank in 0..19 {
            upper[rank + 1] = upper[rank].max(ceiling(grade(r, curve, x, rank as u32)? * scale)?);
        }
        let initial = axis
            .fixed
            .map_or(0, |(raw, n)| raw + u32::from(n) + 1)
            .min(19);
        // A layer contributes at most raw_max + count extra rank indices.
        // Take the largest difference over *all* starting ranks. This works
        // even for non-concave tables and overlapping named rewards.
        let mut incremental = [0u32; 20];
        for (delta, dst) in incremental.iter_mut().enumerate() {
            for i in initial as usize..20 {
                *dst = (*dst).max(upper[(i + delta).min(19)] - upper[i]);
            }
        }
        Ok(Self {
            axis,
            upper,
            incremental,
            initial,
        })
    }
    fn increase(&self, v: &Value) -> u32 {
        let d = v.0[self.axis.pos] + self.axis.count.map_or(0, |i| v.0[i]);
        self.incremental[d.min(19) as usize]
    }
    #[inline]
    fn value(&self, v: &Value) -> u32 {
        let i = self.axis.get(v).map_or(0, |n| 1 + n).min(19);
        self.upper[i as usize]
    }
}
enum Position {
    Weight(u32),
    Agility {
        base_weight: u32,
        base_capacity: u32,
        base_red: u8,
        b3fe: Read,
        e63f: Read,
        unlocked: Read,
    },
    Field(u32, Read),
    Ranged(Read, Read),
    Fixed(u32),
}
struct Grid {
    rank: Read,
    at: Position,
    cols: usize,
    data: Vec<u32>,
    initial: u32,
    upper_rank: [u32; 20],
    incremental: [u32; 20],
}
impl Grid {
    fn eval_x(&self, h: &Hull) -> u32 {
        match self.at {
            Position::Weight(base) => base.saturating_add(h.hi.0[WEIGHT]),
            Position::Agility {
                base_weight,
                base_capacity,
                base_red,
                b3fe,
                e63f,
                unlocked,
            } => {
                let min_w = base_weight.saturating_add(h.lo.0[WEIGHT]);
                let cap_hi = base_capacity
                    .saturating_add((base_capacity as f32 * b3fe.get(&h.hi) as f32 * 0.001) as u32);
                let boost_hi = u32::from(
                    base_red.saturating_add(h.hi.0[RED].min(5) as u8) >= 5
                        && e63f.raw(&h.hi).is_some(),
                );
                let unlocked_hi = unlocked.raw(&h.hi).is_some();
                agility(min_w, cap_hi, boost_hi, unlocked_hi)
            }
            Position::Fixed(x) => x,
            Position::Field(base, bonus) => base.saturating_add(bonus.get(&h.hi)),
            Position::Ranged(a, b) => {
                // Bound the clamped index. Up to a + b = 10_000, binary32
                // roundoff is below one unit. For larger sums this bound
                // already reaches the last column (end <= 10_000).
                let sum = a.get(&h.hi).saturating_add(b.get(&h.hi));
                if sum == 0 {
                    0
                } else {
                    sum.saturating_add(2)
                }
            }
        }
    }
    /// Tighten the x-independent rank upper envelope to the maximum `x` reachable
    /// anywhere in the shape's complete loadout enclosure `whole`.
    /// Sound because `self.data[v * cols + x]` is monotonically non-decreasing in both `v` and `x`.
    fn tighten_to(&mut self, whole: &Hull) {
        let x_cap = (self.eval_x(whole) as usize).min(self.cols - 1);
        self.upper_rank[0] = 0;
        for v in 0..19 {
            self.upper_rank[v + 1] = self.data[v * self.cols + x_cap];
        }
        self.incremental = [0u32; 20];
        for (delta, dst) in self.incremental.iter_mut().enumerate() {
            for i in self.initial as usize..20 {
                *dst = (*dst).max(self.upper_rank[(i + delta).min(19)] - self.upper_rank[i]);
            }
        }
    }
    fn new(r: &Resources, rank: Read, t: u16, at: Position, subtract_one: bool) -> Result<Self> {
        let rows = r.bonus_rows(t);
        let x = rows.last().ok_or(Issue::Growth)?;
        // Beyond the last interpolation knot the evaluator returns a
        // constant. Include the first point after the knot as well.
        let end = match &at {
            Position::Fixed(y) => *y,
            Position::Weight(_)
            | Position::Agility { .. }
            | Position::Field(..)
            | Position::Ranged(..) => (long(x, 4) as i32).max(0) as u32 + 1,
        };
        if end > 10000 || rows.iter().any(|row| !(1..=18).contains(&word(row, 82))) {
            return Err(Issue::Growth);
        }
        let scale = if matches!(at, Position::Ranged(..)) {
            0.001
        } else {
            0.01
        };
        let cols = end as usize + 1;
        let mut data = vec![0; cols * 19];
        for v in 0..19 {
            for x in 0..=end as usize {
                let i = cols * v + x;
                let mut y = grade(r, t, x as u32, v as u32)? * scale;
                if subtract_one {
                    y = (y - 1.0).max(0.0);
                }
                let p = if v > 0 { data[i - cols] } else { 0 };
                let q = if x > 0 { data[i - 1] } else { 0 };
                data[i] = ceiling(y)?.max(p).max(q);
            }
        }
        // Build x-independent rank upper envelope so each mutually exclusive
        // factor contributes only its own rank increment into TOTAL_RATE.
        let mut upper_rank = [0u32; 20];
        for v in 0..19 {
            upper_rank[v + 1] = data[v * cols + (cols - 1)];
        }
        let initial = match rank.axis {
            Some(a) => a
                .fixed
                .map_or(0, |(raw, n)| {
                    1u32.saturating_add(raw).saturating_add(u32::from(n))
                })
                .min(19),
            None => rank.base.map_or(0, |b| 1u32.saturating_add(b)).min(19),
        };
        let mut incremental = [0u32; 20];
        for (delta, dst) in incremental.iter_mut().enumerate() {
            for i in initial as usize..20 {
                *dst = (*dst).max(upper_rank[(i + delta).min(19)] - upper_rank[i]);
            }
        }
        Ok(Self {
            rank,
            at,
            cols,
            data,
            initial,
            upper_rank,
            incremental,
        })
    }
    fn increase(&self, v: &Value) -> u32 {
        let Some(a) = self.rank.axis else {
            return 0;
        };
        let d = if let Some(ci) = a.count {
            v.0[a.pos].saturating_add(v.0[ci])
        } else if a.flag {
            if v.0[a.pos] != 0 {
                19
            } else {
                0
            }
        } else if a.fixed.is_some() {
            v.0[a.pos]
        } else if v.0[a.pos] > 0 {
            v.0[a.pos].saturating_add(1)
        } else {
            0
        };
        self.incremental[d.min(19) as usize]
    }
    fn value(&self, h: &Hull) -> u32 {
        let Some(r) = self.rank.raw(&h.hi) else {
            return 0;
        };
        let x = self.eval_x(h);
        self.data[r.min(18) as usize * self.cols + (x as usize).min(self.cols - 1)]
    }
}
pub(super) struct Bonus {
    linear: Vec<Axis>,
    element: Vec<Axis>,
    atk_common: Vec<Axis>,
    atk_armed: Vec<Axis>,
    stats: Vec<Stat>,
    tables: Vec<Grid>,
    initial: u32,
    total_initial: u32,
    lambda_lo: u32,
    lambda_hi: u32,
    flags: Vec<(Read, u32)>,
    crimson: Option<(Read, u8)>,
    pub omit: Vec<u16>,
}
fn amount(a: &Axis, v: &Value) -> u32 {
    v.0[a.pos] + a.count.map_or(0, |i| v.0[i])
}
impl Bonus {
    pub fn build(
        e: &Engine<'_>,
        axes: &[Axis],
        fixed: &Assembly,
        kin: Option<u16>,
        base_capacity: u32,
        track_red: bool,
    ) -> Result<Self> {
        let r = e.model.r;
        let attr = e.model.actor.attributes;
        let scenario = e.trial.scenario();
        let mut omit = Vec::new();
        let mut stats = Vec::new();
        let mut tables = Vec::new();
        let mut linear = Vec::new();
        let mut element = Vec::new();
        let mut flags = Vec::new();
        let read = |k| Read::new(fixed, axes, k);
        for &axis in axes {
            match axis.key {
                0xb762 | 0x53ca | 0x2e35 | 0x83a4 | 0x72ea | 0x16c8 | 0xd989 | 0xaa25 | 0xeb7a
                | 0x3000 | 0x1a25 | 0xb08a | 0x873f | 0xaf2c | 0x9dfc | 0x09f1 | 0x46f3
                | 0x0347 | 0x0a05 | 0x5049 | 0x2f6e | 0x87d8 | 0x8039 | 0x3c09 | 0xc342
                | 0x43b5 | 0x3864 | 0x35e2 | 0xae4b | 0x3d3d | 0x8b9e | 0x89ed | 0x3268
                | 0x62c5 | 0xb489 => linear.push(axis),
                0x7000 | 0xb628 | 0xbf4a | 0x5c3d | 0x4dcb | 0x5350 | 0xfe30 | 0x5b9d | 0xa69e
                | 0x0899 => element.push(axis),
                // Each remaining group is handled by a grade, an attribute,
                // attack power, a trigger, coating, Mystic Art flag, or a non-positive resistance.
                0x8459 | 0x6a7c | 0x8c47 | 0xf919 | 0x052d | 0x8235 | 0xe2cd | 0xd227 | 0x4329
                | 0xb3fe | 0xb556 | 0xcd4e | 0xdf3f | 0xc2b4 | 0xae3d | 0x267e | 0xd764
                | 0x9bec | 0xb6a5 | 0x3af1 | 0xf2ca | 0x33e4 | 0x52ac | 0xa61b | 0x3b0e
                | 0xd903 | 0x5609 | 0x037d | 0x0f5d | 0x90d7 | 0xa15d | 0x0526 | 0x8a17
                | 0x8048 | 0xcbee | 0xe63f | 0xe71c | 0x5e16 | 0xdd84 | 0x8505 | 0xa180
                | 0xe890 | 0xdb3c | 0x5589 | 0x134b | 0x4bb4 | 0x33c9 | 0x4702 => {}
                k if COAT.contains(&k) => {}
                k if e.model.tables.family_keys.get(&fixed.weapon.token) == Some(&k) => {}
                k if fixed.enhanced_attack_key == Some(k) => {}
                k if BY_ATTRIBUTE.iter().any(|x| x.0 == k) => {}
                _ => return Err(Issue::Unsupported),
            }
        }
        for (k, t, i) in BY_ATTRIBUTE {
            if let Some(axis) = group(axes, k) {
                stats.push(Stat::new(r, axis, t, attr[i], 0.01)?);
                omit.push(k);
            }
        }
        if let Some(axis) = group(axes, 0x8a17) {
            if !fixed.weapon.suppress_familiarity {
                stats.push(Stat::new(
                    r,
                    axis,
                    0xdd41,
                    fixed.weapon.raw_familiarity / 100,
                    0.01,
                )?);
                omit.push(0x8a17);
            }
        }
        if let Some(axis) = group(axes, 0xe890) {
            // Native 0x69D267 multiplies curve 0x00EF (75..107) by 0.001f.
            stats.push(Stat::new(r, axis, 0x00ef, 0, 0.001)?);
            omit.push(0xe890);
        }
        if let Some(k) = fixed.enhanced_attack_key {
            if let Some(axis) = group(axes, k) {
                stats.push(Stat::new(r, axis, 0x1df9, 0, 0.01)?);
                omit.push(k);
            }
        }
        let mut add = |key, curve, at: Position, always: bool, sub1: bool| -> Result<()> {
            let rank = read(key);
            if rank.possible() && (always || rank.axis.is_some()) {
                if rank
                    .axis
                    .is_some_and(|a| a.count.is_none() && a.fixed.is_none())
                {
                    return Err(Issue::Layout);
                }
                tables.push(Grid::new(r, rank, curve, at, sub1)?);
                omit.push(key);
            }
            Ok(())
        };
        let max_pos = 2u32
            + u32::from(scenario.death_dancer > 0)
            + u32::from(scenario.rock_solid > 0)
            + u32::from(scenario.empowered_onmyo)
            + u32::from(scenario.summon_slot.is_some())
            + u32::from(scenario.extra_positive.min(14));
        add(0x267e, 0x8e2d, Position::Weight(fixed.weight), true, false)?;
        add(
            0xae3d,
            0x4354,
            Position::Agility {
                base_weight: fixed.weight,
                base_capacity,
                base_red: fixed.red_count,
                b3fe: read(0xb3fe),
                e63f: read(0xe63f),
                unlocked: read(0x4329),
            },
            true,
            false,
        )?;
        add(0xc2b4, 0x2019, Position::Fixed(0), false, false)?;
        add(0xdf3f, 0xabd8, Position::Fixed(1), false, false)?;
        add(0xf2ca, 0xb554, Position::Fixed(max_pos), false, false)?;
        // 0x33E4 (curve 0xBB2B) returns 100..153 (= 1.00..1.53 multiplier pushed directly),
        // so its additive contribution to pool.up is (y - 1.0).max(0.0).
        add(
            0x33e4,
            0xbb2b,
            Position::Field(0, read(0x52ac)),
            read(0x52ac).axis.is_some(),
            true,
        )?;
        add(
            0xa61b,
            0x6741,
            Position::Field(0, read(0x3b0e)),
            read(0x3b0e).axis.is_some(),
            false,
        )?;
        for (k, t, i, col, extra) in [
            (0xd764, 0x5731, 6, 24, 0x9bec),
            (0xb6a5, 0x4f75, 4, 18, 0x3af1),
        ] {
            let row = r
                .challenge_control
                .row(attr[i].clamp(1, 999) as usize)
                .map_err(|_| Issue::Growth)?;
            let x = u32::from(word(row, col));
            add(
                k,
                t,
                Position::Field(x, read(extra)),
                read(extra).axis.is_some(),
                false,
            )?;
        }
        for (k, t, bonus) in [
            (0xd903, 0xebd0, 0x0f5d),
            (0x5609, 0x4a02, 0x90d7),
            (0x037d, 0x8147, 0xa15d),
        ] {
            add(
                k,
                t,
                Position::Ranged(read(0x0526), read(bonus)),
                true,
                false,
            )?;
        }
        if scenario.low_ki {
            if let Some(x) = group(axes, 0xcd4e) {
                omit.push(x.key);
                flags.push((
                    read(x.key),
                    ceiling(r.param(0x7775).map_err(|_| Issue::Layout)?)?,
                ));
            }
        }
        if let Some(x) = group(axes, 0x8048) {
            omit.push(x.key);
            flags.push((
                read(x.key),
                ceiling(r.param(0x3ce1).map_err(|_| Issue::Layout)? * 0.01)?,
            ));
        }
        if scenario.ailments.any() {
            if let Some(x) = group(axes, 0xe71c) {
                omit.push(x.key);
                let val = linear_curve(r, 0x0329, scenario.ailments.primary_count() as f32)?;
                flags.push((read(x.key), ceiling(val)?));
            }
        }
        for (grp_key, opt_key) in [
            (0xdb3c, 0x075d),
            (0x5589, 0xe056),
            (0x134b, 0x1da9),
            (0x4bb4, 0xdc8a),
            (0x33c9, 0x9305),
            (0x4702, 0xa907),
        ] {
            if let Some(x) = group(axes, grp_key) {
                omit.push(x.key);
                let val = (r.param(opt_key).map_err(|_| Issue::Layout)? - 1.0).max(0.0);
                flags.push((read(x.key), ceiling(val)?));
            }
        }
        let cbee = read(0xcbee);
        let crimson = if cbee.possible() && (track_red || cbee.axis.is_some()) {
            omit.push(0xcbee);
            Some((cbee, fixed.red_count))
        } else {
            None
        };
        let initial: u32 = stats.iter().fold(0u32, |acc, a| {
            acc.saturating_add(a.upper[a.initial as usize])
        });
        let mut total_initial = initial;
        for g in &tables {
            total_initial = total_initial.saturating_add(g.upper_rank[g.initial as usize]);
        }
        for &(test, amt) in &flags {
            if test.base.is_some() {
                total_initial = total_initial.saturating_add(amt);
            }
        }
        if let Some((cbee, _)) = crimson {
            if let Some(raw) = cbee.base {
                total_initial =
                    total_initial.saturating_add(raw.saturating_mul(5).saturating_mul(PER_RAW));
            }
        }
        let atk_common = [0x8459u16, 0x6a7c]
            .into_iter()
            .filter_map(|k| group(axes, k))
            .collect();
        let mut atk_armed_keys = vec![if fixed.style == 0 { 0xf919 } else { 0x052d }];
        if fixed.weapon.token != 0x3c2e {
            atk_armed_keys.push(0x8c47);
        }
        if let Some(k) = kin {
            atk_armed_keys.push(k);
        }
        let atk_armed = atk_armed_keys
            .into_iter()
            .filter_map(|k| group(axes, k))
            .collect();
        Ok(Self {
            omit,
            stats,
            linear,
            element,
            atk_common,
            atk_armed,
            flags,
            crimson,
            initial,
            total_initial,
            lambda_lo: LAMBDA_LO,
            lambda_hi: LAMBDA_HI,
            tables,
        })
    }
    #[inline]
    pub fn lambdas(&self) -> (u32, u32) {
        (self.lambda_lo, self.lambda_hi)
    }
    /// Tighten all variable-x table envelopes against the shape's complete reachable
    /// enclosure `whole` and calibrate the `(ATK_ARMED, TOTAL_RATE)` coupled tangent slopes.
    /// Must be called BEFORE sealing factor buckets, Yang choices, and conditional unlocks.
    pub fn tighten(&mut self, whole: &Hull, lambda_lo: u32, lambda_hi: u32) {
        for g in &mut self.tables {
            g.tighten_to(whole);
        }
        let mut total_initial = self.initial;
        for g in &self.tables {
            total_initial = total_initial.saturating_add(g.upper_rank[g.initial as usize]);
        }
        for &(test, amt) in &self.flags {
            if test.base.is_some() {
                total_initial = total_initial.saturating_add(amt);
            }
        }
        if let Some((cbee, _)) = self.crimson {
            if let Some(raw) = cbee.base {
                total_initial =
                    total_initial.saturating_add(raw.saturating_mul(5).saturating_mul(PER_RAW));
            }
        }
        self.total_initial = total_initial;
        self.lambda_lo = lambda_lo.clamp(1, 4096);
        self.lambda_hi = lambda_hi.clamp(self.lambda_lo, 4096);
    }
    /// RATE and TOTAL_RATE are independent additive support bounds. Unlike a
    /// rectangular hull they cannot combine the best bonus of each of thirty
    /// different Sets/Graces or ten Souls at once.
    pub fn seal(&self, v: &mut Value) {
        let linear = self
            .linear
            .iter()
            .map(|x| amount(x, v))
            .sum::<u32>()
            .saturating_mul(PER_RAW);
        v.0[LINEAR] = linear;
        let rate = self
            .stats
            .iter()
            .fold(linear, |n, x| n.saturating_add(x.increase(v)));
        v.0[RATE] = rate;
        let mut total = self
            .tables
            .iter()
            .fold(rate, |n, g| n.saturating_add(g.increase(v)));
        for &(test, amt) in &self.flags {
            if test.base.is_none() && test.axis.is_some_and(|a| v.0[a.pos] != 0) {
                total = total.saturating_add(amt);
            }
        }
        if let Some((cbee, _)) = self.crimson {
            if let Some(a) = cbee.axis {
                let raw = amount(&a, v);
                total = total.saturating_add(raw.saturating_mul(5).saturating_mul(PER_RAW));
            }
        }
        v.0[TOTAL_RATE] = total;
        let atk_common = self
            .atk_common
            .iter()
            .fold(v.0[FLAT], |n, a| n.saturating_add(amount(a, v)));
        let atk_armed = self
            .atk_armed
            .iter()
            .fold(atk_common, |n, a| n.saturating_add(amount(a, v)));
        v.0[ATK_UNARMED] = atk_common;
        v.0[ATK_ARMED] = atk_armed;
        v.0[COUPLED_HI] = atk_armed
            .saturating_mul(self.lambda_hi)
            .saturating_add(total);
        v.0[COUPLED_LO] = atk_armed
            .saturating_mul(self.lambda_lo)
            .saturating_add(total);
        v.0[ELEMENTAL] = self
            .element
            .iter()
            .map(|x| amount(x, v))
            .sum::<u32>()
            .saturating_mul(PER_RAW);
    }
    #[inline]
    pub fn upper_units(&self, h: &Hull) -> (u32, u32, u32, u32) {
        let hi = &h.hi;
        let stat = self
            .stats
            .iter()
            .fold(hi.0[LINEAR], |n, x| n.saturating_add(x.value(hi)));
        let mut units = stat.min(self.initial.saturating_add(hi.0[RATE]));
        let mut total_init = self.total_initial;
        for x in &self.tables {
            let loc = x.value(h);
            units = units.saturating_add(loc);
            // If no choice in `h` adds rank to `x`, `x.increase` contributed 0 to TOTAL_RATE
            // and COUPLED_*, so we may replace `x.upper_rank[x.initial]` with `loc` exactly.
            if x.initial > 0 {
                let no_added_rank = match x.rank.axis {
                    None => true,
                    Some(a) => hi.0[a.pos] == 0 && a.count.is_none_or(|c| hi.0[c] == 0),
                };
                if no_added_rank {
                    let hi_init = x.upper_rank[x.initial as usize];
                    total_init = total_init.saturating_sub(hi_init.saturating_sub(loc));
                }
            }
        }
        for &(test, amount) in &self.flags {
            if test.raw(hi).is_some() {
                units = units.saturating_add(amount);
            }
        }
        if let Some((cbee, base_red)) = self.crimson {
            let max_red = u32::from(base_red).saturating_add(hi.0[RED]).min(5);
            if max_red > 0 {
                let raw = cbee.get(hi);
                units = units.saturating_add(raw.saturating_mul(max_red).saturating_mul(PER_RAW));
            }
        }
        units = units.min(total_init.saturating_add(hi.0[TOTAL_RATE]));
        let c_hi = total_init.saturating_add(hi.0[COUPLED_HI]);
        let c_lo = total_init.saturating_add(hi.0[COUPLED_LO]);
        (units, hi.0[ELEMENTAL], c_hi, c_lo)
    }
    /// Conservative upper bound on all variable additive `Factors::up` contributions
    /// over an unsealed hull `h` (used to size the IEEE-754 binary32 dominance margin
    /// before diagram compilation).
    pub fn max_unsealed_up(&self, h: &Hull) -> f64 {
        let hi = &h.hi;
        let lin_raw: u64 = self.linear.iter().map(|a| u64::from(amount(a, hi))).sum();
        let elem_raw: u64 = self.element.iter().map(|a| u64::from(amount(a, hi))).sum();
        let stats_units: u64 = self.stats.iter().map(|s| u64::from(s.upper[19])).sum();
        let tables_units: u64 = self
            .tables
            .iter()
            .map(|g| u64::from(g.upper_rank[19]))
            .sum();
        let flags_units: u64 = self.flags.iter().map(|&(_, amt)| u64::from(amt)).sum();
        let crimson_raw: u64 = self
            .crimson
            .map_or(0, |(c, _)| u64::from(c.get(hi)).saturating_mul(5));
        (lin_raw + elem_raw + crimson_raw) as f64 * 0.001
            + (stats_units + tables_units + flags_units) as f64 * 0.00001
    }
    #[inline]
    pub fn units_to_bonus(units: u32, elem: u32) -> [f32; 2] {
        [rating(units), rating(units.saturating_add(elem))]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_extreme_curve_cannot_turn_into_a_smaller_upper_bound() {
        assert_eq!(ceiling(50000.0), Err(Issue::Range));
        assert_eq!(ceiling(f32::NAN), Err(Issue::Range));
        assert!(rating(u32::MAX).is_infinite());
        assert_eq!(ceiling(0.123456), Ok(12346));
    }
}
