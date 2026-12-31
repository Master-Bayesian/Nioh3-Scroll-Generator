//! Upper envelopes for one contact or a fixed, authored contact list.
//! No monotonicity assumption about attack, defense correction, imbue magnitude, or grade.
//!
//! Every elemental bound is decomposed over the finite reachable element modes (0..4) using:
//!   - exact fixed affinities from `contact.rs::Modifiers::at_factors_for_element` (F3),
//!   - exact `COAT_MASK` presence distinguishing present-zero coatings from absence (F2),
//!   - exact reachable imbue superset (<= 64 distinct values) or directed-interval
//!     correction upper bounds `Correction::element_upper_at` over `[min_pos, max_pos]` (F4),
//!   - full `(atk, imbue)` attack-monotonicity certification across every reachable imbue
//!     before dominance runs (failing closed when imbues overflow 64 distinct values), and
//!   - outward `f64` widening covering all binary32 pool/product roundings.
use super::{
    action::{Action, Contact},
    contact::{Modifiers, Scenario},
    curves::{Bonus, Read, LAMBDA_HI, LAMBDA_LO},
    direct::Model,
    hit::linear_curve,
    partition::{Hull, Shape, Value, ATK_ARMED, ATK_UNARMED, COAT, COAT_MASK, FLAT},
    rank::Trial,
    search::Engine,
    solver::EMPTY,
    vitals::grade,
    water::History,
    Issue, Result,
};
use crate::catalog::{long, word};
use nioh3_water::exact::Algebra;
use std::collections::BTreeSet;

/// Dual-coating `(first_element, second_element)` mapping mirroring `contact.rs:556-561`.
const DUAL_PAIRS: [[usize; 2]; 4] = [[2, 0], [1, 2], [0, 1], [0, 2]];

/// Element index produced by coating `c in 0..8` on hit side `second`.
#[inline]
const fn coat_element(c: usize, second: bool) -> usize {
    if c < 4 {
        c
    } else {
        DUAL_PAIRS[c - 4][second as usize]
    }
}

/// Outer directed rounding multiplier covering all binary32 operations in
/// `Direct::unrounded`, `status_multiplier`, and `History::multiplier`.
const WIDEN_F64: f64 = 1.0 + 1024.0 * (f32::EPSILON as f64);
const UP_WIDEN_F64: f64 = 512.0 * (f32::EPSILON as f64);

/// Exact finite superset (or sound `[min_pos, max_pos]` enclosure when > 64 values) of
/// positive raw imbue magnitudes reachable by one coating key `COAT[c]` on a `Shape`.
#[derive(Clone, Debug)]
struct CoatReach {
    /// Positive reachable imbues when `!overflow` (`len <= 64`).
    exact: BTreeSet<u32>,
    overflow: bool,
    min_pos: u32,
    max_pos: u32,
}
impl CoatReach {
    fn empty() -> Self {
        Self {
            exact: BTreeSet::new(),
            overflow: false,
            min_pos: u32::MAX,
            max_pos: 0,
        }
    }
    fn merge_raw_choices(&mut self, choices: &[u32], cap: u32) {
        for &v in choices {
            if v > 0 {
                self.min_pos = self.min_pos.min(v.min(cap));
            }
        }
        if choices.is_empty() || (choices.len() == 1 && choices[0] == 0) {
            return;
        }
        let max_add = choices.iter().copied().max().unwrap_or(0);
        self.max_pos = self.max_pos.saturating_add(max_add).min(cap);
        if self.overflow {
            return;
        }
        let mut next = BTreeSet::new();
        for &a in &self.exact {
            for &b in choices {
                next.insert(a.saturating_add(b).min(cap));
                if next.len() > 64 {
                    self.overflow = true;
                    self.exact.clear();
                    return;
                }
            }
        }
        self.exact = next;
    }
}

/// Scan the entire `set_levels` table for the true maximum multiplier rate per column.
fn max_set_level_rates(e: &Engine<'_>) -> [i64; 5] {
    let mut max_col_rate = [0i64; 5];
    for row in e.model.tables.set_levels.rows() {
        for (col, slot) in max_col_rate.iter_mut().enumerate() {
            let rate = i64::from(crate::catalog::word(row.as_slice(), col * 2));
            if rate > *slot {
                *slot = rate;
            }
        }
    }
    max_col_rate
}

/// Compute a 100% complete superset / enclosure of all positive imbues reachable on each
/// of the 8 `COAT` keys across all 13 slots, active set rewards, secondary spirit, and Mystic Dyad.
fn reachable_coat_imbues(
    e: &Engine<'_>,
    s: &Shape,
    max_col_rate: &[i64; 5],
) -> Result<[CoatReach; 8]> {
    let mut out = std::array::from_fn(|_| CoatReach::empty());
    let t = e.model.tables;
    for (c, &key) in COAT.iter().enumerate() {
        let fixed_raw = s.fixed.groups.lookup(key).unwrap_or(0);
        let Some(axis) = s.index(key) else {
            if fixed_raw > 0 {
                out[c].exact.insert(fixed_raw);
                out[c].min_pos = fixed_raw;
                out[c].max_pos = fixed_raw;
            }
            continue;
        };
        let mut reach = CoatReach::empty();
        reach.exact.insert(fixed_raw);
        if fixed_raw > 0 {
            reach.min_pos = fixed_raw;
            reach.max_pos = fixed_raw;
        }
        // 1. All non-hand slots
        for (slot, ids) in s.slots.iter().enumerate() {
            if slot == s.hand || slot < 2 {
                continue;
            }
            let mut slot_vals: Vec<u32> = Vec::new();
            for &id in ids {
                let gear = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
                let v = s.item(slot, id, gear)?.0[axis.pos];
                if !slot_vals.contains(&v) {
                    slot_vals.push(v);
                }
            }
            reach.merge_raw_choices(&slot_vals, axis.cap);
        }
        // 2. Active set rewards
        for &side in s.active.keys() {
            if let Some(row) = t.set(side) {
                for off in (52..220).step_by(24) {
                    if crate::catalog::word(row, off + 8) != key {
                        continue;
                    }
                    let base = i64::from(crate::catalog::long(row, off + 16) as i32);
                    let slope = i64::from(crate::catalog::long(row, off + 20) as i32);
                    let col = crate::catalog::long(row, off + 12) as usize;
                    let rate = if col < 5 { max_col_rate[col] } else { 0 };
                    let lo_r = base.max(0) as u32;
                    let hi_r = (base + (slope.max(0) * rate) / 1000).max(0) as u32;
                    if slope == 0 {
                        reach.merge_raw_choices(&[0, lo_r], axis.cap);
                    } else if hi_r > 0 {
                        reach.min_pos = reach.min_pos.min(lo_r.max(1).min(axis.cap));
                        if hi_r.saturating_sub(lo_r) <= 32 {
                            let mut vals = vec![0u32];
                            vals.extend(lo_r..=hi_r);
                            reach.merge_raw_choices(&vals, axis.cap);
                        } else {
                            reach.max_pos = reach.max_pos.saturating_add(hi_r).min(axis.cap);
                            reach.overflow = true;
                            reach.exact.clear();
                        }
                    }
                }
            }
        }
        // 3. Conditional unlocks (secondary guardian spirit / Mystic Dyad)
        for extra in [&s.secondary, &s.mystic_dyad].into_iter().flatten() {
            let v = extra.0[axis.pos];
            if v > 0 {
                reach.merge_raw_choices(&[0, v], axis.cap);
            }
        }
        reach.exact.remove(&0);
        out[c] = reach;
    }
    Ok(out)
}

struct Power {
    common: Vec<Read>,
    armed: Vec<Read>,
}
impl Power {
    fn new(s: &Shape) -> Self {
        let keys = |keys: Vec<u16>| {
            keys.into_iter()
                .filter(|&k| s.index(k).is_some())
                .map(|k| Read::new(&s.fixed, &s.axes, k))
                .collect()
        };
        let mut specific = vec![if s.fixed.style == 0 { 0xf919 } else { 0x052d }];
        if s.fixed.weapon.token != 0x3c2e {
            specific.push(0x8c47);
        }
        if let Some(kin) = s.kin {
            specific.push(kin);
        }
        Self {
            common: keys(vec![0x8459, 0x6a7c]),
            armed: keys(specific),
        }
    }
    #[inline]
    fn delta(&self, v: &Value) -> [usize; 2] {
        let diff = |x: &Read| x.get(v) - x.get(&Value::default());
        let base = v.0[FLAT] + self.common.iter().map(diff).sum::<u32>();
        [
            (base + self.armed.iter().map(diff).sum::<u32>()) as usize,
            base as usize,
        ]
    }
    #[inline]
    fn delta_sealed(&self, v: &Value) -> [usize; 2] {
        let raw = self.delta(v);
        [
            raw[0].min(v.0[ATK_ARMED] as usize),
            raw[1].min(v.0[ATK_UNARMED] as usize),
        ]
    }
}

/// Build `Modifiers` for `fixed` (with `s.bonus.omit` stripped) on `(action, hit)` so both
/// `attack_ordered` and `Packet::build` share the exact `contact.rs` pool construction.
fn fixed_modifiers(
    s: &Shape,
    m: &Model<'_>,
    action: &Action,
    hit: &Contact,
    scenario: Scenario,
    target_full: bool,
) -> Result<Modifiers> {
    let mut fixed = s.fixed.clone();
    for &key in &s.bonus.omit {
        fixed.groups.omit(key);
    }
    let w = fixed.weapon;
    let mut condition = action.condition_for(
        fixed.style,
        scenario.stance,
        w.crucible,
        scenario.compat_ninja_stance,
    );
    condition.pierce = hit.pierce;
    let modifiers = Modifiers::prepare_with(
        m.r,
        m.actor,
        &fixed,
        s.vitals,
        condition,
        scenario,
        action.arts_eligible,
        action.arts_history_eligible,
        target_full && scenario.target_full_hp,
    )?;
    Ok(modifiers.contact(action, hit))
}

pub(super) struct PreAnalysis {
    pub attack_ordered: bool,
    pub max_pool_up: f64,
    /// Complete reachable loadout enclosure across all 13 slots, all active set rewards,
    /// and conditional unlocks (`None` if any emit/range check failed closed).
    pub whole_hull: Option<Hull>,
    pub lambda_lo: u32,
    pub lambda_hi: u32,
    /// For single-contact without variable coating:
    /// - `Some(None)`: elemental channel is unconditionally inactive (`elem_hp == 0`).
    /// - `Some(Some(idx))`: single fixed active element index `0..4`.
    /// - `None`: multi-hit series or variable coating.
    pub fixed_contact_elem: Option<Option<usize>>,
}

/// Fast conservative pre-analysis across all 13 slots, ALL reachable active set rewards
/// (including non-axis unlock providers `BOTH_SPIRITS` / `MYSTIC_DYAD` / `0x83A4` and the
/// true table-wide maximum set-level rate), secondary spirit, and Mystic Dyad.
///
/// Returns `PreAnalysis` BEFORE any diagram compilation or dominance pruning runs:
/// - `attack_ordered` is `true` ONLY when every contact's raw correction is verified
///   monotonically non-decreasing across the full reachable attack range for EVERY
///   reachable imbue value (failing closed to `false` if distinct imbues exceed 64).
/// - `max_pool_up` bounds the PRE-penalty `Factors::up` pool over all positive
///   object counts `0..=max_pos` and all 5 element modes (`None`, `0..4`).
/// - `whole_hull` encloses every reachable loadout's variable axes for sound `Grid` tightening.
/// - `(lambda_lo, lambda_hi)` are calibrated coupled `(ATK_ARMED, TOTAL_RATE)` slopes.
/// - Any emit/range error fails closed.
pub(super) fn attack_ordered(e: &Engine<'_>, s: &Shape) -> Result<PreAnalysis> {
    let fail_closed = PreAnalysis {
        attack_ordered: false,
        max_pool_up: f64::INFINITY,
        whole_hull: None,
        lambda_lo: LAMBDA_LO,
        lambda_hi: LAMBDA_HI,
        fixed_contact_elem: None,
    };
    let power = Power::new(s);
    let mut total_hull = s.identity();
    for (slot, ids) in s.slots.iter().enumerate() {
        let mut iter = ids.iter();
        let Some(&first_id) = iter.next() else {
            continue;
        };
        let first_gear = (first_id != EMPTY).then(|| &e.bag.entries[usize::from(first_id)].gear);
        let mut slot_hull = Hull::point(s.item(slot, first_id, first_gear)?);
        for &id in iter {
            let gear = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
            let v = s.item(slot, id, gear)?;
            s.include(&mut slot_hull, &Hull::point(v));
        }
        total_hull = s.product(&total_hull, &slot_hull);
    }
    let max_col_rate = max_set_level_rates(e);
    let t = e.model.tables;
    // Enclose ALL reachable active set rewards, INCLUDING non-axis unlock providers
    // (BOTH_SPIRITS, MYSTIC_DYAD, 0x83A4); fail closed on any emit error.
    let mut hi = total_hull.hi;
    for &side in s.active.keys() {
        if let Some(row) = t.set(side) {
            for off in (52..220).step_by(24) {
                let key = crate::catalog::word(row, off + 8);
                if key == 0 {
                    continue;
                }
                let base = i64::from(crate::catalog::long(row, off + 16) as i32);
                let slope = i64::from(crate::catalog::long(row, off + 20) as i32);
                let col = crate::catalog::long(row, off + 12) as usize;
                let rate = if col < 5 { max_col_rate[col] } else { 0 };
                let max_raw = (base + (slope.max(0) * rate) / 1000).max(0);
                let Ok(raw_u32) = u32::try_from(max_raw) else {
                    return Ok(fail_closed);
                };
                if s.emit(&mut hi, key, raw_u32).is_err() {
                    return Ok(fail_closed);
                }
            }
        }
    }
    let hull = s.conditional(&Hull {
        lo: total_hull.lo,
        hi,
    });
    let var_up = s.bonus.max_unsealed_up(&hull);
    let delta = power.delta(&hull.hi);
    if delta[0].max(delta[1]) > 100_000 {
        return Ok(fail_closed);
    }
    let coat_reach = if s.variable_coat {
        Some(reachable_coat_imbues(e, s, &max_col_rate)?)
    } else {
        None
    };
    let scenario = s.scenario;
    let max_pos = u8::from(e.trial.prior() > 0) * 2
        + u8::from(scenario.death_dancer > 0)
        + u8::from(scenario.rock_solid > 0)
        + u8::from(scenario.empowered_onmyo)
        + u8::from(scenario.summon_slot.is_some())
        + scenario.extra_positive.min(14);
    let mut max_fixed_up = 1.0f64;
    let mut ordered = true;
    let mut armed_raw_lo = 0.0f64;
    let mut armed_raw_hi = 0.0f64;
    let mut fixed_contact_elem: Option<Option<usize>> = None;
    let is_single_contact = matches!(e.trial, Trial::Contact { .. });
    let mut check_hit =
        |m: &Model<'_>, action: &Action, hit: &Contact, target_full: bool| -> Result<()> {
            let bound = fixed_modifiers(s, m, action, hit, scenario, target_full)?;
            if is_single_contact && !s.variable_coat {
                fixed_contact_elem = Some(if hit.motion.element == 0 {
                    None
                } else {
                    hit.element.map(|el| el.index()).or_else(|| {
                        (action.inherits && !hit.uses_unarmed && !hit.fixed_only)
                            .then_some(bound.coating)
                            .flatten()
                    })
                });
            }
            // Sample ALL positive counts 0..=max_pos and ALL 5 element modes (None, 0..4),
            // reading pre-penalty `Factors::up` (never post-product `up * down`).
            for pos in 0..=max_pos {
                for mode in [None, Some(0), Some(1), Some(2), Some(3)] {
                    let (ph, el) = bound.at_factors_for_element(m.r, pos, mode)?;
                    max_fixed_up = max_fixed_up.max(f64::from(ph.up)).max(f64::from(el.up));
                }
            }
            if !hit.uses_unarmed && hit.motion.physical > 0 {
                let p_lo =
                    m.correction
                        .physical(hit.motion.physical, s.fixed.attack, scenario.defense)?;
                let atk_hi = s
                    .fixed
                    .attack
                    .checked_add(delta[0] as u32)
                    .ok_or(Issue::Range)?;
                let p_hi = m
                    .correction
                    .physical(hit.motion.physical, atk_hi, scenario.defense)?;
                armed_raw_lo += f64::from(p_lo.max(0.0));
                armed_raw_hi += f64::from(p_hi.max(0.0));
            }
            if !ordered {
                return Ok(());
            }
            let src = usize::from(hit.uses_unarmed);
            let base_power = if hit.uses_unarmed {
                s.fixed.unarmed
            } else {
                s.fixed.attack
            };
            // 1. Check physical monotonicity over full reachable attack range.
            if hit.motion.physical > 0 {
                let mut top_p = 0.0f32;
                for i in 0..=delta[src] {
                    let atk = base_power.checked_add(i as u32).ok_or(Issue::Range)?;
                    let p = m
                        .correction
                        .physical(hit.motion.physical, atk, scenario.defense)?;
                    if top_p > p.max(0.0) {
                        ordered = false;
                        return Ok(());
                    }
                    top_p = top_p.max(p);
                }
            }
            // 2. Check elemental monotonicity over EVERY reachable positive imbue value!
            if hit.motion.element > 0 {
                let mut imbues = BTreeSet::new();
                if s.variable_coat && action.inherits && !hit.uses_unarmed {
                    let reach = coat_reach.as_ref().ok_or(Issue::Layout)?;
                    let hi_mask = s.fixed_coat_mask | hull.hi.0[COAT_MASK];
                    if hit.element.is_some() {
                        imbues.insert(100);
                        for (c, rc) in reach.iter().enumerate() {
                            if (hi_mask & (1u32 << c)) == 0 {
                                continue;
                            }
                            if rc.overflow {
                                ordered = false;
                                return Ok(());
                            }
                            imbues.extend(rc.exact.iter().copied());
                        }
                    } else if !hit.fixed_only {
                        for (c, rc) in reach.iter().enumerate() {
                            if (hi_mask & (1u32 << c)) == 0 {
                                continue;
                            }
                            if rc.overflow {
                                ordered = false;
                                return Ok(());
                            }
                            imbues.extend(rc.exact.iter().copied());
                        }
                    }
                } else if bound.imbue > 0 {
                    imbues.insert(bound.imbue);
                }
                if imbues.len() > 64 {
                    ordered = false;
                    return Ok(());
                }
                for im in imbues {
                    let mut top_e = 0.0f32;
                    for i in 0..=delta[src] {
                        let atk = base_power.checked_add(i as u32).ok_or(Issue::Range)?;
                        let e_raw = m
                            .correction
                            .direct_at(hit.motion, atk, im, scenario.defense)?
                            .element;
                        if top_e > e_raw.max(0.0) {
                            ordered = false;
                            return Ok(());
                        }
                        top_e = top_e.max(e_raw);
                    }
                }
            }
            Ok(())
        };
    match &e.trial {
        Trial::Contact {
            model, action, hit, ..
        } => check_hit(model, action, hit, true)?,
        Trial::Series(series) if !series.program.route.paid() => {
            for (idx, (action, hit)) in series.program.contacts().enumerate() {
                check_hit(
                    &series.model,
                    action,
                    hit,
                    idx == 0 || scenario.compat_keep_target_full,
                )?;
            }
        }
        Trial::Series(_) | Trial::Water(_) => return Err(Issue::Eligibility),
    }
    let (lambda_lo, lambda_hi) =
        if delta[0] > 0 && armed_raw_lo > 0.0 && armed_raw_hi > armed_raw_lo {
            let rel_slope = (armed_raw_hi / armed_raw_lo).ln() / (delta[0] as f64);
            let u_lo = (max_fixed_up.max(1.0) + 0.45) * 100_000.0;
            let u_hi = (max_fixed_up.max(1.0) + 1.35) * 100_000.0;
            let lo = (rel_slope * u_lo).round().clamp(15.0, 2000.0) as u32;
            let hi = (rel_slope * u_hi * 1.6)
                .round()
                .clamp((lo + 20) as f64, 4000.0) as u32;
            (lo, hi)
        } else {
            (LAMBDA_LO, LAMBDA_HI)
        };
    Ok(PreAnalysis {
        attack_ordered: ordered,
        max_pool_up: max_fixed_up + var_up,
        whole_hull: Some(hull),
        lambda_lo,
        lambda_hi,
        fixed_contact_elem,
    })
}

struct ModeRaws {
    /// Prefix-maximum elemental raw upper bound over `attack_delta in 0..=delta[source]`.
    /// Empty when `max_imbue_hi == 0` (present-zero coating only: raw = 0, allow_min = true).
    raws: Vec<f32>,
    /// Bitmask of `COAT[0..8]` coatings that can activate this mode (0 for intrinsic uncoated).
    coat_bits: u32,
}

enum ElemPlan {
    /// Element channel is unconditionally inactive (always settles to 0).
    None,
    /// Single fixed element mode with singleton imbue and fixed dual factor.
    Fixed {
        elem_idx: usize,
        dual: f32,
        raws: Vec<f32>,
        allow_min: bool,
    },
    /// Variable-coating element plan covering every reachable mode `0..4`, including
    /// present-zero coatings (F2), fixed+variable affinities (F3), `fixed_only` intrinsic
    /// inheritance, and exact-set / interval imbue bounds (F4).
    Variable {
        intrinsic: Option<usize>,
        dual_factor: f32,
        modes: [Option<ModeRaws>; 4],
    },
}

struct Packet {
    source: usize,
    phys_raws: Vec<f32>,
    phys_allow_min: bool,
    phys_up: f64,
    /// Precomputed `impact * last_p * receiver_vuln[0] * phys_down * WIDEN_F64`.
    phys_scale: f64,
    elem_up: [f64; 4],
    /// Precomputed `last_e * receiver_vuln[1] * elem_down[m] * WIDEN_F64` per element mode.
    elem_scale: [f64; 4],
    elem_plan: ElemPlan,
    ordered: bool,
}

impl Packet {
    #[allow(clippy::too_many_arguments)]
    fn build(
        s: &Shape,
        m: &Model<'_>,
        action: &Action,
        hit: &Contact,
        delta: [usize; 2],
        prior: u8,
        scenario: Scenario,
        target_full: bool,
        whole_hull: &Hull,
        coat_reach: Option<&[CoatReach; 8]>,
    ) -> Result<Self> {
        let bound = fixed_modifiers(s, m, action, hit, scenario, target_full)?;
        let max_pos = u8::from(prior > 0) * 2
            + u8::from(scenario.death_dancer > 0)
            + u8::from(scenario.rock_solid > 0)
            + u8::from(scenario.empowered_onmyo)
            + u8::from(scenario.summon_slot.is_some())
            + scenario.extra_positive.min(14);
        let mut phys_up = 0.0f32;
        let mut phys_down = 0.0f32;
        let mut elem_up = [0.0f32; 4];
        let mut elem_down = [0.0f32; 4];
        for pos in 0..=max_pos {
            let (ph, _) = bound.at_factors(m.r, pos)?;
            phys_up = phys_up.max(ph.up);
            phys_down = phys_down.max(ph.down);
            for i in 0..4 {
                let (_, el) = bound.at_factors_for_element(m.r, pos, Some(i))?;
                elem_up[i] = elem_up[i].max(el.up);
                elem_down[i] = elem_down[i].max(el.down);
            }
        }
        // Compute exact contact-invariant scalars matching `direct.rs::Model::contact_with`.
        let w = s.fixed.weapon;
        let channel = if hit.uses_unarmed { 2 } else { w.impact };
        let style = if s.fixed.style == 1 && !hit.ignore_style {
            m.r.param(0xa50e).map_err(|_| Issue::Layout)?
        } else {
            1.0
        };
        let impact = if hit.impact == 2 || (hit.impact == 1 && channel == 2) {
            0.8
        } else {
            1.0
        };
        let enhanced = action.art.enhanced(w.enhanced);
        let has_fixed_83a4 = s.fixed.groups.lookup(0x83a4).is_some();
        let param = |k| m.r.param(k).map_err(|_| Issue::Layout);
        let effective_rear =
            (scenario.rear_hit || (action.shield_rear && w.family == 15)) && !has_fixed_83a4;
        let shield_only = !scenario.rear_hit && action.shield_rear && w.family == 15;
        let rear = if effective_rear {
            let base_rear = param(if s.fixed.style == 1 && !hit.ignore_style {
                0x6737
            } else {
                0x6afe
            })?;
            if shield_only {
                (base_rear * param(0x7717)?).max(1.0)
            } else {
                base_rear
            }
        } else {
            1.0
        };
        let skill = if action.art.kind == super::contact::Art::Hell {
            let value =
                m.r.bonus_value(0x4058, w.familiarity - 1, u16::from(w.rarity))
                    .map_err(|_| Issue::Layout)?;
            [value, 1.0]
        } else if enhanced && action.art.hp {
            [param(0xb6ec)?; 2]
        } else {
            [1.0; 2]
        };
        let receiver_vuln = scenario.ailments.receiver_multipliers();
        let dual_factor = if action.inherits {
            param(if hit.second { 0x3a73 } else { 0x60d7 })?
        } else {
            1.0
        };
        if [
            rear,
            style,
            impact,
            dual_factor,
            skill[0],
            skill[1],
            phys_up,
            phys_down,
            receiver_vuln[0],
            receiver_vuln[1],
        ]
        .iter()
        .chain(elem_up.iter())
        .chain(elem_down.iter())
        .any(|x| !x.is_finite() || *x < 0.0)
            || rear < 1.0
        {
            return Err(Issue::Layout);
        }

        let source = usize::from(hit.uses_unarmed);
        if delta[source] > 100_000 {
            return Err(Issue::Range);
        }
        let base_power = if hit.uses_unarmed {
            s.fixed.unarmed
        } else {
            s.fixed.attack
        };

        // 1. Physical raw prefix-max table
        let mut phys_raws = Vec::with_capacity(delta[source] + 1);
        let mut top_phys = 0.0f32;
        let mut ordered = true;
        for i in 0..=delta[source] {
            let atk = base_power.checked_add(i as u32).ok_or(Issue::Range)?;
            let raw_p = if hit.motion.physical == 0 {
                0.0
            } else {
                m.correction
                    .physical(hit.motion.physical, atk, scenario.defense)?
            };
            ordered &= top_phys <= raw_p.max(0.0);
            top_phys = top_phys.max(raw_p);
            phys_raws.push(top_phys);
        }

        // 2. Exact elemental mode & exact-set / outward-interval raw table
        let intrinsic = hit.element.map(|e| e.index());
        let can_inherit = action.inherits && !hit.uses_unarmed;
        let read = |k| Read::new(&s.fixed, &s.axes, k);
        let hi_mask = s.fixed_coat_mask | whole_hull.hi.0[COAT_MASK];
        let lo_mask = s.fixed_coat_mask | whole_hull.lo.0[COAT_MASK];

        let elem_plan = if hit.motion.element == 0 {
            ElemPlan::None
        } else if !s.variable_coat {
            let active_elem = intrinsic.or_else(|| {
                (can_inherit && !hit.fixed_only)
                    .then_some(bound.coating)
                    .flatten()
            });
            match active_elem {
                None => ElemPlan::None,
                Some(elem_idx) => {
                    let dual = if action.inherits {
                        bound.side_factor(m.r, hit.second)?
                    } else {
                        1.0
                    };
                    let mut raws = Vec::with_capacity(delta[source] + 1);
                    let mut top_el = 0.0f32;
                    for i in 0..=delta[source] {
                        let atk = base_power.checked_add(i as u32).ok_or(Issue::Range)?;
                        let raw_e = m
                            .correction
                            .direct_at(hit.motion, atk, bound.imbue, scenario.defense)?
                            .element;
                        ordered &= top_el <= raw_e.max(0.0);
                        top_el = top_el.max(raw_e);
                        raws.push(top_el);
                    }
                    ElemPlan::Fixed {
                        elem_idx,
                        dual,
                        raws,
                        allow_min: true,
                    }
                }
            }
        } else if !can_inherit {
            match intrinsic {
                None => ElemPlan::None,
                Some(elem_idx) => {
                    let dual_hi = if !action.inherits || (hi_mask & 0xf0) == 0 {
                        1.0
                    } else if (lo_mask & 0xf0) != 0 {
                        dual_factor
                    } else {
                        1.0f32.max(dual_factor)
                    };
                    let mut raws = Vec::with_capacity(delta[source] + 1);
                    let mut top_el = 0.0f32;
                    for i in 0..=delta[source] {
                        let atk = base_power.checked_add(i as u32).ok_or(Issue::Range)?;
                        let raw_e = m
                            .correction
                            .direct_at(hit.motion, atk, 100, scenario.defense)?
                            .element;
                        ordered &= top_el <= raw_e.max(0.0);
                        top_el = top_el.max(raw_e);
                        raws.push(top_el);
                    }
                    ElemPlan::Fixed {
                        elem_idx,
                        dual: dual_hi,
                        raws,
                        allow_min: true,
                    }
                }
            }
        } else if intrinsic.is_none() && (hit.fixed_only || hi_mask == 0) {
            ElemPlan::None
        } else {
            let reach = coat_reach.ok_or(Issue::Layout)?;
            let mut modes: [Option<ModeRaws>; 4] = [None, None, None, None];
            let uncoated_reachable = lo_mask == 0;
            let mut mode_exact: [BTreeSet<u32>; 4] = Default::default();
            let mut mode_overflow = [false; 4];
            let mut mode_min_pos = [u32::MAX; 4];
            let mut mode_max = [0u32; 4];
            let mut mode_present = [false; 4];
            let mut mode_bits = [0u32; 4];

            if let Some(intr) = intrinsic {
                mode_present[intr] = true;
                if uncoated_reachable {
                    mode_min_pos[intr] = mode_min_pos[intr].min(100);
                    mode_max[intr] = mode_max[intr].max(100);
                    mode_exact[intr].insert(100);
                }
            }

            let mut add_coat = |m_idx: usize, c: usize, k: u16| {
                mode_present[m_idx] = true;
                mode_bits[m_idx] |= 1u32 << c;
                let r = read(k);
                let hi_v = r.get(&whole_hull.hi);
                if hi_v == 0 {
                    return;
                }
                let rc = &reach[c];
                mode_max[m_idx] = mode_max[m_idx].max(hi_v);
                if rc.min_pos != u32::MAX {
                    mode_min_pos[m_idx] = mode_min_pos[m_idx].min(rc.min_pos);
                } else {
                    mode_min_pos[m_idx] = 1;
                }
                if rc.overflow || mode_overflow[m_idx] {
                    mode_overflow[m_idx] = true;
                    mode_exact[m_idx].clear();
                } else {
                    for &im in &rc.exact {
                        if im <= hi_v {
                            mode_exact[m_idx].insert(im);
                        }
                    }
                    if mode_exact[m_idx].len() > 64 {
                        mode_overflow[m_idx] = true;
                        mode_exact[m_idx].clear();
                    }
                }
            };

            if let Some(intr) = intrinsic {
                for (c, &k) in COAT.iter().enumerate() {
                    if (hi_mask & (1u32 << c)) != 0 {
                        add_coat(intr, c, k);
                    }
                }
            } else {
                for (c, &k) in COAT.iter().enumerate() {
                    if (hi_mask & (1u32 << c)) != 0 {
                        add_coat(coat_element(c, hit.second), c, k);
                    }
                }
            }

            for m_idx in 0..4 {
                if !mode_present[m_idx] {
                    continue;
                }
                let raws = if mode_max[m_idx] == 0 {
                    Vec::new()
                } else if !mode_overflow[m_idx] && !mode_exact[m_idx].is_empty() {
                    // Exact zero-bloat maximum over every reachable imbue value in this mode,
                    // AND verify attack monotonicity across every single reachable imbue!
                    let ims: Vec<u32> = mode_exact[m_idx].iter().copied().collect();
                    for &im in &ims {
                        if !ordered {
                            break;
                        }
                        let mut prev = 0.0f32;
                        for i in 0..=delta[source] {
                            let atk = base_power.checked_add(i as u32).ok_or(Issue::Range)?;
                            let raw_e = m
                                .correction
                                .direct_at(hit.motion, atk, im, scenario.defense)?
                                .element;
                            if prev > raw_e.max(0.0) {
                                ordered = false;
                                break;
                            }
                            prev = prev.max(raw_e);
                        }
                    }
                    let mut v = Vec::with_capacity(delta[source] + 1);
                    let mut top_el = 0.0f32;
                    for i in 0..=delta[source] {
                        let atk = base_power.checked_add(i as u32).ok_or(Issue::Range)?;
                        let mut atk_max = 0.0f32;
                        for &im in &ims {
                            let raw_e = m
                                .correction
                                .direct_at(hit.motion, atk, im, scenario.defense)?
                                .element;
                            atk_max = atk_max.max(raw_e);
                        }
                        top_el = top_el.max(atk_max);
                        v.push(top_el);
                    }
                    v
                } else {
                    // Overflow (> 64 distinct imbues): fail closed on attack monotonicity
                    // and use directed-interval correction upper bound over [min_pos, max_pos].
                    ordered = false;
                    let pos_lo = mode_min_pos[m_idx].min(mode_max[m_idx]).max(1);
                    let mut v = Vec::with_capacity(delta[source] + 1);
                    let mut top_el = 0.0f32;
                    for i in 0..=delta[source] {
                        let atk = base_power.checked_add(i as u32).ok_or(Issue::Range)?;
                        let raw_e = m.correction.element_upper_at(
                            hit.motion.element,
                            atk,
                            pos_lo,
                            mode_max[m_idx],
                            scenario.defense,
                        )?;
                        top_el = top_el.max(raw_e);
                        v.push(top_el);
                    }
                    v
                };
                modes[m_idx] = Some(ModeRaws {
                    raws,
                    coat_bits: mode_bits[m_idx],
                });
            }

            ElemPlan::Variable {
                intrinsic,
                dual_factor,
                modes,
            }
        };

        let last_p = (((f64::from(rear) - 1.0) + f64::from(skill[0])) * f64::from(style)).max(0.0);
        let last_e = (((f64::from(rear) - 1.0) + f64::from(skill[1])) * f64::from(style)).max(0.0);
        let phys_scale = f64::from(impact)
            * last_p
            * f64::from(receiver_vuln[0])
            * f64::from(phys_down)
            * WIDEN_F64;
        let elem_scale = std::array::from_fn(|i| {
            last_e * f64::from(receiver_vuln[1]) * f64::from(elem_down[i]) * WIDEN_F64
        });

        Ok(Self {
            source,
            phys_raws,
            phys_allow_min: hit.motion.physical > 0,
            phys_up: f64::from(phys_up),
            phys_scale,
            elem_up: elem_up.map(f64::from),
            elem_scale,
            elem_plan,
            ordered,
        })
    }

    #[inline]
    fn channel_upper(val: f64, allow_min: bool) -> u32 {
        if !val.is_finite() {
            return if val.is_sign_negative() {
                u32::from(allow_min)
            } else {
                999_999
            };
        }
        if val >= 1.0 {
            val.min(999_999.0) as u32
        } else {
            u32::from(allow_min)
        }
    }

    #[inline]
    fn score(&self, s: &Shape, h: &Hull, delta: [usize; 2], bonus: [f32; 2], status: f32) -> u32 {
        let d_idx = delta[self.source];
        let st = f64::from(status);
        let up_p = self.phys_up + f64::from(bonus[0]);
        let ph_val = f64::from(self.phys_raws[d_idx])
            * st
            * (up_p + (1.0 + up_p) * UP_WIDEN_F64)
            * self.phys_scale;
        let phys_hp = Self::channel_upper(ph_val, self.phys_allow_min);

        let elem_hp = match &self.elem_plan {
            ElemPlan::None => 0,
            ElemPlan::Fixed {
                elem_idx,
                dual,
                raws,
                allow_min,
            } => {
                let up_e = self.elem_up[*elem_idx] + f64::from(bonus[1]);
                let el_val = f64::from(raws[d_idx])
                    * st
                    * (up_e + (1.0 + up_e) * UP_WIDEN_F64)
                    * f64::from(*dual)
                    * self.elem_scale[*elem_idx];
                Self::channel_upper(el_val, *allow_min)
            }
            ElemPlan::Variable {
                intrinsic,
                dual_factor,
                modes,
            } => {
                let hi_mask = s.fixed_coat_mask | h.hi.0[COAT_MASK];
                let lo_mask = s.fixed_coat_mask | h.lo.0[COAT_MASK];
                let dual_hi = if (hi_mask & 0xf0) == 0 {
                    1.0
                } else if (lo_mask & 0xf0) != 0 {
                    f64::from(*dual_factor)
                } else {
                    f64::from(1.0f32.max(*dual_factor))
                };
                let mut best_el = 0u32;
                for (m_idx, mode_opt) in modes.iter().enumerate() {
                    let Some(mode) = mode_opt else { continue };
                    let active_on_h = *intrinsic == Some(m_idx) || (hi_mask & mode.coat_bits) != 0;
                    if !active_on_h {
                        continue;
                    }
                    let hp = if mode.raws.is_empty() {
                        1
                    } else {
                        let up_e = self.elem_up[m_idx] + f64::from(bonus[1]);
                        let el_val = f64::from(mode.raws[d_idx])
                            * st
                            * (up_e + (1.0 + up_e) * UP_WIDEN_F64)
                            * dual_hi
                            * self.elem_scale[m_idx];
                        Self::channel_upper(el_val, true)
                    };
                    if hp > best_el {
                        best_el = hp;
                    }
                }
                best_el
            }
        };

        phys_hp + elem_hp
    }
}

struct EmpoweredOnmyoBound {
    rank: Read,
    bonus_9bec: Read,
    base_onmyo: u32,
    cols: usize,
    data: Vec<f32>,
}
impl EmpoweredOnmyoBound {
    fn build(r: &crate::Resources, rank: Read, bonus_9bec: Read, base_onmyo: u32) -> Result<Self> {
        let rows = r.bonus_rows(0xdcf1);
        let last = rows.last().ok_or(Issue::Growth)?;
        let end = (long(last, 4) as i32).max(0) as u32 + 1;
        if end > 10_000 || rows.iter().any(|row| !(1..=18).contains(&word(row, 82))) {
            return Err(Issue::Growth);
        }
        let cols = end as usize + 1;
        let mut data = vec![1.0f32; cols * 19];
        for v in 0..19 {
            for x in 0..cols {
                let i = cols * v + x;
                let mult = (grade(r, 0xdcf1, x as u32, v as u32)? * 0.01f32 + 1.0f32).max(1.0);
                let p = if v > 0 { data[i - cols] } else { 1.0 };
                let q = if x > 0 { data[i - 1] } else { 1.0 };
                data[i] = mult.max(p).max(q);
            }
        }
        Ok(Self {
            rank,
            bonus_9bec,
            base_onmyo,
            cols,
            data,
        })
    }
    #[inline]
    fn upper_mult(&self, h: &Hull) -> f32 {
        let Some(rk) = self.rank.raw(&h.hi) else {
            return 1.0;
        };
        let x = self.base_onmyo.saturating_add(self.bonus_9bec.get(&h.hi)) as usize;
        self.data[rk.min(18) as usize * self.cols + x.min(self.cols - 1)]
    }
}

struct EmpoweredSummonBound {
    rank: Read,
    upper: [f32; 20],
}
impl EmpoweredSummonBound {
    fn build(r: &crate::Resources, rank: Read, core_attack: u32) -> Result<Self> {
        let mut upper = [1.0f32; 20];
        for v in 0..19 {
            let mult = (grade(r, 0x1285, core_attack, v as u32)? * 0.01f32 + 1.0f32).max(1.0);
            upper[v + 1] = upper[v].max(mult);
        }
        Ok(Self { rank, upper })
    }
    #[inline]
    fn upper_mult(&self, hi: &Value) -> f32 {
        let idx = self.rank.raw(hi).map_or(0, |r| (r.min(18) + 1) as usize);
        self.upper[idx]
    }
}

pub(super) struct Packets {
    hits: Vec<Packet>,
    power: Power,
    damage: Read,
    core: Read,
    prior: u8,
    death_dancer: Option<(Read, f32)>,
    rock_solid: Option<(Read, f32)>,
    empowered_onmyo: Option<EmpoweredOnmyoBound>,
    empowered_summoning: Option<EmpoweredSummonBound>,
}
impl Packets {
    pub fn build(e: &Engine<'_>, s: &Shape, h: &Hull) -> Result<Self> {
        let power = Power::new(s);
        let whole = s.conditional(h);
        let h = &whole;
        let delta = power.delta(&h.hi);
        let prior = e.trial.prior();
        let scenario = s.scenario;
        let read = |k| Read::new(&s.fixed, &s.axes, k);
        let coat_reach = if s.variable_coat {
            let max_col_rate = max_set_level_rates(e);
            Some(reachable_coat_imbues(e, s, &max_col_rate)?)
        } else {
            None
        };
        let mut hits = Vec::new();
        match &e.trial {
            Trial::Contact {
                model, action, hit, ..
            } => hits.push(Packet::build(
                s,
                model,
                action,
                hit,
                delta,
                prior,
                scenario,
                true,
                h,
                coat_reach.as_ref(),
            )?),
            Trial::Series(series) if !series.program.route.paid() => {
                for (idx, (action, hit)) in series.program.contacts().enumerate() {
                    hits.push(Packet::build(
                        s,
                        &series.model,
                        action,
                        hit,
                        delta,
                        0,
                        scenario,
                        idx == 0 || scenario.compat_keep_target_full,
                        h,
                        coat_reach.as_ref(),
                    )?);
                }
            }
            Trial::Series(_) | Trial::Water(_) => return Err(Issue::Eligibility),
        }
        if hits.is_empty() || hits.len() > 6 {
            return Err(Issue::Layout);
        }
        if read(0xb556).get(&h.hi) > 1000 {
            return Err(Issue::Unsupported);
        }
        let death_dancer = if scenario.death_dancer > 0 {
            let mult = linear_curve(e.model.r, 0x1822, f32::from(scenario.death_dancer.min(9)))?;
            Some((read(0x5e16), mult.max(1.0)))
        } else {
            None
        };
        let rock_solid = if scenario.rock_solid > 0 {
            let mult = linear_curve(e.model.r, 0x5b15, f32::from(scenario.rock_solid.min(9)))?;
            Some((read(0xdd84), mult.max(1.0)))
        } else {
            None
        };
        let empowered_onmyo = if scenario.empowered_onmyo && read(0x8505).possible() {
            let row = e
                .model
                .r
                .challenge_control
                .row(e.model.actor.attributes[6].clamp(1, 999) as usize)
                .map_err(|_| Issue::Growth)?;
            let base_onmyo = u32::from(word(row, 24));
            Some(EmpoweredOnmyoBound::build(
                e.model.r,
                read(0x8505),
                read(0x9bec),
                base_onmyo,
            )?)
        } else {
            None
        };
        let empowered_summoning =
            if let Some(slot) = scenario.summon_slot.filter(|_| read(0xa180).possible()) {
                Some(EmpoweredSummonBound::build(
                    e.model.r,
                    read(0xa180),
                    slot.checked_sub(1)
                        .and_then(|i| s.fixed.summon_sources.get(usize::from(i)))
                        .copied()
                        .flatten()
                        .ok_or(Issue::Eligibility)?,
                )?)
            } else {
                None
            };
        Ok(Self {
            hits,
            power,
            damage: read(0x8235),
            core: read(0xe2cd),
            prior,
            death_dancer,
            rock_solid,
            empowered_onmyo,
            empowered_summoning,
        })
    }
    pub fn ordered(&self) -> bool {
        self.hits.iter().all(|x| x.ordered)
    }
    #[inline]
    pub fn upper(&self, s: &Shape, h: &Hull) -> u32 {
        let augmented;
        let h = if s.secondary.is_some() || s.mystic_dyad.is_some() {
            augmented = s.conditional(h);
            &augmented
        } else {
            h
        };
        let mut status = if self.prior > 0 && self.damage.raw(&h.hi).is_some() {
            History::multiplier(self.prior, self.core.get(&h.hi) as f32 * 0.001)
        } else {
            1.0
        };
        let mut dd_rs = 1.0f32;
        if let Some((key, mult)) = self.death_dancer {
            if key.raw(&h.hi).is_some() {
                dd_rs *= mult;
            }
        }
        if let Some((key, mult)) = self.rock_solid {
            if key.raw(&h.hi).is_some() {
                dd_rs *= mult;
            }
        }
        if let Some(ref eo) = self.empowered_onmyo {
            dd_rs *= eo.upper_mult(h);
        }
        if let Some(ref es) = self.empowered_summoning {
            dd_rs *= es.upper_mult(&h.hi);
        }
        status += dd_rs - 1.0;
        let delta = self.power.delta_sealed(&h.hi);
        let (units, elem, c_hi, c_lo) = s.bonus.upper_units(h);
        if units == u32::MAX || units.saturating_add(elem) == u32::MAX {
            return self.hits.len() as u32 * 1_999_998;
        }
        // Exact coupled (ATK, TOTAL_RATE) upper bound: if lambda*A_max + units exceeds
        // the additive scalarization hull c_hi/c_lo, partition [0, A_max] into 24 exact
        // intervals so mutually exclusive high-ATK and high-%-damage builds cannot combine.
        let (lambda_lo, lambda_hi) = s.bonus.lambdas();
        let a_max = delta[0] as u32;
        let use_hi =
            c_hi < u32::MAX && a_max.saturating_mul(lambda_hi).saturating_add(units) > c_hi;
        let use_lo =
            c_lo < u32::MAX && a_max.saturating_mul(lambda_lo).saturating_add(units) > c_lo;
        if a_max == 0 || (!use_hi && !use_lo) {
            let bonus = Bonus::units_to_bonus(units, elem);
            return self
                .hits
                .iter()
                .map(|p| p.score(s, h, delta, bonus, status))
                .sum();
        }
        const SEGMENTS: u32 = 24;
        let mut best_sum = 0u32;
        for k in 0..SEGMENTS {
            let a_lo = (u64::from(a_max) * u64::from(k) / u64::from(SEGMENTS)) as u32;
            let a_hi = (u64::from(a_max) * u64::from(k + 1) / u64::from(SEGMENTS)) as u32;
            let mut r_hi = units;
            if use_hi {
                r_hi = r_hi.min(c_hi.saturating_sub(a_lo.saturating_mul(lambda_hi)));
            }
            if use_lo {
                r_hi = r_hi.min(c_lo.saturating_sub(a_lo.saturating_mul(lambda_lo)));
            }
            let d_seg = [a_hi as usize, delta[1].min(a_hi as usize)];
            let bonus = Bonus::units_to_bonus(r_hi, elem);
            let seg_sum: u32 = self
                .hits
                .iter()
                .map(|p| p.score(s, h, d_seg, bonus, status))
                .sum();
            if seg_sum > best_sum {
                best_sum = seg_sum;
            }
        }
        best_sum
    }
}
