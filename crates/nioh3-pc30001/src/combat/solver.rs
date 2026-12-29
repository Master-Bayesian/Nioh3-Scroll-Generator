//! Search contract. A plan is a physical row for each of the eleven slots of
//! the active page and two Yang slots. The opposite page and Yin are immutable.
use super::{
    plan,
    rank::{Goal, Line},
    Issue, Result,
};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap, HashSet},
    thread,
};

pub const EMPTY: u16 = u16::MAX;
pub const SLOTS: usize = 13;
pub type Plan = [u16; SLOTS];
pub(super) const PAIRS: [(usize, usize); 3] = [(0, 1), (8, 9), (11, 12)];
pub(super) const fn peer(i: usize) -> Option<usize> {
    match i {
        0 => Some(1),
        1 => Some(0),
        8 => Some(9),
        9 => Some(8),
        11 => Some(12),
        12 => Some(11),
        _ => None,
    }
}
pub(super) fn place(p: Plan, i: usize, id: u16) -> Option<Plan> {
    if id != EMPTY && peer(i).is_some_and(|n| p[n] == id) {
        return None;
    }
    let mut next = p;
    next[i] = id;
    Some(next)
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Mark {
    pub side: u16,
    /// Zero for a Grace. A named set counts the same table member just once.
    pub member: u16,
    /// Active only when new Yang cores must have distinct item types.
    pub core_kind: Option<u16>,
    pub plus: bool,
    pub reduced: bool,
}
#[derive(Clone, Debug)]
pub struct Domain {
    pub base: Plan,
    pub slots: [Vec<u16>; SLOTS],
    pub marks: Vec<Mark>,
}
impl Domain {
    pub(super) fn mark(&self, id: u16) -> Mark {
        if id == EMPTY {
            Mark::default()
        } else {
            self.marks[usize::from(id)]
        }
    }
    fn compatible_cores(&self, p: &Plan) -> bool {
        p[11..] == self.base[11..]
            || self
                .mark(p[11])
                .core_kind
                .is_none_or(|k| Some(k) != self.mark(p[12]).core_kind)
    }
    pub fn valid(&self, p: &Plan) -> bool {
        self.slots
            .iter()
            .zip(p)
            .all(|(q, id)| q.binary_search(id).is_ok())
            && PAIRS
                .into_iter()
                .all(|(i, j)| p[i] == EMPTY || p[i] != p[j])
            && self.compatible_cores(p)
    }
    fn check(&self) -> Result<()> {
        if self.marks.len() >= usize::from(EMPTY)
            || self
                .base
                .iter()
                .any(|&id| id != EMPTY && usize::from(id) >= self.marks.len())
            || !self.valid(&self.base)
        {
            return Err(Issue::Eligibility);
        }
        for q in &self.slots {
            if q.windows(2).any(|w| w[0] >= w[1])
                || q.iter()
                    .any(|&x| x != EMPTY && usize::from(x) >= self.marks.len())
            {
                return Err(Issue::Conflict);
            }
        }
        Ok(())
    }
    fn pair_count(&self, i: usize, j: usize) -> u128 {
        let a = &self.slots[i];
        let b = &self.slots[j];
        if i == 11 && self.marks.iter().any(|v| v.core_kind.is_some()) {
            // Count ordered pairs by type without allocating the Cartesian product.
            let key = |id| {
                self.mark(id)
                    .core_kind
                    .map_or(u32::from(id), |k| 65536 + u32::from(k))
            };
            let mut right = HashMap::new();
            for &id in b.iter().filter(|&&id| id != EMPTY) {
                *right.entry(key(id)).or_insert(0u128) += 1;
            }
            let blocked: u128 = a
                .iter()
                .filter(|&&id| id != EMPTY)
                .map(|&id| right.get(&key(id)).copied().unwrap_or(0))
                .sum();
            let [x, y] = [self.base[i], self.base[j]];
            // Always allow the unchanged original pair. Never allow a repeated physical row.
            let original = x != EMPTY && y != EMPTY && x != y && key(x) == key(y);
            return a.len() as u128 * b.len() as u128 - blocked + u128::from(original);
        }
        let duplicate = a
            .iter()
            .filter(|&&x| x != EMPTY && b.binary_search(&x).is_ok())
            .count();
        a.len() as u128 * b.len() as u128 - duplicate as u128
    }
    /// Count ordered, position-valid proposals. There may still be typed
    /// numerical exclusions, which are reported separately.
    pub fn volume(&self) -> Option<u128> {
        let sizes = PAIRS
            .into_iter()
            .map(|(i, j)| self.pair_count(i, j))
            .chain([2, 3, 4, 5, 6, 7, 10].map(|i| self.slots[i].len() as u128));
        sizes.into_iter().try_fold(1u128, u128::checked_mul)
    }
    pub(super) fn adjusted(&self, p: Plan, i: usize, x: u16) -> Option<Plan> {
        if let Some(key) = place(p, i, x) {
            if i < 11 || self.compatible_cores(&key) {
                return Some(key);
            }
        }
        let j = peer(i)?;
        if self.slots[j].binary_search(&p[i]).is_err() {
            return None;
        }
        let mut next = p;
        next[j] = p[i];
        next[i] = x;
        self.compatible_cores(&next).then_some(next)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    Complete,
    Bounded,
    Partial,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    pub key: Plan,
    pub line: Line,
    pub changes: u8,
}
impl Pick {
    fn order(&self, goal: Goal) -> impl Ord {
        (self.line.priority(goal, self.changes), Reverse(self.key))
    }
}
#[derive(Clone, Debug)]
pub struct Leads {
    pub goal: Goal,
    pub best: Pick,
    pub same_gear: Pick,
    pub same_cores: Pick,
    pub minimal: Pick,
    pub same_sets: Pick,
}
#[derive(Clone, Debug)]
pub struct Report {
    pub base: Pick,
    pub leads: Vec<Leads>,
    pub volume: Option<u128>,
    pub evaluated: usize,
    pub skipped: usize,
    pub coverage: Coverage,
    pub set_seeds: usize,
    pub sides: usize,
    pub pair_seeds: usize,
}
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    pub exact: usize,
    pub proposals: usize,
    pub threads: usize,
}
impl Default for Limit {
    fn default() -> Self {
        Self {
            exact: 80_000,
            proposals: 420_000,
            threads: thread::available_parallelism()
                .map_or(1, usize::from)
                .min(8),
        }
    }
}
pub trait Score: Sync {
    fn eval(&self, key: Plan) -> Result<Line>;
}
impl<T: Sync + Fn(Plan) -> Result<Line>> Score for T {
    fn eval(&self, p: Plan) -> Result<Line> {
        self(p)
    }
}
struct Search<'a, S> {
    domain: &'a Domain,
    limit: Limit,
    goals: &'a [Goal],
    model: &'a S,
    rows: Vec<Pick>,
    seen: HashMap<Plan, Option<usize>>,
    set_seeds: usize,
    sides: usize,
    pair_seeds: usize,
}
impl<S: Score> Search<'_, S> {
    fn lookup(&self, key: &Plan) -> Option<Line> {
        self.seen
            .get(key)
            .copied()
            .flatten()
            .map(|i| self.rows[i].line)
    }
    fn remaining(&self) -> usize {
        self.limit.proposals.saturating_sub(self.seen.len())
    }
    fn batch(&mut self, keys: impl IntoIterator<Item = Plan>) -> Result<usize> {
        let mut todo = Vec::new();
        for p in keys {
            if self.remaining() == 0 {
                break;
            }
            if let std::collections::hash_map::Entry::Vacant(e) = self.seen.entry(p) {
                if !self.domain.valid(&p) {
                    return Err(Issue::Conflict);
                }
                e.insert(None);
                todo.push(p);
            }
        }
        if todo.is_empty() {
            return Ok(0);
        }
        let count = todo.len();
        let model = self.model;
        let mut result = vec![Err(Issue::Conflict); count];
        let size = count.div_ceil(self.limit.threads.clamp(1, 16)).max(128);
        let fill = |input: &[Plan], out: &mut [Result<Line>]| {
            for (&p, x) in input.iter().zip(out) {
                *x = model.eval(p);
            }
        };
        if count <= size {
            fill(&todo, &mut result);
        } else {
            thread::scope(|scope| {
                let mut tasks = Vec::new();
                for (input, out) in todo.chunks(size).zip(result.chunks_mut(size)) {
                    tasks.push(scope.spawn(move || fill(input, out)));
                }
                tasks
                    .into_iter()
                    .try_for_each(|job| job.join().map_err(|_| Issue::Conflict))
            })?;
        }
        for (p, value) in todo.into_iter().zip(result) {
            match value {
                Ok(line) => {
                    let changes = p
                        .iter()
                        .zip(self.domain.base)
                        .filter(|(a, b)| **a != *b)
                        .count() as u8;
                    self.seen.insert(p, Some(self.rows.len()));
                    self.rows.push(Pick {
                        key: p,
                        line,
                        changes,
                    });
                }
                Err(e) if p == self.domain.base => return Err(e),
                Err(Issue::Unsupported | Issue::Range | Issue::Growth | Issue::Eligibility) => {}
                Err(e @ (Issue::Conflict | Issue::UnknownItem | Issue::Layout)) => return Err(e),
            }
        }
        Ok(count)
    }
    fn exhaustive(&mut self) -> Result<()> {
        fn visit(d: &Domain, p: Plan, i: usize, rows: &mut Vec<Plan>) {
            if i == SLOTS {
                if d.compatible_cores(&p) {
                    rows.push(p);
                }
                return;
            }
            for &id in &d.slots[i] {
                if let Some(key) = place(p, i, id) {
                    visit(d, key, i + 1, rows);
                }
            }
        }
        let mut rows = Vec::new();
        visit(self.domain, [EMPTY; SLOTS], 0, &mut rows);
        self.batch(rows)?;
        Ok(())
    }
    fn lead(&self, goal: Goal, allow: impl Fn(&Plan) -> bool) -> Result<Pick> {
        self.rows
            .iter()
            .filter(|p| allow(&p.key))
            .max_by_key(|p| p.order(goal))
            .copied()
            .ok_or(Issue::Eligibility)
    }
    fn leads(&self, goal: Goal) -> Result<Leads> {
        let b = &self.domain.base;
        let best = self.lead(goal, |_| true)?;
        let minimal = self
            .rows
            .iter()
            .filter(|p| {
                u64::from(p.line.value(goal)) * 100 >= u64::from(best.line.value(goal)) * 99
            })
            .max_by_key(|p| (Reverse(p.changes), p.order(goal)))
            .copied()
            .ok_or(Issue::Conflict)?;
        let same_sets = self
            .rows
            .iter()
            .filter(|p| !p.line.lost_tiers)
            .max_by_key(|p| p.order(goal))
            .copied()
            .ok_or(Issue::Conflict)?;
        Ok(Leads {
            goal,
            best,
            minimal,
            same_sets,
            same_gear: self.lead(goal, |p| p[..11] == b[..11])?,
            same_cores: self.lead(goal, |p| p[11..] == b[11..])?,
        })
    }
    fn singles(&mut self, start: Plan) -> Result<usize> {
        let d = self.domain;
        self.batch(
            d.slots
                .iter()
                .enumerate()
                .flat_map(|(i, q)| q.iter().filter_map(move |&id| d.adjusted(start, i, id))),
        )
    }
    fn values(&self, start: Plan, goal: Goal) -> Result<plan::Weights> {
        let base = self.lookup(&start).ok_or(Issue::Conflict)?;
        Ok(std::array::from_fn(|i| {
            self.domain.slots[i]
                .iter()
                .map(|&id| {
                    let score = self
                        .domain
                        .adjusted(start, i, id)
                        .and_then(|p| self.lookup(&p));
                    let delta = score.map_or(-1_000_000_000_000i64, |line| {
                        (i64::from(line.value(goal)) - i64::from(base.value(goal))) * 128
                            - i64::from(start[i] != id)
                    });
                    (id, delta)
                })
                .collect()
        }))
    }

    fn pair(
        &mut self,
        start: Plan,
        i: usize,
        j: usize,
        budget: usize,
        values: &plan::Weights,
    ) -> Result<usize> {
        let mut candidates = Vec::new();
        let limit = budget.min(self.remaining());
        if limit == 0 {
            return Ok(0);
        }
        let a = &values[i];
        let b = &values[j];
        // Widen both axes. A large bag must not consume the entire budget on
        // the first few records of the first slot.
        'outer: for k in 0..a.len().max(b.len()) {
            for (q, z, e, other) in [(a, b, i, j), (b, a, j, i)] {
                let Some(&(id, _)) = q.get(k) else {
                    continue;
                };
                for &(x, _) in z.iter().skip(k + usize::from(e == j)) {
                    if id != EMPTY && id == x {
                        continue;
                    }
                    let mut key = start;
                    key[e] = id;
                    key[other] = x;
                    if !self.domain.compatible_cores(&key) {
                        continue;
                    }
                    candidates.push(key);
                    if candidates.len() >= limit {
                        break 'outer;
                    }
                }
            }
        }
        self.batch(candidates)
    }
    fn propose_sets(&mut self, p: Plan, goal: Goal, budget: usize) -> Result<plan::Weights> {
        let mut values = self.values(p, goal)?;
        plan::sort_weights(&mut values);
        let (n, proposals) = plan::seeds(self.domain, &values, p);
        self.sides = n;
        self.set_seeds += self.batch(proposals.into_iter().take(budget))?;
        Ok(values)
    }
    fn cross(&mut self) -> Result<()> {
        let mut cores = Vec::new();
        let mut layouts = Vec::new();
        for &goal in self.goals {
            let mut pairs = BTreeMap::new();
            let mut page = BTreeMap::new();
            for &r in &self.rows {
                let pair = [r.key[11], r.key[12]];
                let update = |winner: &mut Pick| {
                    if winner.order(goal) < r.order(goal) {
                        *winner = r;
                    }
                };
                pairs.entry(pair).and_modify(update).or_insert(r);
                page.entry(std::array::from_fn::<u16, 11, _>(|i| r.key[i]))
                    .and_modify(update)
                    .or_insert(r);
            }
            let top = |mut values: Vec<Pick>, limit: usize| {
                if values.len() > limit {
                    values.select_nth_unstable_by_key(limit, |p| Reverse(p.order(goal)));
                    values.truncate(limit);
                }
                values.sort_by_key(|p| Reverse(p.order(goal)));
                values
            };
            cores.extend(top(pairs.into_values().collect(), 12));
            layouts.extend(top(page.into_values().collect(), 96));
        }
        self.batch(layouts.into_iter().flat_map(|p| {
            cores.iter().map(move |c| {
                let mut key = p.key;
                key[11..].copy_from_slice(&c.key[11..]);
                key
            })
        }))?;
        Ok(())
    }
    fn exchanges(&mut self, p: Plan, goal: Goal, width: usize) -> Result<()> {
        self.singles(p)?;
        let mut values = self.values(p, goal)?;
        plan::sort_weights(&mut values);
        let mut keys = Vec::new();
        for (i, a) in values.iter().enumerate() {
            for (j, b) in values.iter().enumerate().skip(i + 1) {
                for &(x, _) in a.iter().filter(|v| v.0 != p[i]).take(width) {
                    for &(y, _) in b.iter().filter(|v| v.0 != p[j]).take(width) {
                        let mut next = p;
                        next[i] = x;
                        next[j] = y;
                        if PAIRS
                            .into_iter()
                            .all(|(l, r)| next[l] == EMPTY || next[l] != next[r])
                            && self.domain.compatible_cores(&next)
                        {
                            keys.push(next);
                        }
                    }
                }
            }
        }
        self.pair_seeds += self.batch(keys)?;
        Ok(())
    }
    fn bounded(&mut self) -> Result<()> {
        let base = self.domain.base;
        self.singles(base)?;
        let mut weights = Vec::new();
        for &goal in self.goals {
            weights.push(self.propose_sets(base, goal, 20_000)?);
        }
        let first = &weights[0];
        let allowance = (self.remaining() / 2).min(125_000);
        self.pair_seeds += self.pair(base, 11, 12, allowance, first)?;
        self.cross()?;
        let mut expanded = HashSet::new();
        let mut patterned = HashSet::new();
        for round in 0..8 {
            if self.remaining() == 0 {
                break;
            }
            let mut starts = Vec::new();
            let extra = self.goals.contains(&Goal::Duration).then_some(Goal::Length);
            for goal in self.goals.iter().copied().chain(extra) {
                let best = self.lead(goal, |_| true)?;
                let fixed = self.lead(goal, |p| p[11..] == base[11..])?;
                starts.push((best.key, goal, true));
                if fixed.key != best.key {
                    starts.push((fixed.key, goal, false));
                }
            }
            let mut changed = false;
            for (p, goal, leader) in starts {
                if self.remaining() == 0 {
                    break;
                }
                if expanded.insert(p) {
                    self.singles(p)?;
                    changed = true;
                }
                if leader && round < 3 && patterned.insert((p, goal as u8)) {
                    let sorted = self.propose_sets(p, goal, 8_000)?;
                    if round == 0 && goal != Goal::Length {
                        self.pair_seeds += self.pair(p, 8, 9, 12_000, &sorted)?;
                        self.pair_seeds += self.pair(p, 0, 1, 4_000, &sorted)?;
                    }
                    changed = true;
                }
            }
            if !changed {
                break;
            }
            self.cross()?;
        }
        let extra = self.goals.contains(&Goal::Duration).then_some(Goal::Length);
        let mut refined = HashSet::new();
        for _ in 0..4 {
            for goal in self.goals.iter().copied().chain(extra) {
                let p = self.lead(goal, |_| true)?;
                if self.remaining() > 0 && refined.insert((p.key, goal as u8)) {
                    self.exchanges(p.key, goal, 10)?;
                }
            }
        }
        // Explore additional basins, retaining both immovable and replacement
        // core comparisons. A distinct marker composition is a real restart.
        for &goal in self.goals {
            let mut signatures = HashSet::new();
            let mut points = self.rows.clone();
            points.sort_by_key(|p| Reverse(p.order(goal)));
            let mut starts = 0usize;
            for p in points {
                if self.remaining() == 0 || starts == 5 {
                    break;
                }
                let mut composition = p.key.map(|k| self.domain.mark(k).side);
                composition[..11].sort_unstable();
                if !signatures.insert(composition) || !expanded.insert(p.key) {
                    continue;
                }
                self.singles(p.key)?;
                starts += 1;
            }
        }
        if self.remaining() != 0 {
            self.cross()?;
        }
        for _ in 0..6 {
            let mut progress = false;
            for &goal in self.goals {
                for p in [
                    self.lead(goal, |_| true)?,
                    self.lead(goal, |p| p[11..] == base[11..])?,
                ] {
                    if self.remaining() != 0 && expanded.insert(p.key) {
                        self.singles(p.key)?;
                        progress = true;
                    }
                }
            }
            if !progress {
                break;
            }
        }
        Ok(())
    }
}

pub fn solve(domain: &Domain, model: &impl Score, goals: &[Goal], limit: Limit) -> Result<Report> {
    domain.check()?;
    if goals.is_empty() || goals.len() > 3 || limit.proposals == 0 {
        return Err(Issue::Eligibility);
    }
    let volume = domain.volume();
    let mut state = Search {
        domain,
        model,
        limit,
        goals,
        rows: Vec::new(),
        seen: HashMap::new(),
        set_seeds: 0,
        sides: 0,
        pair_seeds: 0,
    };
    state.batch([domain.base])?;
    let base = state.rows[0];
    if volume.is_some_and(|v| v <= limit.exact.min(limit.proposals) as u128) {
        state.exhaustive()?;
        if volume != Some(state.seen.len() as u128) {
            return Err(Issue::Conflict);
        }
    } else {
        state.bounded()?;
    }
    let leads = goals
        .iter()
        .map(|&g| state.leads(g))
        .collect::<Result<Vec<_>>>()?;
    let skipped = state.seen.len() - state.rows.len();
    let coverage = if skipped != 0 {
        Coverage::Partial
    } else if volume == Some(state.rows.len() as u128) {
        Coverage::Complete
    } else {
        Coverage::Bounded
    };
    for p in leads
        .iter()
        .flat_map(|l| [l.best, l.same_gear, l.same_cores, l.minimal, l.same_sets])
        .chain([base])
    {
        if !domain.valid(&p.key) || model.eval(p.key)? != p.line {
            return Err(Issue::Conflict);
        }
    }
    Ok(Report {
        base,
        leads,
        volume,
        evaluated: state.rows.len(),
        coverage,
        skipped,
        set_seeds: state.set_seeds,
        sides: state.sides,
        pair_seeds: state.pair_seeds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blank(n: usize) -> Domain {
        Domain {
            base: [EMPTY; SLOTS],
            slots: std::array::from_fn(|_| vec![EMPTY]),
            marks: vec![Mark::default(); n],
        }
    }
    fn line(six: u32, total: u32) -> Line {
        Line {
            six,
            total,
            ..Line::default()
        }
    }
    #[test]
    fn preserving_tiers_does_not_freeze_the_equipment() -> Result<()> {
        let mut d = blank(3);
        d.slots[0] = vec![0, 1, 2];
        d.base[0] = 0;
        let score = |p: Plan| {
            Ok(Line {
                lost_tiers: p[0] == 1,
                ..line([5, 12, 11][usize::from(p[0])], 0)
            })
        };
        let report = solve(&d, &score, &[Goal::Opening], Limit::default())?;
        let lead = &report.leads[0];
        assert_eq!(
            [
                lead.same_gear.key[0],
                lead.best.key[0],
                lead.same_sets.key[0]
            ],
            [0, 1, 2]
        );
        Ok(())
    }
    #[test]
    fn every_ordered_assignment_matches_an_independent_oracle() -> Result<()> {
        let mut d = blank(12);
        d.slots[0] = vec![0, 1];
        d.base[0] = 0;
        d.slots[1] = vec![0, 1, 2, EMPTY];
        d.slots[5] = vec![9, 10, EMPTY];
        d.slots[8] = vec![3, 4, EMPTY];
        d.slots[9] = vec![3, 4, EMPTY];
        d.slots[11] = vec![5, 6, 7, EMPTY];
        d.slots[12] = vec![5, 6, 7, EMPTY];
        let score = |p: Plan| {
            let x = p.iter().enumerate().fold(0u32, |v, (i, &id)| {
                v.wrapping_mul(7919)
                    .wrapping_add(u32::from(id) ^ (i as u32))
            });
            Ok(line(x, x.rotate_left(9)))
        };
        let mut oracle = [0u32; 2];
        let mut count = 0;
        for &a in &d.slots[0] {
            for &b in &d.slots[1] {
                if a == b {
                    continue;
                }
                for &c in &d.slots[5] {
                    for &l in &d.slots[8] {
                        for &r in &d.slots[9] {
                            if l != EMPTY && l == r {
                                continue;
                            }
                            for &x in &d.slots[11] {
                                for &y in &d.slots[12] {
                                    if x != EMPTY && x == y {
                                        continue;
                                    }
                                    let mut p = d.base;
                                    for (i, id) in
                                        [(0, a), (1, b), (5, c), (8, l), (9, r), (11, x), (12, y)]
                                    {
                                        p[i] = id;
                                    }
                                    let q = score(p)?;
                                    oracle[0] = oracle[0].max(q.six);
                                    oracle[1] = oracle[1].max(q.total);
                                    count += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        let got = solve(
            &d,
            &score,
            &[Goal::Opening, Goal::Duration],
            Limit::default(),
        )?;
        assert_eq!(got.coverage, Coverage::Complete);
        assert_eq!(got.evaluated, count);
        assert_eq!(got.volume, Some(count as u128));
        assert_eq!(
            [got.leads[0].best.line.six, got.leads[1].best.line.total],
            oracle
        );
        Ok(())
    }
    #[test]
    fn joint_threshold_trap_requires_a_scroll_discount_and_five_weak_pieces() -> Result<()> {
        let mut d = blank(60);
        for i in 0..11 {
            let id = (i * 4) as u16;
            d.slots[i] = vec![id, id + 1, id + 2, id + 3];
            d.base[i] = id;
            d.marks[usize::from(id + 1)] = Mark {
                side: if matches!(i,0..=2|8..=10) { 4 } else { 7 },
                member: if matches!(i, 3..=7) { id } else { 0 },
                plus: true,
                reduced: i == 9,
                core_kind: None,
            };
            d.marks[usize::from(id + 2)] = Mark {
                side: 4,
                ..Mark::default()
            };
        }
        let score = |p: Plan| {
            let mut a = 0;
            let mut b = 0;
            let mut reduction = 0;
            for &k in &p[..11] {
                let m = d.mark(k);
                if m.side == 4 {
                    a += 1;
                }
                if m.side == 7 && m.plus {
                    b += 1;
                }
                if m.reduced {
                    reduction = 1;
                }
            }
            let v = 100 - a - b + u32::from(a + reduction >= 7 && b + reduction >= 6) * 500;
            Ok(line(v, v))
        };
        let got = solve(
            &d,
            &score,
            &[Goal::Opening],
            Limit {
                exact: 0,
                proposals: 5000,
                threads: 2,
            },
        )?;
        assert_eq!(got.coverage, Coverage::Bounded);
        assert_eq!(got.leads[0].best.line.six, 589);
        assert!(got.set_seeds > 0 && got.evaluated <= 5000);
        assert_eq!(got.leads[0].best.key[10] % 4, 1);
        Ok(())
    }
    #[test]
    fn typed_core_pairs_match_an_independent_count_and_keep_the_reference() -> Result<()> {
        let mut d = blank(4);
        for (i, k) in [12, 12, 12, 25].into_iter().enumerate() {
            d.marks[i].core_kind = Some(k);
        }
        d.slots[11] = vec![0, 1, 2, 3];
        d.slots[12] = vec![0, 1, 2, 3];
        d.base[11] = 0;
        d.base[12] = 1;
        let model = |p: Plan| Ok(line(u32::from(p[11]) + u32::from(p[12]), 10));
        assert_eq!(d.volume(), Some(7));
        let r = solve(&d, &model, &[Goal::Opening], Limit::default())?;
        assert_eq!(r.evaluated, 7);
        assert_eq!(r.coverage, Coverage::Complete);
        assert_eq!(r.leads[0].best.line.six, 5);
        assert!(d.adjusted(d.base, 11, 2).is_none());
        d.base[12] = 3;
        assert_eq!(d.volume(), Some(6));
        let changed = d.adjusted(d.base, 12, 2).ok_or(Issue::Conflict)?;
        assert_eq!(changed[11..], [3, 2]);
        let deep = solve(
            &d,
            &model,
            &[Goal::Opening],
            Limit {
                exact: 0,
                proposals: 50,
                threads: 1,
            },
        )?;
        assert_eq!(deep.leads[0].best.line.six, 5);
        d.slots[11].push(EMPTY);
        d.slots[12].push(EMPTY);
        assert_eq!(d.volume(), Some(15));
        Ok(())
    }
    #[test]
    fn exclusions_are_counted_and_never_claim_completion() -> Result<()> {
        let mut d = blank(2);
        d.slots[9] = vec![0, 1, EMPTY];
        let score = |p: Plan| {
            if p[9] == 1 {
                Err(Issue::Unsupported)
            } else {
                Ok(line(4, 6))
            }
        };
        let report = solve(&d, &score, &[Goal::Opening], Limit::default())?;
        assert_eq!(report.coverage, Coverage::Partial);
        assert_eq!(report.skipped, 1);
        assert_eq!(report.leads[0].best.key, d.base);
        d.base[9] = 1;
        assert!(matches!(
            solve(&d, &score, &[Goal::Opening], Limit::default()),
            Err(Issue::Unsupported)
        ));
        Ok(())
    }
}
