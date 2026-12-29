//! Upper envelopes for one contact or a fixed, authored contact list.
//! No monotonicity assumption about attack, defense correction or a grade.
use super::{
    action::{Action, Contact},
    contact::Raw,
    curves::Read,
    direct::{Direct, Model},
    partition::{Hull, Shape, Value, FLAT},
    rank::Trial,
    search::Engine,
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
        let mut specific = vec![if s.fixed.style == 0 { 0xf919 } else { 0x052d }, 0x8c47];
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
}
struct Packet {
    source: usize,
    raws: Vec<Raw>,
    direct: Direct,
    ordered: bool,
}
impl Packet {
    fn build(
        s: &Shape,
        m: &Model<'_>,
        action: &Action,
        hit: &Contact,
        delta: [usize; 2],
        prior: u8,
    ) -> Result<Self> {
        let mut fixed = s.fixed.clone();
        for &key in &s.bonus.omit {
            fixed.groups.omit(key);
        }
        let mut direct = m.contact(&fixed, s.vitals, action, hit, 0)?;
        if prior > 0 {
            for pos in 1..=2 {
                let x = m.contact(&fixed, s.vitals, action, hit, pos)?;
                direct.terms.physical = direct.terms.physical.max(x.terms.physical);
                direct.terms.element = direct.terms.element.max(x.terms.element);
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
                .direct(hit.motion, attack, direct.terms.imbue)?;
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
        let channel = |x: f32| {
            if x > 0.0 {
                (x as u32).clamp(1, 999999)
            } else {
                0
            }
        };
        channel(a) + channel(b)
    }
}
pub(super) struct Packets {
    hits: Vec<Packet>,
    power: Power,
    damage: Read,
    core: Read,
    prior: u8,
}
impl Packets {
    pub fn build(e: &Engine<'_>, s: &Shape, h: &Hull) -> Result<Self> {
        let power = Power::new(s);
        let whole = s.conditional(h);
        let h = &whole;
        let delta = power.delta(&h.hi);
        let prior = e.trial.prior();
        let mut hits = Vec::new();
        match &e.trial {
            Trial::Contact {
                model, action, hit, ..
            } => hits.push(Packet::build(s, model, action, hit, delta, prior)?),
            Trial::Series(series) if !series.program.route.paid() => {
                for (action, hit) in series.program.contacts() {
                    hits.push(Packet::build(s, &series.model, action, hit, delta, 0)?);
                }
            }
            Trial::Series(_) | Trial::Water(_) => return Err(Issue::Eligibility),
        }
        if hits.is_empty() || hits.len() > 6 {
            return Err(Issue::Layout);
        }
        let read = |k| Read::new(&s.fixed, &s.axes, k);
        if read(0xb556).get(&h.hi) > 1000 {
            return Err(Issue::Unsupported);
        }
        Ok(Self {
            hits,
            power,
            damage: read(0x8235),
            core: read(0xe2cd),
            prior,
        })
    }
    pub fn ordered(&self) -> bool {
        self.hits.iter().all(|x| x.ordered)
    }
    #[inline]
    pub fn upper(&self, s: &Shape, h: &Hull) -> u32 {
        let augmented;
        let h = if s.secondary.is_some() {
            augmented = s.conditional(h);
            &augmented
        } else {
            h
        };
        let status = if self.prior > 0 && self.damage.raw(&h.hi).is_some() {
            History::multiplier(self.prior, self.core.get(&h.hi) as f32 * 0.001)
        } else {
            1.0
        };
        let delta = self.power.delta(&h.hi);
        let bonus = s.bonus.upper(h);
        if !bonus[1].is_finite() {
            return self.hits.len() as u32 * 1_999_998;
        }
        self.hits
            .iter()
            .map(|p| p.score(delta, bonus, status))
            .sum()
    }
}
