//! Exact score projection for a fixed held weapon. Keep every operand of an
//! enabled damage or payment branch. A position owns one physical row. Each
//! set factor owns the complete subset wearing that marker, including scroll.
use super::{
    contact::{Art, Condition, Stance},
    equipment::{Assembly, Gear, Outfit},
    groups::{Reward, BOTH_SPIRITS, REDUCTION, REQUIREMENTS},
    rank::Trial,
    search::Engine,
    solver::{Plan, EMPTY, SLOTS},
    vitals::Vitals,
    Issue, Result,
};
use crate::catalog::{long, word};
use nioh3_water::exact::Algebra;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const WEIGHT: usize = 0;
pub(super) const FLAT: usize = 1;
pub(super) const CHANGE: usize = 2;
pub(super) const LOST: usize = 3;
pub(super) const LINEAR: usize = 4;
pub(super) const RATE: usize = 5;
pub(super) const ELEMENTAL: usize = 6;
pub(super) const SPIRIT: usize = 7;
pub(super) const REAR: usize = 8;
pub(super) const FIRST: usize = 9;
pub(super) const WIDTH: usize = 64;
const COAT: [u16; 8] = [
    0x3503, 0x684f, 0xbb6d, 0x794d, 0x7808, 0x5344, 0xf791, 0xa024,
];
const ELEMENT: [(u16, u16); 4] = [
    (0xbf4a, 0x5c3d),
    (0x4dcb, 0x5350),
    (0xfe30, 0x5b9d),
    (0xa69e, 0x0899),
];
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Value(pub [u32; WIDTH]);
impl Default for Value {
    fn default() -> Self {
        Self([0; WIDTH])
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hull {
    pub lo: Value,
    pub hi: Value,
}
impl Hull {
    pub fn point(v: Value) -> Self {
        Self { lo: v, hi: v }
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Axis {
    pub key: u16,
    pub pos: usize,
    pub count: Option<usize>,
    pub cap: u32,
    pub fixed: Option<(u32, u16)>,
    pub flag: bool,
}
impl Axis {
    pub fn get(self, v: &Value) -> Option<u32> {
        let x = v.0[self.pos];
        let (raw, n) = self.fixed.unwrap_or_default();
        if let Some(i) = self.count {
            let sources = v.0[i] + self.fixed.map_or(0, |_| u32::from(n) + 1);
            if sources == 0 {
                return None;
            }
            return Some(x.max(raw) + sources - 1);
        }
        if self.flag {
            return (self.fixed.is_some() || x != 0).then_some(raw.max(x));
        }
        (self.fixed.is_some() || x > 0).then_some((raw + x).min(self.cap))
    }
}
pub(super) struct Shape {
    pub axes: Vec<Axis>,
    pub width: usize,
    pub sums: usize,
    pub weight: bool,
    pub slots: [Vec<u16>; SLOTS],
    pub hand: usize,
    pub fixed: Assembly,
    pub vitals: Vitals,
    pub kin: Option<u16>,
    pub baseline: Plan,
    pub required: Vec<Reward>,
    pub attributes: [u32; 7],
    pub active: BTreeMap<u16, bool>,
    pub secondary: Option<Value>,
    pub credit: bool,
    pub bonus: super::curves::Bonus,
}
impl Algebra for Shape {
    type Hull = Hull;
    fn identity(&self) -> Hull {
        Hull::default()
    }
    #[inline]
    fn product(&self, a: &Hull, b: &Hull) -> Hull {
        Hull {
            lo: self.add(a.lo, &b.lo),
            hi: self.add(a.hi, &b.hi),
        }
    }
    #[inline]
    fn include(&self, a: &mut Hull, b: &Hull) {
        for i in 0..self.width {
            a.lo.0[i] = a.lo.0[i].min(b.lo.0[i]);
            a.hi.0[i] = a.hi.0[i].max(b.hi.0[i]);
        }
    }
    fn order(&self, h: &Hull) -> i64 {
        let v = &h.hi.0;
        i64::from(v[RATE])
            + i64::from(v[ELEMENTAL]) / 5
            + i64::from(v[FLAT]) * 60
            + i64::from(v[WEIGHT]) * 3
            - i64::from(h.lo.0[CHANGE])
    }
}
fn desired(e: &Engine<'_>, a: &Assembly, available: &BTreeSet<u16>) -> BTreeSet<u16> {
    let w = a.weapon;
    let mut keys = BTreeSet::from([
        0x8459,
        0x6a7c,
        0x8c47,
        if a.style == 0 { 0xf919 } else { 0x052d },
        0x83a4,
        0xdf3f,
        0xeb7a,
        0x3000,
        0x87d8,
        0x8039,
        0xcd4e,
        0xae3d,
        0x267e,
        0xd764,
        0xb6a5,
        0xa61b,
        0x33e4,
        0x99c7,
        0x20a1,
        0x34a0,
        0x6f80,
        0x0a12,
        0x48ca,
        0x83fd,
        0xd903,
        0x5609,
        0x037d,
    ]);
    if let Some(k) = e.model.tables.family_keys.get(&w.token) {
        keys.insert(*k);
    }
    if matches!(w.token, 0x1909 | 0x5fff) {
        keys.insert(0x72ea);
    }
    for (parent, child) in [
        (0xd764, 0x9bec),
        (0xb6a5, 0x3af1),
        (0xa61b, 0x3b0e),
        (0x33e4, 0x52ac),
        (0xd903, 0x0f5d),
        (0x5609, 0x90d7),
        (0x037d, 0xa15d),
        (0xae3d, 0x4329),
        (0xae3d, 0xb3fe),
    ] {
        if available.contains(&parent) {
            keys.insert(child);
            if matches!(parent, 0xd903 | 0x5609 | 0x037d) {
                keys.insert(0x0526);
            }
        }
    }
    if matches!(e.trial, Trial::Water(_)) || e.trial.prior() > 0 {
        keys.extend([0x8235, 0xd227, 0xf2ca]);
        if available.contains(&0x8235) {
            keys.insert(0xe2cd);
        }
    }
    if paid(&e.trial) {
        keys.extend([
            0x30a6,
            0xbe59,
            0x9932,
            if a.style == 1 { 0x83ab } else { 0x0fb2 },
            0x0bf9,
            0x5592,
            0x7618,
            0xecc5,
            0x4298,
            0x2eb6,
            0x4329,
            0xe947,
            0x7f69,
            0xb3fe,
        ]);
    }
    let mut elements = [false; 4];
    let mut inherit = false;
    let mut insert = |c: Condition, infused: bool, element: Option<usize>| {
        if let Some(i) = element {
            elements[i] = true;
        }
        inherit |= infused;
        let ordinary = !c.hell_weapon && c.art != Art::Hell && w.token != 0x3c2e;
        if ordinary {
            keys.insert(0xb762);
        }
        if c.pierce {
            keys.insert(0x53ca);
        }
        if c.rear && w.family == 15 {
            keys.insert(0x2e35);
        }
        if c.hell_weapon {
            keys.insert(0x1a25);
        }
        if c.airborne {
            keys.insert(0x3c09);
        }
        if c.assassination {
            keys.insert(0xc342);
        }
        if matches!(
            c.action,
            0xba71 | 0xf844 | 0x7370 | 0x3435 | 0xaa7c | 0x72b4 | 0xbb9f | 0xc449
        ) {
            keys.insert(0x43b5);
        }
        if let Some((attack, art)) = match c.stance {
            Stance::High => Some((0x16c8, 0x9dfc)),
            Stance::Mid => Some((0xd989, 0x09f1)),
            Stance::Low => Some((0xaa25, 0x46f3)),
            Stance::None => None,
        } {
            keys.insert(attack);
            if c.art != Art::None {
                keys.insert(art);
            }
        }
        if c.art == Art::None {
            if c.attack_kind & 2 != 0 {
                keys.insert(0xb08a);
            } else if c.attack_kind & 1 != 0 {
                keys.insert(0x873f);
            }
        } else {
            keys.extend([0xaf2c, 0xc2b4]);
            if matches!(c.action, 0xc9ca | 0xd28c | 0x4a8e) {
                keys.insert(0x0347);
            }
            if c.martial && c.art == Art::Normal {
                keys.insert(0x0a05);
            }
            if c.art == Art::Modified {
                keys.insert(0x5049);
            }
            if ordinary && c.martial {
                keys.insert(0x2f6e);
            }
        }
    };
    match &e.trial {
        Trial::Water(_) => insert(
            Condition {
                hell_weapon: w.crucible,
                ..Condition::WATER
            },
            true,
            None,
        ),
        Trial::Contact { action, hit, .. } => insert(
            Condition {
                pierce: hit.pierce,
                ..action.condition(w.crucible)
            },
            action.inherits && !hit.uses_unarmed,
            hit.element.map(|x| x.index()),
        ),
        Trial::Series(s) => {
            for (action, hit) in s.program.contacts() {
                insert(
                    Condition {
                        pierce: hit.pierce,
                        ..action.condition(w.crucible)
                    },
                    action.inherits && !hit.uses_unarmed,
                    hit.element.map(|x| x.index()),
                );
            }
        }
    }
    if inherit {
        for (i, k) in COAT.iter().take(4).enumerate() {
            elements[i] |= available.contains(k);
        }
        if COAT[4..].iter().any(|k| available.contains(k)) {
            elements[..3].fill(true);
        }
    }
    for (on, (x, y)) in elements.into_iter().zip(ELEMENT) {
        if on {
            keys.extend([0x7000, 0xb628, 0xb556, x, y]);
        }
    }
    keys
}
pub(super) fn paid(t: &Trial<'_>) -> bool {
    match t {
        Trial::Water(_) => true,
        Trial::Series(s) => s.program.route.paid(),
        Trial::Contact { .. } => false,
    }
}
impl Shape {
    pub fn index(&self, k: u16) -> Option<Axis> {
        self.axes
            .binary_search_by_key(&k, |x| x.key)
            .ok()
            .map(|i| self.axes[i])
    }
    #[inline]
    pub fn add(&self, mut a: Value, b: &Value) -> Value {
        for i in 0..self.sums {
            a.0[i] = a.0[i].saturating_add(b.0[i]);
        }
        for i in self.sums..self.width {
            a.0[i] = a.0[i].max(b.0[i]);
        }
        a
    }
    pub fn emit(&self, v: &mut Value, k: u16, raw: u32) -> Result<()> {
        if k == 0x83a4 {
            v.0[REAR] = 1;
        }
        if k == BOTH_SPIRITS && self.secondary.is_some() {
            v.0[SPIRIT] = 1;
            return Ok(());
        }
        let Some(x) = self.index(k) else {
            return Ok(());
        };
        if let Some(i) = REQUIREMENTS.iter().position(|&t| t == k) {
            if self.attributes[i] < raw {
                return Ok(());
            }
        }
        if raw > 50000 {
            return Err(Issue::Range);
        }
        if x.flag {
            v.0[x.pos] = 1;
        } else if let Some(i) = x.count {
            if raw > x.cap {
                return Err(Issue::Unsupported);
            }
            v.0[x.pos] = v.0[x.pos].max(raw);
            v.0[i] += 1;
        } else {
            v.0[x.pos] += raw;
        }
        Ok(())
    }
    pub fn item(&self, slot: usize, id: u16, gear: Option<&Gear>) -> Result<Value> {
        let mut v = Value::default();
        v.0[CHANGE] = u32::from(id != self.baseline[slot]);
        let Some(g) = gear else {
            return Ok(v);
        };
        if slot == self.hand {
            return Ok(v);
        }
        if self.weight && slot < 11 {
            v.0[WEIGHT] = g.weight;
        }
        if slot >= 11 || !self.fixed.repeated {
            v.0[FLAT] = g.flat[0];
        }
        if v.0[WEIGHT].max(v.0[FLAT]) > u32::MAX / 512 {
            return Err(Issue::Range);
        }
        if slot >= 2 {
            for (k, y) in g.lines() {
                if slot >= 11 && k == BOTH_SPIRITS {
                    continue;
                }
                self.emit(&mut v, k, y)?;
            }
        }
        Ok(v)
    }
    /// The second guardian is collected once after both pages and before
    /// Yang. Its unlock is presence-based even when the tier's raw value is 0.
    #[inline]
    pub fn conditional(&self, h: &Hull) -> Hull {
        if let Some(extra) = &self.secondary {
            if h.hi.0[SPIRIT] > 0 {
                return Hull {
                    hi: self.add(h.hi, extra),
                    lo: if h.lo.0[SPIRIT] > 0 {
                        self.add(h.lo, extra)
                    } else {
                        h.lo
                    },
                };
            }
        }
        *h
    }
    pub fn build(e: &Engine<'_>, hand: usize, held: u16, credit: bool) -> Result<Option<Self>> {
        let b = e.baseline;
        let mut slots = e.domain.slots.clone();
        slots[hand] = vec![held];
        slots[1 - hand].retain(|&x| x != held);
        if slots[1 - hand].is_empty() {
            return Ok(None);
        }
        let mut fixed_items = e.bag.references(b, [EMPTY; SLOTS]);
        fixed_items[b.position(hand)] = Some(held);
        let mut weapon = e.bag.get(held)?.gear.clone();
        weapon.marker = 0;
        let mut outfit: Outfit =
            fixed_items.map(|x| x.map(|id| &e.bag.entries[usize::from(id)].gear));
        outfit[b.position(hand)] = Some(&weapon);
        let fixed = e.family.assemble(&outfit, hand)?;
        let r = e.model.r;
        let t = e.model.tables;
        let vitals = fixed.vitals(r, e.model.actor)?;
        let reduction = fixed.sets[usize::from(b.style)].reduction;
        if reduction && !credit {
            return Ok(None);
        }
        let mut varies = BTreeSet::new();
        let mut sides = BTreeMap::<u16, u16>::new();
        let mut limit = fixed.groups.rows().count();
        let mut can_reduce = reduction;
        for (slot, ids) in slots.iter().enumerate() {
            let mut lines = 0;
            for &id in ids.iter().filter(|&&x| x != EMPTY) {
                let mark = e.domain.mark(id);
                if slot < 11 {
                    can_reduce |= mark.reduced;
                    if mark.side != 0 {
                        *sides.entry(mark.side).or_default() |= 1 << slot;
                    }
                }
                if slot >= 2 {
                    let item = &e.bag.get(id)?.gear;
                    lines = lines.max(item.lines().count());
                    varies.extend(item.lines().map(|x| x.0));
                }
            }
            limit += lines;
        }
        if !can_reduce && credit {
            return Ok(None);
        }
        let mut tiers = Vec::new();
        for (&side, &mask) in &sides {
            let n = mask.count_ones().min(7) + u32::from(credit);
            if n < 2 {
                continue;
            }
            let row = t.set(side).ok_or(Issue::Layout)?;
            for off in (52..220).step_by(24) {
                let key = word(row, off + 8);
                if key != 0 && long(row, off) <= n {
                    varies.insert(key);
                    tiers.push((side, key, long(row, off + 20) != 0));
                }
            }
        }
        // This upper count makes the 256-group order cutoff unreachable.
        // Each worn slot can introduce at most one set with seven rows.
        let secondary = varies.contains(&BOTH_SPIRITS) && !fixed.peer_spirit;
        let extra = e.model.secondary_lines(b.style);
        if secondary {
            limit += extra.len();
            varies.extend(extra.iter().map(|x| x.0));
        }
        if limit + 7 * 11 > 256 || COAT.iter().any(|k| varies.contains(k)) {
            return Err(Issue::Unsupported);
        }
        let mut available = varies.clone();
        available.extend(fixed.groups.rows().map(|x| x.0));
        let wanted = desired(e, &fixed, &available);
        let mut active = BTreeMap::new();
        for (side, key, slope) in tiers {
            if wanted.contains(&key) || secondary && key == BOTH_SPIRITS {
                *active.entry(side).or_default() |= slope;
            }
        }
        for row in &e.required {
            active.entry(row.id.side).or_default();
        }
        let mut axes = Vec::new();
        let mut index = FIRST;
        for &k in varies.intersection(&wanted) {
            if k == REDUCTION {
                continue;
            }
            let row = r.group(k).map_err(|_| Issue::UnknownItem)?;
            let cap = long(row, 4);
            let cap = if cap as i32 >= 0 { cap } else { u32::MAX };
            let base = fixed
                .groups
                .rows()
                .find(|x| x.0 == k)
                .map(|(_, raw, n)| (raw, n));
            if base.is_some_and(|(x, _)| x > u32::MAX / 512) {
                return Err(Issue::Range);
            }
            let flag = matches!(k, 0x8235 | 0xd227 | 0x4329 | 0xecc5 | 0x7618 | 0xcd4e);
            let count = if !flag && row[80] & 4 != 0 {
                let i = index;
                index += 1;
                Some(i)
            } else {
                None
            };
            let pos = if flag || count.is_some() {
                0
            } else {
                let i = index;
                index += 1;
                i
            };
            axes.push(Axis {
                key: k,
                pos,
                count,
                cap,
                fixed: base,
                flag,
            });
        }
        let sums = index;
        for axis in &mut axes {
            if axis.pos == 0 {
                axis.pos = index;
                index += 1;
            }
        }
        if index > WIDTH {
            return Err(Issue::Range);
        }
        let kin = t.family_keys.get(&fixed.weapon.token).copied();
        let paid = paid(&e.trial);
        let weight = paid || available.contains(&0x267e) || available.contains(&0xae3d);
        let bonus = super::curves::Bonus::build(e, &axes, &fixed)?;
        let mut shape = Self {
            width: index,
            sums,
            weight,
            axes,
            slots,
            hand,
            fixed,
            vitals,
            kin,
            baseline: b.key,
            required: e.required.clone(),
            attributes: e.model.actor.attributes,
            active,
            credit,
            bonus,
            secondary: None,
        };
        if secondary {
            let mut effect = Value::default();
            for &(k, raw) in extra {
                shape.emit(&mut effect, k, raw)?;
            }
            shape.bonus.seal(&mut effect);
            shape.secondary = Some(effect);
        }
        Ok(Some(shape))
    }
}
