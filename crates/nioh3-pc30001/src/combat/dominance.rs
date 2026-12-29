//! Pareto comparisons are made only at a common diagram node with the
//! same remaining factors, held weapon and reduction hypothesis.
use super::{
    contact::BY_ATTRIBUTE,
    partition::{Shape, Value, CHANGE, COAT, FLAT, LOST, RED, WEIGHT},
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
}
impl Rules {
    pub fn new(r: &Resources, s: &Shape, attack: bool) -> Result<Self> {
        let mut same = Vec::new();
        let mut up = Vec::new();
        let mut down = Vec::new();
        let mut valid = BTreeMap::new();
        let mut good = |curve| -> Result<bool> {
            if let Some(&yes) = valid.get(&curve) {
                return Ok(yes);
            }
            let yes = monotone(r, curve)?;
            valid.insert(curve, yes);
            Ok(yes)
        };
        let has_ae3d = s.index(0xae3d).is_some() || s.fixed.groups.lookup(0xae3d).is_some();
        let has_267e = s.index(0x267e).is_some() || s.fixed.groups.lookup(0x267e).is_some();
        if s.index(0x83a4).is_some() {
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
            up.push(FLAT);
        } else {
            same.push(FLAT);
        }
        for a in &s.axes {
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
                0x5e16 | 0xdd84 => s.index(0xf2ca).is_none() && s.fixed.groups.lookup(0xf2ca).is_none(),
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
        Ok(Self { up, down, same })
    }
    #[inline]
    pub fn dominates(&self, a: &Value, b: &Value) -> bool {
        a.0[CHANGE] <= b.0[CHANGE]
            && a.0[LOST] <= b.0[LOST]
            && self.same.iter().all(|&i| a.0[i] == b.0[i])
            && self.up.iter().all(|&i| a.0[i] >= b.0[i])
            && self.down.iter().all(|&i| a.0[i] <= b.0[i])
    }
    #[inline]
    pub fn seen(&self, front: &mut Vec<Value>, v: Value) -> bool {
        if front.iter().any(|x| self.dominates(x, &v)) {
            return true;
        }
        // A cache miss always continues the proof. This cap affects reuse
        // only, never which states remain eligible.
        if front.len() < 80 {
            front.retain(|x| !self.dominates(&v, x));
            front.push(v);
        }
        false
    }
}
