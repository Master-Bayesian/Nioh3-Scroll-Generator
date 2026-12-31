//! Paid Water Sword trace. Full HP and Ki, facing a fixed neutral target. No
//! regeneration, borrowed statuses, missed contacts or repeated awards for one art.
use super::{
    contact::{has, rate, Condition, Modifiers, Motion, Raw},
    direct::Direct,
    equipment::Assembly,
    groups::Groups,
    hit::{Correction, Hit},
    profile::Actor,
    vitals::{grade, Vitals},
    Issue, Result,
};
use crate::{
    catalog::{long, word},
    resources::float,
    Resources,
};

const RAW_COST: [u16; 10] = [200, 70, 80, 70, 80, 70, 80, 70, 80, 200];
const PAIRS: [[(u16, u16); 2]; 10] = [
    [(18, 13), (14, 10)],
    [(9, 8), (9, 8)],
    [(10, 8), (10, 8)],
    [(11, 8), (10, 8)],
    [(10, 8), (11, 8)],
    [(12, 9), (10, 8)],
    [(10, 8), (12, 9)],
    [(12, 11), (11, 9)],
    [(11, 9), (12, 11)],
    [(22, 17), (26, 21)],
];
const RATES: [u16; 9] = [1042, 1084, 1126, 1168, 1210, 1252, 1294, 1336, 1420];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct History {
    stacks: u8,
    seen: u8,
    damage: bool,
    cost: bool,
}
impl History {
    pub fn new(g: &Groups, distinct_prior: u8) -> Result<Self> {
        if distinct_prior > 9 {
            return Err(Issue::Range);
        }
        let damage = has(g, 0x8235);
        let cost = has(g, 0xd227);
        Ok(Self {
            stacks: if damage || cost { distinct_prior } else { 0 },
            seen: 0,
            damage,
            cost,
        })
    }
    pub fn damage_stacks(&self) -> u8 {
        if self.damage {
            self.stacks
        } else {
            0
        }
    }
    pub fn cost_stacks(&self) -> u8 {
        if self.cost {
            self.stacks
        } else {
            0
        }
    }
    pub fn coefficient(&self, core: f32) -> f32 {
        Self::multiplier(self.damage_stacks(), core)
    }
    pub(super) fn multiplier(count: u8, core: f32) -> f32 {
        if count == 0 {
            1.0
        } else {
            (f32::from(RATES[usize::from(count - 1)]) * 0.001) * (1.0 + core)
        }
    }
    fn after_contact(&mut self, phase: u8) {
        let art = if (3..=8).contains(&phase) { 2 } else { 1 };
        if (self.damage || self.cost) && self.seen & art == 0 {
            self.seen |= art;
            self.stacks = (self.stacks + 1).min(9);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sequence {
    phase: u8,
    extended: bool,
}
impl Sequence {
    fn next(self, upgraded: bool, exhausted: bool) -> Option<Self> {
        if self.phase == 9 {
            return None;
        }
        let phase = match (exhausted, self.phase) {
            (true, _) => 9,
            (_, 2) if !upgraded => 1,
            (_, 6) if !self.extended => 5,
            (_, 8) => 7,
            _ => self.phase + 1,
        };
        Some(Self {
            phase,
            extended: self.extended || self.phase == 6,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Tariff {
    minimum: f32,
    heart: f32,
    thresholds: [f32; 3],
    agility: [f32; 5],
    history: [f32; 9],
}
impl Tariff {
    pub fn read(r: &Resources) -> Result<Self> {
        let get = |key| r.param(key).map_err(|_| Issue::Layout);
        let mut history = [0.0; 9];
        for row in r
            .system_params
            .rows()
            .iter()
            .filter(|row| word(row.as_slice(), 8) == 0xf36)
        {
            let n = long(row, 0) as usize;
            if !(1..=9).contains(&n) || row[10] != 0 {
                return Err(Issue::Layout);
            }
            history[n - 1] = float(row, 4);
        }
        if history
            .iter()
            .any(|x| !x.is_finite() || *x <= 0.0 || *x >= 1.0)
        {
            return Err(Issue::Layout);
        }
        Ok(Self {
            minimum: get(0xfd4a)?,
            heart: get(0xfeb9)? * 0.01,
            thresholds: [get(0x3312)?, get(0x5a3b)?, get(0x4a39)?],
            agility: [
                get(0x322f)?,
                get(0x82b4)?,
                get(0xaa4e)?,
                get(0x254e)?,
                get(0xc35d)?,
            ],
            history,
        })
    }
    fn agility(&self, agility: u32, unlocked: bool) -> f32 {
        let x = agility as f32;
        let [a, b, c] = self.thresholds;
        let i = if unlocked && x >= a {
            0
        } else if x >= b {
            1
        } else if x >= c {
            2
        } else if x > 0.0 {
            3
        } else {
            4
        };
        self.agility[i]
    }
}

pub(super) struct Cost {
    fixed: f32,
    general: f32,
    history: bool,
    tail: f32,
    ki_rank: Option<u32>,
    agility: f32,
}
impl Cost {
    pub(super) fn new(t: &Tariff, g: &Groups, agility: u32, ninja: bool, airborne: bool) -> Self {
        let mut general = 1.0 - (rate(g, 0x30a6) + rate(g, 0xbe59));
        if airborne {
            general *= 1.0 - rate(g, 0x9932);
        }
        general *= 1.0 - rate(g, if ninja { 0x83ab } else { 0x0fb2 });
        general *= 1.0 - rate(g, 0x0bf9);
        general *= 1.0 + rate(g, 0x5592);
        let history = has(g, 0x7618);
        let tail = if has(g, 0xecc5) { 1.0 - t.heart } else { 1.0 };
        Self {
            general,
            history,
            fixed: 1.0 - rate(g, 0x4298),
            tail,
            ki_rank: g.lookup(0x2eb6),
            agility: t.agility(agility, has(g, 0x4329)),
        }
    }
    pub(super) fn latch(
        &self,
        r: &Resources,
        t: &Tariff,
        state: History,
        raw: u16,
        fraction: f32,
        ordinary: f32,
    ) -> Result<f32> {
        let mut v = self.general;
        if self.history {
            v *= 1.0 - t.history[usize::from(state.damage_stacks().clamp(1, 9) - 1)];
        }
        v *= self.fixed;
        v *= ordinary;
        v *= self.tail;
        if let Some(rank) = self.ki_rank {
            let x = ((1.0 - fraction) * 100.0) as u32;
            v *= 1.0 - grade(r, 0xb3a8, x, rank)? / 100.0;
        }
        let cost = (v.max(t.minimum) * self.agility) * f32::from(raw);
        if !cost.is_finite() || cost <= 0.0 {
            return Err(Issue::Range);
        }
        Ok(cost)
    }
}
fn debit(mut ki: f32, amount: f32, closing: bool) -> f32 {
    if !closing {
        return ki - amount;
    }
    let tick = amount / 3.0;
    let mut left = amount;
    for _ in 0..4 {
        if left <= tick {
            return ki - left;
        }
        ki -= tick;
        left -= tick;
    }
    ki
}
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub phase: u8,
    pub before: f32,
    pub cost: f32,
    pub after: f32,
    pub hits: [Hit; 2],
    pub stacks: [u8; 2],
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultLine {
    pub first: u32,
    pub six: u32,
    pub hits: u32,
    pub total: u32,
    pub ending_stacks: u8,
}
pub struct Water<'a> {
    pub r: &'a Resources,
    pub actor: &'a Actor,
    pub correction: &'a Correction,
    pub tariff: &'a Tariff,
    pub upgraded: bool,
    pub prior: u8,
}
impl Water<'_> {
    pub fn score(&self, a: &Assembly, v: Vitals) -> Result<ResultLine> {
        self.trace(a, v, |_| {})
    }
    pub fn trace(
        &self,
        a: &Assembly,
        v: Vitals,
        mut observe: impl FnMut(Step),
    ) -> Result<ResultLine> {
        if a.weapon.family != 2 || a.style != 0 || v.ki == 0 {
            return Err(Issue::Eligibility);
        }
        let modifiers = Modifiers::prepare(
            self.r,
            self.actor,
            a,
            v,
            Condition {
                hell_weapon: a.weapon.crucible,
                ..Condition::WATER
            },
        )?;
        let side_factors = [
            modifiers.side_factor(self.r, false)?,
            modifiers.side_factor(self.r, true)?,
        ];
        let outgoing = |second: bool| -> Result<_> {
            let side = modifiers.clone().side(second);
            let base = side.at(self.r, 0)?;
            if side.dynamic() {
                Ok([base, side.at(self.r, 1)?, side.at(self.r, 2)?])
            } else {
                Ok([base; 3])
            }
        };
        let terms = [outgoing(false)?, outgoing(true)?];
        let impact = if a.weapon.impact == 2 { 0.8 } else { 1.0 };
        let enhanced = self.r.param(0xb6ec).map_err(|_| Issue::Layout)?;
        let imbue = terms[0][0].imbue;
        let mut raws = [[Raw::default(); 2]; 10];
        for (pair, src) in raws.iter_mut().zip(PAIRS) {
            for (dest, (physical, element)) in pair.iter_mut().zip(src) {
                *dest = self
                    .correction
                    .direct(Motion { physical, element }, a.attack, imbue)?;
            }
        }
        let mut state = History::new(&a.groups, self.prior)?;
        let core = rate(&a.groups, 0xe2cd);
        let cost = Cost::new(self.tariff, &a.groups, v.agility, false, false);
        let ordinary = 1.0 - rate(&a.groups, 0xe947);
        let mut seq = Sequence::default();
        let maximum = v.ki as f32;
        let mut ki = maximum;
        let mut result = ResultLine::default();
        for _ in 0..1024 {
            let before = ki;
            let phase = seq.phase;
            let due = cost.latch(
                self.r,
                self.tariff,
                state,
                RAW_COST[usize::from(phase)],
                ki / maximum,
                ordinary,
            )?;
            ki = debit(ki, due, phase == 9);
            let mut hits = [Hit {
                physical: 0,
                element: 0,
            }; 2];
            let mut stacks = [0; 2];
            for (j, raw) in raws[usize::from(phase)].iter().enumerate() {
                stacks[j] = state.damage_stacks();
                let positive =
                    u8::from(state.damage_stacks() > 0) + u8::from(state.cost_stacks() > 0);
                let side = usize::from(phase & 1) ^ j;
                let boosted = match a.weapon.enhanced {
                    0x98cf => true,
                    0x2e74 => (3..=8).contains(&phase),
                    _ => false,
                };
                let (raw_ph, raw_el) = PAIRS[usize::from(phase)][j];
                let direct = Direct {
                    raw: *raw,
                    terms: terms[side][usize::from(positive)],
                    impact,
                    style: 1.0,
                    rear: 1.0,
                    dual: side_factors[side],
                    skill: [if boosted { enhanced } else { 1.0 }; 2],
                    receiver_vuln: [1.0, 1.0],
                    allow_min: [raw_ph > 0, raw_el > 0 && modifiers.coating.is_some()],
                    power: a.attack,
                    enhanced: boosted,
                };
                let hit = direct.settle(state.coefficient(core))?;
                hits[j] = hit;
                state.after_contact(phase);
                result.hits += 1;
                result.total = result
                    .total
                    .checked_add(hit.total() as u32)
                    .ok_or(Issue::Range)?;
                if result.hits == 1 {
                    result.first = result.total;
                }
                if result.hits <= 6 {
                    result.six = result.total;
                }
            }
            observe(Step {
                phase,
                before,
                cost: due,
                after: ki,
                hits,
                stacks,
            });
            match seq.next(self.upgraded, ki <= 0.0) {
                Some(next) => seq = next,
                None => {
                    result.ending_stacks = state.damage_stacks();
                    return Ok(result);
                }
            }
        }
        Err(Issue::Range)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn core_needs_an_active_status_and_cannot_award_itself() {
        let mut h = History {
            stacks: 0,
            seen: 0,
            damage: true,
            cost: false,
        };
        assert_eq!(h.coefficient(0.2), 1.0);
        for (phase, n) in [(0, 1), (0, 1), (1, 1), (2, 1), (3, 2), (8, 2), (9, 2)] {
            h.after_contact(phase);
            assert_eq!(h.damage_stacks(), n);
            assert_eq!(h.cost_stacks(), 0);
        }
        assert!((h.coefficient(0.2) - 1.3008).abs() < 1e-6);
        h = History {
            stacks: 8,
            seen: 0,
            damage: true,
            cost: true,
        };
        h.after_contact(0);
        h.after_contact(3);
        assert_eq!(h.damage_stacks(), 9);
        assert!((h.coefficient(0.2) - 1.704).abs() < 1e-6);
        h.damage = false;
        assert_eq!(h.cost_stacks(), 9);
        assert_eq!(h.coefficient(0.2), 1.0);
    }
    #[test]
    fn exhaustion_goes_to_finisher_once_even_when_early() -> Result<()> {
        let mut q = Sequence::default();
        for x in [0, 1, 2, 3, 4, 5, 6, 5, 6, 7, 8, 7, 8] {
            assert_eq!(q.phase, x);
            let fin = q.next(true, true).ok_or(Issue::Range)?;
            assert_eq!(fin.phase, 9);
            assert_eq!(fin.next(true, true), None);
            q = q.next(true, false).ok_or(Issue::Range)?;
        }
        assert_eq!(
            Sequence {
                phase: 2,
                extended: false
            }
            .next(false, false)
            .ok_or(Issue::Range)?
            .phase,
            1
        );
        assert_eq!(debit(-9.999981, 136.0, true), -145.99997);
        Ok(())
    }
}
