//! Complete damage maximization. Independent factor-count validation,
//! admissible integer packet bounds, actual-plan scoring, and witness replay.
//! There is no time or proposal budget and no local-search exit.
use super::{
    dominance::Rules,
    packets::Packets,
    partition::{Hull, Shape, Value, CHANGE, ELEMENTAL, FLAT, LOST, RATE},
    parts::{self, Choice, Graph},
    search::Engine,
    solver::{Execution, Pick, Report, Winners},
    Issue, Result,
};
use nioh3_water::exact::{Algebra, Id, Proof};
use std::{cmp::Reverse, collections::BTreeSet, thread};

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
        Ok(())
    }
}
/// Yang has no set edge. Separate the original pair from replacements so
/// that a better core can never eliminate the fixed-core optimum.
struct Tree {
    hull: Hull,
    count: u128,
    split: Option<Box<[Tree; 2]>>,
    start: usize,
    end: usize,
}
impl Tree {
    fn build(s: &Shape, rows: &[Choice], start: usize, end: usize) -> Self {
        let mut hull = Hull::point(rows[start].value);
        let mut count = 0;
        let split = if end - start > 4 {
            let mid = (start + end) / 2;
            let a = Self::build(s, rows, start, mid);
            let b = Self::build(s, rows, mid, end);
            hull = a.hull;
            s.include(&mut hull, &b.hull);
            count = a.count + b.count;
            Some(Box::new([a, b]))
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
struct Traverse<'a, 'b> {
    e: &'a Engine<'b>,
    s: &'a Shape,
    graph: &'a Graph,
    cores: &'a [Choice],
    trees: &'a [Tree],
    score: &'a Packets,
    rules: &'a Rules,
    memo: Vec<Vec<Value>>,
    out: &'a mut Aggregate,
}
impl Traverse<'_, '_> {
    fn score_leaf(&mut self, gear: &Choice, yang: &Choice, upper: u32) -> Result<()> {
        let key = gear.append(self.s, yang, 3 << 11).plan;
        let line = self.e.evaluate_at(key, self.s.hand, None)?.line;
        if line.six > upper || line.six != line.total || line.lost_tiers != (gear.value.0[LOST] > 0)
        {
            return Err(Issue::Conflict);
        }
        let p = Pick::checked(key, self.e.domain.base, self.s.hand, line);
        if u32::from(p.changes) != gear.value.0[CHANGE] + yang.value.0[CHANGE] {
            return Err(Issue::Conflict);
        }
        self.out.wins.record(p);
        self.out.proof.leaves += 1;
        self.out.proof.equivalent += gear.count * yang.count - 1;
        Ok(())
    }
    #[inline]
    fn test(&self, g: &Hull, c: &Hull) -> Option<u32> {
        let h = self.s.product(g, c);
        let u = self.score.upper(self.s, &h);
        self.out
            .wins
            .needed(u, g.lo.0[CHANGE], c.lo.0[CHANGE], g.lo.0[LOST] != 0)
            .then_some(u)
    }
    fn cores(&mut self, gear: &Choice, g: &Hull, node: &Tree) -> Result<()> {
        self.out.branches += 1;
        if self.test(g, &node.hull).is_none() {
            self.out.proof.bounded += gear.count * node.count;
            return Ok(());
        }
        if let Some(children) = &node.split {
            self.cores(gear, g, &children[0])?;
            self.cores(gear, g, &children[1])?;
        } else {
            for i in node.start..node.end {
                let item = &self.cores[i];
                if let Some(upper) = self.test(g, &Hull::point(item.value)) {
                    self.score_leaf(gear, item, upper)?;
                } else {
                    self.out.proof.bounded += gear.count * item.count;
                }
            }
        }
        Ok(())
    }
    fn visit(&mut self, id: Id, row: Choice) -> Result<()> {
        self.out.branches += 1;
        let node = self.graph.get(id);
        let paths = row.count * node.count;
        let g = self.s.product(&Hull::point(row.value), &node.hull);
        if self.trees.iter().all(|t| self.test(&g, &t.hull).is_none()) {
            for tree in self.trees {
                self.out.proof.bounded += paths * tree.count;
            }
            return Ok(());
        }
        if self
            .rules
            .seen(&mut self.memo[id.get() as usize - 1], row.value)
        {
            for tree in self.trees {
                self.out.proof.dominated += paths * tree.count;
            }
            return Ok(());
        }
        if node.edges.is_empty() {
            for t in self.trees {
                self.cores(&row, &g, t)?;
            }
        } else {
            for edge in &node.edges {
                let opt = &self.graph.options[edge.bucket as usize];
                for c in &opt.choices {
                    self.visit(edge.child, row.append(self.s, c, opt.mask))?;
                }
            }
        }
        Ok(())
    }
}
fn diagram(
    e: &Engine<'_>,
    (hand, held): (usize, u16),
    credit: bool,
    winners: Winners,
) -> Result<Aggregate> {
    let mut a = Aggregate::new(winners);
    let Some(s) = Shape::build(e, hand, held, credit)? else {
        return Ok(a);
    };
    let graph = parts::gear(e, &s)?;
    let Some(root) = graph.root else {
        return Ok(a);
    };
    let mut rows = parts::yang(e, &s)?;
    let n = graph
        .count()
        .checked_mul(e.domain.pair_count(11, 12))
        .ok_or(Issue::Range)?;
    rows.sort_by_cached_key(|c| {
        let v = &c.value.0;
        (
            v[CHANGE] != 0,
            Reverse(u64::from(v[RATE]) + u64::from(v[FLAT]) * 60 + u64::from(v[ELEMENTAL]) / 5),
            c.plan,
        )
    });
    let mut trees = Vec::new();
    if rows.len() > 1 {
        trees.push(Tree::build(&s, &rows, 1, rows.len()));
    }
    trees.push(Tree::build(&s, &rows, 0, 1));
    let mut cores = trees[0].hull;
    for t in &trees[1..] {
        s.include(&mut cores, &t.hull);
    }
    let hull = s.product(&graph.get(root).hull, &cores);
    let packets = Packets::build(e, &s, &hull)?;
    let rules = Rules::new(e.model.r, &s, packets.ordered())?;
    let memo = vec![Vec::new(); graph.nodes()];
    let mut search = Traverse {
        e,
        s: &s,
        graph: &graph,
        cores: &rows,
        trees: &trees,
        score: &packets,
        rules: &rules,
        memo,
        out: &mut a,
    };
    search.visit(root, Choice::default())?;
    a.proof.verify(n).map_err(|_| Issue::Conflict)?;
    a.nodes = graph.nodes();
    a.diagrams = 1;
    Ok(a)
}
fn held(e: &Engine<'_>, weapon: (usize, u16), w: Winners) -> Result<Aggregate> {
    let mut a = diagram(e, weapon, true, w)?;
    let b = diagram(e, weapon, false, a.wins.clone())?;
    a.merge(b)?;
    Ok(a)
}
pub(super) fn solve(e: &Engine<'_>, execution: Execution) -> Result<Report> {
    if super::partition::paid(&e.trial) {
        return Err(Issue::Eligibility);
    }
    let d = &e.domain;
    d.check()?;
    let volume = d.volume().ok_or(Issue::Range)?;
    let base = Pick::checked(
        d.base,
        d.base,
        e.baseline.hand,
        e.evaluate(d.base, None)?.line,
    );
    let mut hands = d.hands().collect::<Vec<_>>();
    hands.sort_by_key(|&(h, id)| {
        (
            Reverse(
                e.bag.entries[usize::from(id)]
                    .gear
                    .weapon
                    .map_or(0, |w| w.intrinsic),
            ),
            h != e.baseline.hand,
        )
    });
    let (&first, others) = hands.split_first().ok_or(Issue::Eligibility)?;
    let mut out = held(e, first, Winners::new(base))?;
    let pilot = &out.wins.clone();
    // Every job uses the same committed lower bound, independent of scheduling.
    for chunk in others.chunks(execution.threads.clamp(1, 8)) {
        thread::scope(|scope| -> Result<()> {
            let jobs = chunk
                .iter()
                .map(|&id| scope.spawn(move || held(e, id, pilot.clone())))
                .collect::<Vec<_>>();
            for job in jobs {
                out.merge(job.join().map_err(|_| Issue::Conflict)??)?;
            }
            Ok(())
        })?;
    }
    out.proof.verify(volume).map_err(|_| Issue::Conflict)?;
    let l = out.wins.leads();
    for p in [
        l.best,
        l.minimal,
        l.same_cores,
        l.same_gear,
        l.same_sets,
        base,
    ] {
        if e.evaluate_at(p.key, p.hand, None)?.line != p.line {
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
        leads: vec![l],
        volume,
        proof: out.proof,
        nodes: out.nodes,
        diagrams: out.diagrams,
        branches: out.branches,
        sides,
    })
}
