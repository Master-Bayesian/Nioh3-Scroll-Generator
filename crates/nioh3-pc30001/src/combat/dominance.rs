//! Pareto comparisons are made only at a common diagram node with the
//! same remaining factors, held weapon and reduction hypothesis.
use super::{
    contact::BY_ATTRIBUTE,
    partition::{Shape, Value, CHANGE, COAT, FLAT, LOST, RED, WEIGHT},
    rank::Trial,
    vitals::grade,
    Issue, Result,
};
use crate::{
    catalog::{long, word},
    Resources,
};
use std::collections::BTreeMap;

/// Check every input on the table, not just endpoints. Binary32
/// interpolation can round a segment differently from its neighbours.
fn monotone(r: &Resources, t: u16) -> Result<bool> {
    let rows = r.bonus_rows(t);
    let last = rows.last().ok_or(Issue::Growth)?;
    if rows.iter().any(|a| !(1..=18).contains(&word(a, 82))) {
        return Ok(false);
    }
    let end = (long(last, 4) as i32).max(0) as u32 + 1;
    if end > 10000 {
        return Ok(false);
    }
    let mut col = [0.0; 19];
    for x in 0..=end {
        let mut prev = 0.0;
        for (i, y) in col.iter_mut().enumerate() {
            let z = grade(r, t, x, i as u32)?;
            if z < prev || z < *y {
                return Ok(false);
            }
            *y = z;
            prev = z;
        }
    }
    Ok(true)
}
pub(super) struct Rules {
    up: Vec<usize>,
    down: Vec<usize>,
    same: Vec<usize>,
    /// Uncapped additive attack-power axes (`u32` exact integer sum on single armed contact).
    atk_sum: Vec<usize>,
    /// Uncapped linear `pool.both` damage axes (`0.001` raw units on single contact).
    /// Dominated when sum differs by >= 2 raw units (0.2%, >4x worst-case binary32 sum rounding
    /// across <=32 terms up to +10,000% damage) or componentwise >=.
    lin_sum: Vec<usize>,
}
impl Rules {
    pub fn new(r: &Resources, s: &Shape, trial: &Trial<'_>, attack: bool) -> Result<Self> {
        let mut same = Vec::new();
        let mut up = Vec::new();
        let mut down = Vec::new();
        let mut atk_sum = Vec::new();
        let mut lin_sum = Vec::new();
        let mut valid = BTreeMap::new();
        let mut good = |curve| -> Result<bool> {
            if let Some(&yes) = valid.get(&curve) {
                return Ok(yes);
            }
            let yes = monotone(r, curve)?;
            valid.insert(curve, yes);
            Ok(yes)
        };
        let single_contact = matches!(trial, Trial::Contact { .. });
        let single_armed_contact = matches!(
            trial,
            Trial::Contact { hit, .. } if !hit.uses_unarmed
        );
        let has_ae3d = s.index(0xae3d).is_some() || s.fixed.groups.lookup(0xae3d).is_some();
        let has_267e = s.index(0x267e).is_some() || s.fixed.groups.lookup(0x267e).is_some();
        let has_83a4 = s.index(0x83a4).is_some();
        if has_83a4 {
            same.push(super::partition::REAR);
        }
        if s.secondary.is_some() {
            same.push(super::partition::SPIRIT);
        }
        if s.track_red {
            if !has_ae3d || good(0x4354)? {
                up.push(RED);
            } else {
                same.push(RED);
            }
        }
        if s.weight {
            if s.load_cap.active() {
                if has_267e {
                    same.push(WEIGHT);
                } else if !has_ae3d || good(0x4354)? {
                    down.push(WEIGHT);
                } else {
                    same.push(WEIGHT);
                }
            } else if !has_ae3d && good(0x8e2d)? {
                up.push(WEIGHT);
            } else {
                same.push(WEIGHT);
            }
        }
        if attack {
            if single_armed_contact {
                atk_sum.push(FLAT);
            } else {
                up.push(FLAT);
            }
        } else {
            same.push(FLAT);
        }
        for a in &s.axes {
            let is_atk_key = matches!(a.key, 0x8459 | 0x6a7c | 0x8c47 | 0xf919 | 0x052d)
                || Some(a.key) == s.kin;
            if is_atk_key
                && attack
                && single_armed_contact
                && a.cap == u32::MAX
                && a.count.is_none()
                && !a.flag
            {
                atk_sum.push(a.pos);
                continue;
            }
            let is_pure_linear_both = matches!(
                a.key,
                0xb762
                    | 0x53ca
                    | 0x72ea
                    | 0x16c8
                    | 0xd989
                    | 0xaa25
                    | 0xeb7a
                    | 0x3000
                    | 0x1a25
                    | 0xb08a
                    | 0x873f
                    | 0xaf2c
                    | 0x9dfc
                    | 0x09f1
                    | 0x46f3
                    | 0x0347
                    | 0x0a05
                    | 0x5049
                    | 0x2f6e
                    | 0x87d8
                    | 0x8039
                    | 0x3c09
                    | 0xc342
                    | 0x43b5
                    | 0x3864
                    | 0x35e2
                    | 0xae4b
                    | 0x3d3d
                    | 0x8b9e
                    | 0x62c5
            ) || (a.key == 0x2e35 && !has_83a4);
            if is_pure_linear_both
                && single_contact
                && a.cap == u32::MAX
                && a.count.is_none()
                && !a.flag
            {
                lin_sum.push(a.pos);
                continue;
            }
            let inc = match a.key {
                0x83a4 | 0xb556 | 0x4329 | 0xb3fe | 0x8235 | 0xd227 | 0xcd4e | 0x33e4 | 0x52ac
                | 0xf2ca => false,
                k if COAT.contains(&k) => false,
                0x8459 | 0x6a7c | 0x8c47 | 0xf919 | 0x052d => attack,
                k if Some(k) == s.kin => attack,
                k if Some(k) == s.enhanced_attack => good(0x1df9)?,
                0x8a17 => good(0xdd41)?,
                0xe890 => good(0x00ef)?,
                0xe63f => !has_ae3d || good(0x4354)?,
                0x8048 | 0xcbee | 0x3864 | 0x35e2 | 0xae4b | 0x3d3d | 0x8b9e | 0x62c5 | 0xe71c => {
                    true
                }
                0x5e16 | 0xdd84 => {
                    s.index(0xf2ca).is_none() && s.fixed.groups.lookup(0xf2ca).is_none()
                }
                0x267e => good(0x8e2d)?,
                0xae3d => good(0x4354)?,
                0xd764 | 0x9bec => good(0x5731)?,
                0xb6a5 | 0x3af1 => good(0x4f75)?,
                0xa61b | 0x3b0e => good(0x6741)?,
                0xc2b4 => good(0x2019)?,
                0xdf3f => good(0xabd8)?,
                0xd903 | 0x0f5d => good(0xebd0)?,
                0x5609 | 0x90d7 => good(0x4a02)?,
                0x037d | 0xa15d => good(0x8147)?,
                0x0526 => good(0xebd0)? && good(0x4a02)? && good(0x8147)?,
                k => match BY_ATTRIBUTE.iter().find(|x| x.0 == k) {
                    Some(&(_, t, _)) => good(t)?,
                    None => true,
                },
            };
            let positions = if inc { &mut up } else { &mut same };
            positions.push(a.pos);
            if let Some(i) = a.count {
                positions.push(i);
            }
        }
        Ok(Self {
            up,
            down,
            same,
            atk_sum,
            lin_sum,
        })
    }
    #[inline]
    pub fn dominates(&self, a: &Value, b: &Value) -> bool {
        if !(a.0[CHANGE] <= b.0[CHANGE]
            && a.0[LOST] <= b.0[LOST]
            && self.same.iter().all(|&i| a.0[i] == b.0[i])
            && self.up.iter().all(|&i| a.0[i] >= b.0[i])
            && self.down.iter().all(|&i| a.0[i] <= b.0[i]))
        {
            return false;
        }
        if !self.atk_sum.is_empty() {
            let sa: u64 = self.atk_sum.iter().map(|&i| u64::from(a.0[i])).sum();
            let sb: u64 = self.atk_sum.iter().map(|&i| u64::from(b.0[i])).sum();
            if sa < sb {
                return false;
            }
        }
        if !self.lin_sum.is_empty() {
            let la: u64 = self.lin_sum.iter().map(|&i| u64::from(a.0[i])).sum();
            let lb: u64 = self.lin_sum.iter().map(|&i| u64::from(b.0[i])).sum();
            if la < lb {
                return false;
            }
            // Margin of >= 2 raw units (0.2%) provably dominates binary32 sum rounding
            // (< 0.0005 across <= 32 terms up to 100_000 raw units). Below that margin,
            // fall back to exact componentwise >= so ties stay bit-exact.
            if !(la <= 100_000 && la >= lb + 2)
                && !self.lin_sum.iter().all(|&i| a.0[i] >= b.0[i])
            {
                return false;
            }
        }
        true
    }
    #[inline]
    pub fn seen(&self, front: &mut Vec<Value>, v: Value) -> bool {
        if front.iter().any(|x| self.dominates(x, &v)) {
            return true;
        }
        // A cache miss always continues the proof. This cap affects reuse
        // only, never which states remain eligible.
        if front.len() < 256 {
            front.retain(|x| !self.dominates(&v, x));
            front.push(v);
        }
        false
    }
}
