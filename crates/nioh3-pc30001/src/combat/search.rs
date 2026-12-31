//! Bind a supported action to one immutable bag. The model only receives local
//! physical row numbers from the current read-only snapshot.
use super::{
    action::{is_bare_handed, style},
    equipment::{Assembly, Builder, Family, Gear, Outfit, Skipped},
    groups::{LockedSet, Omission, Reward, TierId, REDUCTION},
    rank::{Line, Trial},
    solver::{Domain, Execution, Mark, Plan, Report, EMPTY, SLOTS},
    tables::Tables,
    vitals::Vitals,
    Issue, Result,
};
use crate::catalog::{long, word};
use std::cmp::Reverse;

pub type References = [Option<u16>; 30];
#[derive(Clone, Debug)]
pub struct Entry {
    pub gear: Gear,
    pub slots: u32,
}
impl Entry {
    pub fn fits(&self, pos: usize) -> bool {
        pos < 30 && self.slots & (1 << pos) != 0
    }
    pub fn known(&self) -> bool {
        !self
            .gear
            .omissions
            .iter()
            .flatten()
            .any(|s| *s != Skipped::EmptyTail)
    }
    fn allowed(&self, pos: usize, cap: Option<u16>) -> bool {
        // Legal unpermitted items may be equipped (base stats only; native 0x314F80/0x316354
        // suppress their affixes and set membership). Keep them in the exact search domain.
        self.fits(pos) && self.known() && cap.is_none_or(|m| self.gear.reinforcement <= m)
    }
    fn mark(&self, t: &Tables) -> Mark {
        let g = &self.gear;
        if !g.permitted {
            return Mark::default();
        }
        let mut mark = Mark {
            reduced: g.lines().any(|(key, _)| key == REDUCTION),
            ..Mark::default()
        };
        if g.level == 0 {
            return mark;
        }
        if let Some(row) = t.set(g.marker) {
            if long(row, 16) == 0 {
                mark.side = g.marker;
            } else if (0..7).any(|i| word(row, 24 + 4 * i) == g.id) {
                mark.side = g.marker;
                mark.member = g.id;
                mark.plus = g.plus;
            }
        }
        mark
    }
}
#[derive(Clone, Debug, Default)]
pub struct Bag {
    pub active: References,
    pub entries: Vec<Entry>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadCap {
    #[default]
    Unlimited,
    NoOverload,
    AgilityB,
    AgilityA,
}
impl LoadCap {
    pub const fn min_agility(self) -> u32 {
        match self {
            Self::Unlimited => 0,
            Self::NoOverload => 20,
            Self::AgilityB => 50,
            Self::AgilityA => 80,
        }
    }
    pub const fn active(self) -> bool {
        !matches!(self, Self::Unlimited)
    }
    pub const fn satisfies(self, weight: u32, capacity: u32, agility: u32) -> bool {
        match self {
            Self::Unlimited => true,
            Self::NoOverload => weight <= capacity && agility >= 20,
            Self::AgilityB => weight <= capacity && agility >= 50,
            Self::AgilityA => weight <= capacity && agility >= 80,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToughnessCap {
    #[default]
    Unlimited,
    GradeB,
    GradeA,
    GradeAA,
}
impl ToughnessCap {
    pub const fn active(self) -> bool {
        !matches!(self, Self::Unlimited)
    }
    pub const fn min_toughness(self) -> u32 {
        match self {
            Self::Unlimited => 0,
            Self::GradeB => 130,
            Self::GradeA => 260,
            Self::GradeAA => 320,
        }
    }
    pub const fn requires_unlock(self) -> bool {
        matches!(self, Self::GradeAA)
    }
    pub const fn satisfies(self, toughness: u32, grade: u8) -> bool {
        match self {
            Self::Unlimited => true,
            Self::GradeB => toughness >= 130 && grade <= 2,
            Self::GradeA => toughness >= 260 && grade <= 1,
            Self::GradeAA => toughness >= 320 && grade == 0,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    pub weapon: Option<u16>,
    pub different_cores: bool,
    pub freeze_cores: bool,
    pub keep_worn: bool,
    pub cap: Option<u16>,
    pub load_cap: LoadCap,
    pub toughness_cap: ToughnessCap,
    pub locked_sets: Vec<LockedSet>,
}
#[derive(Clone, Copy, Debug)]
pub struct Baseline {
    pub style: u8,
    pub hand: usize,
    pub changed_weapon: bool,
    pub key: Plan,
}
impl Baseline {
    pub fn position(&self, slot: usize) -> usize {
        if slot < 11 {
            slot + 11 * usize::from(self.style)
        } else {
            22 + slot - 11
        }
    }
}
impl Bag {
    pub fn get(&self, id: u16) -> Result<&Entry> {
        self.entries.get(usize::from(id)).ok_or(Issue::Eligibility)
    }
    pub fn check(&self) -> Result<()> {
        if self.entries.len() >= usize::from(EMPTY) {
            return Err(Issue::Range);
        }
        for (pos, &id) in self.active.iter().enumerate() {
            if let Some(id) = id {
                let row = self.get(id)?;
                if !row.fits(pos) {
                    return Err(Issue::Conflict);
                }
                if !row.known() {
                    return Err(Issue::Unsupported);
                }
                let start = if pos >= 22 { 22 } else { pos / 11 * 11 };
                if self.active[start..pos].contains(&Some(id)) {
                    return Err(Issue::Conflict);
                }
            }
        }
        Ok(())
    }
    pub fn weapons(&self, family: u8, cap: Option<u16>) -> Result<Vec<u16>> {
        let base = usize::from(style(family)?) * 11;
        if is_bare_handed(family) {
            return Ok(Vec::new());
        }
        let mut ids = Vec::new();
        for (i, row) in self.entries.iter().enumerate() {
            if !row.gear.weapon.is_some_and(|w| w.family == family) {
                continue;
            }
            let id = u16::try_from(i).map_err(|_| Issue::Range)?;
            if (base..base + 2).any(|j| self.active[j] == Some(id) || row.allowed(j, cap)) {
                ids.push(id);
            }
        }
        Ok(ids)
    }
    pub fn baseline(&self, family: u8, policy: &Policy) -> Result<Baseline> {
        self.check()?;
        let style = style(family)?;
        let start = 11 * usize::from(style);
        let pair = &self.active[start..start + 2];
        if is_bare_handed(family) {
            if policy.weapon.is_some() {
                return Err(Issue::Eligibility);
            }
            let hand = pair.iter().position(Option::is_none).unwrap_or(0);
            let mut b = Baseline {
                style,
                hand,
                changed_weapon: pair[hand].is_some(),
                key: [EMPTY; SLOTS],
            };
            for i in 0..SLOTS {
                b.key[i] = self.active[b.position(i)].unwrap_or(EMPTY);
            }
            b.key[hand] = EMPTY;
            return Ok(b);
        }
        let choices = self.weapons(family, policy.cap)?;
        let held = pair.iter().flatten().copied().find(|v| choices.contains(v));
        let hand = policy
            .weapon
            .or(held)
            .and_then(|id| pair.iter().position(|v| *v == Some(id)))
            .or_else(|| held.and_then(|id| pair.iter().position(|v| *v == Some(id))))
            .or_else(|| pair.iter().position(Option::is_none))
            .unwrap_or(1);
        let selected = policy
            .weapon
            .or(held)
            .or_else(|| {
                choices
                    .iter()
                    .copied()
                    .filter(|&id| self.entries[usize::from(id)].fits(start + hand))
                    .max_by_key(|&id| {
                        let g = &self.entries[usize::from(id)].gear;
                        (g.reinforcement, g.level, Reverse(id))
                    })
            })
            .ok_or(Issue::Eligibility)?;
        if !choices.contains(&selected) || !self.get(selected)?.fits(start + hand) {
            return Err(Issue::Eligibility);
        }
        let mut b = Baseline {
            style,
            hand,
            changed_weapon: pair[hand] != Some(selected),
            key: [EMPTY; SLOTS],
        };
        for i in 0..SLOTS {
            b.key[i] = self.active[b.position(i)].unwrap_or(EMPTY);
        }
        b.key[hand] = selected;
        Ok(b)
    }
    pub fn domain(&self, t: &Tables, family: u8, b: Baseline, policy: &Policy) -> Result<Domain> {
        let bare = is_bare_handed(family);
        let mut slots: [Vec<u16>; SLOTS] = std::array::from_fn(|_| Vec::new());
        let mut marks = Vec::with_capacity(self.entries.len());
        for (i, row) in self.entries.iter().enumerate() {
            let id = u16::try_from(i).map_err(|_| Issue::Range)?;
            let mut mark = row.mark(t);
            mark.attacks = !bare
                && row.gear.weapon.is_some_and(|w| w.family == family)
                && policy.weapon.is_none_or(|x| x == id);
            let conflicts_yin = if policy.different_cores && (row.fits(22) || row.fits(23)) {
                mark.core_kind = Some(row.gear.id);
                self.active[24..]
                    .iter()
                    .flatten()
                    .any(|&idx| self.entries[usize::from(idx)].gear.id == row.gear.id)
            } else {
                false
            };
            marks.push(mark);
            for (slot, items) in slots.iter_mut().enumerate() {
                let locked = slot >= 11 && policy.freeze_cores
                    || slot < 11
                        && policy.keep_worn
                        && (b.key[slot] != EMPTY || (bare && slot == b.hand));
                if id != b.key[slot] && (locked || !row.allowed(b.position(slot), policy.cap)) {
                    continue;
                }
                if slot >= 11
                    && (self.active[24..].contains(&Some(id)) || conflicts_yin && id != b.key[slot])
                {
                    continue;
                }
                items.push(id);
            }
        }
        for (slot, q) in slots.iter_mut().enumerate() {
            let locked = if slot < 11 {
                policy.keep_worn
            } else {
                policy.freeze_cores
            };
            if b.key[slot] == EMPTY || !locked {
                q.push(EMPTY);
            }
        }
        Ok(Domain {
            base: b.key,
            slots,
            marks,
            bare_handed: bare,
        })
    }
    pub fn references(&self, b: Baseline, key: Plan) -> References {
        let mut positions = self.active;
        for (i, id) in key.into_iter().enumerate() {
            positions[b.position(i)] = (id != EMPTY).then_some(id);
        }
        positions
    }
}
pub struct Evaluation {
    pub assembly: Assembly,
    pub vitals: Vitals,
    pub line: Line,
}
pub struct Engine<'a> {
    pub model: &'a Builder<'a>,
    pub family: Family<'a>,
    pub trial: Trial<'a>,
    pub bag: &'a Bag,
    pub baseline: Baseline,
    pub domain: Domain,
    pub load_cap: LoadCap,
    pub toughness_cap: ToughnessCap,
    pub locked_sets: Vec<LockedSet>,
    pub window: u32,
    pub(super) required: Vec<Reward>,
}
impl<'a> Engine<'a> {
    pub fn bind(
        model: &'a Builder<'a>,
        bag: &'a Bag,
        family: u8,
        policy: Policy,
        trial: Trial<'a>,
    ) -> Result<Self> {
        let baseline = bag.baseline(family, &policy)?;
        let domain = bag.domain(model.tables, family, baseline, &policy)?;
        let family = model.select(family, baseline.style)?;
        let mut engine = Self {
            model,
            family,
            trial,
            bag,
            baseline,
            domain,
            load_cap: policy.load_cap,
            toughness_cap: policy.toughness_cap,
            locked_sets: policy.locked_sets,
            window: 0,
            required: Vec::new(),
        };
        let original = engine.evaluate(baseline.key, None)?;
        engine.window = original.line.hits;
        engine.required =
            original.assembly.sets[usize::from(baseline.style)].rewards(model.tables, false)?;
        Ok(engine)
    }
    /// Single source of truth for hard feasibility constraints (`LoadCap`, `ToughnessCap`,
    /// and `locked_sets`) across baseline, seeding, leaves, and final verification.
    #[inline]
    pub fn is_feasible(&self, eval: &Evaluation) -> bool {
        self.load_cap.satisfies(
            eval.assembly.weight,
            eval.vitals.capacity,
            eval.vitals.agility,
        ) && self
            .toughness_cap
            .satisfies(eval.vitals.toughness, eval.vitals.toughness_grade)
            && eval.assembly.sets[usize::from(self.baseline.style)]
                .satisfies_locked(&self.locked_sets)
    }
    fn compute(&self, key: Plan, hand: usize, omit: Omission) -> Result<Evaluation> {
        let attack_ok = if self.domain.bare_handed {
            key[hand] == EMPTY
        } else {
            self.domain.mark(key[hand]).attacks
        };
        if hand > 1 || !self.domain.valid(&key) || !attack_ok {
            return Err(Issue::Conflict);
        }
        let slots = self.bag.references(self.baseline, key);
        let outfit: Outfit = slots.map(|id| id.map(|i| &self.bag.entries[usize::from(i)].gear));
        let assembly = self.family.project(&outfit, hand, omit)?;
        let vitals = assembly.vitals(self.model.r, self.model.actor)?;
        let mut line = self.trial.eval(&assembly, vitals, self.window)?;
        line.lost_tiers =
            !assembly.sets[usize::from(self.baseline.style)].preserves(&self.required);
        Ok(Evaluation {
            assembly,
            vitals,
            line,
        })
    }
    pub fn evaluate(&self, key: Plan, exclude: Option<TierId>) -> Result<Evaluation> {
        self.evaluate_at(key, self.baseline.hand, exclude)
    }
    pub fn evaluate_at(
        &self,
        key: Plan,
        hand: usize,
        exclude: Option<TierId>,
    ) -> Result<Evaluation> {
        self.compute(key, hand, exclude.map_or(Omission::None, Omission::Tier))
    }
    pub fn without_reduction(&self, key: Plan, hand: usize) -> Result<Line> {
        self.compute(key, hand, Omission::ActiveReduction)
            .map(|e| e.line)
    }
    pub fn run(&self, execution: Execution) -> Result<Report> {
        self.run_with(execution, None)
    }
    pub fn run_with(
        &self,
        execution: Execution,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Report> {
        super::cert::solve(self, execution, cancel)
    }
}
