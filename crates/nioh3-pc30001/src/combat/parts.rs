//! Local bags for the mask diagram. Never split a named marker or Grace
//! between two factors. A scroll and a secondary weapon may both be members.
use super::{
    groups::{Reward, WornSets},
    partition::{Hull, Shape, Value, LOST},
    search::Engine,
    solver::{Plan, EMPTY, SLOTS},
    Issue, Result,
};
use nioh3_water::exact::{Algebra, Bucket, Diagram, Group};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug)]
pub(super) struct Choice {
    pub value: Value,
    pub plan: Plan,
    pub count: u128,
}
impl Default for Choice {
    fn default() -> Self {
        Self {
            value: Value::default(),
            plan: [EMPTY; SLOTS],
            count: 1,
        }
    }
}
impl Choice {
    #[inline]
    pub fn append(&self, s: &Shape, part: &Self, mask: u16) -> Self {
        let mut plan = self.plan;
        let mut m = mask;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            plan[i] = part.plan[i];
            m &= m - 1;
        }
        Self {
            value: s.add(self.value, &part.value),
            plan,
            count: self.count * part.count,
        }
    }
}
pub(super) type Graph = Diagram<Vec<Choice>, Hull>;
type Table = HashMap<Value, (u128, Plan)>;
fn merge(map: &mut Table, x: Choice) -> Result<()> {
    let entry = map.entry(x.value).or_insert((0, x.plan));
    entry.1 = entry.1.min(x.plan);
    entry.0 = entry.0.checked_add(x.count).ok_or(Issue::Range)?;
    Ok(())
}
fn finish(map: Table, s: &Shape) -> Vec<Choice> {
    // Seal additive upper supports after equivalent local choices merge.
    let mut choices: Vec<_> = map
        .into_iter()
        .map(|(mut value, (count, plan))| {
            s.bonus.seal(&mut value);
            Choice { value, plan, count }
        })
        .collect();
    choices.sort_by_cached_key(|c| (std::cmp::Reverse(s.order(&Hull::point(c.value))), c.plan));
    choices
}
#[derive(Clone, Copy, Debug)]
struct Candidate {
    credit: bool,
    value: Value,
    id: u16,
    mult: u128,
}
type Bins = BTreeMap<(u16, bool), Table>;
struct Local<'a, 'b> {
    e: &'a Engine<'b>,
    s: &'a Shape,
    side: u16,
    required: Vec<Reward>,
    slots: Vec<(usize, Vec<Candidate>)>,
    set: WornSets,
    bins: Bins,
}
impl Local<'_, '_> {
    fn close(&mut self, mask: u16, credit: bool, mut row: Choice) -> Result<()> {
        if self.side != 0 {
            let t = self.e.model.tables;
            self.set.pieces.clear();
            let mut m = mask;
            while m != 0 {
                let i = m.trailing_zeros() as usize;
                let g = &self.e.bag.get(row.plan[i])?.gear;
                self.set.add(t, self.side, g.id, g.level, g.plus)?;
                m &= m - 1;
            }
            self.set.visit(t, false, |reward| {
                self.s.emit(&mut row.value, reward.key, reward.raw)?;
                Ok(false)
            })?;
            if !self.set.preserves(&self.required) {
                row.value.0[LOST] = 1;
            }
        }
        merge(self.bins.entry((mask, credit)).or_default(), row)
    }
    fn visit(&mut self, depth: usize, mask: u16, credit: bool, row: Choice) -> Result<()> {
        if depth == self.slots.len() {
            return self.close(mask, credit, row);
        }
        let slot = self.slots[depth].0;
        if slot != self.s.hand {
            self.visit(depth + 1, mask, credit, row)?;
        }
        for i in 0..self.slots[depth].1.len() {
            let c = self.slots[depth].1[i];
            if slot == 9 && c.id != EMPTY && row.plan[8] == c.id {
                continue;
            }
            let mut next = row;
            next.plan[slot] = c.id;
            next.count = next.count.checked_mul(c.mult).ok_or(Issue::Range)?;
            next.value = self.s.add(next.value, &c.value);
            self.visit(depth + 1, mask | 1 << slot, credit || c.credit, next)?;
        }
        Ok(())
    }
    fn compile(mut self) -> Result<Vec<Bucket<Vec<Choice>, Hull>>> {
        self.visit(0, 0, false, Choice::default())?;
        let mut buckets = Vec::with_capacity(self.bins.len());
        for ((mask, credit), map) in self.bins {
            let choices = finish(map, self.s);
            let mut count = 0u128;
            let mut hull = Hull::point(choices[0].value);
            for c in &choices {
                count = count.checked_add(c.count).ok_or(Issue::Range)?;
                self.s.include(&mut hull, &Hull::point(c.value));
            }
            buckets.push(Bucket {
                mask,
                credit,
                count,
                hull,
                choices,
            });
        }
        Ok(buckets)
    }
}
pub(super) fn gear(e: &Engine<'_>, s: &Shape) -> Result<Graph> {
    let mut groups = BTreeMap::<Group, BTreeMap<usize, Vec<u16>>>::new();
    for &side in s.active.keys() {
        groups.entry(Group::Marker(side)).or_default();
    }
    for (i, ids) in s.slots[..11].iter().enumerate() {
        for &id in ids {
            let m = e.domain.mark(id);
            if !s.credit && m.reduced {
                continue;
            }
            let group = if s.active.contains_key(&m.side) {
                Group::Marker(m.side)
            } else {
                Group::Neutral(if i == 9 { 8 } else { i })
            };
            groups
                .entry(group)
                .or_default()
                .entry(i)
                .or_default()
                .push(id);
        }
    }
    let mut factors = Vec::new();
    for (group, parts) in groups {
        let (side, slope) = match group {
            Group::Marker(k) => (k, s.active[&k]),
            Group::Neutral(_) => (0, false),
        };
        let mut slots = Vec::new();
        for (i, ids) in parts {
            let mut by = HashMap::new();
            let mut candidates = Vec::<Candidate>::new();
            for id in ids {
                let mark = e.domain.mark(id);
                let g = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
                let value = s.item(i, id, g)?;
                // Physical identity stays open until the accessory pair closes.
                // Named duplicate levels and enhanced flags matter even when
                // all relevant payouts on this side are constant.
                let identity = if i == 8 || i == 9 { id } else { EMPTY };
                let named = side != 0 && mark.member != 0;
                let lv = if named || slope {
                    g.map_or(0, |item| item.level)
                } else {
                    0
                };
                let key = (
                    identity,
                    value,
                    mark.reduced,
                    if named { mark.member } else { 0 },
                    lv,
                    named && mark.plus,
                );
                match by.entry(key) {
                    std::collections::hash_map::Entry::Vacant(v) => {
                        v.insert(candidates.len());
                        candidates.push(Candidate {
                            credit: mark.reduced,
                            value,
                            id,
                            mult: 1,
                        });
                    }
                    std::collections::hash_map::Entry::Occupied(v) => {
                        candidates[*v.get()].mult += 1
                    }
                }
            }
            slots.push((i, candidates));
        }
        let required = s
            .required
            .iter()
            .filter(|t| t.id.side == side)
            .copied()
            .collect();
        let set = WornSets {
            reduction: s.credit,
            ..WornSets::default()
        };
        let local = Local {
            e,
            s,
            side,
            required,
            slots,
            set,
            bins: Bins::new(),
        };
        let factor = local.compile()?;
        factors.push(factor);
    }
    // Keep large marker factors towards the root: many masks are still
    // empty there. Neutral slots at the tail close the remaining support.
    factors.sort_by_key(|f| std::cmp::Reverse(f.len()));
    let fixed = s.fixed.sets[usize::from(e.baseline.style)].reduction;
    Graph::build(factors, s, s.credit, fixed).map_err(|_| Issue::Range)
}
pub(super) fn yang(e: &Engine<'_>, s: &Shape) -> Result<Vec<Choice>> {
    // The typed exclusion and original-pair exception operate on identities,
    // before any score projection. No Yang row can reoccupy a fixed Yin slot.
    let items = |slot: usize| {
        s.slots[slot]
            .iter()
            .map(|&id| {
                let gear = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
                s.item(slot, id, gear).map(|v| (id, v))
            })
            .collect::<Result<Vec<_>>>()
    };
    let a = items(11)?;
    let b = items(12)?;
    let mut map = Table::new();
    for (left, v) in a {
        for &(right, w) in &b {
            if left == right && left != EMPTY {
                continue;
            }
            let mut plan = [EMPTY; SLOTS];
            plan[11] = left;
            plan[12] = right;
            if !e.domain.compatible_cores(&plan) {
                continue;
            }
            merge(
                &mut map,
                Choice {
                    plan,
                    count: 1,
                    value: s.add(v, &w),
                },
            )?;
        }
    }
    let choices = finish(map, s);
    if choices.iter().map(|c| c.count).sum::<u128>() != e.domain.pair_count(11, 12) {
        return Err(Issue::Conflict);
    }
    Ok(choices)
}
