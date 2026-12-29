//! Joint set and Grace proposals. Enumerate slot assignments after grouping by
//! contribution, before comparing actual rebuilt combat packets. This is a
//! candidate generator. Its additive surrogate cannot certify the final rank.
use super::solver::{Domain, Mark, Plan, EMPTY, SLOTS};
use std::collections::{BTreeMap, HashSet};
pub(super) type Weights = [Vec<(u16, i64)>; SLOTS];

#[derive(Clone, Copy, Debug, Default)]
struct Focus {
    side: u16,
    plus: bool,
}
impl Focus {
    fn accepts(self, m: Mark) -> bool {
        self.side != 0 && m.side == self.side && (!self.plus || m.plus)
    }
}
#[derive(Clone, Copy, Debug)]
struct Choice {
    id: u16,
    weight: i64,
    lane: u8,
    reduced: bool,
    member: u16,
}
#[derive(Clone, Copy, Debug)]
struct Candidate {
    key: Plan,
    weight: i64,
}
impl Candidate {
    fn update(self, slot: &mut Option<Self>) {
        if slot.is_none_or(|old| {
            self.weight > old.weight || self.weight == old.weight && self.key < old.key
        }) {
            *slot = Some(self);
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Count {
    a: u8,
    b: u8,
    reduced: bool,
}
impl Count {
    fn decode(i: usize) -> Self {
        Self {
            a: (i & 7) as u8,
            b: ((i >> 3) & 7) as u8,
            reduced: i >= 64,
        }
    }
    fn index(self) -> usize {
        usize::from(self.a) + 8 * usize::from(self.b) + 64 * usize::from(self.reduced)
    }
    fn put(mut self, c: Choice, previous: Option<Choice>) -> Self {
        self.reduced |= c.reduced;
        if previous.is_some_and(|old| old.lane == c.lane && c.member != 0 && old.member == c.member)
        {
            return self;
        }
        if c.lane == 1 {
            self.a = (self.a + 1).min(7);
        }
        if c.lane == 2 {
            self.b = (self.b + 1).min(7);
        }
        self
    }
}

fn options(d: &Domain, weights: &[(u16, i64)], targets: [Focus; 2], paired: bool) -> Vec<Choice> {
    // The second choice keeps an otherwise colliding position available.
    let mut lanes = [0u8; 6];
    let mut choices = Vec::new();
    for &(id, weight) in weights {
        let mark = d.mark(id);
        let lane = if targets[0].accepts(mark) {
            1
        } else if targets[1].accepts(mark) {
            2
        } else {
            0
        };
        let n = usize::from(lane) + 3 * usize::from(mark.reduced);
        if lanes[n] < if paired { 2 } else { 1 }
            || paired
                && lane != 0
                && mark.member != 0
                && !choices.iter().any(|c: &Choice| {
                    c.member == mark.member && c.lane == lane && c.reduced == mark.reduced
                })
        {
            choices.push(Choice {
                id,
                weight,
                lane,
                reduced: mark.reduced,
                member: mark.member,
            });
            lanes[n] = lanes[n].saturating_add(1);
        }
    }
    choices
}
fn fill(d: &Domain, weights: &Weights, start: Plan, targets: [Focus; 2], out: &mut Vec<Plan>) {
    let mut cells = [None; 128];
    cells[0] = Some(Candidate {
        key: start,
        weight: 0,
    });
    let mut i = 0;
    while i < 11 {
        let pair = matches!(i, 0 | 8);
        let left = options(d, &weights[i], targets, pair);
        let right = if pair {
            options(d, &weights[i + 1], targets, true)
        } else {
            Vec::new()
        };
        let mut next = [None; 128];
        for (state, old) in cells.into_iter().enumerate() {
            let Some(old) = old else {
                continue;
            };
            for &a in &left {
                let pos = Count::decode(state).put(a, None);
                let mut cand = old;
                cand.weight += a.weight;
                cand.key[i] = a.id;
                if !pair {
                    cand.update(&mut next[pos.index()]);
                    continue;
                }
                for &b in &right {
                    if a.id != EMPTY && b.id == a.id {
                        continue;
                    }
                    let mut both = cand;
                    both.weight += b.weight;
                    both.key[i + 1] = b.id;
                    both.update(&mut next[pos.put(b, Some(a)).index()]);
                }
            }
        }
        cells = next;
        i += if pair { 2 } else { 1 };
    }
    for (i, candidate) in cells.into_iter().enumerate() {
        let Some(row) = candidate else {
            continue;
        };
        let n = Count::decode(i);
        if targets[0].side != 0 && n.a == 0 || targets[1].side != 0 && n.b == 0 {
            continue;
        }
        out.push(row.key);
    }
}
pub(super) fn sort_weights(values: &mut Weights) {
    for q in values {
        q.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    }
}
pub(super) fn seeds(d: &Domain, weights: &Weights, start: Plan) -> (usize, Vec<Plan>) {
    let mut sides = BTreeMap::<u16, (u16, u16)>::new();
    for (i, rows) in d.slots[..11].iter().enumerate() {
        for &id in rows {
            let m = d.mark(id);
            if m.side == 0 {
                continue;
            }
            let row = sides.entry(m.side).or_default();
            row.0 |= 1 << i;
            if m.plus {
                row.1 |= 1 << i;
            }
        }
    }
    let mut targets = Vec::new();
    for (&side, &(positions, plus)) in &sides {
        targets.push((Focus { side, plus: false }, positions.count_ones()));
        if plus != 0 && positions != plus
            || plus != 0 && d.marks.iter().any(|m| m.side == side && !m.plus)
        {
            targets.push((Focus { side, plus: true }, plus.count_ones()));
        }
    }
    let mut proposals = Vec::new();
    fill(d, weights, start, [Focus::default(); 2], &mut proposals);
    for &(a, _) in &targets {
        fill(d, weights, start, [a, Focus::default()], &mut proposals);
    }
    for (i, &(a, n)) in targets.iter().enumerate() {
        for &(b, m) in &targets[i + 1..] {
            if a.side != b.side && n.min(m) >= 2 && n.max(m) >= 3 {
                fill(d, weights, start, [a, b], &mut proposals);
            }
        }
    }
    let mut unique = HashSet::new();
    proposals.retain(|p| unique.insert(*p));
    (sides.len(), proposals)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_named_member_and_two_discounts_do_not_increment_twice() {
        let c = Choice {
            id: 5,
            lane: 2,
            weight: 1,
            reduced: true,
            member: 37,
        };
        let first = Count::default().put(c, None);
        let second = first.put(Choice { id: 6, ..c }, Some(c));
        assert!(second.reduced);
        assert_eq!(second.b, 1);
        let grace = second.put(Choice { member: 0, ..c }, Some(c));
        assert_eq!(grace.b, 2);
        for i in 0..128 {
            assert_eq!(Count::decode(i).index(), i);
        }
    }
}
