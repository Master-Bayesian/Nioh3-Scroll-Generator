//! Complete damage maximization. Independent factor-count validation,
//! admissible integer packet bounds, exact load-cap feasibility pruning,
//! greedy incumbent seeding, cooperative cancellation, work/memory budgets,
//! actual-plan scoring, and witness replay.
use super::{
    dominance::{CompiledRules, MemoKey, Rules},
    packets::{attack_ordered, Packets},
    partition::{Hull, Shape, Value, ATK_ARMED, CHANGE, ELEMENTAL, LOST, TOTAL_RATE, WEIGHT},
    parts::{self, Choice, Graph, WorkBudget},
    search::Engine,
    solver::{Execution, Pick, Report, Winners, PAIRS},
    Issue, Result,
};
use nioh3_water::exact::{Algebra, Id, Proof};
use std::{
    cmp::Reverse,
    collections::{BTreeSet, HashMap},
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

#[inline]
fn value_nz_mask(v: &Value, width: usize) -> u128 {
    let mut mask = 0u128;
    for i in 0..width {
        if v.0[i] != 0 {
            mask |= 1u128 << i;
        }
    }
    mask
}

#[derive(Clone)]
struct Aggregate {
    wins: Winners,
    proof: Proof,
    nodes: usize,
    diagrams: usize,
    branches: u64,
}
impl Aggregate {
    fn new(wins: Winners) -> Self {
        Self {
            wins,
            proof: Proof::default(),
            nodes: 0,
            diagrams: 0,
            branches: 0,
        }
    }
    fn merge(&mut self, x: Self) -> Result<()> {
        self.wins.combine(&x.wins);
        self.nodes += x.nodes;
        self.diagrams += x.diagrams;
        self.branches += x.branches;
        let a = &mut self.proof;
        let b = x.proof;
        a.bounded = a.bounded.checked_add(b.bounded).ok_or(Issue::Range)?;
        a.dominated = a.dominated.checked_add(b.dominated).ok_or(Issue::Range)?;
        a.equivalent = a.equivalent.checked_add(b.equivalent).ok_or(Issue::Range)?;
        a.leaves = a.leaves.checked_add(b.leaves).ok_or(Issue::Range)?;
        a.infeasible = a.infeasible.checked_add(b.infeasible).ok_or(Issue::Range)?;
        Ok(())
    }
}
/// Yang has no set edge. Separate the original pair from replacements so
/// that a better core can never eliminate the fixed-core optimum.
/// Partition replacements with an axis-aligned 3D k-d tree over `(ATK_ARMED, TOTAL_RATE, ELEMENTAL)`
/// so high-ATK and high-%-damage cores occupy disjoint tight bounding hulls.
struct Tree {
    hull: Hull,
    count: u128,
    split: Option<Box<[Tree; 2]>>,
    start: usize,
    end: usize,
}
impl Tree {
    fn build(s: &Shape, rows: &mut [Choice], start: usize, end: usize) -> Self {
        let mut hull = Hull::point(rows[start].value);
        let mut count = 0;
        let split = if end - start > 4 {
            let slice = &mut rows[start..end];
            let atk_w = u64::from(s.bonus.lambdas().0.clamp(40, 250));
            let spread = |axis: usize, weight: u64| -> u64 {
                let mut lo = u32::MAX;
                let mut hi = 0u32;
                for c in slice.iter() {
                    let v = c.value.0[axis];
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                u64::from(hi.saturating_sub(lo)).saturating_mul(weight)
            };
            let s_atk = spread(ATK_ARMED, atk_w);
            let s_rate = spread(TOTAL_RATE, 1);
            let s_elem = spread(ELEMENTAL, 1);
            let split_axis = if s_atk >= s_rate && s_atk >= s_elem {
                ATK_ARMED
            } else if s_rate >= s_elem {
                TOTAL_RATE
            } else {
                ELEMENTAL
            };
            let mid_rel = slice.len() / 2;
            slice.select_nth_unstable_by_key(mid_rel, |c| (Reverse(c.value.0[split_axis]), c.plan));
            let mid = start + mid_rel;
            let a = Self::build(s, rows, start, mid);
            let b = Self::build(s, rows, mid, end);
            hull = a.hull;
            s.include(&mut hull, &b.hull);
            count = a.count + b.count;
            if s.order(&b.hull) > s.order(&a.hull) {
                Some(Box::new([b, a]))
            } else {
                Some(Box::new([a, b]))
            }
        } else {
            for c in &rows[start..end] {
                s.include(&mut hull, &Hull::point(c.value));
                count += c.count;
            }
            None
        };
        Self {
            hull,
            count,
            split,
            start,
            end,
        }
    }
}
struct Traverse<'a, 'b, 'c> {
    e: &'a Engine<'b>,
    s: &'a Shape,
    graph: &'a Graph,
    skip_jump: &'a [Id],
    node_rule_idx: &'a [u32],
    compiled_rules: &'a [CompiledRules],
    cores: &'a [Choice],
    trees: &'a [Tree],
    total_yang: u128,
    yang_dropped: u128,
    score: &'a Packets,
    rules: &'a Rules,
    memo: Vec<Vec<MemoKey>>,
    max_branches: u64,
    cancel: Option<&'c AtomicBool>,
    out: &'a mut Aggregate,
}
impl Traverse<'_, '_, '_> {
    #[inline]
    fn check_limits(&self) -> Result<()> {
        if (self.out.branches & 255) == 0
            && self
                .cancel
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(Issue::Cancelled);
        }
        if self.out.branches >= self.max_branches {
            return Err(Issue::Budget);
        }
        Ok(())
    }
    fn seed_greedy(&mut self, root: Id) -> Result<()> {
        // Deterministically probe a width-16 beam guided by exact upper bounds plus
        // constraint-focused walks to establish tight feasible incumbents for all 5
        // objectives before full exact traversal. Never mutates proof counters.
        let mut samples = Vec::<Choice>::new();
        let top_core_hull = self.trees[0].hull;
        {
            const BEAM_W: usize = 16;
            let mut beam: Vec<(Id, Choice)> = vec![(root, Choice::default())];
            loop {
                if beam.is_empty() {
                    break;
                }
                if self.graph.get(beam[0].0).edges.is_empty() {
                    for (_, row) in beam {
                        samples.push(row);
                    }
                    break;
                }
                let mut next: Vec<(u32, i64, Id, Choice)> = Vec::new();
                for (id, row) in beam {
                    let node = self.graph.get(id);
                    for edge in node.edges.iter().take(8) {
                        let opt = &self.graph.options[edge.bucket as usize];
                        let child_hull = &self.graph.get(edge.child).hull;
                        for c in opt.choices.choices.iter().take(2) {
                            let cand = row.append(self.s, c, opt.mask);
                            let g = self.s.product(&Hull::point(cand.value), child_hull);
                            let h = self.s.product(&g, &top_core_hull);
                            if !self.s.feasible_hull(&h) {
                                continue;
                            }
                            let u = self.score.upper(self.s, &h);
                            let ord = self.s.order(&g);
                            next.push((u, ord, edge.child, cand));
                        }
                    }
                }
                next.sort_unstable_by(|a, b| {
                    b.0.cmp(&a.0)
                        .then_with(|| b.1.cmp(&a.1))
                        .then_with(|| a.3.plan.cmp(&b.3.plan))
                });
                let mut kept: Vec<(Id, Choice)> = Vec::with_capacity(BEAM_W);
                for (_, _, cid, cand) in next {
                    if kept.len() >= BEAM_W {
                        break;
                    }
                    if !kept.iter().any(|(kid, kc)| *kid == cid && kc.value == cand.value) {
                        kept.push((cid, cand));
                    }
                }
                beam = kept;
            }
        }
        let walk = |mode: u8, out: &mut Vec<Choice>| {
            let mut id = root;
            let mut row = Choice::default();
            loop {
                let node = self.graph.get(id);
                if node.edges.is_empty() {
                    out.push(row);
                    break;
                }
                let mut best: Option<(i64, usize, usize)> = None;
                for (ei, edge) in node.edges.iter().enumerate() {
                    let opt = &self.graph.options[edge.bucket as usize];
                    let child_hull = &self.graph.get(edge.child).hull;
                    for (ci, c) in opt.choices.choices.iter().enumerate().take(4) {
                        let next_val = self.s.add(row.value, &c.value);
                        let combined = self.s.product(&Hull::point(next_val), child_hull);
                        let key = match mode {
                            0 => self.s.order(&combined),
                            1 => {
                                // Prefer feasible / lightest weight
                                -i64::from(combined.lo.0[WEIGHT]) * 1000
                                    + self.s.order(&combined) / 100
                            }
                            2 => {
                                // Prefer zero gear changes (same_gear / minimal)
                                -i64::from(combined.lo.0[CHANGE]) * 1_000_000
                                    + self.s.order(&combined)
                            }
                            _ => {
                                // Prefer preserved tiers (same_sets)
                                -i64::from(combined.lo.0[LOST]) * 1_000_000
                                    + self.s.order(&combined)
                            }
                        };
                        if best.is_none_or(|b| key > b.0) {
                            best = Some((key, ei, ci));
                        }
                    }
                }
                let Some((_, ei, ci)) = best else {
                    break;
                };
                let edge = node.edges[ei];
                let opt = &self.graph.options[edge.bucket as usize];
                row = row.append(self.s, &opt.choices.choices[ci], opt.mask);
                id = edge.child;
            }
        };
        for mode in 0..4u8 {
            walk(mode, &mut samples);
        }
        // Pair each sampled gear plan with top Yang choices (original at 0, top 8 sorted,
        // plus for the top 2 gear plans sweep all Yang cores so no niche core is missed).
        let mut core_indices = vec![0usize];
        for i in 1..self.cores.len().min(12) {
            core_indices.push(i);
        }
        for (gi, gear) in samples.into_iter().enumerate() {
            let mut try_core = |yang: &Choice| {
                let key = gear.append(self.s, yang, 3 << 11).plan;
                if let Ok(eval) = self.e.evaluate_at(key, self.s.hand, None) {
                    if self.e.load_cap.satisfies(
                        eval.assembly.weight,
                        eval.vitals.capacity,
                        eval.vitals.agility,
                    ) {
                        let p = Pick::checked(key, self.e.domain.base, self.s.hand, eval.line);
                        self.out.wins.record(p);
                    }
                }
            };
            if gi < 2 && self.cores.len() <= 512 {
                for yang in self.cores {
                    try_core(yang);
                }
            } else {
                for &ci in &core_indices {
                    try_core(&self.cores[ci]);
                }
            }
        }
        // Greedy iterative revert from the best found feasible plan toward `base` to seed
        // tight `at_most[0..=12]` incumbents for the 99% `minimal` objective (< 80 evals).
        if let Some(best_pick) = self.out.wins.best() {
            if best_pick.hand == self.s.hand {
                let base = self.e.domain.base;
                let mut cur = best_pick.key;
                for _ in 0..12 {
                    let mut best_next: Option<(u32, [u16; super::solver::SLOTS])> = None;
                    for slot in 0..super::solver::SLOTS {
                        if slot == self.s.hand || cur[slot] == base[slot] {
                            continue;
                        }
                        let mut cand = cur;
                        cand[slot] = base[slot];
                        // Resolve pair collision by reverting the paired slot too when needed.
                        for (a, b) in PAIRS {
                            if slot == a && cand[a] != super::solver::EMPTY && cand[a] == cand[b] {
                                cand[b] = base[b];
                            } else if slot == b
                                && cand[b] != super::solver::EMPTY
                                && cand[b] == cand[a]
                            {
                                cand[a] = base[a];
                            }
                        }
                        if !self.e.domain.valid(&cand) {
                            continue;
                        }
                        if let Ok(eval) = self.e.evaluate_at(cand, self.s.hand, None) {
                            if self.e.load_cap.satisfies(
                                eval.assembly.weight,
                                eval.vitals.capacity,
                                eval.vitals.agility,
                            ) {
                                let p = Pick::checked(
                                    cand,
                                    self.e.domain.base,
                                    self.s.hand,
                                    eval.line,
                                );
                                let sc = p.score();
                                self.out.wins.record(p);
                                if best_next.is_none_or(|bn| sc > bn.0) {
                                    best_next = Some((sc, cand));
                                }
                            }
                        }
                    }
                    let Some((_, next_plan)) = best_next else {
                        break;
                    };
                    cur = next_plan;
                }
            }
        }
        Ok(())
    }
    fn score_leaf(&mut self, gear: &Choice, yang: &Choice, upper: u32) -> Result<()> {
        let key = gear.append(self.s, yang, 3 << 11).plan;
        let eval = self.e.evaluate_at(key, self.s.hand, None)?;
        let line = eval.line;
        let mult = gear.count.checked_mul(yang.count).ok_or(Issue::Range)?;
        if !self.e.load_cap.satisfies(
            eval.assembly.weight,
            eval.vitals.capacity,
            eval.vitals.agility,
        ) {
            self.out.proof.infeasible = self
                .out
                .proof
                .infeasible
                .checked_add(mult)
                .ok_or(Issue::Range)?;
            return Ok(());
        }
        if line.six > upper || line.six != line.total || line.lost_tiers != (gear.value.0[LOST] > 0)
        {
            return Err(Issue::Conflict);
        }
        let p = Pick::checked(key, self.e.domain.base, self.s.hand, line);
        if u32::from(p.changes) != gear.value.0[CHANGE] + yang.value.0[CHANGE] {
            return Err(Issue::Conflict);
        }
        self.out.wins.record(p);
        self.out.proof.leaves = self.out.proof.leaves.checked_add(1).ok_or(Issue::Range)?;
        self.out.proof.equivalent = self
            .out
            .proof
            .equivalent
            .checked_add(mult - 1)
            .ok_or(Issue::Range)?;
        Ok(())
    }
    #[inline]
    fn test(&self, g: &Hull, c: &Hull) -> TestOutcome {
        let h = self.s.product(g, c);
        if !self.s.feasible_hull(&h) {
            return TestOutcome::Infeasible;
        }
        let u = self.score.upper(self.s, &h);
        if self
            .out
            .wins
            .needed(u, g.lo.0[CHANGE], c.lo.0[CHANGE], g.lo.0[LOST] != 0)
        {
            TestOutcome::Explore(u)
        } else {
            TestOutcome::Bounded
        }
    }
    fn cores(&mut self, gear: &Choice, g: &Hull, node: &Tree) -> Result<()> {
        self.out.branches += 1;
        self.check_limits()?;
        match self.test(g, &node.hull) {
            TestOutcome::Infeasible => {
                let n = gear.count.checked_mul(node.count).ok_or(Issue::Range)?;
                self.out.proof.infeasible =
                    self.out.proof.infeasible.checked_add(n).ok_or(Issue::Range)?;
                return Ok(());
            }
            TestOutcome::Bounded => {
                let n = gear.count.checked_mul(node.count).ok_or(Issue::Range)?;
                self.out.proof.bounded =
                    self.out.proof.bounded.checked_add(n).ok_or(Issue::Range)?;
                return Ok(());
            }
            TestOutcome::Explore(_) => {}
        }
        if let Some(children) = &node.split {
            self.cores(gear, g, &children[0])?;
            self.cores(gear, g, &children[1])?;
        } else {
            for i in node.start..node.end {
                let item = &self.cores[i];
                match self.test(g, &Hull::point(item.value)) {
                    TestOutcome::Explore(upper) => self.score_leaf(gear, item, upper)?,
                    TestOutcome::Infeasible => {
                        let n = gear.count.checked_mul(item.count).ok_or(Issue::Range)?;
                        self.out.proof.infeasible =
                            self.out.proof.infeasible.checked_add(n).ok_or(Issue::Range)?;
                    }
                    TestOutcome::Bounded => {
                        let n = gear.count.checked_mul(item.count).ok_or(Issue::Range)?;
                        self.out.proof.bounded =
                            self.out.proof.bounded.checked_add(n).ok_or(Issue::Range)?;
                    }
                }
            }
        }
        Ok(())
    }
    #[inline]
    fn probe_tree(&self, g: &Hull, t: &Tree, depth_left: u8) -> TreePrune {
        match self.test(g, &t.hull) {
            TestOutcome::Infeasible => TreePrune {
                explore: false,
                infeasible_cores: t.count,
                bounded_cores: 0,
            },
            TestOutcome::Bounded => TreePrune {
                explore: false,
                infeasible_cores: 0,
                bounded_cores: t.count,
            },
            TestOutcome::Explore(_) => {
                if depth_left == 0 {
                    return TreePrune {
                        explore: true,
                        infeasible_cores: 0,
                        bounded_cores: 0,
                    };
                }
                if let Some(children) = &t.split {
                    let a = self.probe_tree(g, &children[0], depth_left - 1);
                    if a.explore {
                        return a;
                    }
                    let b = self.probe_tree(g, &children[1], depth_left - 1);
                    if b.explore {
                        return b;
                    }
                    TreePrune {
                        explore: false,
                        infeasible_cores: a.infeasible_cores + b.infeasible_cores,
                        bounded_cores: a.bounded_cores + b.bounded_cores,
                    }
                } else {
                    let mut inf = 0u128;
                    let mut bnd = 0u128;
                    for i in t.start..t.end {
                        let item = &self.cores[i];
                        match self.test(g, &Hull::point(item.value)) {
                            TestOutcome::Infeasible => inf += item.count,
                            TestOutcome::Bounded => bnd += item.count,
                            TestOutcome::Explore(_) => {
                                return TreePrune {
                                    explore: true,
                                    infeasible_cores: 0,
                                    bounded_cores: 0,
                                };
                            }
                        }
                    }
                    TreePrune {
                        explore: false,
                        infeasible_cores: inf,
                        bounded_cores: bnd,
                    }
                }
            }
        }
    }
    fn visit(&mut self, id: Id, row: Choice) -> Result<()> {
        let id = self.skip_jump[id.get() as usize - 1];
        self.out.branches += 1;
        self.check_limits()?;
        let node = self.graph.get(id);
        let paths = row.count.checked_mul(node.count).ok_or(Issue::Range)?;
        let total_paths = paths.checked_mul(self.total_yang).ok_or(Issue::Range)?;
        let g = self.s.product(&Hull::point(row.value), &node.hull);
        let mut any_explore = false;
        let mut pruned_inf = 0u128;
        let mut pruned_bnd = 0u128;
        for t in self.trees {
            let pr = self.probe_tree(&g, t, 3);
            if pr.explore {
                any_explore = true;
                break;
            }
            pruned_inf += pr.infeasible_cores;
            pruned_bnd += pr.bounded_cores;
        }
        if !any_explore {
            if pruned_bnd == 0 {
                self.out.proof.infeasible = self
                    .out
                    .proof
                    .infeasible
                    .checked_add(total_paths)
                    .ok_or(Issue::Range)?;
            } else {
                if pruned_inf > 0 {
                    let n = paths.checked_mul(pruned_inf).ok_or(Issue::Range)?;
                    self.out.proof.infeasible = self
                        .out
                        .proof
                        .infeasible
                        .checked_add(n)
                        .ok_or(Issue::Range)?;
                }
                if pruned_bnd > 0 {
                    let n = paths.checked_mul(pruned_bnd).ok_or(Issue::Range)?;
                    self.out.proof.bounded = self
                        .out
                        .proof
                        .bounded
                        .checked_add(n)
                        .ok_or(Issue::Range)?;
                }
                if self.yang_dropped > 0 {
                    let dom = paths
                        .checked_mul(self.yang_dropped)
                        .ok_or(Issue::Range)?;
                    self.out.proof.dominated = self
                        .out
                        .proof
                        .dominated
                        .checked_add(dom)
                        .ok_or(Issue::Range)?;
                }
            }
            return Ok(());
        }
        let node_idx = id.get() as usize - 1;
        let node_rules = &self.compiled_rules[self.node_rule_idx[node_idx] as usize];
        if node_rules.seen(
            self.e.model.r,
            self.rules,
            &mut self.memo[node_idx],
            row.value,
        )? {
            self.out.proof.dominated = self
                .out
                .proof
                .dominated
                .checked_add(total_paths)
                .ok_or(Issue::Range)?;
            return Ok(());
        }
        if node.edges.is_empty() {
            if self.yang_dropped > 0 {
                let dom = row
                    .count
                    .checked_mul(self.yang_dropped)
                    .ok_or(Issue::Range)?;
                self.out.proof.dominated = self
                    .out
                    .proof
                    .dominated
                    .checked_add(dom)
                    .ok_or(Issue::Range)?;
            }
            for t in self.trees {
                self.cores(&row, &g, t)?;
            }
        } else {
            for edge in &node.edges {
                let opt = &self.graph.options[edge.bucket as usize];
                let child = self.graph.get(edge.child);
                if opt.choices.dropped > 0 {
                    let dom = row
                        .count
                        .checked_mul(opt.choices.dropped)
                        .and_then(|v| v.checked_mul(child.count))
                        .and_then(|v| v.checked_mul(self.total_yang))
                        .ok_or(Issue::Range)?;
                    self.out.proof.dominated = self
                        .out
                        .proof
                        .dominated
                        .checked_add(dom)
                        .ok_or(Issue::Range)?;
                }
                // Edge-level hull pre-prune: when a bucket has multiple choices, test the
                // bucket's combined hull once before expanding each individual choice.
                if opt.choices.choices.len() > 1 {
                    let edge_part = self.s.product(&opt.hull, &child.hull);
                    let edge_g = self.s.product(&Hull::point(row.value), &edge_part);
                    let mut edge_explore = false;
                    let mut edge_inf = 0u128;
                    let mut edge_bnd = 0u128;
                    for t in self.trees {
                        let pr = self.probe_tree(&edge_g, t, 2);
                        if pr.explore {
                            edge_explore = true;
                            break;
                        }
                        edge_inf += pr.infeasible_cores;
                        edge_bnd += pr.bounded_cores;
                    }
                    if !edge_explore {
                        let active_opt = opt
                            .count
                            .checked_sub(opt.choices.dropped)
                            .ok_or(Issue::Conflict)?;
                        let active_paths = row
                            .count
                            .checked_mul(active_opt)
                            .and_then(|v| v.checked_mul(child.count))
                            .ok_or(Issue::Range)?;
                        if edge_bnd == 0 {
                            let n = active_paths
                                .checked_mul(self.total_yang)
                                .ok_or(Issue::Range)?;
                            self.out.proof.infeasible = self
                                .out
                                .proof
                                .infeasible
                                .checked_add(n)
                                .ok_or(Issue::Range)?;
                        } else {
                            if edge_inf > 0 {
                                let n = active_paths
                                    .checked_mul(edge_inf)
                                    .ok_or(Issue::Range)?;
                                self.out.proof.infeasible = self
                                    .out
                                    .proof
                                    .infeasible
                                    .checked_add(n)
                                    .ok_or(Issue::Range)?;
                            }
                            if edge_bnd > 0 {
                                let n = active_paths
                                    .checked_mul(edge_bnd)
                                    .ok_or(Issue::Range)?;
                                self.out.proof.bounded = self
                                    .out
                                    .proof
                                    .bounded
                                    .checked_add(n)
                                    .ok_or(Issue::Range)?;
                            }
                            if self.yang_dropped > 0 {
                                let dom = active_paths
                                    .checked_mul(self.yang_dropped)
                                    .ok_or(Issue::Range)?;
                                self.out.proof.dominated = self
                                    .out
                                    .proof
                                    .dominated
                                    .checked_add(dom)
                                    .ok_or(Issue::Range)?;
                            }
                        }
                        continue;
                    }
                }
                for c in &opt.choices.choices {
                    self.visit(edge.child, row.append(self.s, c, opt.mask))?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum TestOutcome {
    Explore(u32),
    Bounded,
    Infeasible,
}

#[derive(Clone, Copy)]
struct TreePrune {
    explore: bool,
    infeasible_cores: u128,
    bounded_cores: u128,
}

fn probe_tree_static(
    s: &Shape,
    score: &Packets,
    wins: &Winners,
    cores: &[Choice],
    g: &Hull,
    t: &Tree,
    depth_left: u8,
) -> TreePrune {
    let comb = s.product(g, &t.hull);
    let outcome = if !s.feasible_hull(&comb) {
        TestOutcome::Infeasible
    } else {
        let u = score.upper(s, &comb);
        if wins.needed(u, g.lo.0[CHANGE], t.hull.lo.0[CHANGE], g.lo.0[LOST] != 0) {
            TestOutcome::Explore(u)
        } else {
            TestOutcome::Bounded
        }
    };
    match outcome {
        TestOutcome::Infeasible => TreePrune {
            explore: false,
            infeasible_cores: t.count,
            bounded_cores: 0,
        },
        TestOutcome::Bounded => TreePrune {
            explore: false,
            infeasible_cores: 0,
            bounded_cores: t.count,
        },
        TestOutcome::Explore(_) => {
            if depth_left == 0 {
                return TreePrune {
                    explore: true,
                    infeasible_cores: 0,
                    bounded_cores: 0,
                };
            }
            if let Some(children) = &t.split {
                let a = probe_tree_static(s, score, wins, cores, g, &children[0], depth_left - 1);
                if a.explore {
                    return a;
                }
                let b = probe_tree_static(s, score, wins, cores, g, &children[1], depth_left - 1);
                if b.explore {
                    return b;
                }
                TreePrune {
                    explore: false,
                    infeasible_cores: a.infeasible_cores + b.infeasible_cores,
                    bounded_cores: a.bounded_cores + b.bounded_cores,
                }
            } else {
                let mut inf = 0u128;
                let mut bnd = 0u128;
                for item in &cores[t.start..t.end] {
                    let c_hull = Hull::point(item.value);
                    let comb = s.product(g, &c_hull);
                    if !s.feasible_hull(&comb) {
                        inf += item.count;
                    } else {
                        let u = score.upper(s, &comb);
                        if wins.needed(u, g.lo.0[CHANGE], c_hull.lo.0[CHANGE], g.lo.0[LOST] != 0) {
                            return TreePrune {
                                explore: true,
                                infeasible_cores: 0,
                                bounded_cores: 0,
                            };
                        }
                        bnd += item.count;
                    }
                }
                TreePrune {
                    explore: false,
                    infeasible_cores: inf,
                    bounded_cores: bnd,
                }
            }
        }
    }
}

fn diagram(
    e: &Engine<'_>,
    (hand, held): (usize, u16),
    credit: bool,
    winners: Winners,
    execution: Execution,
    cancel: Option<&AtomicBool>,
) -> Result<Aggregate> {
    if cancel.is_some_and(|f| f.load(Ordering::Relaxed)) {
        return Err(Issue::Cancelled);
    }
    let mut a = Aggregate::new(winners);
    let Some(mut s) = Shape::build(e, hand, held, credit)? else {
        return Ok(a);
    };
    let fixed_reduction = s.fixed.sets[usize::from(e.baseline.style)].reduction;
    let pre = attack_ordered(e, &s)?;
    if let Some(whole) = pre.whole_hull {
        s.tighten_bounds(&whole, pre.lambda_lo, pre.lambda_hi);
    }
    let mut pre_ordered = pre.attack_ordered;
    let (factors, mut yang_set, rules, pre_packets, pre_hull, core_hull) = loop {
        let mut budget = WorkBudget::new(
            execution.max_work,
            execution.max_nodes,
            execution.max_states,
            cancel,
        );
        let rules = Rules::new(
            e.model.r,
            &s,
            &e.trial,
            pre_ordered,
            pre.max_pool_up,
            pre.fixed_contact_elem,
        )?;
        let factors = parts::compile_factors(e, &s, &rules, &mut budget)?;
        let Some(pre_hull) = parts::cardinality_hull(&factors, &s, s.credit, fixed_reduction)
        else {
            return Ok(a);
        };
        let gear_hi = s.conditional(&pre_hull).hi;
        let yang_rules = rules.compile(value_nz_mask(&gear_hi, s.width));
        let yang_set = parts::yang(e, &s, &rules, &yang_rules, &mut budget)?;
        if yang_set.choices.is_empty() {
            return Err(Issue::Conflict);
        }
        let mut core_hull = Hull::point(yang_set.choices[0].value);
        for c in &yang_set.choices[1..] {
            s.include(&mut core_hull, &Hull::point(c.value));
        }
        let hull = s.product(&pre_hull, &core_hull);
        let packets = Packets::build(e, &s, &hull)?;
        if pre_ordered && !packets.ordered() {
            // Fail-closed guard: if hull revealed non-monotonic attack power,
            // rebuild with conservative attack-equality rules.
            pre_ordered = false;
            continue;
        }
        break (factors, yang_set, rules, packets, pre_hull, core_hull);
    };
    let rows = &mut yang_set.choices;
    let atk_w = u64::from(s.bonus.lambdas().0.clamp(40, 250));
    rows.sort_by_cached_key(|c| {
        let v = &c.value.0;
        (
            v[CHANGE] != 0,
            Reverse(
                u64::from(v[TOTAL_RATE])
                    + u64::from(v[ATK_ARMED]) * atk_w
                    + u64::from(v[ELEMENTAL]) / 5,
            ),
            c.plan,
        )
    });
    let mut trees = Vec::new();
    let rows_len = rows.len();
    if rows_len > 1 {
        trees.push(Tree::build(&s, rows, 1, rows_len));
    }
    trees.push(Tree::build(&s, rows, 0, 1));
    // Exact pre-ZDD root prune: test each core tree (replacement vs original)
    // with depth-3 k-d sub-hulls against the 24-state homomorphic cardinality hull.
    let mut pre_explore = false;
    let mut pre_inf = 0u128;
    let mut pre_bnd = 0u128;
    for t in &trees {
        let pr = probe_tree_static(&s, &pre_packets, &a.wins, rows, &pre_hull, t, 3);
        if pr.explore {
            pre_explore = true;
            break;
        }
        pre_inf += pr.infeasible_cores;
        pre_bnd += pr.bounded_cores;
    }
    if !pre_explore {
        let n_gear = parts::exact_count_dp(&factors, s.credit, fixed_reduction)?;
        if n_gear == 0 {
            return Ok(a);
        }
        let n = n_gear
            .checked_mul(yang_set.total_count)
            .ok_or(Issue::Range)?;
        if pre_bnd == 0 {
            a.proof.infeasible = a.proof.infeasible.checked_add(n).ok_or(Issue::Range)?;
        } else {
            if pre_inf > 0 {
                let tn = n_gear.checked_mul(pre_inf).ok_or(Issue::Range)?;
                a.proof.infeasible = a.proof.infeasible.checked_add(tn).ok_or(Issue::Range)?;
            }
            if pre_bnd > 0 {
                let tn = n_gear.checked_mul(pre_bnd).ok_or(Issue::Range)?;
                a.proof.bounded = a.proof.bounded.checked_add(tn).ok_or(Issue::Range)?;
            }
            if yang_set.dropped > 0 {
                let dom = n_gear.checked_mul(yang_set.dropped).ok_or(Issue::Range)?;
                a.proof.dominated = a.proof.dominated.checked_add(dom).ok_or(Issue::Range)?;
            }
        }
        a.proof.verify(n).map_err(|_| Issue::Conflict)?;
        a.nodes = 1;
        a.diagrams = 1;
        a.branches = 1;
        return Ok(a);
    }
    let mut build_budget = WorkBudget::new(
        execution.max_work,
        execution.max_nodes,
        execution.max_states,
        cancel,
    );
    let graph = parts::build_diagram(e, &s, factors, &mut build_budget)?;
    let Some(root) = graph.root else {
        return Ok(a);
    };
    let root_hull = graph.get(root).hull;
    let exact_hull = s.product(&root_hull, &core_hull);
    let packets = Packets::build(e, &s, &exact_hull)?;
    let n = graph
        .count()
        .checked_mul(yang_set.total_count)
        .ok_or(Issue::Range)?;
    let root_needs_explore = trees.iter().any(|t| {
        let comb = s.product(&root_hull, &t.hull);
        s.feasible_hull(&comb)
            && a.wins.needed(
                packets.upper(&s, &comb),
                root_hull.lo.0[CHANGE],
                t.hull.lo.0[CHANGE],
                root_hull.lo.0[LOST] != 0,
            )
    });
    let memo = if root_needs_explore {
        vec![Vec::new(); graph.nodes()]
    } else {
        Vec::new()
    };
    // Exact bottom-up identity skip-chain compression (`child.get() < parent.get()` in Diagram).
    let mut skip_jump: Vec<Id> = Vec::with_capacity(graph.nodes());
    for raw_id in 1..=graph.nodes() as u32 {
        let id = Id::new(raw_id).ok_or(Issue::Layout)?;
        let node = graph.get(id);
        let target = if node.edges.len() == 1 {
            let edge = node.edges[0];
            let opt = &graph.options[edge.bucket as usize];
            if opt.mask == 0
                && !opt.credit
                && opt.choices.dropped == 0
                && opt.choices.choices.len() == 1
                && opt.choices.choices[0].count == 1
                && opt.choices.choices[0].value == Value::default()
            {
                skip_jump[edge.child.get() as usize - 1]
            } else {
                id
            }
        } else {
            id
        };
        skip_jump.push(target);
    }
    // Compile specialized suffix-projected dominance rules per unique remaining-axis bitmask.
    let mut base_rem = value_nz_mask(&core_hull.hi, s.width);
    if let Some(sec) = &s.secondary {
        base_rem |= value_nz_mask(sec, s.width);
    }
    if let Some(dyad) = &s.mystic_dyad {
        base_rem |= value_nz_mask(dyad, s.width);
    }
    let mut rule_map: HashMap<u128, u32> = HashMap::new();
    let mut compiled_rules: Vec<CompiledRules> = Vec::new();
    let mut node_rule_idx: Vec<u32> = Vec::with_capacity(graph.nodes());
    for raw_id in 1..=graph.nodes() as u32 {
        let id = Id::new(raw_id).ok_or(Issue::Layout)?;
        let rem_mask = base_rem | value_nz_mask(&graph.get(id).hull.hi, s.width);
        let idx = if let Some(&i) = rule_map.get(&rem_mask) {
            i
        } else {
            let i = u32::try_from(compiled_rules.len()).map_err(|_| Issue::Range)?;
            compiled_rules.push(rules.compile(rem_mask));
            rule_map.insert(rem_mask, i);
            i
        };
        node_rule_idx.push(idx);
    }
    let mut search = Traverse {
        e,
        s: &s,
        graph: &graph,
        skip_jump: &skip_jump,
        node_rule_idx: &node_rule_idx,
        compiled_rules: &compiled_rules,
        cores: rows,
        trees: &trees,
        total_yang: yang_set.total_count,
        yang_dropped: yang_set.dropped,
        score: &packets,
        rules: &rules,
        memo,
        max_branches: execution.max_work,
        cancel,
        out: &mut a,
    };
    if root_needs_explore {
        search.seed_greedy(root)?;
    }
    search.visit(root, Choice::default())?;
    a.proof.verify(n).map_err(|_| Issue::Conflict)?;
    a.nodes = graph.nodes();
    a.diagrams = 1;
    Ok(a)
}
fn held(
    e: &Engine<'_>,
    weapon: (usize, u16),
    w: Winners,
    execution: Execution,
    cancel: Option<&AtomicBool>,
) -> Result<Aggregate> {
    let mut a = diagram(e, weapon, true, w, execution, cancel)?;
    let b = diagram(e, weapon, false, a.wins.clone(), execution, cancel)?;
    a.merge(b)?;
    Ok(a)
}
pub(super) fn solve(
    e: &Engine<'_>,
    execution: Execution,
    cancel: Option<&AtomicBool>,
) -> Result<Report> {
    if super::partition::paid(&e.trial) {
        return Err(Issue::Eligibility);
    }
    let d = &e.domain;
    d.check()?;
    let volume = d.volume().ok_or(Issue::Range)?;
    let base_eval = e.evaluate(d.base, None)?;
    let base_feasible = e.load_cap.satisfies(
        base_eval.assembly.weight,
        base_eval.vitals.capacity,
        base_eval.vitals.agility,
    );
    let base = Pick::checked(d.base, d.base, e.baseline.hand, base_eval.line);
    let mut initial_wins = Winners::new(base, base_feasible);
    let mut ranked_hands: Vec<(u32, u32, bool, usize, u16)> = d
        .hands()
        .into_iter()
        .map(|(h, id)| {
            let mut probe = d.base;
            probe[h] = id;
            if id != super::solver::EMPTY && probe[1 - h] == id {
                probe[1 - h] = d.slots[1 - h]
                    .iter()
                    .copied()
                    .find(|&x| x != id)
                    .unwrap_or(super::solver::EMPTY);
            }
            let quick = if d.valid(&probe) {
                if let Ok(eval) = e.evaluate_at(probe, h, None) {
                    if e.load_cap.satisfies(
                        eval.assembly.weight,
                        eval.vitals.capacity,
                        eval.vitals.agility,
                    ) {
                        initial_wins.record(Pick::checked(probe, d.base, h, eval.line));
                    }
                    eval.line.six
                } else {
                    0
                }
            } else {
                0
            };
            let intrinsic = if id == super::solver::EMPTY {
                e.model.unarmed_base
            } else {
                e.bag.entries[usize::from(id)]
                    .gear
                    .weapon
                    .map_or(0, |w| w.intrinsic)
            };
            (quick, intrinsic, h != e.baseline.hand, h, id)
        })
        .collect();
    ranked_hands.sort_by_key(|&(q, intr, diff, _, id)| (Reverse(q), Reverse(intr), diff, id));
    let hands: Vec<(usize, u16)> = ranked_hands.into_iter().map(|(_, _, _, h, id)| (h, id)).collect();
    let (&first, others) = hands.split_first().ok_or(Issue::Eligibility)?;
    let mut out = held(e, first, initial_wins, execution, cancel)?;
    // Propagate tightened incumbents deterministically between parallel chunks.
    for chunk in others.chunks(execution.threads.clamp(1, 8)) {
        if cancel.is_some_and(|f| f.load(Ordering::Relaxed)) {
            return Err(Issue::Cancelled);
        }
        let pilot = out.wins.clone();
        thread::scope(|scope| -> Result<()> {
            let jobs = chunk
                .iter()
                .map(|&id| {
                    let seed = pilot.clone();
                    scope.spawn(move || held(e, id, seed, execution, cancel))
                })
                .collect::<Vec<_>>();
            for job in jobs {
                out.merge(job.join().map_err(|_| Issue::Conflict)??)?;
            }
            Ok(())
        })?;
    }
    out.proof.verify(volume).map_err(|_| Issue::Conflict)?;
    let l = out.wins.leads()?;
    let mut to_check = vec![l.best, l.minimal, base];
    for p in [l.same_cores, l.same_gear, l.same_sets]
        .into_iter()
        .flatten()
    {
        to_check.push(p);
    }
    for (idx, p) in to_check.into_iter().enumerate() {
        let eval = e.evaluate_at(p.key, p.hand, None)?;
        if eval.line != p.line {
            return Err(Issue::Conflict);
        }
        // Every recommended pick (everything except index 2 = base) must satisfy load_cap.
        if idx != 2
            && !e.load_cap.satisfies(
                eval.assembly.weight,
                eval.vitals.capacity,
                eval.vitals.agility,
            )
        {
            return Err(Issue::Conflict);
        }
    }
    let sides = d.slots[..11]
        .iter()
        .flatten()
        .map(|&id| d.mark(id).side)
        .filter(|&x| x != 0)
        .collect::<BTreeSet<_>>()
        .len();
    Ok(Report {
        base,
        base_feasible,
        leads: vec![l],
        volume,
        proof: out.proof,
        nodes: out.nodes,
        diagrams: out.diagrams,
        branches: out.branches,
        sides,
    })
}
