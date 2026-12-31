//! Local bags for the mask diagram. Never split a named marker or Grace
//! between two factors. A scroll and a secondary weapon may both be members.
//! Uses exact slot-by-slot DP with per-slot/per-step Pareto dominance and
//! exact pre-dominance multiplicity accounting (`dropped = total - active`).
use super::{
    dominance::{CompiledRules, MemoKey, Rules},
    groups::{LockedSet, Reward, WornSets},
    partition::{Hull, Shape, Value, CHANGE, LOCK_FAIL, LOST, WEIGHT},
    search::Engine,
    solver::{Plan, EMPTY, SLOTS},
    Issue, Result,
};
use crate::catalog::long;
use nioh3_water::exact::{Algebra, Bucket, Diagram, DiagramLimits, Error as ExactError, Group};
use std::{
    collections::{BTreeMap, HashMap},
    sync::atomic::{AtomicBool, Ordering},
};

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

#[derive(Clone, Debug)]
pub(super) struct BucketChoices {
    pub choices: Vec<Choice>,
    /// Physical combinations in this `(mask, credit)` bucket strictly dominated
    /// locally before diagram traversal. `sum(c.count) + dropped == bucket.count`.
    pub dropped: u128,
}

pub(super) type FactorList = Vec<Vec<Bucket<BucketChoices, Hull>>>;
pub(super) type Graph = Diagram<BucketChoices, Hull>;

pub(super) struct YangSet {
    pub choices: Vec<Choice>,
    pub total_count: u128,
    pub dropped: u128,
}

pub(super) struct WorkBudget<'a> {
    pub remaining: u64,
    pub max_nodes: usize,
    pub max_states: usize,
    pub cancel: Option<&'a AtomicBool>,
    checks: u64,
}
impl<'a> WorkBudget<'a> {
    pub fn new(
        max_work: u64,
        max_nodes: usize,
        max_states: usize,
        cancel: Option<&'a AtomicBool>,
    ) -> Self {
        Self {
            remaining: max_work,
            max_nodes,
            max_states,
            cancel,
            checks: 0,
        }
    }
    #[inline]
    pub fn charge(&mut self, n: u64) -> Result<()> {
        self.checks = self.checks.wrapping_add(1);
        if (self.checks & 255) == 0 && self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(Issue::Cancelled);
        }
        self.remaining = self.remaining.checked_sub(n).ok_or(Issue::Budget)?;
        Ok(())
    }
}

const PARETO_INLINE_CAP: usize = 512;

#[derive(Clone, Default)]
struct LocalBin {
    front: Vec<Choice>,
    exact_idx: HashMap<Value, usize>,
    total_count: u128,
}
impl LocalBin {
    fn add_total(&mut self, n: u128) -> Result<()> {
        self.total_count = self.total_count.checked_add(n).ok_or(Issue::Range)?;
        Ok(())
    }
    fn offer(&mut self, cand: Choice, rules: &Rules, budget: &mut WorkBudget<'_>) -> Result<()> {
        if cand.count == 0 {
            return Ok(());
        }
        budget.charge(1)?;
        if let Some(&idx) = self.exact_idx.get(&cand.value) {
            let slot = &mut self.front[idx];
            slot.plan = slot.plan.min(cand.plan);
            slot.count = slot.count.checked_add(cand.count).ok_or(Issue::Range)?;
            return Ok(());
        }
        if self.front.len() <= PARETO_INLINE_CAP {
            budget.charge(self.front.len() as u64)?;
            if self
                .front
                .iter()
                .any(|x| rules.dominates(&x.value, &cand.value))
            {
                return Ok(());
            }
            let mut removed = false;
            let mut i = 0;
            while i < self.front.len() {
                if rules.dominates(&cand.value, &self.front[i].value) {
                    self.front.swap_remove(i);
                    removed = true;
                } else {
                    i += 1;
                }
            }
            if removed {
                self.exact_idx.clear();
                for (j, c) in self.front.iter().enumerate() {
                    self.exact_idx.insert(c.value, j);
                }
            }
        }
        if self.front.len() >= budget.max_states {
            return Err(Issue::Budget);
        }
        let idx = self.front.len();
        self.exact_idx.insert(cand.value, idx);
        self.front.push(cand);
        Ok(())
    }
    fn into_bucket(
        mut self,
        mask: u16,
        credit: bool,
        s: &Shape,
    ) -> Result<Bucket<BucketChoices, Hull>> {
        if self.front.is_empty() {
            return Err(Issue::Conflict);
        }
        // If every physical assignment in this `(mask, credit)` bucket provably violates a
        // locked-set constraint (`LOCK_FAIL == 1`), collapse into a single canonical infeasible
        // choice with zero damage-hull bloat and exact `total_count` accounted to `proof.infeasible`.
        if self.front.iter().all(|c| c.value.0[LOCK_FAIL] > 0) {
            let mut v = Value::default();
            v.0[LOCK_FAIL] = 1;
            v.0[CHANGE] = SLOTS as u32;
            v.0[LOST] = 1;
            if s.load_cap.active() {
                v.0[WEIGHT] = u32::MAX / 4;
            }
            let choice = Choice {
                value: v,
                plan: self.front[0].plan,
                count: self.total_count,
            };
            return Ok(Bucket {
                mask,
                credit,
                count: self.total_count,
                hull: Hull::point(v),
                choices: BucketChoices {
                    choices: vec![choice],
                    dropped: 0,
                },
            });
        }
        let mut active_count = 0u128;
        for c in &mut self.front {
            s.bonus.seal(&mut c.value);
            active_count = active_count.checked_add(c.count).ok_or(Issue::Range)?;
        }
        if active_count > self.total_count {
            return Err(Issue::Conflict);
        }
        let dropped = self.total_count - active_count;
        self.front
            .sort_by_cached_key(|c| (std::cmp::Reverse(s.order(&Hull::point(c.value))), c.plan));
        let mut hull = Hull::point(self.front[0].value);
        for c in &self.front[1..] {
            s.include(&mut hull, &Hull::point(c.value));
        }
        Ok(Bucket {
            mask,
            credit,
            count: self.total_count,
            hull,
            choices: BucketChoices {
                choices: self.front,
                dropped,
            },
        })
    }
}

type LocalBins = BTreeMap<(u16, bool), LocalBin>;

fn fold_bins(
    cur: &LocalBins,
    add: &LocalBins,
    s: &Shape,
    rules: &Rules,
    budget: &mut WorkBudget<'_>,
) -> Result<LocalBins> {
    let mut next = LocalBins::new();
    for (&(m1, c1), b1) in cur {
        for (&(m2, c2), b2) in add {
            if m1 & m2 != 0 {
                continue;
            }
            let credit = c1 || c2;
            if credit && !s.credit {
                continue;
            }
            let mask = m1 | m2;
            let entry = next.entry((mask, credit)).or_default();
            let paths = b1
                .total_count
                .checked_mul(b2.total_count)
                .ok_or(Issue::Range)?;
            entry.add_total(paths)?;
            for x in &b1.front {
                for y in &b2.front {
                    let combined = x.append(s, y, m2);
                    entry.offer(combined, rules, budget)?;
                }
            }
        }
    }
    Ok(next)
}

fn single_slot_bins(
    e: &Engine<'_>,
    s: &Shape,
    rules: &Rules,
    slot: usize,
    ids: &[u16],
    mandatory: bool,
    budget: &mut WorkBudget<'_>,
) -> Result<LocalBins> {
    let mut bins = LocalBins::new();
    if !mandatory {
        let skip = bins.entry((0, false)).or_default();
        skip.add_total(1)?;
        skip.offer(Choice::default(), rules, budget)?;
    }
    for &id in ids {
        budget.charge(1)?;
        let mark = e.domain.mark(id);
        if !s.credit && mark.reduced {
            continue;
        }
        let g = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
        let value = s.item(slot, id, g)?;
        let mut plan = [EMPTY; SLOTS];
        plan[slot] = id;
        let entry = bins.entry((1 << slot, mark.reduced)).or_default();
        entry.add_total(1)?;
        entry.offer(
            Choice {
                value,
                plan,
                count: 1,
            },
            rules,
            budget,
        )?;
    }
    Ok(bins)
}

/// Class-compressed top-2 pair builder for accessory slots (8, 9) when items in
/// the same `(Value, credit)` class have identical set contribution (neutral or uniform-level Grace).
fn paired_accessory_bins(
    e: &Engine<'_>,
    s: &Shape,
    rules: &Rules,
    ids8: &[u16],
    ids9: &[u16],
    budget: &mut WorkBudget<'_>,
) -> Result<LocalBins> {
    let mut bins = LocalBins::new();
    let skip = bins.entry((0, false)).or_default();
    skip.add_total(1)?;
    skip.offer(Choice::default(), rules, budget)?;

    // Build per-slot classes keyed by (Value, credit) storing (total_count, top-2 physical ids).
    // Note: an item can appear in ids8 and/or ids9; keep track of whether an id is shared.
    #[derive(Default)]
    struct Class {
        ids: Vec<u16>,
        value: Value,
        credit: bool,
    }
    let collect = |slot: usize,
                   ids: &[u16],
                   budget: &mut WorkBudget<'_>|
     -> Result<BTreeMap<(Value, bool), Class>> {
        let mut map = BTreeMap::<(Value, bool), Class>::new();
        for &id in ids {
            budget.charge(1)?;
            let mark = e.domain.mark(id);
            if !s.credit && mark.reduced {
                continue;
            }
            let g = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
            let value = s.item(slot, id, g)?;
            let c = map.entry((value, mark.reduced)).or_insert_with(|| Class {
                ids: Vec::new(),
                value,
                credit: mark.reduced,
            });
            c.ids.push(id);
        }
        for c in map.values_mut() {
            c.ids.sort_unstable();
        }
        Ok(map)
    };
    let c8 = collect(8, ids8, budget)?;
    let c9 = collect(9, ids9, budget)?;

    // Only slot 8 occupied
    for cl in c8.values() {
        let entry = bins.entry((1 << 8, cl.credit)).or_default();
        entry.add_total(cl.ids.len() as u128)?;
        let mut plan = [EMPTY; SLOTS];
        plan[8] = cl.ids[0];
        entry.offer(
            Choice {
                value: cl.value,
                plan,
                count: cl.ids.len() as u128,
            },
            rules,
            budget,
        )?;
    }
    // Only slot 9 occupied
    for cl in c9.values() {
        let entry = bins.entry((1 << 9, cl.credit)).or_default();
        entry.add_total(cl.ids.len() as u128)?;
        let mut plan = [EMPTY; SLOTS];
        plan[9] = cl.ids[0];
        entry.offer(
            Choice {
                value: cl.value,
                plan,
                count: cl.ids.len() as u128,
            },
            rules,
            budget,
        )?;
    }
    // Both slots 8 and 9 occupied (exclude same physical non-EMPTY id)
    let both_mask = (1u16 << 8) | (1u16 << 9);
    for l in c8.values() {
        for r in c9.values() {
            budget.charge(1)?;
            let credit = l.credit || r.credit;
            if credit && !s.credit {
                continue;
            }
            // Count non-EMPTY collisions between l.ids and r.ids via sorted two-pointer merge.
            let mut collisions = 0u128;
            let (mut a, mut b) = (0, 0);
            while a < l.ids.len() && b < r.ids.len() {
                match l.ids[a].cmp(&r.ids[b]) {
                    std::cmp::Ordering::Less => a += 1,
                    std::cmp::Ordering::Greater => b += 1,
                    std::cmp::Ordering::Equal => {
                        if l.ids[a] != EMPTY {
                            collisions += 1;
                        }
                        a += 1;
                        b += 1;
                    }
                }
            }
            let mult = (l.ids.len() as u128) * (r.ids.len() as u128) - collisions;
            if mult == 0 {
                continue;
            }
            // Find the lexicographically smallest non-colliding pair (x, y) from top-2 of each.
            let mut best_pair = None::<(u16, u16)>;
            for &x in l.ids.iter().take(2) {
                for &y in r.ids.iter().take(2) {
                    if x != EMPTY && x == y {
                        continue;
                    }
                    if best_pair.is_none_or(|p| (x, y) < p) {
                        best_pair = Some((x, y));
                    }
                }
            }
            let Some((x, y)) = best_pair else {
                continue;
            };
            let mut plan = [EMPTY; SLOTS];
            plan[8] = x;
            plan[9] = y;
            let entry = bins.entry((both_mask, credit)).or_default();
            entry.add_total(mult)?;
            entry.offer(
                Choice {
                    value: s.add(l.value, &r.value),
                    plan,
                    count: mult,
                },
                rules,
                budget,
            )?;
        }
    }
    Ok(bins)
}

#[allow(clippy::too_many_arguments)]
fn compile_uniform_grace(
    e: &Engine<'_>,
    s: &Shape,
    rules: &Rules,
    side: u16,
    uniform_level: u16,
    required: &[Reward],
    locked: &[LockedSet],
    parts: &BTreeMap<usize, Vec<u16>>,
    budget: &mut WorkBudget<'_>,
) -> Result<Vec<Bucket<BucketChoices, Hull>>> {
    let mut dp = LocalBins::new();
    let root = dp.entry((0, false)).or_default();
    root.add_total(1)?;
    root.offer(Choice::default(), rules, budget)?;

    for (&slot, ids) in parts {
        if slot == 8 || slot == 9 {
            continue;
        }
        let slot_bins = single_slot_bins(e, s, rules, slot, ids, slot == s.hand, budget)?;
        dp = fold_bins(&dp, &slot_bins, s, rules, budget)?;
    }
    if parts.contains_key(&8) || parts.contains_key(&9) {
        let ids8 = parts.get(&8).map(Vec::as_slice).unwrap_or(&[]);
        let ids9 = parts.get(&9).map(Vec::as_slice).unwrap_or(&[]);
        let pair_bins = paired_accessory_bins(e, s, rules, ids8, ids9, budget)?;
        dp = fold_bins(&dp, &pair_bins, s, rules, budget)?;
    }

    let t = e.model.tables;
    let mut buckets = Vec::with_capacity(dp.len());
    for ((mask, credit), bin) in dp {
        let piece_count = mask.count_ones() as usize;
        let mut set = WornSets {
            reduction: s.credit,
            ..WornSets::default()
        };
        for _ in 0..piece_count {
            set.add(t, side, 0, uniform_level, false)?;
        }
        if !set.satisfies_locked(locked) {
            let mut v = Value::default();
            v.0[LOCK_FAIL] = 1;
            v.0[CHANGE] = SLOTS as u32;
            v.0[LOST] = 1;
            if s.load_cap.active() {
                v.0[WEIGHT] = u32::MAX / 4;
            }
            let choice = Choice {
                value: v,
                plan: bin.front[0].plan,
                count: bin.total_count,
            };
            buckets.push(Bucket {
                mask,
                credit,
                count: bin.total_count,
                hull: Hull::point(v),
                choices: BucketChoices {
                    choices: vec![choice],
                    dropped: 0,
                },
            });
            continue;
        }
        let mut reward_delta = Value::default();
        set.visit(t, false, |reward| {
            s.emit(&mut reward_delta, reward.key, reward.raw)?;
            Ok(false)
        })?;
        let lost = u32::from(!set.preserves(required));

        // Re-apply Pareto reduction after adding constant Grace rewards & LOST bit.
        let mut final_bin = LocalBin {
            total_count: bin.total_count,
            ..LocalBin::default()
        };
        for mut c in bin.front {
            c.value = s.add(c.value, &reward_delta);
            if lost != 0 {
                c.value.0[LOST] = 1;
            }
            final_bin.offer(c, rules, budget)?;
        }
        buckets.push(final_bin.into_bucket(mask, credit, s)?);
    }
    Ok(buckets)
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    credit: bool,
    value: Value,
    id: u16,
    mult: u128,
    span: u128,
}

#[derive(Clone, Copy, Debug)]
struct PairCandidate {
    mask: u16,
    credit: bool,
    value: Value,
    id8: u16,
    id9: u16,
    mult: u128,
    span: u128,
}

enum LocalStep {
    Single(usize, Vec<Candidate>),
    Pair(Vec<PairCandidate>),
}

struct Local<'a, 'b, 'c> {
    e: &'a Engine<'b>,
    s: &'a Shape,
    rules: &'a Rules,
    side: u16,
    required: Vec<Reward>,
    locked: Vec<LockedSet>,
    steps: Vec<LocalStep>,
    set: WornSets,
    bins: LocalBins,
    budget: &'a mut WorkBudget<'c>,
}
impl Local<'_, '_, '_> {
    fn close(&mut self, mask: u16, credit: bool, mut row: Choice, total_span: u128) -> Result<()> {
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
            if !self.set.satisfies_locked(&self.locked) {
                let mut v = Value::default();
                v.0[LOCK_FAIL] = 1;
                v.0[CHANGE] = SLOTS as u32;
                v.0[LOST] = 1;
                if self.s.load_cap.active() {
                    v.0[WEIGHT] = u32::MAX / 4;
                }
                row.value = v;
            } else {
                self.set.visit(t, false, |reward| {
                    self.s.emit(&mut row.value, reward.key, reward.raw)?;
                    Ok(false)
                })?;
                if !self.set.preserves(&self.required) {
                    row.value.0[LOST] = 1;
                }
            }
        }
        let entry = self.bins.entry((mask, credit)).or_default();
        entry.add_total(total_span)?;
        entry.offer(row, self.rules, self.budget)
    }
    fn visit(
        &mut self,
        depth: usize,
        mask: u16,
        credit: bool,
        row: Choice,
        total_span: u128,
    ) -> Result<()> {
        self.budget.charge(1)?;
        if depth == self.steps.len() {
            return self.close(mask, credit, row, total_span);
        }
        match &self.steps[depth] {
            LocalStep::Single(slot, _) => {
                let slot = *slot;
                if slot != self.s.hand {
                    self.visit(depth + 1, mask, credit, row, total_span)?;
                }
                let len = match &self.steps[depth] {
                    LocalStep::Single(_, v) => v.len(),
                    LocalStep::Pair(_) => 0,
                };
                for i in 0..len {
                    let c = match &self.steps[depth] {
                        LocalStep::Single(_, v) => v[i],
                        LocalStep::Pair(_) => unreachable!(),
                    };
                    let next_credit = credit || c.credit;
                    if next_credit && !self.s.credit {
                        continue;
                    }
                    let mut next = row;
                    next.plan[slot] = c.id;
                    next.count = next.count.checked_mul(c.mult).ok_or(Issue::Range)?;
                    next.value = self.s.add(next.value, &c.value);
                    let next_span = total_span.checked_mul(c.span).ok_or(Issue::Range)?;
                    self.visit(depth + 1, mask | (1 << slot), next_credit, next, next_span)?;
                }
            }
            LocalStep::Pair(_) => {
                // Skip both accessory slots
                self.visit(depth + 1, mask, credit, row, total_span)?;
                let len = match &self.steps[depth] {
                    LocalStep::Pair(v) => v.len(),
                    LocalStep::Single(_, _) => 0,
                };
                for i in 0..len {
                    let c = match &self.steps[depth] {
                        LocalStep::Pair(v) => v[i],
                        LocalStep::Single(_, _) => unreachable!(),
                    };
                    let next_credit = credit || c.credit;
                    if next_credit && !self.s.credit {
                        continue;
                    }
                    let mut next = row;
                    if c.mask & (1 << 8) != 0 {
                        next.plan[8] = c.id8;
                    }
                    if c.mask & (1 << 9) != 0 {
                        next.plan[9] = c.id9;
                    }
                    next.count = next.count.checked_mul(c.mult).ok_or(Issue::Range)?;
                    next.value = self.s.add(next.value, &c.value);
                    let next_span = total_span.checked_mul(c.span).ok_or(Issue::Range)?;
                    self.visit(depth + 1, mask | c.mask, next_credit, next, next_span)?;
                }
            }
        }
        Ok(())
    }
    fn compile(mut self) -> Result<Vec<Bucket<BucketChoices, Hull>>> {
        self.visit(0, 0, false, Choice::default(), 1)?;
        let mut buckets = Vec::with_capacity(self.bins.len());
        for ((mask, credit), bin) in self.bins {
            buckets.push(bin.into_bucket(mask, credit, self.s)?);
        }
        Ok(buckets)
    }
}

pub(super) fn compile_factors(
    e: &Engine<'_>,
    s: &Shape,
    rules: &Rules,
    budget: &mut WorkBudget<'_>,
) -> Result<FactorList> {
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
        // Fast exact paths: neutral slots and uniform-level/slope-free Graces.
        if side == 0 {
            let factor = if parts.contains_key(&8) || parts.contains_key(&9) {
                let ids8 = parts.get(&8).map(Vec::as_slice).unwrap_or(&[]);
                let ids9 = parts.get(&9).map(Vec::as_slice).unwrap_or(&[]);
                let bins = paired_accessory_bins(e, s, rules, ids8, ids9, budget)?;
                bins.into_iter()
                    .map(|((m, c), b)| b.into_bucket(m, c, s))
                    .collect::<Result<Vec<_>>>()?
            } else if let Some((&slot, ids)) = parts.iter().next() {
                let bins = single_slot_bins(e, s, rules, slot, ids, slot == s.hand, budget)?;
                bins.into_iter()
                    .map(|((m, c), b)| b.into_bucket(m, c, s))
                    .collect::<Result<Vec<_>>>()?
            } else {
                let mut b = LocalBin::default();
                b.add_total(1)?;
                b.offer(Choice::default(), rules, budget)?;
                vec![b.into_bucket(0, false, s)?]
            };
            factors.push(factor);
            continue;
        }
        let required: Vec<Reward> = s
            .required
            .iter()
            .filter(|t| t.id.side == side)
            .copied()
            .collect();
        let locked: Vec<LockedSet> = s
            .locked_sets
            .iter()
            .filter(|t| t.side == side)
            .copied()
            .collect();
        let is_grace = e
            .model
            .tables
            .set(side)
            .is_some_and(|row| long(row, 16) == 0);
        if is_grace {
            let mut uniform_lv: Option<u16> = None;
            let mut same_lv = true;
            if slope {
                for ids in parts.values() {
                    for &id in ids {
                        if id == EMPTY {
                            continue;
                        }
                        let lv = e.bag.entries[usize::from(id)].gear.level;
                        match uniform_lv {
                            None => uniform_lv = Some(lv),
                            Some(prev) if prev != lv => {
                                same_lv = false;
                                break;
                            }
                            Some(_) => {}
                        }
                    }
                    if !same_lv {
                        break;
                    }
                }
            }
            if !slope || same_lv {
                let lv = uniform_lv.unwrap_or(1);
                let factor = compile_uniform_grace(
                    e, s, rules, side, lv, &required, &locked, &parts, budget,
                )?;
                factors.push(factor);
                continue;
            }
        }

        // General exact path for Fixed Sets and multi-level level-sensitive Graces,
        // with per-slot and paired-accessory exact Pareto pre-pruning inside every
        // WornSets equivalence class!
        type SetKey = (u16, u16, bool);
        let mut steps = Vec::new();
        let mut ids8 = Vec::new();
        let mut ids9 = Vec::new();
        for (i, ids) in parts {
            if i == 8 {
                ids8 = ids;
                continue;
            }
            if i == 9 {
                ids9 = ids;
                continue;
            }
            // Group by equivalence class to WornSets::add and run Pareto pre-pruning per class!
            let mut classes: BTreeMap<(bool, SetKey), LocalBin> = BTreeMap::new();
            for id in ids {
                budget.charge(1)?;
                let mark = e.domain.mark(id);
                let g = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
                let value = s.item(i, id, g)?;
                let named = mark.member != 0;
                let lv = if named || slope {
                    g.map_or(0, |item| item.level)
                } else {
                    0
                };
                let key = (
                    mark.reduced,
                    (if named { mark.member } else { 0 }, lv, named && mark.plus),
                );
                let mut plan = [EMPTY; SLOTS];
                plan[i] = id;
                let bin = classes.entry(key).or_default();
                bin.add_total(1)?;
                bin.offer(
                    Choice {
                        value,
                        plan,
                        count: 1,
                    },
                    rules,
                    budget,
                )?;
            }
            let mut candidates = Vec::new();
            for ((credit, _), bin) in classes {
                let active_sum: u128 = bin.front.iter().map(|c| c.count).sum();
                let dropped = bin.total_count - active_sum;
                for (idx, c) in bin.front.into_iter().enumerate() {
                    let span = if idx == 0 { c.count + dropped } else { c.count };
                    candidates.push(Candidate {
                        credit,
                        value: c.value,
                        id: c.plan[i],
                        mult: c.count,
                        span,
                    });
                }
            }
            steps.push(LocalStep::Single(i, candidates));
        }
        if !ids8.is_empty() || !ids9.is_empty() {
            struct AccClass {
                ids: Vec<u16>,
                value: Value,
                credit: bool,
                sk: SetKey,
            }
            let collect =
                |slot: usize, ids: &[u16], budget: &mut WorkBudget<'_>| -> Result<Vec<AccClass>> {
                    let mut map: BTreeMap<(Value, bool, SetKey), AccClass> = BTreeMap::new();
                    for &id in ids {
                        budget.charge(1)?;
                        let mark = e.domain.mark(id);
                        if !s.credit && mark.reduced {
                            continue;
                        }
                        let g = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
                        let value = s.item(slot, id, g)?;
                        let named = mark.member != 0;
                        let lv = if named || slope {
                            g.map_or(0, |item| item.level)
                        } else {
                            0
                        };
                        let sk = (if named { mark.member } else { 0 }, lv, named && mark.plus);
                        let c = map
                            .entry((value, mark.reduced, sk))
                            .or_insert_with(|| AccClass {
                                ids: Vec::new(),
                                value,
                                credit: mark.reduced,
                                sk,
                            });
                        c.ids.push(id);
                    }
                    for c in map.values_mut() {
                        c.ids.sort_unstable();
                    }
                    Ok(map.into_values().collect())
                };
            let c8 = collect(8, &ids8, budget)?;
            let c9 = collect(9, &ids9, budget)?;
            let mut pbins: BTreeMap<(u16, bool, Option<SetKey>, Option<SetKey>), LocalBin> =
                BTreeMap::new();
            for cl in &c8 {
                let entry = pbins
                    .entry((1 << 8, cl.credit, Some(cl.sk), None))
                    .or_default();
                entry.add_total(cl.ids.len() as u128)?;
                let mut plan = [EMPTY; SLOTS];
                plan[8] = cl.ids[0];
                entry.offer(
                    Choice {
                        value: cl.value,
                        plan,
                        count: cl.ids.len() as u128,
                    },
                    rules,
                    budget,
                )?;
            }
            for cl in &c9 {
                let entry = pbins
                    .entry((1 << 9, cl.credit, None, Some(cl.sk)))
                    .or_default();
                entry.add_total(cl.ids.len() as u128)?;
                let mut plan = [EMPTY; SLOTS];
                plan[9] = cl.ids[0];
                entry.offer(
                    Choice {
                        value: cl.value,
                        plan,
                        count: cl.ids.len() as u128,
                    },
                    rules,
                    budget,
                )?;
            }
            let both_mask = (1u16 << 8) | (1u16 << 9);
            for l in &c8 {
                for r in &c9 {
                    budget.charge(1)?;
                    let credit = l.credit || r.credit;
                    if credit && !s.credit {
                        continue;
                    }
                    let mut collisions = 0u128;
                    let (mut a, mut b) = (0, 0);
                    while a < l.ids.len() && b < r.ids.len() {
                        match l.ids[a].cmp(&r.ids[b]) {
                            std::cmp::Ordering::Less => a += 1,
                            std::cmp::Ordering::Greater => b += 1,
                            std::cmp::Ordering::Equal => {
                                if l.ids[a] != EMPTY {
                                    collisions += 1;
                                }
                                a += 1;
                                b += 1;
                            }
                        }
                    }
                    let mult = (l.ids.len() as u128) * (r.ids.len() as u128) - collisions;
                    if mult == 0 {
                        continue;
                    }
                    let mut best_pair = None::<(u16, u16)>;
                    for &x in l.ids.iter().take(2) {
                        for &y in r.ids.iter().take(2) {
                            if x != EMPTY && x == y {
                                continue;
                            }
                            if best_pair.is_none_or(|p| (x, y) < p) {
                                best_pair = Some((x, y));
                            }
                        }
                    }
                    let Some((x, y)) = best_pair else {
                        continue;
                    };
                    let mut plan = [EMPTY; SLOTS];
                    plan[8] = x;
                    plan[9] = y;
                    let entry = pbins
                        .entry((both_mask, credit, Some(l.sk), Some(r.sk)))
                        .or_default();
                    entry.add_total(mult)?;
                    entry.offer(
                        Choice {
                            value: s.add(l.value, &r.value),
                            plan,
                            count: mult,
                        },
                        rules,
                        budget,
                    )?;
                }
            }
            let mut pairs = Vec::new();
            for ((mask, credit, _, _), bin) in pbins {
                let active_sum: u128 = bin.front.iter().map(|c| c.count).sum();
                let dropped = bin.total_count - active_sum;
                for (idx, c) in bin.front.into_iter().enumerate() {
                    let span = if idx == 0 { c.count + dropped } else { c.count };
                    pairs.push(PairCandidate {
                        mask,
                        credit,
                        value: c.value,
                        id8: c.plan[8],
                        id9: c.plan[9],
                        mult: c.count,
                        span,
                    });
                }
            }
            steps.push(LocalStep::Pair(pairs));
        }
        let set = WornSets {
            reduction: s.credit,
            ..WornSets::default()
        };
        let local = Local {
            e,
            s,
            rules,
            side,
            required,
            locked,
            steps,
            set,
            bins: LocalBins::new(),
            budget,
        };
        let factor = local.compile()?;
        factors.push(factor);
    }
    // Keep large marker factors towards the root: many masks are still
    // empty there. Neutral slots at the tail close the remaining support.
    factors.sort_by_key(|f| std::cmp::Reverse(f.len()));
    Ok(factors)
}

/// Homomorphic 12-state cardinality relaxation (`mask -> popcount(mask)`) of
/// the 2^11 disjoint-mask join. Because disjoint masks satisfy
/// `popcount(a | b) == popcount(a) + popcount(b)`, this 24-state `Algebra` DP
/// encloses every complete `(GEAR, credit)` path in microseconds.
pub(super) fn cardinality_hull(
    factors: &FactorList,
    s: &Shape,
    credit: bool,
    fixed: bool,
) -> Option<Hull> {
    let mut cur: [[Option<Hull>; 12]; 2] = [[None; 12]; 2];
    cur[usize::from(fixed)][0] = Some(s.identity());
    for factor in factors {
        let mut f_bins: [[Option<Hull>; 12]; 2] = [[None; 12]; 2];
        for b in factor {
            if b.credit && !credit {
                continue;
            }
            let k = b.mask.count_ones() as usize;
            if k > 11 {
                continue;
            }
            let c = usize::from(b.credit);
            match &mut f_bins[c][k] {
                Some(h) => s.include(h, &b.hull),
                None => f_bins[c][k] = Some(b.hull),
            }
        }
        let mut next: [[Option<Hull>; 12]; 2] = [[None; 12]; 2];
        for (fc, fk_row) in f_bins.iter().enumerate() {
            for (fk, fh) in fk_row.iter().enumerate() {
                let Some(fh) = fh else { continue };
                for (cc, ck_row) in cur.iter().enumerate() {
                    let nc = cc | fc;
                    for (ck, ch) in ck_row.iter().enumerate() {
                        if ck + fk > 11 {
                            continue;
                        }
                        let Some(ch) = ch else { continue };
                        let prod = s.product(ch, fh);
                        match &mut next[nc][ck + fk] {
                            Some(h) => s.include(h, &prod),
                            None => next[nc][ck + fk] = Some(prod),
                        }
                    }
                }
            }
        }
        cur = next;
    }
    cur[usize::from(credit)][11]
}

/// Exact count of complete `(GEAR, credit)` plans across `factors` without
/// allocating diagram nodes or edges.
pub(super) fn exact_count_dp(factors: &FactorList, credit: bool, fixed: bool) -> Result<u128> {
    if fixed && !credit {
        return Ok(0);
    }
    let mut cur = vec![[0u128; 2048]; 2];
    cur[usize::from(fixed)][0] = 1;
    for factor in factors {
        let mut next = vec![[0u128; 2048]; 2];
        for b in factor {
            if b.credit && !credit {
                continue;
            }
            let bm = usize::from(b.mask);
            let bc = usize::from(b.credit);
            let rem = (!bm) & 0x7FF;
            let mut m = rem;
            loop {
                for c in 0..2 {
                    let v = cur[c][m];
                    if v != 0 {
                        let prod = v.checked_mul(b.count).ok_or(Issue::Range)?;
                        let dst = &mut next[c | bc][m | bm];
                        *dst = dst.checked_add(prod).ok_or(Issue::Range)?;
                    }
                }
                if m == 0 {
                    break;
                }
                m = (m - 1) & rem;
            }
        }
        cur = next;
    }
    Ok(cur[usize::from(credit)][0x7FF])
}

pub(super) fn build_diagram(
    e: &Engine<'_>,
    s: &Shape,
    factors: FactorList,
    budget: &mut WorkBudget<'_>,
) -> Result<Graph> {
    let fixed = s.fixed.sets[usize::from(e.baseline.style)].reduction;
    let limits = DiagramLimits {
        max_nodes: budget.max_nodes,
        max_work: budget.remaining,
        cancel: budget.cancel,
    };
    Graph::build_with(factors, s, s.credit, fixed, limits).map_err(|err| match err {
        ExactError::Cancelled => Issue::Cancelled,
        ExactError::Budget | ExactError::TooManyNodes => Issue::Budget,
        ExactError::CountOverflow | ExactError::InvalidFactor | ExactError::InvalidCertificate => {
            Issue::Range
        }
    })
}

pub(super) fn yang(
    e: &Engine<'_>,
    s: &Shape,
    rules: &Rules,
    yang_rules: &CompiledRules,
    budget: &mut WorkBudget<'_>,
) -> Result<YangSet> {
    // Class-compress Yang slots by (Value, core_kind_if_diff_cores, is_base_row) keeping top-2
    // physical IDs per class, so large Soul Core bags never expand quadratically.
    // Keep original baseline rows in singleton classes so the unchanged-pair exception stays exact.
    type CoreKey = (Value, Option<u16>, Option<u16>);
    struct CoreClass {
        ids: Vec<u16>,
        value: Value,
        core_kind: Option<u16>,
    }
    let build_slot =
        |slot: usize, budget: &mut WorkBudget<'_>| -> Result<BTreeMap<CoreKey, CoreClass>> {
            let mut map = BTreeMap::<CoreKey, CoreClass>::new();
            for &id in &s.slots[slot] {
                budget.charge(1)?;
                let gear = (id != EMPTY).then(|| &e.bag.entries[usize::from(id)].gear);
                let value = s.item(slot, id, gear)?;
                let kind = e.domain.mark(id).core_kind;
                let pinned = (id == e.domain.base[11] || id == e.domain.base[12]).then_some(id);
                let c = map
                    .entry((value, kind, pinned))
                    .or_insert_with(|| CoreClass {
                        ids: Vec::new(),
                        value,
                        core_kind: kind,
                    });
                c.ids.push(id);
            }
            for c in map.values_mut() {
                c.ids.sort_unstable();
            }
            Ok(map)
        };
    let left_classes = build_slot(11, budget)?;
    let right_classes = build_slot(12, budget)?;

    const YANG_PARETO_CAP: usize = 2048;
    let mut front: Vec<Choice> = Vec::new();
    let mut front_keys: Vec<MemoKey> = Vec::new();
    let mut exact_idx: HashMap<Value, usize> = HashMap::new();
    let mut total_count = 0u128;

    for l in left_classes.values() {
        for r in right_classes.values() {
            budget.charge(1)?;
            let same_kind_blocked = l.core_kind.is_some() && l.core_kind == r.core_kind;
            if same_kind_blocked {
                // Only the exact unchanged original pair is exempt from same-kind blocking.
                let is_orig = l.ids.len() == 1
                    && r.ids.len() == 1
                    && l.ids[0] == e.domain.base[11]
                    && r.ids[0] == e.domain.base[12]
                    && (l.ids[0] == EMPTY || l.ids[0] != r.ids[0]);
                if !is_orig {
                    continue;
                }
            }
            let mut collisions = 0u128;
            let (mut a, mut b) = (0, 0);
            while a < l.ids.len() && b < r.ids.len() {
                match l.ids[a].cmp(&r.ids[b]) {
                    std::cmp::Ordering::Less => a += 1,
                    std::cmp::Ordering::Greater => b += 1,
                    std::cmp::Ordering::Equal => {
                        if l.ids[a] != EMPTY {
                            collisions += 1;
                        }
                        a += 1;
                        b += 1;
                    }
                }
            }
            let mult = (l.ids.len() as u128) * (r.ids.len() as u128) - collisions;
            if mult == 0 {
                continue;
            }
            let mut best_pair = None::<(u16, u16)>;
            for &x in l.ids.iter().take(2) {
                for &y in r.ids.iter().take(2) {
                    if x != EMPTY && x == y {
                        continue;
                    }
                    if best_pair.is_none_or(|p| (x, y) < p) {
                        best_pair = Some((x, y));
                    }
                }
            }
            let Some((x, y)) = best_pair else {
                continue;
            };
            let mut plan = [EMPTY; SLOTS];
            plan[11] = x;
            plan[12] = y;
            total_count = total_count.checked_add(mult).ok_or(Issue::Range)?;
            let val = s.add(l.value, &r.value);
            let cand = Choice {
                value: val,
                plan,
                count: mult,
            };
            budget.charge(1)?;
            if let Some(&idx) = exact_idx.get(&val) {
                let slot = &mut front[idx];
                slot.plan = slot.plan.min(cand.plan);
                slot.count = slot.count.checked_add(cand.count).ok_or(Issue::Range)?;
                continue;
            }
            let key = yang_rules.make_key(e.model.r, rules, val)?;
            if front_keys.len() <= YANG_PARETO_CAP {
                budget.charge(front_keys.len() as u64)?;
                if front_keys
                    .iter()
                    .any(|xk| yang_rules.dominates_key(rules, xk, &key))
                {
                    continue;
                }
                let mut removed = false;
                let mut i = 0;
                while i < front_keys.len() {
                    if yang_rules.dominates_key(rules, &key, &front_keys[i]) {
                        front.swap_remove(i);
                        front_keys.swap_remove(i);
                        removed = true;
                    } else {
                        i += 1;
                    }
                }
                if removed {
                    exact_idx.clear();
                    for (j, c) in front.iter().enumerate() {
                        exact_idx.insert(c.value, j);
                    }
                }
            }
            if front.len() >= budget.max_states {
                return Err(Issue::Budget);
            }
            let idx = front.len();
            exact_idx.insert(val, idx);
            front.push(cand);
            front_keys.push(key);
        }
    }
    if total_count != e.domain.pair_count(11, 12) {
        return Err(Issue::Conflict);
    }
    let mut active_count = 0u128;
    for c in &mut front {
        s.bonus.seal(&mut c.value);
        active_count = active_count.checked_add(c.count).ok_or(Issue::Range)?;
    }
    if active_count > total_count {
        return Err(Issue::Conflict);
    }
    let dropped = total_count - active_count;
    Ok(YangSet {
        choices: front,
        total_count,
        dropped,
    })
}
