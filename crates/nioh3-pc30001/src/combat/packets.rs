//! Upper envelopes for one contact or a fixed, authored contact list.
//! No monotonicity assumption about attack, defense correction or a grade.
use super::{
    action::{Action, Contact},
    contact::{Raw, Scenario},
    curves::{Bonus, Read, LAMBDA_HI, LAMBDA_LO},
    direct::{Direct, Model},
    hit::linear_curve,
    partition::{Hull, Shape, Value, ATK_ARMED, ATK_UNARMED, COAT, FLAT},
    rank::Trial,
    search::Engine,
    solver::EMPTY,
    water::History,
    Issue, Result,
};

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
/// Fast conservative pre-analysis across all 13 slots + active set rewards + secondary spirit:
/// returns `(attack_monotone, max_pool_up)` so `Rules::new` can verify attack-power monotonicity
/// and size the exact IEEE-754 binary32 dominance margin over the full loadout space.
pub(super) fn attack_ordered(e: &Engine<'_>, s: &Shape) -> Result<(bool, f64)> {
    let power = Power::new(s);
    let mut hi = Value::default();
    for (slot, ids) in s.slots.iter().enumerate() {
        let mut slot_max = Value::default();
        for &id in ids {
            let gear = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
            let v = s.item(slot, id, gear)?;
            for i in 0..s.width {
                slot_max.0[i] = slot_max.0[i].max(v.0[i]);
            }
        }
        hi = s.add(hi, &slot_max);
    }
    // Also add upper bound of all reachable active set rewards on all shape axes.
    let t = e.model.tables;
    for &side in s.active.keys() {
        if let Some(row) = t.set(side) {
            for off in (52..220).step_by(24) {
                let key = crate::catalog::word(row, off + 8);
                if key == 0 || s.index(key).is_none() {
                    continue;
                }
                let base = i64::from(crate::catalog::long(row, off + 16) as i32);
                let slope = i64::from(crate::catalog::long(row, off + 20) as i32);
                let col = crate::catalog::long(row, off + 12) as usize;
                let rate = if col < 5 {
                    i64::from(crate::catalog::word(
                        t.set_levels.row(500).map_err(|_| Issue::Layout)?,
                        col * 2,
                    ))
                } else {
                    0
                };
                let max_raw = (base + (slope.max(0) * rate) / 1000).max(0) as u32;
                let _ = s.emit(&mut hi, key, max_raw);
            }
        }
    }
    let hull = s.conditional(&Hull::point(hi));
    let var_up = s.bonus.max_unsealed_up(&hull);
    let delta = power.delta(&hull.hi);
    if delta[0].max(delta[1]) > 100_000 {
        return Ok((false, f64::INFINITY));
    }
    let scenario = s.scenario;
    let max_pos = u8::from(e.trial.prior() > 0) * 2
        + u8::from(scenario.death_dancer > 0)
        + u8::from(scenario.rock_solid > 0)
        + scenario.extra_positive.min(14);
    let mut max_fixed_terms = 1.0f64;
    let mut check_hit =
        |m: &Model<'_>, action: &Action, hit: &Contact, target_full: bool| -> Result<bool> {
            let mut fixed = s.fixed.clone();
            for &key in &s.bonus.omit {
                fixed.groups.omit(key);
            }
            let d = m.contact_with(&fixed, s.vitals, action, hit, 0, scenario, target_full)?;
            max_fixed_terms = max_fixed_terms
                .max(f64::from(d.terms.physical))
                .max(f64::from(d.terms.element));
            if max_pos > 0 {
                let dp =
                    m.contact_with(&fixed, s.vitals, action, hit, max_pos, scenario, target_full)?;
                max_fixed_terms = max_fixed_terms
                    .max(f64::from(dp.terms.physical))
                    .max(f64::from(dp.terms.element));
            }
            let src = usize::from(hit.uses_unarmed);
            let max_imbue = if s.variable_coat {
                COAT.iter()
                    .map(|&k| Read::new(&s.fixed, &s.axes, k).get(&hull.hi))
                    .max()
                    .unwrap_or(0)
                    .max(d.terms.imbue)
            } else {
                d.terms.imbue
            };
            let mut top = Raw::default();
            for i in 0..=delta[src] {
                let atk = d.power.checked_add(i as u32).ok_or(Issue::Range)?;
                let raw = m
                    .correction
                    .direct_at(hit.motion, atk, max_imbue, scenario.defense)?;
                if top.physical > raw.physical.max(0.0) || top.element > raw.element.max(0.0) {
                    return Ok(false);
                }
                top.physical = top.physical.max(raw.physical);
                top.element = top.element.max(raw.element);
            }
            Ok(true)
        };
    let ordered = match &e.trial {
        Trial::Contact {
            model, action, hit, ..
        } => check_hit(model, action, hit, true)?,
        Trial::Series(series) if !series.program.route.paid() => {
            let mut ok = true;
            for (idx, (action, hit)) in series.program.contacts().enumerate() {
                if !check_hit(&series.model, action, hit, idx == 0)? {
                    ok = false;
                    break;
                }
            }
            ok
        }
        Trial::Series(_) | Trial::Water(_) => return Err(Issue::Eligibility),
    };
    Ok((ordered, max_fixed_terms + var_up))
}
struct Packet {
    source: usize,
    raws: Vec<Raw>,
    direct: Direct,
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
        max_coat_imbue: u32,
        has_variable_dual_coat: bool,
    ) -> Result<Self> {
        let mut fixed = s.fixed.clone();
        for &key in &s.bonus.omit {
            fixed.groups.omit(key);
        }
        let mut direct = m.contact_with(&fixed, s.vitals, action, hit, 0, scenario, target_full)?;
        let max_pos = u8::from(prior > 0) * 2
            + u8::from(scenario.death_dancer > 0)
            + u8::from(scenario.rock_solid > 0)
            + scenario.extra_positive.min(14);
        if max_pos > 0 {
            for pos in 1..=max_pos {
                let x =
                    m.contact_with(&fixed, s.vitals, action, hit, pos, scenario, target_full)?;
                direct.terms.physical = direct.terms.physical.max(x.terms.physical);
                direct.terms.element = direct.terms.element.max(x.terms.element);
            }
        }
        let mut imbue = direct.terms.imbue;
        if s.variable_coat && action.inherits && !hit.uses_unarmed && !hit.fixed_only {
            imbue = imbue.max(max_coat_imbue);
            if hit.motion.element > 0 && imbue > 0 {
                direct.allow_min[1] = true;
            }
            if has_variable_dual_coat {
                let p0 = m.r.param(0x60d7).map_err(|_| Issue::Layout)?;
                let p1 = m.r.param(0x3a73).map_err(|_| Issue::Layout)?;
                direct.dual = direct.dual.max(p0).max(p1).max(1.0);
            }
        }
        let d = &direct;
        if [
            d.rear,
            d.style,
            d.impact,
            d.dual,
            d.skill[0],
            d.skill[1],
            d.terms.physical,
            d.terms.element,
            d.receiver_vuln[0],
            d.receiver_vuln[1],
        ]
        .iter()
        .any(|x| !x.is_finite() || *x < 0.0)
            || d.rear < 1.0
        {
            return Err(Issue::Layout);
        }
        let source = usize::from(hit.uses_unarmed);
        if delta[source] > 100000 {
            return Err(Issue::Range);
        }
        let mut raws = Vec::with_capacity(delta[source] + 1);
        let mut top = Raw::default();
        let mut ordered = true;
        for i in 0..=delta[source] {
            let attack = direct.power.checked_add(i as u32).ok_or(Issue::Range)?;
            let raw = m
                .correction
                .direct_at(hit.motion, attack, imbue, scenario.defense)?;
            ordered &= top.physical <= raw.physical.max(0.0) && top.element <= raw.element.max(0.0);
            top.physical = top.physical.max(raw.physical);
            top.element = top.element.max(raw.element);
            raws.push(top);
        }
        Ok(Self {
            source,
            raws,
            direct,
            ordered,
        })
    }
    #[inline]
    fn score(&self, delta: [usize; 2], bonus: [f32; 2], status: f32) -> u32 {
        let mut d = self.direct;
        d.raw = self.raws[delta[self.source]];
        // Each bonus is counted in one pool per contact. The independent
        // upper includes a full unit for a factor's subtract-one rounding.
        // 1024 binary32 unit roundoffs cover the <128 elementary operations
        // per pool, including the fixed and variable evaluations. See contract.
        let widen = |base: f32, x: f32| {
            let sum = base + x;
            sum + (1.0 + sum) * (512.0 * f32::EPSILON)
        };
        d.terms.physical = widen(d.terms.physical, bonus[0]);
        d.terms.element = widen(d.terms.element, bonus[1]);
        let [a, b] = d.unrounded(status);
        let channel = |x: f32, allow_min: bool| {
            if x >= 1.0 {
                (x as u32).min(999_999)
            } else {
                u32::from(allow_min)
            }
        };
        channel(a, d.allow_min[0]) + channel(b, d.allow_min[1])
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
        let max_coat_imbue = if s.variable_coat {
            COAT.iter().map(|&k| read(k).get(&h.hi)).max().unwrap_or(0)
        } else {
            0
        };
        let has_variable_dual_coat =
            s.variable_coat && COAT[4..].iter().any(|&k| read(k).possible());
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
                max_coat_imbue,
                has_variable_dual_coat,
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
                        max_coat_imbue,
                        has_variable_dual_coat,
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
        Ok(Self {
            hits,
            power,
            damage: read(0x8235),
            core: read(0xe2cd),
            prior,
            death_dancer,
            rock_solid,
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
        status += dd_rs - 1.0;
        let delta = self.power.delta_sealed(&h.hi);
        let (units, elem, c_hi, c_lo) = s.bonus.upper_units(h);
        if units == u32::MAX || units.saturating_add(elem) == u32::MAX {
            return self.hits.len() as u32 * 1_999_998;
        }
        // Exact coupled (ATK, TOTAL_RATE) upper bound: if LAMBDA*A_max + units exceeds
        // the additive scalarization hull c_hi/c_lo, partition [0, A_max] into 16 exact
        // intervals so mutually exclusive high-ATK and high-%-damage builds cannot combine.
        let a_max = delta[0] as u32;
        let use_hi = c_hi < u32::MAX && a_max.saturating_mul(LAMBDA_HI).saturating_add(units) > c_hi;
        let use_lo = c_lo < u32::MAX && a_max.saturating_mul(LAMBDA_LO).saturating_add(units) > c_lo;
        if a_max == 0 || (!use_hi && !use_lo) {
            let bonus = Bonus::units_to_bonus(units, elem);
            return self
                .hits
                .iter()
                .map(|p| p.score(delta, bonus, status))
                .sum();
        }
        const SEGMENTS: u32 = 16;
        let mut best_sum = 0u32;
        for k in 0..SEGMENTS {
            let a_lo = (u64::from(a_max) * u64::from(k) / u64::from(SEGMENTS)) as u32;
            let a_hi = (u64::from(a_max) * u64::from(k + 1) / u64::from(SEGMENTS)) as u32;
            let mut r_hi = units;
            if use_hi {
                r_hi = r_hi.min(c_hi.saturating_sub(a_lo.saturating_mul(LAMBDA_HI)));
            }
            if use_lo {
                r_hi = r_hi.min(c_lo.saturating_sub(a_lo.saturating_mul(LAMBDA_LO)));
            }
            let d_seg = [a_hi as usize, delta[1].min(a_hi as usize)];
            let bonus = Bonus::units_to_bonus(r_hi, elem);
            let seg_sum: u32 = self
                .hits
                .iter()
                .map(|p| p.score(d_seg, bonus, status))
                .sum();
            if seg_sum > best_sum {
                best_sum = seg_sum;
            }
        }
        best_sum
    }
}
