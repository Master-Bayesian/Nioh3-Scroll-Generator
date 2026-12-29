use super::*;
use catalog::Set;
use reduce::{add, unpack, Bins, Bucket, DISCOUNT};

/// Every anonymous row belongs to one component. The only multi-slot rows
/// have both hands, both accessories or both Yang positions in their mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Marker(u16),
    Neutral(usize),
}

pub(super) struct Factor {
    pub ordinary: Vec<Bucket>,
    pub hands: BTreeMap<u16, Vec<Bucket>>,
    pub support: u16,
    pub neutral: bool,
}

pub(super) fn partition(
    pool: &Pool,
    catalog: &Catalog,
    discount: bool,
    mut upper: Stats,
    work: &mut Budget,
) -> Result<Vec<Factor>> {
    let mut membership = BTreeMap::<u16, Vec<&Item>>::new();
    let mut sum_caps = [0u64; 13];
    let sum_down = |t: Stats| {
        t.0.iter()
            .enumerate()
            .filter(|(i, _)| !matches!(*i, 0 | 5))
            .map(|(_, v)| *v)
            .sum::<u64>()
    };
    let mut total = sum_down(upper);
    let mut maximum = [Stats::default(); 13];
    let mut markers = vec![None; pool.rows.len()];
    let mut effects = Vec::with_capacity(pool.rows.len());
    for (i, row) in pool.rows.iter().enumerate() {
        let raw = Stats::lines(row);
        effects.push(raw);
        if row.mask & 1023 != 0 {
            if let Some(key) = catalog.marker(row) {
                markers[i] = Some(key);
                membership.entry(key).or_default().push(row);
            }
        }
        for (j, m) in maximum.iter_mut().enumerate() {
            if row.mask & (1 << j) != 0 && !matches!(j, 0 | 2) {
                sum_caps[j] = sum_caps[j].max(sum_down(raw));
                for (x, y) in m.0.iter_mut().zip(raw.0) {
                    *x = (*x).max(y);
                }
            }
        }
    }
    for bound in maximum {
        upper = upper.plus(bound);
    }
    total += sum_caps.iter().sum::<u64>();
    let mut active = BTreeSet::new();
    for (marker, items) in membership {
        if let Some(bound) = catalog.bank(marker).upper(&items, discount) {
            active.insert(marker);
            upper = upper.plus(bound);
            total += sum_down(bound);
        }
    }
    work.rule = upper.pruning(total)?;

    // A neutral piece cannot produce any modeled marker reward, so its only
    // dependency is a possible identity collision with a second slot.
    let mut grouped = BTreeMap::<Group, BTreeMap<usize, Vec<u16>>>::new();
    for (id, row) in pool.rows.iter().enumerate() {
        if row.mask == 0 {
            continue;
        }
        let family = match row.mask {
            3 => 0,
            768 => 8,
            6144 => 11,
            mask => mask.trailing_zeros() as usize,
        };
        let key = markers[id]
            .filter(|m| active.contains(m))
            .map_or(Group::Neutral(family), Group::Marker);
        let slots = grouped.entry(key).or_default();
        for i in 0..13 {
            if row.mask & (1 << i) != 0 {
                slots.entry(i).or_default().push(id as u16);
            }
        }
    }
    let mut factors = vec![];
    for (group, slots) in grouped {
        if group == Group::Neutral(11) {
            let ids = slots.get(&11).ok_or(Error::Incomplete)?;
            factors.push(yang(pool, &effects, ids, work)?);
            continue;
        }
        let marker = match group {
            Group::Neutral(_) => None,
            Group::Marker(key) => Some(catalog.bank(key)),
        };
        let mut enumeration = Enumeration {
            pool,
            marker,
            effects: &effects,
            discount,
            plain: BTreeMap::new(),
            hands: BTreeMap::new(),
        };
        let choices: Vec<_> = slots.into_iter().collect();
        enumeration.visit(work, &choices, 0, State::default())?;
        let support = choices.iter().fold(0u16, |m, (bit, _)| m | (1 << bit));
        factors.push(Factor {
            support,
            neutral: marker.is_none(),
            ordinary: unpack(enumeration.plain),
            hands: enumeration
                .hands
                .into_iter()
                .map(|(hand, bins)| (hand, unpack(bins)))
                .collect(),
        });
    }
    Ok(factors)
}

struct Enumeration<'a> {
    pool: &'a Pool,
    marker: Option<&'a Set>,
    effects: &'a [Stats],
    discount: bool,
    plain: Bins,
    hands: BTreeMap<u16, Bins>,
}
impl Enumeration<'_> {
    fn visit(
        &mut self,
        work: &mut Budget,
        slots: &[(usize, Vec<u16>)],
        key: u16,
        state: State,
    ) -> Result<()> {
        work.charge(1)?;
        if let Some(((slot, ids), tail)) = slots.split_first() {
            self.visit(work, tail, key, state)?;
            for &id in ids {
                if state.picks.contains(&(id + 1)) {
                    continue;
                }
                let mark = *slot < 11 && Catalog::reduces(&self.pool.rows[id as usize]);
                if mark && !self.discount {
                    continue;
                }
                let mut next = state;
                let stats = if matches!(*slot, 0 | 2) {
                    Stats::default()
                } else {
                    self.effects[id as usize]
                };
                next.add(self.pool, *slot, id, stats);
                let next_key = key | (1 << slot) | if mark { DISCOUNT } else { 0 };
                self.visit(work, tail, next_key, next)?;
            }
        } else {
            let mut completed = state;
            if let Some(set) = self.marker {
                let items = state
                    .picks
                    .iter()
                    .filter_map(|i| i.checked_sub(1))
                    .map(|i| &self.pool.rows[i as usize]);
                completed.stats = state.stats.plus(set.reward(items, self.discount, false));
            }
            let bins = if let Some(held) = state.picks[1].checked_sub(1) {
                self.hands.entry(held).or_default()
            } else {
                &mut self.plain
            };
            let bucket = bins.entry(key).or_default();
            bucket.paths += 1;
            add(&mut bucket.points, completed, work)?;
        }
        Ok(())
    }
}

// With identical Yang eligibility, classify by the raw eight-coordinate
// contribution. Each slot can lose at most its first choice to the other slot,
// so its first two are sufficient for all within-class collision resolutions.
// Multiplicity still counts every ordered pair of distinct physical objects.
fn yang(pool: &Pool, effects: &[Stats], ids: &[u16], work: &mut Budget) -> Result<Factor> {
    let mut classes = BTreeMap::<[u64; 8], [Vec<State>; 2]>::new();
    for &id in ids {
        let stats = effects[usize::from(id)];
        let class = classes.entry(stats.0).or_default();
        for (i, list) in class.iter_mut().enumerate() {
            let mut state = State::default();
            state.add(pool, i + 11, id, stats);
            list.push(state);
        }
    }
    let mut bins = Bins::new();
    for class in classes.values_mut() {
        for list in class {
            list.sort_unstable_by(|a, b| b.tie(a));
        }
    }
    if ids.len() == 1 {
        for slot in 11..=12 {
            let entry = bins.entry(1 << slot).or_default();
            entry.paths = 1;
            let mut s = State::default();
            s.add(pool, slot, ids[0], effects[usize::from(ids[0])]);
            add(&mut entry.points, s, work)?;
        }
    } else {
        let entry = bins.entry(6144).or_default();
        for (lk, l) in &classes {
            for (rk, r) in &classes {
                let multiplicity = l[0].len() * (r[1].len() - usize::from(lk == rk));
                if multiplicity == 0 {
                    continue;
                }
                let mut best = None::<State>;
                for x in l[0].iter().take(2) {
                    for y in r[1].iter().take(2) {
                        if x.picks[11] == y.picks[12] {
                            continue;
                        }
                        let candidate = x.merge(*y);
                        if best.is_none_or(|z| candidate.tie(&z).is_gt()) {
                            best = Some(candidate);
                        }
                    }
                }
                entry.paths += multiplicity as u128;
                add(&mut entry.points, best.ok_or(Error::Incomplete)?, work)?;
            }
        }
    }
    Ok(Factor {
        ordinary: unpack(bins),
        hands: BTreeMap::new(),
        neutral: true,
        support: 6144,
    })
}
