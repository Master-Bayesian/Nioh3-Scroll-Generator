//! Exact score projection for a fixed held weapon. Keep every operand of an
//! enabled damage or payment branch. A position owns one physical row. Each
//! set factor owns the complete subset wearing that marker, including scroll.
use super::{
    contact::{Art, Condition, PlayerHp, Scenario, Stance},
    curves::Read,
    equipment::{mystic_dyad_keys, Assembly, Gear, Outfit},
    groups::{LockedSet, Reward, BOTH_SPIRITS, REDUCTION, REQUIREMENTS},
    rank::Trial,
    search::{Engine, LoadCap, ToughnessCap},
    solver::{Plan, EMPTY, SLOTS},
    vitals::{agility, toughness_grade, Vitals},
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
pub(super) const RED: usize = 9;
pub(super) const TOTAL_RATE: usize = 10;
pub(super) const ATK_ARMED: usize = 11;
pub(super) const ATK_UNARMED: usize = 12;
pub(super) const COUPLED_HI: usize = 13;
pub(super) const COUPLED_LO: usize = 14;
pub(super) const MYSTIC_DYAD_FLAG: usize = 15;
pub(super) const COAT_MASK: usize = 16;
pub(super) const TOUGHNESS: usize = 17;
pub(super) const LOCK_FAIL: usize = 18;
pub(super) const FIRST: usize = 19;
pub(super) const WIDTH: usize = 96;
pub(super) const COAT: [u16; 8] = [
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
    /// Bit index `0..8` in `COAT_MASK` when `key` is one of `COAT[0..8]`, preserving
    /// exact presence independently of raw magnitude (distinguishing `Some(0)` from `None`).
    pub coat_bit: Option<u8>,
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
        if let Some(bit) = self.coat_bit {
            let present = self.fixed.is_some() || (v.0[COAT_MASK] & (1u32 << bit)) != 0;
            return present.then_some(raw.saturating_add(x).min(self.cap));
        }
        (self.fixed.is_some() || x > 0).then_some(raw.saturating_add(x).min(self.cap))
    }
}
pub(super) struct Shape {
    pub axes: Vec<Axis>,
    pub width: usize,
    pub sums: usize,
    pub weight: bool,
    pub track_red: bool,
    pub track_toughness: bool,
    pub load_cap: LoadCap,
    pub toughness_cap: ToughnessCap,
    pub base_capacity: u32,
    pub base_toughness: u32,
    pub tough_need: u32,
    pub scenario: Scenario,
    pub variable_coat: bool,
    /// Bitmask of `COAT[0..8]` keys present in `fixed.groups` (even with raw value 0).
    pub fixed_coat_mask: u32,
    pub slots: [Vec<u16>; SLOTS],
    pub hand: usize,
    pub fixed: Assembly,
    pub vitals: Vitals,
    pub kin: Option<u16>,
    pub enhanced_attack: Option<u16>,
    pub baseline: Plan,
    pub required: Vec<Reward>,
    pub locked_sets: Vec<LockedSet>,
    pub attributes: [u32; 7],
    pub active: BTreeMap<u16, bool>,
    pub secondary: Option<Value>,
    pub mystic_dyad: Option<Value>,
    pub dyad_keys: Option<[u16; 3]>,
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
        let coat_and = a.lo.0[COAT_MASK] & b.lo.0[COAT_MASK];
        let coat_or = a.hi.0[COAT_MASK] | b.hi.0[COAT_MASK];
        for i in 0..self.width {
            a.lo.0[i] = a.lo.0[i].min(b.lo.0[i]);
            a.hi.0[i] = a.hi.0[i].max(b.hi.0[i]);
        }
        a.lo.0[COAT_MASK] = coat_and;
        a.hi.0[COAT_MASK] = coat_or;
    }
    fn order(&self, h: &Hull) -> i64 {
        let v = &h.hi.0;
        let weight_term = if self.load_cap.active() {
            -i64::from(h.lo.0[WEIGHT])
        } else {
            i64::from(v[WEIGHT]) * 3
        };
        let tough_term = if self.track_toughness {
            i64::from(v[TOUGHNESS]) * 5
        } else {
            0
        };
        let lock_term = -i64::from(h.lo.0[LOCK_FAIL]) * 1_000_000;
        let atk_w = i64::from(self.bonus.lambdas().0.clamp(40, 250));
        i64::from(v[TOTAL_RATE])
            + i64::from(v[ELEMENTAL]) / 5
            + i64::from(v[ATK_ARMED]) * atk_w
            + weight_term
            + tough_term
            + lock_term
            - i64::from(h.lo.0[CHANGE])
    }
}
fn desired(
    e: &Engine<'_>,
    a: &Assembly,
    available: &BTreeSet<u16>,
    varies: &BTreeSet<u16>,
    load_cap: LoadCap,
    toughness_cap: ToughnessCap,
) -> BTreeSet<u16> {
    let w = a.weapon;
    let scenario = e.trial.scenario();
    let mut keys = BTreeSet::from([
        0x8459,
        0x6a7c,
        if a.style == 0 { 0xf919 } else { 0x052d },
        0x83a4,
        0xdf3f,
        0xeb7a,
        0x3000,
        0x8048,
        0xcbee,
        0xe890,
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
    if w.token == 0x3c2e {
        keys.insert(0xb489);
    } else {
        keys.insert(0x8c47);
    }
    match scenario.player_hp {
        PlayerHp::Full => {
            keys.insert(0x87d8);
        }
        PlayerHp::Normal => {}
        PlayerHp::Critical => {
            keys.insert(0x3864);
        }
    }
    if scenario.target_full_hp {
        keys.insert(0x8039);
    }
    if scenario.low_ki {
        keys.insert(0xcd4e);
    }
    if scenario.ailments.scorched {
        keys.insert(0x35e2);
    }
    if scenario.ailments.saturated {
        keys.insert(0xae4b);
    }
    if scenario.ailments.electrified {
        keys.insert(0x3d3d);
    }
    if scenario.ailments.blustered {
        keys.insert(0x8b9e);
    }
    if scenario.ailments.any() {
        keys.extend([0xe71c, 0x89ed]);
    }
    if scenario.death_dancer > 0 {
        keys.extend([0x5e16, 0xf2ca]);
    }
    if scenario.rock_solid > 0 {
        keys.extend([0xdd84, 0xf2ca]);
    }
    if scenario.extra_positive > 0 {
        keys.insert(0xf2ca);
    }
    if scenario.empowered_onmyo {
        keys.extend([0x8505, 0xf2ca]);
        if available.contains(&0x8505) {
            keys.insert(0x9bec);
        }
    }
    if scenario.summon_slot.is_some() {
        keys.extend([0xa180, 0xf2ca]);
    }
    if scenario.faint_infernal_glow {
        keys.insert(0x3268);
    }
    if load_cap.active() {
        keys.extend([0x4329, 0xb3fe, 0xe63f]);
    }
    if toughness_cap.active() {
        keys.insert(0xecc1);
        if toughness_cap.requires_unlock() {
            keys.insert(0x4329);
        }
    }
    if let Some(k) = e.model.tables.family_keys.get(&w.token) {
        keys.insert(*k);
    }
    if let Some(k) = a.enhanced_attack_key {
        keys.insert(k);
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
        (0xae3d, 0xe63f),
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
            0xe63f,
        ]);
    }
    let mut elements = [false; 4];
    let mut inherit = false;
    let mut insert = |c: Condition,
                      infused: bool,
                      element: Option<usize>,
                      arts_eligible: bool,
                      uses_unarmed: bool,
                      second: bool| {
        if let Some(i) = element {
            elements[i] = true;
        }
        inherit |= infused;
        if !w.suppress_familiarity {
            keys.insert(0x8a17);
        }
        if scenario.arts_proficiency && a.style == 0 && arts_eligible {
            keys.insert(0x62c5);
        }
        let ordinary = !c.hell_weapon && c.art != Art::Hell && w.token != 0x3c2e;
        if ordinary {
            keys.insert(0xb762);
        }
        if c.pierce {
            keys.insert(0x53ca);
        }
        let rear_possible =
            (scenario.rear_hit || (c.rear && w.family == 15)) && a.groups.lookup(0x83a4).is_none();
        if rear_possible {
            keys.insert(0x2e35);
        }
        match w.token {
            0x1909 if rear_possible && !uses_unarmed => {
                keys.insert(0xdb3c);
            }
            0x5fff if rear_possible && !uses_unarmed => {
                keys.insert(0x5589);
            }
            0x5095 if c.pierce => {
                keys.insert(0x134b);
            }
            0x2d3f => {
                keys.insert(if second { 0x4bb4 } else { 0x33c9 });
            }
            0x33c9 if !second && !uses_unarmed => {
                keys.insert(0x4702);
            }
            _ => {}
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
            true,
            false,
            false,
        ),
        Trial::Contact { action, hit, .. } => insert(
            Condition {
                pierce: hit.pierce,
                ..action.condition_for(
                    a.style,
                    scenario.stance,
                    w.crucible,
                    scenario.compat_ninja_stance,
                )
            },
            action.inherits,
            hit.element.map(|x| x.index()),
            action.arts_eligible,
            hit.uses_unarmed,
            hit.second,
        ),
        Trial::Series(s) => {
            for (action, hit) in s.program.contacts() {
                insert(
                    Condition {
                        pierce: hit.pierce,
                        ..action.condition_for(
                            a.style,
                            scenario.stance,
                            w.crucible,
                            scenario.compat_ninja_stance,
                        )
                    },
                    action.inherits,
                    hit.element.map(|x| x.index()),
                    action.arts_eligible,
                    hit.uses_unarmed,
                    hit.second,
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
        for &k in &COAT {
            if varies.contains(&k) {
                keys.insert(k);
            }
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
    /// Tighten all variable-x table envelopes against the complete reachable enclosure `whole`
    /// and calibrate coupled `(ATK_ARMED, TOTAL_RATE)` slopes, re-sealing conditional unlocks.
    pub fn tighten_bounds(&mut self, whole: &Hull, lambda_lo: u32, lambda_hi: u32) {
        self.bonus.tighten(whole, lambda_lo, lambda_hi);
        if let Some(ref mut v) = self.mystic_dyad {
            self.bonus.seal(v);
        }
        if let Some(ref mut v) = self.secondary {
            self.bonus.seal(v);
        }
    }
    pub fn index(&self, k: u16) -> Option<Axis> {
        self.axes
            .binary_search_by_key(&k, |x| x.key)
            .ok()
            .map(|i| self.axes[i])
    }
    #[inline]
    pub fn add(&self, mut a: Value, b: &Value) -> Value {
        let coat_or = a.0[COAT_MASK] | b.0[COAT_MASK];
        for i in 0..self.sums {
            a.0[i] = a.0[i].saturating_add(b.0[i]);
        }
        for i in self.sums..self.width {
            a.0[i] = a.0[i].max(b.0[i]);
        }
        // Pure presence booleans, clamped toughness monoid, lock failure, & coating mask.
        a.0[SPIRIT] = a.0[SPIRIT].min(1);
        a.0[REAR] = a.0[REAR].min(1);
        a.0[MYSTIC_DYAD_FLAG] = a.0[MYSTIC_DYAD_FLAG].min(1);
        if self.track_toughness {
            a.0[TOUGHNESS] = a.0[TOUGHNESS].min(self.tough_need);
        }
        a.0[LOCK_FAIL] = a.0[LOCK_FAIL].min(1);
        a.0[COAT_MASK] = coat_or;
        a
    }
    pub fn emit(&self, v: &mut Value, k: u16, raw: u32) -> Result<()> {
        if k == 0xecc1 {
            if self.track_toughness {
                if raw > 1_000_000 {
                    return Err(Issue::Range);
                }
                v.0[TOUGHNESS] = v.0[TOUGHNESS]
                    .saturating_add(raw)
                    .min(self.tough_need);
            }
            return Ok(());
        }
        if k == 0x83a4 {
            v.0[REAR] = 1;
        }
        if k == BOTH_SPIRITS && self.secondary.is_some() {
            v.0[SPIRIT] = 1;
            return Ok(());
        }
        if self.mystic_dyad.is_some() && self.dyad_keys.is_some_and(|ks| ks.contains(&k)) {
            v.0[MYSTIC_DYAD_FLAG] = 1;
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
        if raw > 1_000_000 {
            return Err(Issue::Range);
        }
        if let Some(bit) = x.coat_bit {
            v.0[COAT_MASK] |= 1u32 << bit;
        }
        if x.flag {
            v.0[x.pos] = 1;
        } else if let Some(i) = x.count {
            if raw > x.cap {
                return Err(Issue::Unsupported);
            }
            v.0[x.pos] = v.0[x.pos].max(raw);
            v.0[i] = v.0[i].checked_add(1).ok_or(Issue::Range)?;
        } else {
            v.0[x.pos] = v.0[x.pos].checked_add(raw).ok_or(Issue::Range)?;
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
        if self.track_toughness && slot < 11 {
            v.0[TOUGHNESS] = g.toughness.min(self.tough_need);
        }
        if self.track_red && (3..=7).contains(&slot) && g.red_armor {
            v.0[RED] = 1;
        }
        if self.fixed.flat_attack_survives(slot) {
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
    /// Apply conditional unlocks: secondary guardian spirit (`0x8508`) and secondary Mystic Art (`0x59A40C`).
    #[inline]
    pub fn conditional(&self, h: &Hull) -> Hull {
        let mut out = *h;
        if let Some(extra) = &self.secondary {
            if out.hi.0[SPIRIT] > 0 {
                out.hi = self.add(out.hi, extra);
                if out.lo.0[SPIRIT] > 0 {
                    out.lo = self.add(out.lo, extra);
                }
            }
        }
        if let Some(extra) = &self.mystic_dyad {
            if out.hi.0[MYSTIC_DYAD_FLAG] > 0 {
                out.hi = self.add(out.hi, extra);
                if out.lo.0[MYSTIC_DYAD_FLAG] > 0 {
                    out.lo = self.add(out.lo, extra);
                }
            }
        }
        out
    }
    /// Admissible feasibility test for locked sets, LoadCap, and ToughnessCap over a hull.
    /// Returns false only when EVERY assignment enclosed by `h` provably violates a hard constraint.
    #[inline]
    pub fn feasible_hull(&self, h: &Hull) -> bool {
        if h.lo.0[LOCK_FAIL] > 0 {
            return false;
        }
        if !self.load_cap.active() && !self.toughness_cap.active() {
            return true;
        }
        let augmented;
        let h = if self.secondary.is_some() || self.mystic_dyad.is_some() {
            augmented = self.conditional(h);
            &augmented
        } else {
            h
        };
        if self.load_cap.active() {
            let min_weight = self.fixed.weight.saturating_add(h.lo.0[WEIGHT]);
            let b3fe_hi = Read::new(&self.fixed, &self.axes, 0xb3fe).get(&h.hi);
            let cap_hi = self
                .base_capacity
                .saturating_add((self.base_capacity as f32 * b3fe_hi as f32 * 0.001) as u32);
            let boost_hi = u32::from(
                self.fixed.red_count.saturating_add(h.hi.0[RED].min(5) as u8) >= 5
                    && Read::new(&self.fixed, &self.axes, 0xe63f).raw(&h.hi).is_some(),
            );
            let unlocked_hi = Read::new(&self.fixed, &self.axes, 0x4329)
                .raw(&h.hi)
                .is_some();
            let best_agility = agility(min_weight, cap_hi, boost_hi, unlocked_hi);
            if !self.load_cap.satisfies(min_weight, cap_hi, best_agility) {
                return false;
            }
        }
        if self.toughness_cap.active() {
            let max_tough = self.base_toughness.saturating_add(h.hi.0[TOUGHNESS]);
            let unlocked_hi = Read::new(&self.fixed, &self.axes, 0x4329)
                .raw(&h.hi)
                .is_some();
            let best_grade = toughness_grade(max_tough, unlocked_hi);
            if !self.toughness_cap.satisfies(max_tough, best_grade) {
                return false;
            }
        }
        true
    }
    pub fn build(e: &Engine<'_>, hand: usize, held: u16, credit: bool) -> Result<Option<Self>> {
        let b = e.baseline;
        let mut slots = e.domain.slots.clone();
        slots[hand] = vec![held];
        if held != EMPTY {
            slots[1 - hand].retain(|&x| x != held);
        }
        if slots[1 - hand].is_empty() {
            return Ok(None);
        }
        let fixed_items = e.bag.references(b, [EMPTY; SLOTS]);
        let mut owned_weapon;
        let mut outfit: Outfit =
            fixed_items.map(|x| x.map(|id| &e.bag.entries[usize::from(id)].gear));
        if held == EMPTY {
            outfit[b.position(hand)] = None;
        } else {
            owned_weapon = e.bag.get(held)?.gear.clone();
            owned_weapon.marker = 0;
            outfit[b.position(hand)] = Some(&owned_weapon);
        }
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
        let secondary = varies.contains(&BOTH_SPIRITS) && !fixed.peer_spirit;
        let extra = e.model.secondary_lines(b.style);
        if secondary {
            limit += extra.len();
            varies.extend(extra.iter().map(|x| x.0));
        }
        let dyad_keys = mystic_dyad_keys(e.family.family, b.style);
        let mystic_dyad_needed = !fixed.secondary_mystic_active
            && !e.family.secondary_mystic.is_empty()
            && dyad_keys.is_some_and(|ks| ks.iter().any(|k| varies.contains(k)));
        if mystic_dyad_needed {
            limit += e.family.secondary_mystic.len();
            varies.extend(e.family.secondary_mystic.iter().map(|x| x.0));
        }
        let mut available = varies.clone();
        available.extend(fixed.groups.rows().map(|x| x.0));
        // Groups::add caps distinct keys at 256. Bound by exact distinct reachable keys
        // rather than over-summing lines across all 11 slots and 7 tiers per slot.
        let max_tiers = 7 * sides.len().min(11);
        if available.len() > 256 && limit + max_tiers > 256 {
            return Err(Issue::Unsupported);
        }
        let stamina_row = r
            .challenge_control
            .row(e.model.actor.attributes[2].clamp(1, 999) as usize)
            .map_err(|_| Issue::Growth)?;
        let base_capacity = u32::from(word(stamina_row, if fixed.style == 0 { 8 } else { 10 }));
        // Zero capacity has a non-monotone special branch in `vitals::agility` (0/0 -> 100 > 0/1 -> 80).
        if base_capacity == 0 {
            return Err(Issue::Growth);
        }
        // Exact vacuous-cap elimination: because agility(weight, cap, boost, unlocked) is
        // monotonically non-increasing in weight and non-decreasing in (cap, boost, unlocked),
        // if even the heaviest possible combination in this shape with zero capacity/agility
        // bonuses satisfies e.load_cap, then every assignment in this shape is guaranteed
        // feasible and WEIGHT need not constrain dominance or track load-cap helper axes.
        let mut max_weight = fixed.weight;
        for (slot, ids) in slots[..11].iter().enumerate() {
            if slot == hand {
                continue;
            }
            let slot_max = ids
                .iter()
                .filter(|&&id| id != EMPTY)
                .map(|&id| e.bag.entries[usize::from(id)].gear.weight)
                .max()
                .unwrap_or(0);
            max_weight = max_weight.saturating_add(slot_max);
        }
        let load_cap = if e.load_cap.satisfies(
            max_weight,
            base_capacity,
            agility(max_weight, base_capacity, 0, false),
        ) {
            LoadCap::Unlimited
        } else {
            e.load_cap
        };
        let base_toughness = fixed.toughness.saturating_add(fixed.groups.get(0xecc1));
        let toughness_cap = if e.toughness_cap.satisfies(
            base_toughness,
            toughness_grade(base_toughness, fixed.groups.lookup(0x4329).is_some()),
        ) {
            ToughnessCap::Unlimited
        } else {
            e.toughness_cap
        };
        let tough_need = toughness_cap.min_toughness().saturating_sub(base_toughness);
        let track_toughness = toughness_cap.active() && tough_need > 0;
        let wanted = desired(e, &fixed, &available, &varies, load_cap, toughness_cap);
        let mystic_dyad_active = mystic_dyad_needed
            && e.family
                .secondary_mystic
                .iter()
                .any(|&(k, _)| wanted.contains(&k));
        let secondary_active = secondary
            && extra.iter().any(|&(k, _)| {
                wanted.contains(&k)
                    || (mystic_dyad_active && dyad_keys.is_some_and(|ks| ks.contains(&k)))
            });
        let variable_coat = COAT.iter().any(|k| varies.contains(k) && wanted.contains(k));
        let mut active = BTreeMap::new();
        for (side, key, slope) in tiers {
            let unlocks_dyad =
                mystic_dyad_active && dyad_keys.is_some_and(|ks| ks.contains(&key));
            if wanted.contains(&key) || (secondary_active && key == BOTH_SPIRITS) || unlocks_dyad {
                *active.entry(side).or_default() |= slope;
            }
        }
        for row in &e.required {
            active.entry(row.id.side).or_default();
        }
        for req in &e.locked_sets {
            active.entry(req.side).or_default();
        }
        let mut axes = Vec::new();
        let mut index = FIRST;
        for &k in varies.intersection(&wanted) {
            if k == REDUCTION || k == 0xecc1 {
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
            let flag = matches!(
                k,
                0x8235
                    | 0xd227
                    | 0x4329
                    | 0xecc5
                    | 0x7618
                    | 0xcd4e
                    | 0x8048
                    | 0xe63f
                    | 0xe71c
                    | 0x5e16
                    | 0xdd84
                    | 0xdb3c
                    | 0x5589
                    | 0x134b
                    | 0x4bb4
                    | 0x33c9
                    | 0x4702
            );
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
            let coat_bit = COAT.iter().position(|&c| c == k).map(|b| b as u8);
            axes.push(Axis {
                key: k,
                pos,
                count,
                cap,
                fixed: base,
                flag,
                coat_bit,
            });
        }
        let mut fixed_coat_mask = 0u32;
        for (bit, &k) in COAT.iter().enumerate() {
            if fixed.groups.lookup(k).is_some() {
                fixed_coat_mask |= 1u32 << bit;
            }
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
        let enhanced_attack = fixed.enhanced_attack_key;
        let paid = paid(&e.trial);
        let weight =
            paid || load_cap.active() || available.contains(&0x267e) || available.contains(&0xae3d);
        let track_red = available.contains(&0xcbee)
            || (available.contains(&0xe63f)
                && (load_cap.active() || available.contains(&0xae3d) || paid));
        let bonus = super::curves::Bonus::build(
            e,
            &axes,
            &fixed,
            kin,
            base_capacity,
            track_red,
        )?;
        let mut shape = Self {
            width: index,
            sums,
            weight,
            track_red,
            track_toughness,
            load_cap,
            toughness_cap,
            base_capacity,
            base_toughness,
            tough_need,
            scenario: e.trial.scenario(),
            variable_coat,
            fixed_coat_mask,
            axes,
            slots,
            hand,
            fixed,
            vitals,
            kin,
            enhanced_attack,
            baseline: b.key,
            required: e.required.clone(),
            locked_sets: e.locked_sets.clone(),
            attributes: e.model.actor.attributes,
            active,
            credit,
            bonus,
            secondary: None,
            mystic_dyad: None,
            dyad_keys: mystic_dyad_active.then_some(dyad_keys).flatten(),
        };
        if mystic_dyad_active {
            let mut effect = Value::default();
            for &(k, raw) in &e.family.secondary_mystic {
                shape.emit(&mut effect, k, raw)?;
            }
            shape.bonus.seal(&mut effect);
            shape.mystic_dyad = Some(effect);
        }
        if secondary_active {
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
