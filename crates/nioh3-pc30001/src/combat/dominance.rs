//! Pareto dominance rules at a common diagram node (identical remaining
//! factors, held weapon, and set-reduction hypothesis).
//!
//! # Mathematical Justification of Merged & Suffix-Projected Dominance Axes
//!
//! 1. **Exact integer attack sum (`atk_sum`)**:
//!    On a single armed contact (`Trial::Contact { hit, .. }` with `!hit.uses_unarmed`)
//!    when attack-power monotonicity is verified over the full reachable delta (`attack == true`),
//!    `equipment.rs::Family::project` computes exact `u32` attack power as:
//!    `attack = intrinsic + flat[0] + g[0x8459] + g[0x6A7C] + g[style_key] + g[0x8C47] + g[kin]`
//!    where `style_key = 0xF919` (Samurai) or `0x052D` (Ninja). None of these keys is read
//!    elsewhere in combat evaluation. When a key is uncapped (`cap == u32::MAX`), non-count,
//!    and non-flag, replacing any subset of them by their exact `u64` sum is an exact
//!    homomorphism of `attack(prefix + suffix)` with zero rounding error.
//!
//! 2. **Sound IEEE-754 binary32 linear pool sum (`lin_sum`) & suffix-closed curve folding**:
//!    On a single contact (`Trial::Contact { action, hit, .. }`), every key admitted by
//!    `active_single_contact_linear` is verified directly against the exact branch predicate
//!    in `contact.rs::Modifiers::prepare_with` (including `s.fixed.style == 0 && action.arts_eligible`
//!    for `0x62C5` per native `0x32F458(0x104)` / `0x18BC18`, `!has_83a4` across both fixed and
//!    variable groups for `0x2E35`, exact stance/art/action/HP/ailment/weapon-token gates, and
//!    `cap == u32::MAX`, non-count, non-flag).
//!    Every admitted key enters `Factors::up` on both physical and elemental channels with
//!    exact non-negative weight `+raw * 0.001` and no side effects.
//!
//!    Similarly, every `FoldCurve` enters `pool.both` (or `start.physical` for `0xDF3F` solely
//!    when the elemental channel is unconditionally inactive) with a verified non-negative,
//!    monotonically non-decreasing `f32` contribution `g_c(v)`. Whenever NO remaining suffix
//!    factor/edge, Yang core, or conditional unlock can modify `c`'s rank or `x`-inputs
//!    (`(rem_mask & c.rem_mask) == 0`), `g_c(v + t) == g_c(v)` is invariant across ALL valid
//!    completions `t`. Defining the deterministic micro-unit scalar (`1 raw unit = 1_000`
//!    micro-units = `10^-3`):
//!    `M(v) = 1_000 * sum_{i in lin_sum} v[i] + sum_{c in closed_folds} floor(f64(g_c(v)) * 1e6)`,
//!    the truncation error across `<= 32` closed curves is `< 32e-6`, and the worst-case
//!    opposite-sign binary32 rounding across `<= 96` additions in `Modifiers::at_factors` on
//!    both `a + t` and `b + t` is `< 256 * (0.5 * f32::EPSILON) * (1 + U_max)`.
//!    Setting `margin_micro = max(500, ceil(64 + (1 + U_max) * 512e6 * f32::EPSILON))`
//!    (> 4x analytical worst-case error) guarantees:
//!    `M(a) >= M(b) + margin_micro  ==>  fl(pool.up(a + t)) >= fl(pool.up(b + t))`
//!    for EVERY completion `t` on both physical and elemental channels.
//!    When `M(a) < M(b) + margin_micro`, dominance falls back to exact componentwise
//!    `a[i] >= b[i]` on `lin_sum` and `(rank, x)` product order on every closed curve.
//!    Because `(M(a) >= M(b) + m) || (M(a) >= M(b) && comp_ge(a, b))` is reflexive,
//!    antisymmetric, and transitive for every fixed `m >= 1`, the resulting Pareto order
//!    is a valid strict partial order that can never prune a globally optimal loadout.
//!
//! 3. **Exact fixed-element channel sum (`elem_sum`) & dead elemental axes**:
//!    On a single contact with `!s.variable_coat`, if `hit.motion.element == 0` or no element
//!    is active (`fixed_contact_elem == Some(None)`), `direct.rs` settles elemental HP to 0
//!    unconditionally, so `{0x7000, 0xB628, 0xB556, ELEMENT[*]}` are dead. If a single element
//!    `ei in 0..4` is active (`Some(Some(ei))`), `ELEMENT[j != ei]` are dead and uncapped
//!    `{0x7000, 0xB628, ELEMENT[ei].0, ELEMENT[ei].1}` enter `pool.element.up` additively
//!    as `+raw * 0.001 >= 0`, admitting the same binary32-guarded scalar merge.
//!
//! 4. **Exact dead child-field projection (`ChildDep`)**:
//!    For each child field read exclusively inside an active-parent branch in `contact.rs`
//!    (`0x9BEC <- 0xD764`, `0x3AF1 <- 0xB6A5`, `0x3B0E <- 0xA61B`, `0x0F5D <- 0xD903`,
//!    `0x90D7 <- 0x5609`, `0xA15D <- 0x037D`, `0x0526 <- {0xD903, 0x5609, 0x037D}`,
//!    `0xE2CD <- 0x8235`), whenever NO parent is in `fixed` and NO remaining suffix edge,
//!    Yang core, or conditional unlock can supply a parent (`(rem_mask & parent_rem_mask) == 0`),
//!    defining `eff_child(v) = if any_parent_present(v) { v[child] } else { 0 }` is a bit-for-bit
//!    semantic identity on `score(v + t)` for every completion `t`.
use super::{
    action::{Action, Contact},
    contact::{Art, Condition, PlayerHp, Stance, BY_ATTRIBUTE},
    curves::Read,
    hit::linear_curve,
    partition::{Axis, Shape, Value, CHANGE, COAT, FLAT, LOCK_FAIL, LOST, RED, TOUGHNESS, WEIGHT},
    rank::Trial,
    vitals::grade,
    Issue, Result,
};
use crate::{
    catalog::{long, word},
    Resources,
};
use std::collections::BTreeMap;

const ELEM_KEYS: [(u16, u16); 4] = [
    (0xbf4a, 0x5c3d),
    (0x4dcb, 0x5350),
    (0xfe30, 0x5b9d),
    (0xa69e, 0x0899),
];
const MICRO_PER_RAW: u64 = 1_000;
const NODE_MEMO_CAP: usize = 1024;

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

/// Exact single-contact activation predicate mirroring `contact.rs::Modifiers::prepare_with`.
/// Returns `true` ONLY when `key` provably enters `pool.both` additively as `+value(key)`
/// (`raw * 0.001 >= 0`) with no side effects for this exact `(action, hit, shape)`.
fn active_single_contact_linear(
    key: u16,
    s: &Shape,
    action: &Action,
    hit: &Contact,
    has_83a4: bool,
    arts_base_nonneg: bool,
) -> bool {
    let w = s.fixed.weapon;
    let scenario = s.scenario;
    let c = Condition {
        pierce: hit.pierce,
        ..action.condition_for(
            s.fixed.style,
            scenario.stance,
            w.crucible,
            scenario.compat_ninja_stance,
        )
    };
    let ordinary = !c.hell_weapon && c.art != Art::Hell && w.token != 0x3c2e;
    match key {
        0xb762 => ordinary,
        0x53ca => c.pierce,
        0x2e35 => (scenario.rear_hit || (c.rear && w.family == 15)) && !has_83a4,
        0x72ea => matches!(w.token, 0x1909 | 0x5fff),
        0x16c8 => c.stance == Stance::High,
        0xd989 => c.stance == Stance::Mid,
        0xaa25 => c.stance == Stance::Low,
        0xeb7a | 0x3000 => true,
        0xb489 => w.token == 0x3c2e,
        0x1a25 => c.hell_weapon,
        0xb08a => c.art == Art::None && (c.attack_kind & 2 != 0),
        0x873f => c.art == Art::None && (c.attack_kind & 2 == 0) && (c.attack_kind & 1 != 0),
        0xaf2c => c.art != Art::None,
        0x9dfc => c.art != Art::None && c.stance == Stance::High,
        0x09f1 => c.art != Art::None && c.stance == Stance::Mid,
        0x46f3 => c.art != Art::None && c.stance == Stance::Low,
        0x0347 => c.art != Art::None && matches!(c.action, 0xc9ca | 0xd28c | 0x4a8e),
        0x0a05 => c.art == Art::Normal && c.martial,
        0x5049 => c.art == Art::Modified,
        0x2f6e => c.art != Art::None && ordinary && c.martial,
        0x87d8 => scenario.player_hp == PlayerHp::Full,
        0x3864 => scenario.player_hp == PlayerHp::Critical,
        0x8039 => scenario.target_full_hp,
        0x35e2 => scenario.ailments.scorched,
        0xae4b => scenario.ailments.saturated,
        0x3d3d => scenario.ailments.electrified,
        0x8b9e => scenario.ailments.blustered,
        0x89ed => scenario.ailments.any(),
        0x3268 => scenario.faint_infernal_glow,
        0x62c5 => {
            scenario.arts_proficiency
                && s.fixed.style == 0
                && action.arts_eligible
                && arts_base_nonneg
        }
        0x3c09 => c.airborne,
        0xc342 => c.assassination,
        0x43b5 => matches!(
            c.action,
            0xba71 | 0xf844 | 0x7370 | 0x3435 | 0xaa7c | 0x72b4 | 0xbb9f | 0xc449
        ),
        _ => false,
    }
}

#[derive(Clone, Copy)]
enum VarX {
    Weight(u32),
    Field(u32, Read),
    Ranged(Read, Read),
}
impl VarX {
    /// Exact `x` input mirroring `contact.rs::Modifiers::prepare_with`.
    /// Returns `None` for `Ranged` when `1.0 + (a + b) <= 1.0` (exact bonus = 0.0).
    #[inline]
    fn eval(self, v: &Value) -> Option<u32> {
        match self {
            VarX::Weight(base) => Some(base.saturating_add(v.0[WEIGHT])),
            VarX::Field(base, bonus) => Some(base.saturating_add(bonus.get(v))),
            VarX::Ranged(a, b) => {
                let scalar = 1.0f32 + (a.get(v) as f32 * 0.001 + b.get(v) as f32 * 0.001);
                if scalar > 1.0 {
                    Some(((scalar - 1.0) * 1000.0) as u32)
                } else {
                    None
                }
            }
        }
    }
}

#[derive(Clone)]
enum FoldKind {
    /// Fixed-x graded curve: `table_micro[0] = 0` (absent), `table_micro[r + 1]` for `rank r in 0..=18`.
    FixedGrade { axis: Axis, table_micro: [u32; 20] },
    /// Fixed boolean flag bonus in micro-units when `axis.get(v).is_some()`.
    FixedFlag { axis: Axis, bonus_micro: u32 },
    /// Variable-x graded curve, folded only when BOTH `axis` and its `x`-inputs are closed in `rem_mask`.
    VarGrade {
        axis: Axis,
        table: u16,
        scale: f32,
        x_src: VarX,
    },
}

#[derive(Clone)]
struct FoldCurve {
    kind: FoldKind,
    /// Coordinate bits `(pos, count)` of the curve itself (replaced when folded).
    axis_mask: u128,
    /// Coordinate bits (`axis_mask` plus any `x`-dependency bits) that must ALL be 0 in `rem_mask`.
    rem_mask: u128,
    /// Optional extra axis (e.g. `WEIGHT` for `0x267e` when weight has no other consumer)
    /// that is completely consumed once this curve folds.
    consumed_extra_mask: u128,
}
impl FoldCurve {
    #[inline]
    fn eval_micro(&self, r: &Resources, v: &Value) -> Result<u64> {
        match &self.kind {
            FoldKind::FixedGrade { axis, table_micro } => {
                let idx = axis.get(v).map_or(0, |rank| (rank.min(18) + 1) as usize);
                Ok(u64::from(table_micro[idx]))
            }
            FoldKind::FixedFlag { axis, bonus_micro } => Ok(if axis.get(v).is_some() {
                u64::from(*bonus_micro)
            } else {
                0
            }),
            FoldKind::VarGrade {
                axis,
                table,
                scale,
                x_src,
            } => {
                let Some(rank) = axis.get(v) else {
                    return Ok(0);
                };
                let Some(x) = x_src.eval(v) else {
                    return Ok(0);
                };
                let y = grade(r, *table, x, rank.min(18))? * *scale;
                if !y.is_finite() || y < 0.0 {
                    return Err(Issue::Range);
                }
                Ok((f64::from(y) * 1_000_000.0).floor().max(0.0) as u64)
            }
        }
    }
    /// Exact product-order fallback key `(rank_plus_1, x)` ensuring transitivity & antisymmetry
    /// when `M(a) - M(b) < margin_micro`.
    #[inline]
    fn component_ge(&self, a: &Value, b: &Value) -> bool {
        match &self.kind {
            FoldKind::FixedGrade { axis, .. } => {
                let ra = axis.get(a).map_or(0, |r| r.min(18) + 1);
                let rb = axis.get(b).map_or(0, |r| r.min(18) + 1);
                ra >= rb
            }
            FoldKind::FixedFlag { axis, .. } => {
                u8::from(axis.get(a).is_some()) >= u8::from(axis.get(b).is_some())
            }
            FoldKind::VarGrade { axis, x_src, .. } => {
                let ka = match axis.get(a) {
                    None => (0u32, 0u32),
                    Some(r) => match x_src.eval(a) {
                        None => (0, 0),
                        Some(x) => (r.min(18) + 1, x),
                    },
                };
                let kb = match axis.get(b) {
                    None => (0u32, 0u32),
                    Some(r) => match x_src.eval(b) {
                        None => (0, 0),
                        Some(x) => (r.min(18) + 1, x),
                    },
                };
                ka.0 >= kb.0 && ka.1 >= kb.1
            }
        }
    }
}

#[derive(Clone, Copy)]
struct ChildDep {
    child_pos: usize,
    parent_pres: [usize; 3],
    parent_len: u8,
    parent_rem_mask: u128,
    parent_in_fixed: bool,
    /// Indices into `Rules::folds` for every variable parent axis of this child.
    /// `all_parents_foldable` is true iff every variable parent is in `Rules::folds` and none is fixed.
    parent_fold_mask: u64,
    all_parents_foldable: bool,
}
impl ChildDep {
    #[inline]
    fn parent_present(&self, v: &Value) -> bool {
        if self.parent_in_fixed {
            return true;
        }
        for i in 0..usize::from(self.parent_len) {
            if v.0[self.parent_pres[i]] > 0 {
                return true;
            }
        }
        false
    }
}

#[derive(Clone, Copy)]
pub(super) struct MemoKey {
    change: u8,
    lost: u8,
    atk_sum: u32,
    elem_sum: u32,
    eff_lin_micro: u64,
    same_hash: u64,
    pub raw: Value,
}

#[derive(Clone)]
pub(super) struct CompiledRules {
    same: Vec<usize>,
    live_up: Vec<usize>,
    cond_up: Vec<(usize, ChildDep)>,
    down: Vec<usize>,
    atk_sum: Vec<usize>,
    lin_sum: Vec<usize>,
    elem_sum: Vec<usize>,
    closed_folds: Vec<usize>,
    margin_micro: u64,
    elem_margin_raw: u64,
}
impl CompiledRules {
    #[inline]
    pub fn make_key(&self, r: &Resources, rules: &Rules, raw: Value) -> Result<MemoKey> {
        let atk_sum: u32 = self.atk_sum.iter().map(|&i| raw.0[i]).sum();
        let elem_sum: u32 = self.elem_sum.iter().map(|&i| raw.0[i]).sum();
        let mut eff_lin_micro: u64 = self
            .lin_sum
            .iter()
            .map(|&i| u64::from(raw.0[i]))
            .sum::<u64>()
            .saturating_mul(MICRO_PER_RAW);
        for &fi in &self.closed_folds {
            eff_lin_micro = eff_lin_micro.saturating_add(rules.folds[fi].eval_micro(r, &raw)?);
        }
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for &i in &self.same {
            h ^= u64::from(raw.0[i]);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Ok(MemoKey {
            change: raw.0[CHANGE].min(255) as u8,
            lost: u8::from(raw.0[LOST] != 0),
            atk_sum,
            elem_sum,
            eff_lin_micro,
            same_hash: h,
            raw,
        })
    }
    #[inline]
    pub fn dominates_key(&self, rules: &Rules, a: &MemoKey, b: &MemoKey) -> bool {
        if a.change > b.change
            || a.lost > b.lost
            || a.same_hash != b.same_hash
            || a.atk_sum < b.atk_sum
            || a.eff_lin_micro < b.eff_lin_micro
            || a.elem_sum < b.elem_sum
        {
            return false;
        }
        if !self.same.iter().all(|&i| a.raw.0[i] == b.raw.0[i])
            || !self.down.iter().all(|&i| a.raw.0[i] <= b.raw.0[i])
            || !self.live_up.iter().all(|&i| a.raw.0[i] >= b.raw.0[i])
        {
            return false;
        }
        for &(pos, dep) in &self.cond_up {
            let vb = if dep.parent_present(&b.raw) {
                b.raw.0[pos]
            } else {
                0
            };
            if vb == 0 {
                continue;
            }
            let va = if dep.parent_present(&a.raw) {
                a.raw.0[pos]
            } else {
                0
            };
            if va < vb {
                return false;
            }
        }
        if !self.elem_sum.is_empty()
            && u64::from(a.elem_sum) < u64::from(b.elem_sum).saturating_add(self.elem_margin_raw)
            && !self.elem_sum.iter().all(|&i| a.raw.0[i] >= b.raw.0[i])
        {
            return false;
        }
        if (!self.lin_sum.is_empty() || !self.closed_folds.is_empty())
            && a.eff_lin_micro < b.eff_lin_micro.saturating_add(self.margin_micro)
        {
            if !self.lin_sum.iter().all(|&i| a.raw.0[i] >= b.raw.0[i]) {
                return false;
            }
            for &fi in &self.closed_folds {
                if !rules.folds[fi].component_ge(&a.raw, &b.raw) {
                    return false;
                }
            }
        }
        true
    }
    #[inline]
    pub fn seen(
        &self,
        r: &Resources,
        rules: &Rules,
        front: &mut Vec<MemoKey>,
        v: Value,
    ) -> Result<bool> {
        let key = self.make_key(r, rules, v)?;
        if front.iter().any(|x| self.dominates_key(rules, x, &key)) {
            return Ok(true);
        }
        // Evict entries strictly dominated by `key` even when `front` is at cap,
        // preventing weak early states from clogging the frontier.
        front.retain(|x| !self.dominates_key(rules, &key, x));
        if front.len() < NODE_MEMO_CAP {
            front.push(key);
        }
        Ok(false)
    }
}

pub(super) struct Rules {
    up: Vec<usize>,
    down: Vec<usize>,
    same: Vec<usize>,
    /// Uncapped additive attack-power axes (`u32` exact integer sum on single armed contact).
    atk_sum: Vec<usize>,
    /// Uncapped active linear `pool.both` damage axes (`0.001` raw units on single contact).
    lin_sum: Vec<usize>,
    /// Uncapped active fixed-element `pool.element.up` axes (`0.001` raw units on single contact).
    elem_sum: Vec<usize>,
    /// Global IEEE-754 binary32 safety margin in raw `0.001` units derived from `max_pool_up`.
    lin_margin: u64,
    /// Global IEEE-754 binary32 + micro-unit truncation safety margin (`10^-6` units).
    margin_micro: u64,
    /// Verified single-contact curves eligible to fold into `eff_lin_micro` when suffix-closed.
    folds: Vec<FoldCurve>,
    /// Verified parent-gated child fields whose values become dead when all parents are absent.
    child_deps: Vec<ChildDep>,
}
impl Rules {
    pub fn new(
        r: &Resources,
        s: &Shape,
        trial: &Trial<'_>,
        attack: bool,
        max_pool_up: f64,
        fixed_contact_elem: Option<Option<usize>>,
    ) -> Result<Self> {
        let mut same = Vec::new();
        let mut up = Vec::new();
        let mut down = Vec::new();
        let mut atk_sum = Vec::new();
        let mut lin_sum = Vec::new();
        let mut elem_sum = Vec::new();
        let mut folds = Vec::new();
        let mut valid = BTreeMap::new();
        let mut good = |curve| -> Result<bool> {
            if let Some(&yes) = valid.get(&curve) {
                return Ok(yes);
            }
            let yes = monotone(r, curve)?;
            valid.insert(curve, yes);
            Ok(yes)
        };
        let single_contact = match trial {
            Trial::Contact { action, hit, .. } => Some((*action, *hit)),
            Trial::Series(_) | Trial::Water(_) => None,
        };
        let single_armed_contact = single_contact.is_some_and(|(_, hit)| !hit.uses_unarmed);
        let elem_dead = fixed_contact_elem == Some(None);
        let fixed_elem_idx = fixed_contact_elem.flatten();
        // Require pre-penalty `max_pool_up <= 16_000.0` (so every raw additive sum <= 16_000_000
        // < 2^24, keeping u32 -> f32 exact) and widen by `(1.0 + max_pool_up)` to cover both
        // unit base and full pre-penalty pool rounding across <= 96 binary32 operations.
        let allow_lin_merge = max_pool_up.is_finite() && max_pool_up <= 16_000.0;
        let lin_margin = if allow_lin_merge {
            ((1.0 + max_pool_up) * 256_000.0 * f64::from(f32::EPSILON))
                .ceil()
                .max(2.0) as u64
        } else {
            u64::MAX
        };
        let margin_micro = if allow_lin_merge {
            (64.0 + (1.0 + max_pool_up) * 512_000_000.0 * f64::from(f32::EPSILON))
                .ceil()
                .max(500.0) as u64
        } else {
            u64::MAX
        };
        let mystic_ge_one = |opt: u32| r.param(opt).is_ok_and(|v| v.is_finite() && v >= 1.0);
        let arts_base_nonneg = if s.scenario.arts_proficiency {
            let skill_row = r
                .challenge_control
                .row(s.attributes[4].clamp(1, 999) as usize)
                .map_err(|_| Issue::Growth)?;
            let stat_1bc = f32::from(word(skill_row, 0x10));
            let base_arts = (linear_curve(r, 0xeacd, stat_1bc)? - 1.0) + 0.10;
            base_arts.is_finite() && base_arts >= 0.0
        } else {
            false
        };
        let ruthless_nonneg = r
            .param(0x3ce1)
            .is_ok_and(|v| v.is_finite() && v * 0.01 >= 0.0);
        let ailment_curve_nonneg = !s.scenario.ailments.any()
            || linear_curve(r, 0x0329, s.scenario.ailments.primary_count() as f32)
                .is_ok_and(|v| v.is_finite() && v >= 0.0);
        let has_ae3d = s.index(0xae3d).is_some() || s.fixed.groups.lookup(0xae3d).is_some();
        let has_267e = s.index(0x267e).is_some() || s.fixed.groups.lookup(0x267e).is_some();
        let has_83a4 = s.index(0x83a4).is_some() || s.fixed.groups.lookup(0x83a4).is_some();
        let style_atk_key = if s.fixed.style == 0 { 0xf919 } else { 0x052d };
        let weight_only_for_267e = s.weight && !s.load_cap.active() && !has_ae3d;
        if s.index(0x83a4).is_some() {
            same.push(super::partition::REAR);
        }
        if s.secondary.is_some() {
            same.push(super::partition::SPIRIT);
        }
        if s.mystic_dyad.is_some() {
            same.push(super::partition::MYSTIC_DYAD_FLAG);
        }
        if s.variable_coat {
            same.push(super::partition::COAT_MASK);
        }
        if s.track_toughness {
            up.push(TOUGHNESS);
        }
        if !s.locked_sets.is_empty() {
            same.push(LOCK_FAIL);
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
        let mut fold_index_by_key = BTreeMap::<u16, usize>::new();
        let build_fixed_grade = |axis: Axis, curve: u16, x: u32, scale: f32| -> Result<FoldCurve> {
            let mut table_micro = [0u32; 20];
            for rank in 0..19 {
                let y = grade(r, curve, x, rank as u32)? * scale;
                if !y.is_finite() || y < 0.0 {
                    return Err(Issue::Range);
                }
                let m = (f64::from(y) * 1_000_000.0).floor().max(0.0);
                if m > f64::from(u32::MAX / 64) {
                    return Err(Issue::Range);
                }
                table_micro[rank + 1] = m as u32;
            }
            let axis_mask = (1u128 << axis.pos) | axis.count.map_or(0, |ci| 1u128 << ci);
            Ok(FoldCurve {
                kind: FoldKind::FixedGrade { axis, table_micro },
                axis_mask,
                rem_mask: axis_mask,
                consumed_extra_mask: 0,
            })
        };
        let single_art_active = single_contact.is_some_and(|(action, hit)| {
            let c = Condition {
                pierce: hit.pierce,
                ..action.condition_for(
                    s.fixed.style,
                    s.scenario.stance,
                    s.fixed.weapon.crucible,
                    s.scenario.compat_ninja_stance,
                )
            };
            c.art != Art::None
        });
        for &a in &s.axes {
            let is_elem_key = matches!(a.key, 0x7000 | 0xb628 | 0xb556)
                || ELEM_KEYS.iter().any(|&(x, y)| a.key == x || a.key == y);
            if is_elem_key {
                if elem_dead {
                    continue;
                }
                if let Some(ei) = fixed_elem_idx {
                    if ELEM_KEYS
                        .iter()
                        .enumerate()
                        .any(|(j, &(x, y))| j != ei && (a.key == x || a.key == y))
                    {
                        continue;
                    }
                    if allow_lin_merge
                        && a.cap == u32::MAX
                        && a.count.is_none()
                        && !a.flag
                        && (matches!(a.key, 0x7000 | 0xb628)
                            || a.key == ELEM_KEYS[ei].0
                            || a.key == ELEM_KEYS[ei].1)
                    {
                        elem_sum.push(a.pos);
                        continue;
                    }
                }
            }
            let is_atk_key = matches!(a.key, 0x8459 | 0x6a7c)
                || a.key == style_atk_key
                || (s.fixed.weapon.token != 0x3c2e && a.key == 0x8c47)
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
            if allow_lin_merge
                && a.cap == u32::MAX
                && a.count.is_none()
                && !a.flag
                && single_contact.is_some_and(|(action, hit)| {
                    active_single_contact_linear(a.key, s, action, hit, has_83a4, arts_base_nonneg)
                })
            {
                lin_sum.push(a.pos);
                continue;
            }
            // Closed monotone classification: ONLY keys with an explicit non-decreasing proof
            // enter `up`; any unclassified or interacting key fails closed to `same`.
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
                0x8048 => ruthless_nonneg,
                0xe71c => ailment_curve_nonneg,
                // Provably non-decreasing additive (+raw * 0.001 >= 0) linear, elemental, and
                // Versatility-core (`History::multiplier` monotone in core >= 0) keys:
                0xb762 | 0x53ca | 0x2e35 | 0x72ea | 0x16c8 | 0xd989 | 0xaa25 | 0xeb7a | 0x3000
                | 0x1a25 | 0xb08a | 0x873f | 0xaf2c | 0x9dfc | 0x09f1 | 0x46f3 | 0x0347
                | 0x0a05 | 0x5049 | 0x2f6e | 0x87d8 | 0x8039 | 0x3c09 | 0xc342 | 0x43b5
                | 0x3864 | 0x35e2 | 0xae4b | 0x3d3d | 0x8b9e | 0x89ed | 0x3268 | 0x62c5
                | 0xb489 | 0xcbee | 0x7000 | 0xb628 | 0xbf4a | 0x5c3d | 0x4dcb | 0x5350
                | 0xfe30 | 0x5b9d | 0xa69e | 0x0899 | 0xe2cd => true,
                // Mystic Art multipliers require explicit param >= 1.0 (and !has_83a4 for rear ones).
                0xdb3c => !has_83a4 && mystic_ge_one(0x075d),
                0x5589 => !has_83a4 && mystic_ge_one(0xe056),
                0x134b => mystic_ge_one(0x1da9),
                0x4bb4 => mystic_ge_one(0xdc8a),
                0x33c9 => mystic_ge_one(0x9305),
                0x4702 => mystic_ge_one(0xa907),
                0x5e16 | 0xdd84 => {
                    s.index(0xf2ca).is_none() && s.fixed.groups.lookup(0xf2ca).is_none()
                }
                0x8505 => {
                    good(0xdcf1)?
                        && s.index(0xf2ca).is_none()
                        && s.fixed.groups.lookup(0xf2ca).is_none()
                }
                0xa180 => {
                    good(0x1285)?
                        && s.index(0xf2ca).is_none()
                        && s.fixed.groups.lookup(0xf2ca).is_none()
                }
                0x267e => good(0x8e2d)?,
                0xae3d => good(0x4354)?,
                0xd764 => good(0x5731)?,
                0x9bec => good(0x5731)? && (!s.scenario.empowered_onmyo || good(0xdcf1)?),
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
                    // Fail closed: unseen or uncertified keys MUST preserve exact equality.
                    None => false,
                },
            };
            let positions = if inc { &mut up } else { &mut same };
            positions.push(a.pos);
            if let Some(i) = a.count {
                positions.push(i);
            }
            // Register suffix-foldable single-contact `pool.both` curves (capped at 32 so
            // micro-unit truncation error stays strictly < 32e-6 << margin_micro).
            if inc && single_contact.is_some() && allow_lin_merge && folds.len() < 32 {
                let mut reg = |fc: FoldCurve| {
                    let idx = folds.len();
                    folds.push(fc);
                    fold_index_by_key.insert(a.key, idx);
                };
                let read = |k| Read::new(&s.fixed, &s.axes, k);
                let ax_bit = |k| s.index(k).map_or(0u128, |ax| 1u128 << ax.pos);
                if a.count.is_some() {
                    if let Some(&(_, curve, attr_i)) = BY_ATTRIBUTE.iter().find(|x| x.0 == a.key) {
                        reg(build_fixed_grade(a, curve, s.attributes[attr_i], 0.01)?);
                    } else if a.key == 0x8a17 && !s.fixed.weapon.suppress_familiarity {
                        reg(build_fixed_grade(
                            a,
                            0xdd41,
                            s.fixed.weapon.raw_familiarity / 100,
                            0.01,
                        )?);
                    } else if Some(a.key) == s.enhanced_attack {
                        reg(build_fixed_grade(a, 0x1df9, 0, 0.01)?);
                    } else if a.key == 0xe890 {
                        reg(build_fixed_grade(a, 0x00ef, 0, 0.001)?);
                    } else if a.key == 0xc2b4 && single_art_active {
                        reg(build_fixed_grade(a, 0x2019, 0, 0.01)?);
                    } else if a.key == 0xdf3f && elem_dead {
                        reg(build_fixed_grade(a, 0xabd8, 1, 0.01)?);
                    } else if a.key == 0x267e {
                        let axis_mask = (1u128 << a.pos) | a.count.map_or(0, |ci| 1u128 << ci);
                        reg(FoldCurve {
                            kind: FoldKind::VarGrade {
                                axis: a,
                                table: 0x8e2d,
                                scale: 0.01,
                                x_src: VarX::Weight(s.fixed.weight),
                            },
                            axis_mask,
                            rem_mask: axis_mask | (1u128 << WEIGHT),
                            consumed_extra_mask: if weight_only_for_267e {
                                1u128 << WEIGHT
                            } else {
                                0
                            },
                        });
                    } else if a.key == 0xd764 {
                        let row = r
                            .challenge_control
                            .row(s.attributes[6].clamp(1, 999) as usize)
                            .map_err(|_| Issue::Growth)?;
                        let base = u32::from(word(row, 24));
                        let axis_mask = (1u128 << a.pos) | a.count.map_or(0, |ci| 1u128 << ci);
                        reg(FoldCurve {
                            kind: FoldKind::VarGrade {
                                axis: a,
                                table: 0x5731,
                                scale: 0.01,
                                x_src: VarX::Field(base, read(0x9bec)),
                            },
                            axis_mask,
                            rem_mask: axis_mask | ax_bit(0x9bec),
                            consumed_extra_mask: 0,
                        });
                    } else if a.key == 0xb6a5 {
                        let row = r
                            .challenge_control
                            .row(s.attributes[4].clamp(1, 999) as usize)
                            .map_err(|_| Issue::Growth)?;
                        let base = u32::from(word(row, 18));
                        let axis_mask = (1u128 << a.pos) | a.count.map_or(0, |ci| 1u128 << ci);
                        reg(FoldCurve {
                            kind: FoldKind::VarGrade {
                                axis: a,
                                table: 0x4f75,
                                scale: 0.01,
                                x_src: VarX::Field(base, read(0x3af1)),
                            },
                            axis_mask,
                            rem_mask: axis_mask | ax_bit(0x3af1),
                            consumed_extra_mask: 0,
                        });
                    } else if a.key == 0xa61b {
                        let axis_mask = (1u128 << a.pos) | a.count.map_or(0, |ci| 1u128 << ci);
                        reg(FoldCurve {
                            kind: FoldKind::VarGrade {
                                axis: a,
                                table: 0x6741,
                                scale: 0.01,
                                x_src: VarX::Field(0, read(0x3b0e)),
                            },
                            axis_mask,
                            rem_mask: axis_mask | ax_bit(0x3b0e),
                            consumed_extra_mask: 0,
                        });
                    } else if let Some((table, primary)) = match a.key {
                        0xd903 => Some((0xebd0, 0x0f5d)),
                        0x5609 => Some((0x4a02, 0x90d7)),
                        0x037d => Some((0x8147, 0xa15d)),
                        _ => None,
                    } {
                        let axis_mask = (1u128 << a.pos) | a.count.map_or(0, |ci| 1u128 << ci);
                        reg(FoldCurve {
                            kind: FoldKind::VarGrade {
                                axis: a,
                                table,
                                scale: 0.001,
                                x_src: VarX::Ranged(read(0x0526), read(primary)),
                            },
                            axis_mask,
                            rem_mask: axis_mask | ax_bit(0x0526) | ax_bit(primary),
                            consumed_extra_mask: 0,
                        });
                    }
                } else if a.flag {
                    let flag_bonus = match a.key {
                        0x8048 if ruthless_nonneg => {
                            Some(r.param(0x3ce1).map_err(|_| Issue::Layout)? * 0.01)
                        }
                        0xe71c if s.scenario.ailments.any() && ailment_curve_nonneg => Some(
                            linear_curve(r, 0x0329, s.scenario.ailments.primary_count() as f32)?,
                        ),
                        _ => None,
                    };
                    if let Some(y) = flag_bonus {
                        if y.is_finite() && y >= 0.0 {
                            let m = (f64::from(y) * 1_000_000.0).floor().max(0.0);
                            if m <= f64::from(u32::MAX / 64) {
                                let axis_mask = 1u128 << a.pos;
                                reg(FoldCurve {
                                    kind: FoldKind::FixedFlag {
                                        axis: a,
                                        bonus_micro: m as u32,
                                    },
                                    axis_mask,
                                    rem_mask: axis_mask,
                                    consumed_extra_mask: 0,
                                });
                            }
                        }
                    }
                }
            }
        }
        // Build parent-gated child-field dependency table for `up` axes (Theorem 2).
        // When `scenario.empowered_onmyo` is active, `0x9BEC` feeds BOTH `0xD764` and `0x8505`.
        let onmyo_parents: &[u16] = if s.scenario.empowered_onmyo {
            &[0xd764u16, 0x8505u16]
        } else {
            &[0xd764u16]
        };
        let mut child_deps = Vec::new();
        for &(child_key, parents) in &[
            (0x9becu16, onmyo_parents),
            (0x3af1, &[0xb6a5][..]),
            (0x3b0e, &[0xa61b][..]),
            (0x0f5d, &[0xd903][..]),
            (0x90d7, &[0x5609][..]),
            (0xa15d, &[0x037d][..]),
            (0x0526, &[0xd903, 0x5609, 0x037d][..]),
            (0xe2cd, &[0x8235][..]),
        ] {
            let Some(ca) = s.index(child_key) else {
                continue;
            };
            if !up.contains(&ca.pos) {
                continue;
            }
            let parent_in_fixed = parents
                .iter()
                .any(|&pk| s.fixed.groups.lookup(pk).is_some());
            let mut parent_pres = [0usize; 3];
            let mut parent_len = 0u8;
            let mut parent_rem_mask = 0u128;
            let mut parent_fold_mask = 0u64;
            let mut all_parents_foldable = !parent_in_fixed;
            for &pk in parents {
                if let Some(pa) = s.index(pk) {
                    let pres = pa.count.unwrap_or(pa.pos);
                    parent_pres[usize::from(parent_len)] = pres;
                    parent_len += 1;
                    parent_rem_mask |= (1u128 << pa.pos) | (1u128 << pres);
                    if let Some(&fi) = fold_index_by_key.get(&pk) {
                        parent_fold_mask |= 1u64 << fi;
                    } else {
                        all_parents_foldable = false;
                    }
                }
            }
            child_deps.push(ChildDep {
                child_pos: ca.pos,
                parent_pres,
                parent_len,
                parent_rem_mask,
                parent_in_fixed,
                parent_fold_mask,
                all_parents_foldable,
            });
        }
        Ok(Self {
            up,
            down,
            same,
            atk_sum,
            lin_sum,
            elem_sum,
            lin_margin,
            margin_micro,
            folds,
            child_deps,
        })
    }
    /// Compile a specialized dominance rule set for a suffix bitmask `rem_mask` where bit `i`
    /// is 1 iff coordinate `i` can receive a nonzero contribution from any remaining edge,
    /// Yang core, or conditional unlock.
    pub fn compile(&self, rem_mask: u128) -> CompiledRules {
        let mut closed_folds = Vec::new();
        let mut closed_fold_bits = 0u64;
        let mut dropped_up_mask = 0u128;
        for (fi, fc) in self.folds.iter().enumerate() {
            if (rem_mask & fc.rem_mask) == 0 {
                closed_folds.push(fi);
                closed_fold_bits |= 1u64 << fi;
                dropped_up_mask |= fc.axis_mask | fc.consumed_extra_mask;
            }
        }
        let mut cond_up = Vec::new();
        for &dep in &self.child_deps {
            if dep.parent_in_fixed || (rem_mask & dep.parent_rem_mask) != 0 {
                continue;
            }
            // If every variable parent of this child is already folded (and the child itself
            // is closed in `rem_mask`), its final effect is already captured in `closed_folds`.
            if dep.all_parents_foldable
                && (rem_mask & (1u128 << dep.child_pos)) == 0
                && (dep.parent_fold_mask & !closed_fold_bits) == 0
            {
                dropped_up_mask |= 1u128 << dep.child_pos;
            } else {
                dropped_up_mask |= 1u128 << dep.child_pos;
                cond_up.push((dep.child_pos, dep));
            }
        }
        let live_up: Vec<usize> = self
            .up
            .iter()
            .copied()
            .filter(|&pos| (dropped_up_mask & (1u128 << pos)) == 0)
            .collect();
        CompiledRules {
            same: self.same.clone(),
            live_up,
            cond_up,
            down: self.down.clone(),
            atk_sum: self.atk_sum.clone(),
            lin_sum: self.lin_sum.clone(),
            elem_sum: self.elem_sum.clone(),
            closed_folds,
            margin_micro: self.margin_micro,
            elem_margin_raw: self.lin_margin,
        }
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
        if !self.elem_sum.is_empty() {
            let ea: u64 = self.elem_sum.iter().map(|&i| u64::from(a.0[i])).sum();
            let eb: u64 = self.elem_sum.iter().map(|&i| u64::from(b.0[i])).sum();
            if ea < eb {
                return false;
            }
            if ea < eb.saturating_add(self.lin_margin)
                && !self.elem_sum.iter().all(|&i| a.0[i] >= b.0[i])
            {
                return false;
            }
        }
        if !self.lin_sum.is_empty() {
            let la: u64 = self.lin_sum.iter().map(|&i| u64::from(a.0[i])).sum();
            let lb: u64 = self.lin_sum.iter().map(|&i| u64::from(b.0[i])).sum();
            if la < lb {
                return false;
            }
            if la < lb.saturating_add(self.lin_margin)
                && !self.lin_sum.iter().all(|&i| a.0[i] >= b.0[i])
            {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::combat::{
        action::{style, Book},
        contact::Scenario,
        direct::Model,
        equipment::Builder,
        hit::Correction,
        item::Record,
        profile::Actor,
        search::{Bag, Engine, Entry, LoadCap, Policy},
        solver::Execution,
        tables::Tables,
    };
    use std::path::PathBuf;

    fn game_exe() -> Option<PathBuf> {
        let p = std::env::var_os("NIOH3_PC30001_EXECUTABLE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"D:\Steam\steamapps\common\Nioh3\Nioh3.exe"));
        p.is_file().then_some(p)
    }

    fn mk_rec(id: u16, fam: u32) -> Record {
        let mut b = [0u8; 232];
        b[0..2].copy_from_slice(&id.to_le_bytes());
        b[6..8].copy_from_slice(&190u16.to_le_bytes());
        b[10..12].copy_from_slice(&30u16.to_le_bytes());
        b[12] = 5;
        b[0x14..0x18].copy_from_slice(&fam.to_le_bytes());
        b
    }

    /// Exact soundness verification for `0x62C5` (Increased Arts Proficiency Damage)
    /// under native PC 3.1.1.0 `0x32F458(0x104)` / `0x18BC18` / `0x69E707`:
    /// Item A has `0x62C5 = 200` (+20%) and `0x3000 = 0`;
    /// Item B has `0x62C5 = 0` and `0x3000 = 100` (+10%).
    /// 1. Ineligible Samurai action (`!action.arts_eligible`, e.g., quick attack):
    ///    `0x62C5` is INACTIVE -> Item A MUST NOT dominate Item B; solver picks Item B.
    /// 2. Eligible Samurai martial-art kick (`action.arts_eligible && hit.uses_unarmed`):
    ///    Native `0x69E707` does NOT exclude `uses_unarmed` -> `0x62C5` IS ACTIVE -> solver picks Item A.
    /// 3. Ninja contact (`style == 1`, even with `action.arts_eligible == true`):
    ///    Native `0x331729`/`0x6C3E05` restricts Arts Proficiency to Samurai (`style == 0`) ->
    ///    `0x62C5` is INACTIVE -> Item A MUST NOT dominate Item B; solver picks Item B.
    #[test]
    fn astra_counterexample_0x62c5_gate_never_dominates_active_melee() {
        let Some(exe) = game_exe() else {
            return;
        };
        let r = Resources::load(&exe).unwrap();
        let t = Tables::read(&exe, &r).unwrap();
        let correction = Correction::read(&r).unwrap();
        let books = Book::all(&exe, &t).unwrap();

        // Find a Samurai family that has BOTH an ineligible quick attack AND an eligible
        // martial-art unarmed/kick hit (`arts_eligible && uses_unarmed`).
        let (sam_fam, inelig_act, inelig_hit, kick_act, kick_hit) = books
            .iter()
            .enumerate()
            .filter(|(_, b)| b.style == 0)
            .find_map(|(f, book)| {
                let inelig = book.actions.iter().find_map(|a| {
                    (!a.arts_eligible)
                        .then(|| {
                            a.contacts
                                .iter()
                                .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                                .map(|h| (a, h))
                        })
                        .flatten()
                })?;
                let kick = book.actions.iter().find_map(|a| {
                    a.arts_eligible
                        .then(|| {
                            a.contacts
                                .iter()
                                .find(|h| h.uses_unarmed && h.motion.physical > 0)
                                .map(|h| (a, h))
                        })
                        .flatten()
                })?;
                Some((f as u8, inelig.0, inelig.1, kick.0, kick.1))
            })
            .expect("Samurai family with both ineligible quick attack and eligible kick hit");

        // Find a Ninja action whose param passes 0x18BC18 (`arts_eligible == true`),
        // proving `style == 0` alone blocks Arts Proficiency on Ninja.
        let (nin_fam, nin_act, nin_hit) = books
            .iter()
            .enumerate()
            .filter(|(_, b)| b.style == 1)
            .find_map(|(f, book)| {
                book.actions.iter().find_map(|a| {
                    a.arts_eligible
                        .then(|| {
                            a.contacts
                                .iter()
                                .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                                .map(|h| (f as u8, a, h))
                        })
                        .flatten()
                })
            })
            .expect("Ninja family with arts_eligible action");

        let actor = Actor {
            stage: 3,
            level: 600,
            attributes: [99; 7],
            ..Actor::default()
        };
        let builder = Builder::read(&r, &t, &actor).unwrap();
        let build_bag = |fam: u8| -> Bag {
            let st = usize::from(style(fam).unwrap());
            let wpos = st * 11;
            let cpos = st * 11 + 4;
            let wpn_id = r
                .item
                .rows()
                .iter()
                .find_map(|row| {
                    let id = word(row, 338);
                    if row[0x182] != 1 || !r.item_fits_slot_and_style(id, wpos) {
                        return None;
                    }
                    builder
                        .item(&mk_rec(id, 99900))
                        .ok()
                        .filter(|g| g.weapon.is_some_and(|w| w.family == fam))
                        .map(|_| id)
                })
                .expect("weapon id");
            let chest_id = r
                .item
                .rows()
                .iter()
                .find_map(|row| {
                    let id = word(row, 338);
                    (row[0x182] == 3 && r.item_fits_slot_and_style(id, cpos)).then_some(id)
                })
                .expect("chest id");
            let g_wpn = builder.item(&mk_rec(wpn_id, 99900)).unwrap();
            let g_base = builder.item(&mk_rec(chest_id, 0)).unwrap();
            let mut g_a = builder.item(&mk_rec(chest_id, 0)).unwrap();
            g_a.push_test_line(0x62c5, 200);
            let mut g_b = builder.item(&mk_rec(chest_id, 0)).unwrap();
            g_b.push_test_line(0x3000, 100);
            let mut bag = Bag {
                active: [None; 30],
                entries: vec![
                    Entry {
                        gear: g_wpn,
                        slots: 3 << wpos,
                    },
                    Entry {
                        gear: g_base,
                        slots: 1 << cpos,
                    },
                    Entry {
                        gear: g_a,
                        slots: 1 << cpos,
                    },
                    Entry {
                        gear: g_b,
                        slots: 1 << cpos,
                    },
                ],
            };
            bag.active[wpos] = Some(0);
            bag.active[cpos] = Some(1);
            bag.check().unwrap();
            bag
        };

        let scen = Scenario {
            arts_proficiency: true,
            ..Scenario::default()
        };
        let sam_bag = build_bag(sam_fam);

        // 1. Ineligible Samurai quick attack: Item B (+10% 0x3000) MUST beat Item A (+20% inactive 0x62C5).
        let eng_inelig = Engine::bind(
            &builder,
            &sam_bag,
            sam_fam,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: inelig_act,
                hit: inelig_hit,
                prior: 0,
                scenario: scen,
            },
        )
        .unwrap();
        let mut pa = eng_inelig.domain.base;
        pa[4] = 2;
        let mut pb = eng_inelig.domain.base;
        pb[4] = 3;
        let d_a = eng_inelig.evaluate(pa, None).unwrap().line.six;
        let d_b = eng_inelig.evaluate(pb, None).unwrap().line.six;
        assert!(
            d_b > d_a,
            "Ineligible Samurai quick: B ({d_b}) must beat A ({d_a})"
        );
        let rep_inelig = eng_inelig.run(Execution::default()).unwrap();
        assert_eq!(rep_inelig.leads[0].best.key[4], 3);
        assert_eq!(rep_inelig.leads[0].best.line.six, d_b);

        // 2. Eligible Samurai martial-art kick (`uses_unarmed == true && arts_eligible == true`):
        //    Item A (+20% active 0x62C5) MUST beat Item B (+10% 0x3000).
        let eng_kick = Engine::bind(
            &builder,
            &sam_bag,
            sam_fam,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: kick_act,
                hit: kick_hit,
                prior: 0,
                scenario: scen,
            },
        )
        .unwrap();
        let kick_a = eng_kick.evaluate(pa, None).unwrap().line.six;
        let kick_b = eng_kick.evaluate(pb, None).unwrap().line.six;
        assert!(
            kick_a > kick_b,
            "Eligible Samurai kick: A ({kick_a}) must beat B ({kick_b})"
        );
        let rep_kick = eng_kick.run(Execution::default()).unwrap();
        assert_eq!(rep_kick.leads[0].best.key[4], 2);
        assert_eq!(rep_kick.leads[0].best.line.six, kick_a);

        // 3. Ninja contact (`style == 1`, even with `arts_eligible == true`):
        //    Item B (+10% 0x3000) MUST beat Item A (+20% inactive 0x62C5).
        let nin_bag = build_bag(nin_fam);
        let eng_nin = Engine::bind(
            &builder,
            &nin_bag,
            nin_fam,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: nin_act,
                hit: nin_hit,
                prior: 0,
                scenario: scen,
            },
        )
        .unwrap();
        let nin_a = eng_nin.evaluate(pa, None).unwrap().line.six;
        let nin_b = eng_nin.evaluate(pb, None).unwrap().line.six;
        assert!(nin_b > nin_a, "Ninja: B ({nin_b}) must beat A ({nin_a})");
        let rep_nin = eng_nin.run(Execution::default()).unwrap();
        assert_eq!(rep_nin.leads[0].best.key[4], 3);
        assert_eq!(rep_nin.leads[0].best.line.six, nin_b);
    }

    /// Direct dominance soundness verification for the three new PC 3.1.1.0 conditional gates:
    /// 1. Variable `0x83A4` vs `0x2E35` + primary `0xDB3C` on `rear_hit=true` (both trade-off regimes).
    /// 2. Inactive `0x89ED` when `!ailments.any()` vs active `0x89ED` when `ailments.scorched`.
    /// 3. Inactive `0x8C47` on Pure Bare-Handed `0x3C2E` (`family=16`) vs active `0x8459` / `0xB489`.
    #[test]
    fn variable_83a4_89ed_and_bare_8c47_dominance_soundness() {
        let Some(exe) = game_exe() else {
            return;
        };
        let r = Resources::load(&exe).unwrap();
        let t = Tables::read(&exe, &r).unwrap();
        let correction = Correction::read(&r).unwrap();
        let sword_book = Book::load(&exe, &t, 0).unwrap();
        let bare_book = Book::load(&exe, &t, 16).unwrap();
        let (sw_act, sw_hit) = sword_book
            .actions
            .iter()
            .find_map(|a| {
                a.contacts
                    .iter()
                    .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                    .map(|h| (a, h))
            })
            .unwrap();
        let (bare_act, bare_hit) = bare_book
            .actions
            .iter()
            .find_map(|a| {
                a.contacts
                    .iter()
                    .find(|h| !h.uses_unarmed && h.motion.physical > 0)
                    .map(|h| (a, h))
            })
            .unwrap();

        let mut actor = Actor {
            stage: 3,
            level: 600,
            attributes: [99; 7],
            ..Actor::default()
        };
        actor.mystic_assignments[0][0] = 0xd609; // Sword 0xDB3C (+20% rear)
        let builder = Builder::read(&r, &t, &actor).unwrap();
        let sw_id = r
            .item
            .rows()
            .iter()
            .find_map(|row| {
                let id = word(row, 338);
                (row[0x182] == 1 && r.item_fits_slot_and_style(id, 0))
                    .then(|| builder.item(&mk_rec(id, 99900)).ok())
                    .flatten()
                    .filter(|g| g.weapon.is_some_and(|w| w.family == 0))
                    .map(|_| id)
            })
            .unwrap();
        let head_id = r
            .item
            .rows()
            .iter()
            .find_map(|row| {
                let id = word(row, 338);
                (row[0x182] == 3 && r.item_fits_slot_and_style(id, 3)).then_some(id)
            })
            .unwrap();
        let chest_id = r
            .item
            .rows()
            .iter()
            .find_map(|row| {
                let id = word(row, 338);
                (row[0x182] == 3 && r.item_fits_slot_and_style(id, 4)).then_some(id)
            })
            .unwrap();

        // 1. Variable 0x83A4 on head vs 0x2E35 (+30%) & 0x3000 (+15%) on chest under rear_hit=true!
        for suppress_val in [100u32, 950u32] {
            let g_wpn = builder.item(&mk_rec(sw_id, 99900)).unwrap();
            let g_h0 = builder.item(&mk_rec(head_id, 0)).unwrap();
            let mut g_h1 = builder.item(&mk_rec(head_id, 0)).unwrap();
            g_h1.push_test_line(0x83a4, suppress_val);
            let g_c0 = builder.item(&mk_rec(chest_id, 0)).unwrap();
            let mut g_c_rear = builder.item(&mk_rec(chest_id, 0)).unwrap();
            g_c_rear.push_test_line(0x2e35, 300);
            let mut g_c_mel = builder.item(&mk_rec(chest_id, 0)).unwrap();
            g_c_mel.push_test_line(0x3000, 150);
            let mut bag = Bag {
                active: [None; 30],
                entries: vec![
                    Entry {
                        gear: g_wpn,
                        slots: 3,
                    },
                    Entry {
                        gear: g_h0,
                        slots: 1 << 3,
                    },
                    Entry {
                        gear: g_h1,
                        slots: 1 << 3,
                    },
                    Entry {
                        gear: g_c0,
                        slots: 1 << 4,
                    },
                    Entry {
                        gear: g_c_rear,
                        slots: 1 << 4,
                    },
                    Entry {
                        gear: g_c_mel,
                        slots: 1 << 4,
                    },
                ],
            };
            bag.active[0] = Some(0);
            bag.active[3] = Some(1);
            bag.active[4] = Some(3);
            bag.check().unwrap();
            let eng = Engine::bind(
                &builder,
                &bag,
                0,
                Policy {
                    load_cap: LoadCap::NoOverload,
                    different_cores: true,
                    ..Policy::default()
                },
                Trial::Contact {
                    model: Model {
                        r: &r,
                        actor: &actor,
                        correction: &correction,
                    },
                    action: sw_act,
                    hit: sw_hit,
                    prior: 0,
                    scenario: Scenario {
                        rear_hit: true,
                        ..Scenario::default()
                    },
                },
            )
            .unwrap();
            let rep = eng.run(Execution::default()).unwrap();
            let best = rep.leads[0].best;
            if suppress_val == 100 {
                assert_ne!(best.key[3], 2);
                assert_eq!(
                    best.key[4], 4,
                    "Rear + 0x2E35 must win when 0x83A4 is small"
                );
            } else {
                assert_eq!(best.key[3], 2, "Huge 0x83A4 must win");
                assert_eq!(
                    best.key[4], 5,
                    "0x3000 must beat suppressed 0x2E35 under 0x83A4"
                );
            }
        }

        // 2. 0x89ED (+25%) vs 0x3000 (+10%) with scorched=false vs scorched=true
        let g_wpn = builder.item(&mk_rec(sw_id, 99900)).unwrap();
        let g_c0 = builder.item(&mk_rec(chest_id, 0)).unwrap();
        let mut g_aff = builder.item(&mk_rec(chest_id, 0)).unwrap();
        g_aff.push_test_line(0x89ed, 250);
        let mut g_mel = builder.item(&mk_rec(chest_id, 0)).unwrap();
        g_mel.push_test_line(0x3000, 100);
        let mut bag_aff = Bag {
            active: [None; 30],
            entries: vec![
                Entry {
                    gear: g_wpn,
                    slots: 3,
                },
                Entry {
                    gear: g_c0,
                    slots: 1 << 4,
                },
                Entry {
                    gear: g_aff,
                    slots: 1 << 4,
                },
                Entry {
                    gear: g_mel,
                    slots: 1 << 4,
                },
            ],
        };
        bag_aff.active[0] = Some(0);
        bag_aff.active[4] = Some(1);
        bag_aff.check().unwrap();
        for scorched in [false, true] {
            let eng = Engine::bind(
                &builder,
                &bag_aff,
                0,
                Policy {
                    load_cap: LoadCap::NoOverload,
                    different_cores: true,
                    ..Policy::default()
                },
                Trial::Contact {
                    model: Model {
                        r: &r,
                        actor: &actor,
                        correction: &correction,
                    },
                    action: sw_act,
                    hit: sw_hit,
                    prior: 0,
                    scenario: Scenario {
                        ailments: crate::combat::contact::Ailments {
                            scorched,
                            ..Default::default()
                        },
                        ..Scenario::default()
                    },
                },
            )
            .unwrap();
            let rep = eng.run(Execution::default()).unwrap();
            let want = if scorched { 2 } else { 3 };
            assert_eq!(rep.leads[0].best.key[4], want, "0x89ed scorched={scorched}");
        }

        // 3. Bare-handed 0x3C2E: 0x8C47 (+500) is INACTIVE and must NEVER dominate 0x8459 (+50)!
        let g_b0 = builder.item(&mk_rec(chest_id, 0)).unwrap();
        let mut g_8c47 = builder.item(&mk_rec(chest_id, 0)).unwrap();
        g_8c47.push_test_line(0x8c47, 500);
        let mut g_8459 = builder.item(&mk_rec(chest_id, 0)).unwrap();
        g_8459.push_test_line(0x8459, 50);
        let mut bag_bare = Bag {
            active: [None; 30],
            entries: vec![
                Entry {
                    gear: g_b0,
                    slots: 1 << 4,
                },
                Entry {
                    gear: g_8c47,
                    slots: 1 << 4,
                },
                Entry {
                    gear: g_8459,
                    slots: 1 << 4,
                },
            ],
        };
        bag_bare.active[4] = Some(0);
        bag_bare.check().unwrap();
        let eng_bare = Engine::bind(
            &builder,
            &bag_bare,
            16,
            Policy {
                load_cap: LoadCap::NoOverload,
                different_cores: true,
                ..Policy::default()
            },
            Trial::Contact {
                model: Model {
                    r: &r,
                    actor: &actor,
                    correction: &correction,
                },
                action: bare_act,
                hit: bare_hit,
                prior: 0,
                scenario: Scenario::default(),
            },
        )
        .unwrap();
        let rep_bare = eng_bare.run(Execution::default()).unwrap();
        assert_eq!(
            rep_bare.leads[0].best.key[4], 2,
            "0x8459 must beat inactive 0x8C47 on 0x3C2E"
        );
    }
}
