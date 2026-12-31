//! Neutral, authored sequences, pinned to the PC 3.01.01 action bank.
//! One phase may have zero hits, several hits, or two visits to a single slot.
//! Neither an action number nor the order of the animation rows defines a route.
use super::{
    action::{Action, Book, Contact},
    contact::{rate, status_multiplier_for, Scenario},
    direct::Model,
    equipment::Assembly,
    hit::Hit,
    rank::Line,
    vitals::Vitals,
    water::{Cost, History, Tariff},
    Issue, Result,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Schedule {
    Fixed,
    Reaper,
    Ninja,
    Moushin,
    Gouatsu,
    Spin,
    Talons,
    Ren,
    Uzushio,
    Soryu,
}
#[derive(Clone, Copy)]
pub struct Route {
    pub family: u8,
    pub start: u16,
    kind: Schedule,
    /// Only the ordinary version consumes the extra cost term. Variant moves are a separate path.
    ordinary: bool,
    slots: &'static [&'static [u16]],
}
use Schedule::*;
const PAIR: &[u16] = &[0, 1];
const SWORD: &[&[u16]] = &[PAIR; 10];
const WHEEL: &[&[u16]] = &[
    &[],
    &[0],
    &[0],
    &[0],
    &[0],
    &[0],
    &[0],
    &[0],
    &[0],
    &[0],
    &[0],
    &[0],
    &[],
    &[],
    &[],
    &[0, 4],
];
const CLAW: &[&[u16]] = &[&[], &[0, 1, 2, 3], &[], &[0, 1]];
const fn spec(
    family: u8,
    start: u16,
    kind: Schedule,
    ordinary: bool,
    slots: &'static [&'static [u16]],
) -> Route {
    Route {
        family,
        start,
        kind,
        ordinary,
        slots,
    }
}
// The route identity is (weapon family, first action). Keys overlap across banks.
pub const ROUTES: [Route; 16] = [
    spec(0, 25281, Fixed, false, &[&[0, 1, 2]]),
    spec(2, 25036, Fixed, false, &[&[0, 1]]),
    spec(3, 25238, Ninja, true, SWORD),
    spec(3, 25248, Ninja, false, SWORD),
    spec(5, 25292, Gouatsu, true, &[&[], &[1], &[0]]),
    spec(5, 25261, Spin, true, WHEEL),
    spec(5, 25543, Spin, false, WHEEL),
    spec(6, 25192, Reaper, true, &[&[0], &[0], &[0]]),
    spec(9, 25299, Fixed, false, &[&[1, 3, 5, 7]]),
    spec(10, 25599, Moushin, true, &[&[0, 1], &[0, 1]]),
    spec(11, 25198, Soryu, true, &[&[8], &[5, 2, 11], &[8, 11, 10]]),
    spec(11, 25263, Uzushio, true, &[&[2, 2, 3], &[5], &[3, 4]]),
    spec(13, 25191, Talons, true, CLAW),
    spec(13, 25308, Ren, false, CLAW),
    spec(15, 25163, Fixed, false, &[&[0, 1, 2]]),
    spec(15, 25047, Fixed, false, &[&[0, 1, 2, 3]]),
];
impl Route {
    pub fn find(family: u8, start: u16) -> Result<Self> {
        ROUTES
            .into_iter()
            .find(|k| k.family == family && k.start == start)
            .ok_or(Issue::Eligibility)
    }
    pub fn paid(self) -> bool {
        self.kind != Fixed
    }
    pub fn templates(self) -> usize {
        self.slots.iter().map(|s| s.len()).sum()
    }
    pub fn resolve(self, b: &Book) -> Result<Program<'_>> {
        if self.family != b.family {
            return Err(Issue::Conflict);
        }
        let mut phases = Vec::with_capacity(self.slots.len());
        for (i, slots) in self.slots.iter().enumerate() {
            let key = self.start + i as u16;
            if self.kind == Spin && (12..15).contains(&i) {
                phases.push(None);
                continue;
            }
            let mut it = b.actions.iter().filter(|a| a.number == key);
            let action = it.next().ok_or(Issue::Layout)?;
            if it.next().is_some() || self.paid() && (action.trigger < 0 || action.cost <= 0) {
                return Err(Issue::Layout);
            }
            // The sole airborne route in this pinned bank uses the airborne
            // reduction on all three phases, including the finishing phase.
            if self.paid() && action.airborne != (self.kind == Uzushio) {
                return Err(Issue::Layout);
            }
            let hits = slots
                .iter()
                .map(|&j| action.contact(j))
                .collect::<Result<Vec<_>>>()?;
            phases.push(Some(Bound { action, hits }));
        }
        Ok(Program {
            route: self,
            style: b.style,
            phases,
        })
    }
}
struct Bound<'a> {
    action: &'a Action,
    hits: Vec<&'a Contact>,
}
pub struct Program<'a> {
    pub route: Route,
    style: u8,
    phases: Vec<Option<Bound<'a>>>,
}
impl Program<'_> {
    pub(super) fn contacts(&self) -> impl Iterator<Item = (&Action, &Contact)> {
        self.phases
            .iter()
            .flatten()
            .flat_map(|b| b.hits.iter().map(|&h| (b.action, h)))
    }
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        self.phases
            .iter()
            .flatten()
            .filter(|x| !x.hits.is_empty())
            .map(|x| x.action)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Visit {
    phase: u8,
    ticks: Option<u16>,
    carry: u16,
    early: bool,
}
impl Visit {
    fn one(phase: u8) -> Self {
        Self {
            phase,
            ticks: None,
            carry: 0,
            early: false,
        }
    }
    fn timed(phase: u8, ticks: u16, carry: u16, early: bool) -> Self {
        Self {
            phase,
            ticks: Some(ticks),
            carry,
            early,
        }
    }
}
impl Schedule {
    /// The supplied clock and admitted input schedule mirror the independently
    /// replayed held routes. A finisher may be admitted on a negative balance.
    fn walk(self, mut run: impl FnMut(Visit) -> Result<bool>) -> Result<()> {
        let one = Visit::one;
        let timed = Visit::timed;
        match self {
            Fixed => {
                run(one(0))?;
            }
            Reaper => {
                let mut phase = 0;
                while run(one(phase))? {
                    phase = if phase == 1 { 2 } else { 1 };
                }
            }
            Moushin => {
                if run(one(0))? {
                    while run(one(1))? {}
                }
            }
            Ninja => {
                for phase in [0, 1, 2, 3, 4, 5, 6, 5, 6]
                    .into_iter()
                    .chain([7, 8].into_iter().cycle())
                {
                    if !run(one(phase))? {
                        break;
                    }
                }
                run(one(9))?;
            }
            Gouatsu => {
                if run(timed(0, 13, 0, true))? {
                    while run(timed(1, 33, 0, true))? {}
                }
                run(one(2))?;
            }
            Spin => {
                let durations = [9, 62, 30, 28, 25, 23, 20, 20, 19, 19, 18, 18];
                for (j, ticks) in durations.into_iter().enumerate() {
                    let carry = match j {
                        0 | 1 => 0,
                        2 | 3 => 2,
                        _ => 1,
                    };
                    if !run(timed(j as u8, ticks - carry, carry, false))? {
                        break;
                    }
                }
                run(Visit {
                    carry: 1,
                    ..one(15)
                })?;
            }
            Talons | Ren => {
                let mut alive = run(one(0))?;
                let mut i = 0usize;
                while alive {
                    let (a, b) = if self == Ren {
                        (
                            [50, 42, 38, 33, 29, 26, 24, 23][i.min(7)],
                            if i < 7 { 4 } else { 2 },
                        )
                    } else {
                        (50, 4)
                    };
                    alive = run(timed(1, a, 0, false))? && run(timed(2, b, 0, false))?;
                    i += 1;
                }
                run(one(3))?;
            }
            Uzushio => {
                if run(one(0))? {
                    while run(one(1))? {}
                }
                run(one(2))?;
            }
            Soryu => {
                let mut step = 0;
                while run(one(step))? {
                    step ^= 1;
                }
                run(one(2))?;
            }
        }
        Ok(())
    }
}

// Latching uses the balance at entry. Some moves pay one or two ticks
// of the previous continuous drain before arming the next debit.
#[derive(Clone, Copy, Debug)]
struct Balance {
    ki: f32,
    previous: f32,
    ticks: u32,
}
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub phase: u8,
    pub before: f32,
    pub cost: f32,
    pub after: f32,
    pub per: f32,
    pub carry: u16,
    pub ticks: u16,
    pub hits: [Hit; 4],
    pub count: usize,
}
const ZERO: Hit = Hit {
    physical: 0,
    element: 0,
};
impl Balance {
    fn charge(&mut self, visit: Visit, cost: f32, duration: i16) -> Result<(u16, f32)> {
        let before = self.ki;
        let rate = cost / f32::from(duration.unsigned_abs().max(1));
        let t = visit.ticks.unwrap_or(duration.max(1) as u16);
        if !(rate > 0.0 && rate.is_finite()) || visit.carry > 0 && self.previous <= 0.0 {
            return Err(Issue::Range);
        }
        let mut n = visit.carry;
        for _ in 0..visit.carry {
            self.ki -= self.previous;
        }
        self.previous = if duration < 0 { rate } else { 0.0 };
        let mut rest = cost;
        for _ in 0..t {
            // Do not replace an ordered binary32 debit with a single product.
            if duration < 0 {
                self.ki -= rate;
            } else {
                let due = rate.min(rest);
                self.ki -= due;
                rest -= due;
            }
            n += 1;
            if visit.early && self.ki <= 0.0 {
                break;
            }
        }
        self.ticks += u32::from(n);
        if self.ticks > 20000
            || !self.ki.is_finite()
            || self.ki >= before
            || duration >= 0 && self.ki < -1000.0
        {
            return Err(Issue::Range);
        }
        Ok((n, rate))
    }
}
pub struct Series<'a> {
    pub program: Program<'a>,
    pub model: Model<'a>,
    pub tariff: &'a Tariff,
    pub scenario: Scenario,
}
impl Series<'_> {
    /// A neutral replay does not infer a distinct-art event from a translated
    /// move name. No prior stacks or between-hit awards on this branch.
    /// Verified PC 3.1.1.0 `receiver-scenarios.md`: Target Unscathed (0x8039)
    /// applies only on the first hit when the target begins at full HP, and
    /// turns off on hits 2..N once damage has been dealt.
    pub fn trace(
        &self,
        a: &Assembly,
        v: Vitals,
        limit: u32,
        mut observe: impl FnMut(Step),
    ) -> Result<Line> {
        let route = self.program.route;
        if a.weapon.family != route.family || a.style != self.program.style || v.ki == 0 {
            return Err(Issue::Eligibility);
        }
        let tariff = Cost::new(
            self.tariff,
            &a.groups,
            v.agility,
            a.style == 1,
            route.kind == Uzushio,
        );
        let ordinary = if route.ordinary {
            1.0 - rate(&a.groups, 0xe947)
        } else {
            1.0
        };
        let history = History::new(&a.groups, 0)?;
        let (status, positive) =
            status_multiplier_for(self.model.r, self.model.actor, a, 0, self.scenario)?;
        let maximum = v.ki as f32;
        let mut balance = Balance {
            ki: maximum,
            previous: 0.0,
            ticks: 0,
        };
        let mut score = Line {
            hp: v.hp,
            agility: v.agility,
            defense: v.defense,
            ..Line::default()
        };
        let mut cache: [Option<[Hit; 4]>; 16] = [None; 16];
        let mut phases = 0;
        let mut target_unscathed = self.scenario.target_full_hp;
        route.kind.walk(|visit| {
            phases += 1;
            if phases > 2048 {
                return Err(Issue::Range);
            }
            let slot = usize::from(visit.phase);
            let bound = self
                .program
                .phases
                .get(slot)
                .and_then(Option::as_ref)
                .ok_or(Issue::Layout)?;
            let act = bound.action;
            let before = balance.ki;
            let (cost, ticks, per) = if route.paid() {
                let cost = tariff.latch(
                    self.model.r,
                    self.tariff,
                    history,
                    act.cost as u16,
                    before / maximum,
                    ordinary,
                )?;
                let (ticks, per) = balance.charge(visit, cost, act.duration)?;
                (cost, ticks, per)
            } else {
                (0.0, 0, 0.0)
            };
            let count = bound.hits.len();
            if count > 4 {
                return Err(Issue::Layout);
            }
            let hits = if !target_unscathed {
                if let Some(h) = cache[slot] {
                    h
                } else {
                    let mut hits = [ZERO; 4];
                    for (dst, hit) in hits.iter_mut().zip(&bound.hits) {
                        *dst = self
                            .model
                            .contact_with(a, v, act, hit, positive, self.scenario, false)?
                            .settle(status)?;
                    }
                    cache[slot] = Some(hits);
                    hits
                }
            } else {
                let mut hits = [ZERO; 4];
                for (dst, hit) in hits.iter_mut().zip(&bound.hits) {
                    let settled = self
                        .model
                        .contact_with(
                            a,
                            v,
                            act,
                            hit,
                            positive,
                            self.scenario,
                            target_unscathed,
                        )?
                        .settle(status)?;
                    if settled.total() > 0 && !self.scenario.compat_keep_target_full {
                        target_unscathed = false;
                    }
                    *dst = settled;
                }
                hits
            };
            for h in &hits[..count] {
                let value = u32::try_from(h.total()).map_err(|_| Issue::Range)?;
                score.hits += 1;
                if score.hits > 2048 {
                    return Err(Issue::Range);
                }
                score.total = score.total.checked_add(value).ok_or(Issue::Range)?;
                if score.hits == 1 {
                    score.first = value;
                }
                if score.hits <= 6 {
                    score.six = score.total;
                }
                if score.hits <= limit {
                    score.window = score.total;
                }
            }
            observe(Step {
                phase: visit.phase,
                before,
                cost,
                after: balance.ki,
                per,
                carry: visit.carry,
                ticks,
                hits,
                count,
            });
            Ok(balance.ki > 0.0)
        })?;
        if score.hits == 0 {
            return Err(Issue::Layout);
        }
        if score.hits < limit {
            score.window = 0;
        }
        Ok(score)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn order(kind: Schedule, start: usize) -> Result<Vec<u8>> {
        let mut seen = Vec::new();
        kind.walk(|s| {
            seen.push(s.phase);
            if seen.len() > 32 {
                return Err(Issue::Range);
            }
            Ok(seen.len() < start)
        })?;
        Ok(seen)
    }
    #[test]
    fn keys_are_scoped_and_preserve_contact_multiplicity() -> Result<()> {
        use std::collections::BTreeSet;
        let mut set = BTreeSet::new();
        for r in ROUTES {
            assert!(set.insert((r.family, r.start)));
            assert!(r.slots.len() <= 16 && r.slots.iter().all(|s| s.len() <= 4));
            assert!(r.templates() >= 2);
        }
        assert_eq!(ROUTES.iter().filter(|r| r.paid()).count(), 11);
        assert_eq!(Route::find(11, 25263)?.slots[0], &[2, 2, 3]);
        assert_eq!(Route::find(11, 25198)?.slots[1], &[5, 2, 11]);
        assert!(Route::find(2, 25263).is_err());
        Ok(())
    }
    #[test]
    fn required_finishers_and_loop_order() -> Result<()> {
        for (kind, want) in [
            (Ninja, 9),
            (Spin, 15),
            (Gouatsu, 2),
            (Talons, 3),
            (Ren, 3),
            (Soryu, 2),
            (Uzushio, 2),
        ] {
            assert_eq!(order(kind, 1)?, [0, want]);
        }
        assert_eq!(
            order(Ninja, 13)?,
            [0, 1, 2, 3, 4, 5, 6, 5, 6, 7, 8, 7, 8, 9]
        );
        assert_eq!(order(Reaper, 5)?, [0, 1, 2, 1, 2]);
        assert_eq!(order(Moushin, 3)?, [0, 1, 1]);
        assert_eq!(order(Talons, 4)?, [0, 1, 2, 1, 3]);
        assert_eq!(order(Spin, 23)?, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 15]);
        assert_eq!(order(Fixed, 1)?, [0]);
        Ok(())
    }
    #[test]
    fn discrete_debit_carry_and_limits() -> Result<()> {
        let mut balance = Balance {
            ki: 1350.0,
            previous: 0.0,
            ticks: 0,
        };
        let (n, rate) = balance.charge(Visit::one(0), 136.0, 5)?;
        assert_eq!((n, rate, balance.ki), (5, 27.2, 1214.0002));
        balance.ki = 20.0;
        balance.charge(Visit::timed(1, 2, 0, false), 100.0, -50)?;
        assert_eq!(balance.ki, 16.0);
        balance.charge(Visit::timed(2, 2, 2, false), 200.0, -50)?;
        assert_eq!(balance.ki, 4.0);
        let (n, _) = balance.charge(Visit::timed(3, 30, 0, true), 100.0, -50)?;
        assert_eq!((n, balance.ki), (2, 0.0));
        assert!(balance.charge(Visit::one(4), 0.0, 0).is_err());
        Ok(())
    }
}
