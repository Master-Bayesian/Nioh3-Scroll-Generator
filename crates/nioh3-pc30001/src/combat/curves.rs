//! Enclose the positive side of the two outgoing pools. The exact evaluator
//! still runs the game's ordered binary32 operations on each surviving witness.
//! A grade with multiple sources uses max(raw) + multiplicity - 1. Retain
//! both operands, including a present source whose raw value is zero.
use super::{
    contact::BY_ATTRIBUTE,
    equipment::Assembly,
    hit::linear_curve,
    partition::{Axis, Hull, Value, COAT, ELEMENTAL, LINEAR, RATE, RED, WEIGHT},
    search::Engine,
    vitals::grade,
    Issue, Result,
};
use crate::{
    catalog::{long, word},
    Resources,
};
const UNIT: f64 = 100000.0;
const PER_RAW: u32 = 100;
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
    fn new(r: &Resources, axis: Axis, curve: u16, x: u32) -> Result<Self> {
        if axis.count.is_none()
            || r.bonus_rows(curve)
                .iter()
                .any(|row| !(1..=18).contains(&word(row, 82)))
        {
            return Err(Issue::Layout);
        }
        let mut upper = [0u32; 20];
        for rank in 0..19 {
            upper[rank + 1] = upper[rank].max(ceiling(grade(r, curve, x, rank as u32)? * 0.01)?);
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
    Agility,
    Field(u32, Read),
    Ranged(Read, Read),
    Fixed(u32),
}
struct Grid {
    rank: Read,
    at: Position,
    cols: usize,
    data: Vec<u32>,
}
impl Grid {
    fn new(r: &Resources, rank: Read, t: u16, at: Position, subtract_one: bool) -> Result<Self> {
        let rows = r.bonus_rows(t);
        let x = rows.last().ok_or(Issue::Growth)?;
        // Beyond the last interpolation knot the evaluator returns a
        // constant. Include the first point after the knot as well.
        let end = match &at {
            Position::Fixed(y) => *y,
            Position::Weight(_)
            | Position::Agility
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
        Ok(Self {
            rank,
            at,
            cols,
            data,
        })
    }
    fn value(&self, h: &Hull) -> u32 {
        let Some(r) = self.rank.raw(&h.hi) else {
            return 0;
        };
        let x = match self.at {
            Position::Weight(base) => base + h.hi.0[WEIGHT],
            Position::Agility => 100,
            Position::Fixed(x) => x,
            Position::Field(base, bonus) => base + bonus.get(&h.hi),
            Position::Ranged(a, b) => {
                let combined = 1.0 + (a.get(&h.hi) as f32 * 0.001 + b.get(&h.hi) as f32 * 0.001);
                if combined <= 1.0 {
                    return 0;
                }
                ((combined - 1.0) * 1000.0) as u32
            }
        };
        self.data[r.min(18) as usize * self.cols + (x as usize).min(self.cols - 1)]
    }
}
pub(super) struct Bonus {
    linear: Vec<Axis>,
    element: Vec<Axis>,
    stats: Vec<Stat>,
    tables: Vec<Grid>,
    initial: u32,
    flags: Vec<(Read, u32)>,
    crimson: Option<(Read, u8)>,
    pub omit: Vec<u16>,
}
fn amount(a: &Axis, v: &Value) -> u32 {
    v.0[a.pos] + a.count.map_or(0, |i| v.0[i])
}
impl Bonus {
    pub fn build(e: &Engine<'_>, axes: &[Axis], fixed: &Assembly, track_red: bool) -> Result<Self> {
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
                | 0x43b5 | 0x3864 | 0x35e2 | 0xae4b | 0x3d3d | 0x8b9e | 0x62c5 => {
                    linear.push(axis)
                }
                0x7000 | 0xb628 | 0xbf4a | 0x5c3d | 0x4dcb | 0x5350 | 0xfe30 | 0x5b9d | 0xa69e
                | 0x0899 => element.push(axis),
                // Each remaining group is handled by a grade, an attribute,
                // attack power, a trigger, coating, or a non-positive resistance.
                0x8459 | 0x6a7c | 0x8c47 | 0xf919 | 0x052d | 0x8235 | 0xe2cd | 0xd227 | 0x4329
                | 0xb3fe | 0xb556 | 0xcd4e | 0xdf3f | 0xc2b4 | 0xae3d | 0x267e | 0xd764
                | 0x9bec | 0xb6a5 | 0x3af1 | 0xf2ca | 0x33e4 | 0x52ac | 0xa61b | 0x3b0e
                | 0xd903 | 0x5609 | 0x037d | 0x0f5d | 0x90d7 | 0xa15d | 0x0526 | 0x8a17
                | 0x8048 | 0xcbee | 0xe63f | 0xe71c | 0x5e16 | 0xdd84 | 0xe890 => {}
                k if COAT.contains(&k) => {}
                k if e.model.tables.family_keys.get(&fixed.weapon.token) == Some(&k) => {}
                k if fixed.enhanced_attack_key == Some(k) => {}
                k if BY_ATTRIBUTE.iter().any(|x| x.0 == k) => {}
                _ => return Err(Issue::Unsupported),
            }
        }
        for (k, t, i) in BY_ATTRIBUTE {
            if let Some(axis) = group(axes, k) {
                stats.push(Stat::new(r, axis, t, attr[i])?);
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
                )?);
                omit.push(0x8a17);
            }
        }
        if let Some(axis) = group(axes, 0xe890) {
            stats.push(Stat::new(r, axis, 0x00ef, 0)?);
            omit.push(0xe890);
        }
        if let Some(k) = fixed.enhanced_attack_key {
            if let Some(axis) = group(axes, k) {
                stats.push(Stat::new(r, axis, 0x1df9, 0)?);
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
            + u32::from(scenario.rock_solid > 0);
        add(0x267e, 0x8e2d, Position::Weight(fixed.weight), true, false)?;
        add(0xae3d, 0x4354, Position::Agility, true, false)?;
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
                ceiling(r.param(0x3ce1).map_err(|_| Issue::Layout)?)?,
            ));
        }
        if scenario.ailments.any() {
            if let Some(x) = group(axes, 0xe71c) {
                omit.push(x.key);
                let val = linear_curve(r, 0x0329, scenario.ailments.primary_count() as f32)?;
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
        let initial = stats.iter().map(|a| a.upper[a.initial as usize]).sum();
        Ok(Self {
            omit,
            stats,
            linear,
            element,
            flags,
            crimson,
            initial,
            tables,
        })
    }
    /// RATE is an independent additive support bound. Unlike a rectangular
    /// hull it cannot combine the best attribute of each of ten different
    /// Souls in two positions.
    pub fn seal(&self, v: &mut Value) {
        let linear = self
            .linear
            .iter()
            .map(|x| amount(x, v))
            .sum::<u32>()
            .saturating_mul(PER_RAW);
        v.0[LINEAR] = linear;
        v.0[RATE] = self
            .stats
            .iter()
            .fold(linear, |n, x| n.saturating_add(x.increase(v)));
        v.0[ELEMENTAL] = self
            .element
            .iter()
            .map(|x| amount(x, v))
            .sum::<u32>()
            .saturating_mul(PER_RAW);
    }
    #[inline]
    pub fn upper(&self, h: &Hull) -> [f32; 2] {
        let hi = &h.hi;
        let stat = self
            .stats
            .iter()
            .fold(hi.0[LINEAR], |n, x| n.saturating_add(x.value(hi)));
        let mut units = stat.min(self.initial.saturating_add(hi.0[RATE]));
        for x in &self.tables {
            units = units.saturating_add(x.value(h));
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
        [rating(units), rating(units.saturating_add(hi.0[ELEMENTAL]))]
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
