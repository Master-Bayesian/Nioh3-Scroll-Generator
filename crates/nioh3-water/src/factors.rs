use super::*;
use catalog::Set;
use reduce::{add_simple, unpack, Bins, Bucket, Frontier, DISCOUNT};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Marker(u16),
    Neutral(usize),
}

#[derive(Clone)]
pub(super) struct Factor {
    pub ordinary: Vec<Bucket>,
    pub hands: BTreeMap<u16, Vec<Bucket>>,
    pub support: u16,
    pub active_axes: u8,
    pub has_discount: bool,
}

impl Factor {
    fn finalize(support: u16, ordinary: Vec<Bucket>, hands: BTreeMap<u16, Vec<Bucket>>) -> Self {
        let mut active_axes = 0u8;
        let mut has_discount = false;
        for b in &ordinary {
            if b.key & DISCOUNT != 0 {
                has_discount = true;
            }
            for s in &b.front.points {
                active_axes |= s.stats.active_mask();
            }
        }
        for buckets in hands.values() {
            for b in buckets {
                if b.key & DISCOUNT != 0 {
                    has_discount = true;
                }
                for s in &b.front.points {
                    active_axes |= s.stats.active_mask();
                }
            }
        }
        Self {
            ordinary,
            hands,
            support,
            active_axes,
            has_discount,
        }
    }
}

/// Precomputed per-pool metadata shared across both discount hypotheses.
pub(super) struct Prepared<'a> {
    pub possible_discount: bool,
    effects: Vec<Stats>,
    reduces: Vec<bool>,
    markers: Vec<Option<u16>>,
    membership: BTreeMap<u16, Vec<&'a Item>>,
    base_upper: [u64; 8],
    base_total: u64,
    yang_ids: Vec<u16>,
}

fn sum_down_u64(t: [u64; 8]) -> u64 {
    t[1] + t[2] + t[3] + t[4] + t[6] + t[7]
}

pub(super) fn prepare<'a>(
    pool: &'a Pool,
    catalog: &Catalog,
    fixed_u64: [u64; 8],
) -> Result<Prepared<'a>> {
    let mut membership = BTreeMap::<u16, Vec<&Item>>::new();
    let mut sum_caps = [0u64; 13];
    let mut maximum = [[0u64; 8]; 13];
    let mut markers = vec![None; pool.rows.len()];
    let mut effects = Vec::with_capacity(pool.rows.len());
    let mut reduces = Vec::with_capacity(pool.rows.len());
    let mut possible_discount = false;
    let mut yang_ids = Vec::new();
    for (i, row) in pool.rows.iter().enumerate() {
        let raw_u64 = Stats::lines_u64(row);
        if row.mask & 2047 != 0 {
            if let Some(key) = catalog.marker(row) {
                markers[i] = Some(key);
                membership.entry(key).or_default().push(row);
            }
        }
        let red = Catalog::reduces(row);
        if row.mask & 2047 != 0 && red {
            possible_discount = true;
        }
        reduces.push(red);
        if row.mask == 6144 {
            yang_ids.push(i as u16);
        }
        for (j, m) in maximum.iter_mut().enumerate() {
            if row.mask & (1 << j) != 0 && !matches!(j, 0 | 2) {
                sum_caps[j] = sum_caps[j].max(sum_down_u64(raw_u64));
                for k in 0..8 {
                    m[k] = m[k].max(raw_u64[k]);
                }
            }
        }
        if row.mask != 0 && row.mask != 1 && row.mask != 4 {
            effects.push(Stats::from_checked_u64(raw_u64)?);
        } else {
            effects.push(Stats::default());
        }
    }
    let mut base_upper = fixed_u64;
    for bound in maximum {
        for k in 0..8 {
            base_upper[k] += bound[k];
        }
    }
    let base_total = sum_down_u64(fixed_u64) + sum_caps.iter().sum::<u64>();
    Ok(Prepared {
        possible_discount,
        effects,
        reduces,
        markers,
        membership,
        base_upper,
        base_total,
        yang_ids,
    })
}

pub(super) fn build_factors(
    prep: &Prepared<'_>,
    pool: &Pool,
    catalog: &Catalog,
    discount: bool,
    cached_yang: &mut Option<(Pruning, Factor)>,
    work: &mut Budget,
) -> Result<Vec<Factor>> {
    let mut upper = prep.base_upper;
    let mut total = prep.base_total;
    let mut active = BTreeSet::new();
    for (&marker, items) in &prep.membership {
        if let Some(bound) = catalog.bank(marker).upper_u64(items, discount) {
            active.insert(marker);
            for k in 0..8 {
                upper[k] += bound[k];
            }
            total += sum_down_u64(bound);
        }
    }
    work.rule = Stats::pruning_u64(upper, total)?;

    let mut grouped = BTreeMap::<Group, BTreeMap<usize, Vec<u16>>>::new();
    for (id, row) in pool.rows.iter().enumerate() {
        if row.mask == 0 || row.mask == 6144 {
            continue;
        }
        let family = match row.mask {
            3 => 0,
            768 => 8,
            mask => mask.trailing_zeros() as usize,
        };
        let key = prep.markers[id]
            .filter(|m| active.contains(m))
            .map_or(Group::Neutral(family), Group::Marker);
        let slots = grouped.entry(key).or_default();
        for i in 0..11 {
            if row.mask & (1 << i) != 0 {
                slots.entry(i).or_default().push(id as u16);
            }
        }
    }

    let mut factors = Vec::with_capacity(grouped.len() + 1);
    if !prep.yang_ids.is_empty() {
        if let Some((rule, ref fac)) = cached_yang {
            if *rule == work.rule {
                factors.push(fac.clone());
            } else {
                let fac = yang(pool, &prep.effects, &prep.yang_ids, work)?;
                *cached_yang = Some((work.rule, fac.clone()));
                factors.push(fac);
            }
        } else {
            let fac = yang(pool, &prep.effects, &prep.yang_ids, work)?;
            *cached_yang = Some((work.rule, fac.clone()));
            factors.push(fac);
        }
    }

    for (group, slots) in grouped {
        if group == Group::Neutral(8) {
            let ids = slots.get(&8).ok_or(Error::Incomplete)?;
            factors.push(neutral_accessories(
                pool,
                &prep.effects,
                &prep.reduces,
                ids,
                discount,
                work,
            )?);
            continue;
        }
        if group == Group::Neutral(0) {
            factors.push(neutral_melee(
                pool,
                &prep.effects,
                &prep.reduces,
                &slots,
                discount,
                work,
            )?);
            continue;
        }
        let marker = match group {
            Group::Neutral(_) => None,
            Group::Marker(key) => Some(catalog.bank(key)),
        };
        if let Some(set) = marker {
            if set.grace {
                let mut uniform_lvl: Option<usize> = None;
                let mut same_lvl = true;
                if !set.level_invariant {
                    for ids in slots.values() {
                        for &id in ids {
                            let lv = usize::from(pool.rows[id as usize].level.min(200));
                            match uniform_lvl {
                                None => uniform_lvl = Some(lv),
                                Some(prev) if prev != lv => {
                                    same_lvl = false;
                                    break;
                                }
                                Some(_) => {}
                            }
                        }
                        if !same_lvl {
                            break;
                        }
                    }
                }
                if set.level_invariant || same_lvl {
                    let lvl = uniform_lvl.unwrap_or(0);
                    factors.push(grace_slot_dp(
                        pool,
                        set,
                        &prep.effects,
                        &prep.reduces,
                        &slots,
                        lvl,
                        discount,
                        work,
                    )?);
                    continue;
                }
            }
        }

        // Pre-prune interchangeable items within non-paired single slots (ranged through feet, plus scroll)
        // before enumerating multi-slot fixed sets or level-sensitive graces.
        let mut choices: Vec<(usize, Vec<(u16, u128)>)> = Vec::with_capacity(slots.len());
        let support = slots.keys().fold(0u16, |m, &bit| m | (1 << bit));
        for (slot, ids) in slots {
            if matches!(slot, 2..=7 | 10) && ids.len() > 1 {
                let pruned = preprune_single_slot(
                    pool,
                    marker,
                    &prep.effects,
                    &prep.reduces,
                    slot,
                    &ids,
                    discount,
                    work,
                )?;
                choices.push((slot, pruned));
            } else {
                choices.push((slot, ids.into_iter().map(|id| (id, 1u128)).collect()));
            }
        }
        let mut enumeration = Enumeration {
            pool,
            marker,
            effects: &prep.effects,
            reduces: &prep.reduces,
            discount,
            plain: BTreeMap::new(),
            hands: BTreeMap::new(),
        };
        enumeration.visit(work, &choices, 0, State::default(), 1)?;
        factors.push(Factor::finalize(
            support,
            unpack(enumeration.plain),
            enumeration
                .hands
                .into_iter()
                .map(|(hand, bins)| (hand, unpack(bins)))
                .collect(),
        ));
    }
    Ok(factors)
}

/// Within a single non-paired slot (`2..=7`), items sharing `(item_id_if_set,
/// effective_level, enhanced_if_set, reduces)` are identical to `Set::reward`
/// and cannot collide with any other slot. Keep only their Pareto frontier and
/// assign exact total multiplicity across surviving representatives.
#[allow(clippy::too_many_arguments)]
fn preprune_single_slot(
    pool: &Pool,
    marker: Option<&Set>,
    effects: &[Stats],
    reduces: &[bool],
    slot: usize,
    ids: &[u16],
    discount: bool,
    work: &mut Budget,
) -> Result<Vec<(u16, u128)>> {
    type SlotClassKey = (u16, u16, bool, bool);
    type SlotClassVal = (u128, Vec<State>);
    let mut classes: BTreeMap<SlotClassKey, SlotClassVal> = BTreeMap::new();
    let is_grace = marker.is_none_or(|s| s.grace);
    // Even constant fixed-set rewards depend on which level wins a duplicate
    // item comparison, and therefore on whether its enhanced flag survives.
    let level_inv = marker.is_none_or(|s| s.grace && s.level_invariant);
    for &id in ids {
        work.charge(1)?;
        let red = reduces[id as usize];
        if red && !discount {
            continue;
        }
        let row = &pool.rows[id as usize];
        let key = (
            if is_grace { 0 } else { row.item },
            if level_inv { 0 } else { row.level.min(200) },
            !is_grace && row.enhanced,
            red,
        );
        let entry = classes.entry(key).or_default();
        entry.0 += 1;
        let mut st = State::default();
        let stats = if slot == 2 {
            Stats::default()
        } else {
            effects[id as usize]
        };
        st.add(pool, slot, id, stats);
        add_simple(&mut entry.1, st, work)?;
    }
    let mut out = Vec::with_capacity(classes.len());
    for (_, (count, reps)) in classes {
        for (idx, st) in reps.into_iter().enumerate() {
            let id = st.picks[slot].checked_sub(1).ok_or(Error::Incomplete)?;
            out.push((id, if idx == 0 { count } else { 0 }));
        }
    }
    Ok(out)
}

/// Slot-by-slot DP for Graces where tier values do not vary across member levels.
/// Since reward depends only on piece count == (key & ALL).count_ones(), Pareto
/// reduction applies after every single slot and avoids (1 + k)^11 blowup.
#[allow(clippy::too_many_arguments)]
fn grace_slot_dp(
    pool: &Pool,
    set: &Set,
    effects: &[Stats],
    reduces: &[bool],
    slots: &BTreeMap<usize, Vec<u16>>,
    uniform_level: usize,
    discount: bool,
    work: &mut Budget,
) -> Result<Factor> {
    let support = slots.keys().fold(0u16, |m, &bit| m | (1 << bit));
    let mut plain_dp = Bins::new();
    let e0 = plain_dp.entry(0).or_default();
    e0.paths = 1;
    e0.points.push(State::default());

    let fold_bins = |cur: Bins, add_b: &Bins, work: &mut Budget| -> Result<Bins> {
        let mut next = Bins::new();
        for (&k1, f1) in &cur {
            for (&k2, f2) in add_b {
                let k = k1 | k2;
                let entry = next.entry(k).or_default();
                let paths = f1.paths.checked_mul(f2.paths).ok_or(Error::Budget)?;
                entry.paths = entry.paths.checked_add(paths).ok_or(Error::Budget)?;
                for &x in &f1.points {
                    for &y in &f2.points {
                        add_simple(&mut entry.points, x.merge(y), work)?;
                    }
                }
            }
        }
        Ok(next)
    };

    for s in [2, 3, 4, 5, 6, 7, 10] {
        if let Some(ids) = slots.get(&s) {
            let mut mini = Bins::new();
            let empty = mini.entry(0).or_default();
            empty.paths = 1;
            empty.points.push(State::default());
            for &id in ids {
                work.charge(1)?;
                let mark = reduces[id as usize];
                if mark && !discount {
                    continue;
                }
                let k = (1u16 << s) | if mark { DISCOUNT } else { 0 };
                let entry = mini.entry(k).or_default();
                entry.paths += 1;
                let mut st = State::default();
                let stats = if s == 2 {
                    Stats::default()
                } else {
                    effects[id as usize]
                };
                st.add(pool, s, id, stats);
                add_simple(&mut entry.points, st, work)?;
            }
            plain_dp = fold_bins(plain_dp, &mini, work)?;
        }
    }

    if let Some(ids) = slots.get(&8) {
        let mini = paired_slot_bins(pool, effects, reduces, ids, 8, discount, work)?;
        plain_dp = fold_bins(plain_dp, &mini, work)?;
    }

    let mut final_plain;
    let mut final_hands = BTreeMap::<u16, Bins>::new();
    if slots.contains_key(&0) || slots.contains_key(&1) {
        let s0_ids = slots.get(&0).map(Vec::as_slice).unwrap_or(&[]);
        let s1_ids = slots.get(&1).map(Vec::as_slice).unwrap_or(&[]);
        let mut s0_mini = Bins::new();
        let e = s0_mini.entry(0).or_default();
        e.paths = 1;
        e.points.push(State::default());
        for &id in s0_ids {
            work.charge(1)?;
            let mark = reduces[id as usize];
            if mark && !discount {
                continue;
            }
            let k = 1u16 | if mark { DISCOUNT } else { 0 };
            let entry = s0_mini.entry(k).or_default();
            entry.paths += 1;
            let mut st = State::default();
            st.add(pool, 0, id, Stats::default());
            add_simple(&mut entry.points, st, work)?;
        }
        final_plain = fold_bins(clone_bins(&plain_dp), &s0_mini, work)?;

        let mut s0_by_disc: [Vec<State>; 2] = [Vec::new(), Vec::new()];
        let mut s0_counts: [u128; 2] = [0, 0];
        let mut s0_has_hand: [BTreeSet<u16>; 2] = [BTreeSet::new(), BTreeSet::new()];
        for &id in s0_ids {
            let mark = reduces[id as usize];
            if mark && !discount {
                continue;
            }
            let d = usize::from(mark);
            s0_counts[d] += 1;
            if pool.rows[id as usize].mask & 2 != 0 {
                s0_has_hand[d].insert(id);
            }
            let mut st = State::default();
            st.add(pool, 0, id, Stats::default());
            s0_by_disc[d].push(st);
        }
        for list in &mut s0_by_disc {
            list.sort_unstable_by(|a, b| b.tie(a));
            list.truncate(2);
        }

        for &hand in s1_ids {
            work.charge(1)?;
            let h_mark = reduces[hand as usize];
            if h_mark && !discount {
                continue;
            }
            let mut h_st = State::default();
            h_st.add(pool, 1, hand, effects[hand as usize]);
            let h_key = (1u16 << 1) | if h_mark { DISCOUNT } else { 0 };

            let mut h_mini = Bins::new();
            let e = h_mini.entry(h_key).or_default();
            e.paths = 1;
            e.points.push(h_st);

            for d in 0..2 {
                let collisions = u128::from(s0_has_hand[d].contains(&hand));
                let cnt = s0_counts[d].saturating_sub(collisions);
                if cnt == 0 {
                    continue;
                }
                let best_s0 = s0_by_disc[d]
                    .iter()
                    .find(|s| s.picks[0] != hand + 1)
                    .copied()
                    .ok_or(Error::Incomplete)?;
                let k = h_key | 1u16 | if d == 1 { DISCOUNT } else { 0 };
                let entry = h_mini.entry(k).or_default();
                entry.paths += cnt;
                add_simple(&mut entry.points, best_s0.merge(h_st), work)?;
            }
            let h_bins = fold_bins(clone_bins(&plain_dp), &h_mini, work)?;
            final_hands.insert(hand, h_bins);
        }
    } else {
        final_plain = plain_dp;
    }

    let apply_reward = |bins: &mut Bins| {
        for (&key, front) in bins.iter_mut() {
            let count = (key & ALL).count_ones() as usize;
            let rew = set.reward_uniform(count, 0, uniform_level, discount);
            if rew != Stats::default() {
                for st in &mut front.points {
                    st.stats = st.stats.plus(rew);
                }
            }
        }
    };
    apply_reward(&mut final_plain);
    for bins in final_hands.values_mut() {
        apply_reward(bins);
    }

    Ok(Factor::finalize(
        support,
        unpack(final_plain),
        final_hands
            .into_iter()
            .map(|(h, b)| (h, unpack(b)))
            .collect(),
    ))
}

fn clone_bins(bins: &Bins) -> Bins {
    bins.iter()
        .map(|(&k, f)| {
            (
                k,
                Frontier {
                    points: f.points.clone(),
                    paths: f.paths,
                },
            )
        })
        .collect()
}

/// Class-compressed paired-slot builder (top-2 per `(stats, reduces)` class).
fn paired_slot_bins(
    pool: &Pool,
    effects: &[Stats],
    reduces: &[bool],
    ids: &[u16],
    base_slot: usize,
    discount: bool,
    work: &mut Budget,
) -> Result<Bins> {
    let mut classes = BTreeMap::<([u32; 8], bool), [Vec<State>; 2]>::new();
    for &id in ids {
        work.charge(1)?;
        let mark = reduces[id as usize];
        if mark && !discount {
            continue;
        }
        let stats = effects[usize::from(id)];
        let class = classes.entry((stats.0, mark)).or_default();
        for (i, list) in class.iter_mut().enumerate() {
            let mut st = State::default();
            st.add(pool, base_slot + i, id, stats);
            list.push(st);
        }
    }
    for class in classes.values_mut() {
        for list in class {
            list.sort_unstable_by(|a, b| b.tie(a));
        }
    }

    let mut bins = Bins::new();
    let e0 = bins.entry(0).or_default();
    e0.paths = 1;
    e0.points.push(State::default());

    for (&(_, mark), class) in &classes {
        let m = class[0].len() as u128;
        for (i, slot_list) in class.iter().enumerate() {
            let k = (1u16 << (base_slot + i)) | if mark { DISCOUNT } else { 0 };
            let entry = bins.entry(k).or_default();
            entry.paths += m;
            add_simple(&mut entry.points, slot_list[0], work)?;
        }
    }

    let both_mask = (1u16 << base_slot) | (1u16 << (base_slot + 1));
    for (lk, l) in &classes {
        for (rk, r) in &classes {
            let multiplicity = l[0].len() * (r[1].len() - usize::from(lk == rk));
            if multiplicity == 0 {
                continue;
            }
            let mut best = None::<State>;
            for x in l[0].iter().take(2) {
                for y in r[1].iter().take(2) {
                    if x.picks[base_slot] == y.picks[base_slot + 1] {
                        continue;
                    }
                    let candidate = x.merge(*y);
                    if best.is_none_or(|z| candidate.tie(&z).is_gt()) {
                        best = Some(candidate);
                    }
                }
            }
            let k = both_mask | if lk.1 || rk.1 { DISCOUNT } else { 0 };
            let entry = bins.entry(k).or_default();
            entry.paths += multiplicity as u128;
            add_simple(&mut entry.points, best.ok_or(Error::Incomplete)?, work)?;
        }
    }
    Ok(bins)
}

fn neutral_accessories(
    pool: &Pool,
    effects: &[Stats],
    reduces: &[bool],
    ids: &[u16],
    discount: bool,
    work: &mut Budget,
) -> Result<Factor> {
    let bins = paired_slot_bins(pool, effects, reduces, ids, 8, discount, work)?;
    Ok(Factor::finalize(768, unpack(bins), BTreeMap::new()))
}

fn neutral_melee(
    pool: &Pool,
    effects: &[Stats],
    reduces: &[bool],
    slots: &BTreeMap<usize, Vec<u16>>,
    discount: bool,
    work: &mut Budget,
) -> Result<Factor> {
    let s0_ids = slots.get(&0).map(Vec::as_slice).unwrap_or(&[]);
    let s1_ids = slots.get(&1).map(Vec::as_slice).unwrap_or(&[]);
    let support = slots.keys().fold(0u16, |m, &bit| m | (1 << bit));

    let mut plain = Bins::new();
    let e0 = plain.entry(0).or_default();
    e0.paths = 1;
    e0.points.push(State::default());

    let mut s0_by_disc: [Vec<State>; 2] = [Vec::new(), Vec::new()];
    let mut s0_counts: [u128; 2] = [0, 0];
    let mut s0_has_hand: [BTreeSet<u16>; 2] = [BTreeSet::new(), BTreeSet::new()];
    for &id in s0_ids {
        work.charge(1)?;
        let mark = reduces[id as usize];
        if mark && !discount {
            continue;
        }
        let d = usize::from(mark);
        s0_counts[d] += 1;
        if pool.rows[id as usize].mask & 2 != 0 {
            s0_has_hand[d].insert(id);
        }
        let mut st = State::default();
        st.add(pool, 0, id, Stats::default());
        s0_by_disc[d].push(st);
    }
    for d in 0..2 {
        s0_by_disc[d].sort_unstable_by(|a, b| b.tie(a));
        s0_by_disc[d].truncate(2);
        if s0_counts[d] > 0 {
            let k = 1u16 | if d == 1 { DISCOUNT } else { 0 };
            let entry = plain.entry(k).or_default();
            entry.paths += s0_counts[d];
            add_simple(&mut entry.points, s0_by_disc[d][0], work)?;
        }
    }

    let mut hands = BTreeMap::new();
    for &hand in s1_ids {
        work.charge(1)?;
        let h_mark = reduces[hand as usize];
        if h_mark && !discount {
            continue;
        }
        let mut h_st = State::default();
        h_st.add(pool, 1, hand, effects[hand as usize]);
        let h_key = (1u16 << 1) | if h_mark { DISCOUNT } else { 0 };
        let mut h_bins = Bins::new();
        let e = h_bins.entry(h_key).or_default();
        e.paths = 1;
        e.points.push(h_st);

        for d in 0..2 {
            let collisions = u128::from(s0_has_hand[d].contains(&hand));
            let cnt = s0_counts[d].saturating_sub(collisions);
            if cnt == 0 {
                continue;
            }
            let best_s0 = s0_by_disc[d]
                .iter()
                .find(|s| s.picks[0] != hand + 1)
                .copied()
                .ok_or(Error::Incomplete)?;
            let k = h_key | 1u16 | if d == 1 { DISCOUNT } else { 0 };
            let entry = h_bins.entry(k).or_default();
            entry.paths += cnt;
            add_simple(&mut entry.points, best_s0.merge(h_st), work)?;
        }
        hands.insert(hand, unpack(h_bins));
    }

    Ok(Factor::finalize(support, unpack(plain), hands))
}

struct Enumeration<'a> {
    pool: &'a Pool,
    marker: Option<&'a Set>,
    effects: &'a [Stats],
    reduces: &'a [bool],
    discount: bool,
    plain: Bins,
    hands: BTreeMap<u16, Bins>,
}
impl Enumeration<'_> {
    fn visit(
        &mut self,
        work: &mut Budget,
        slots: &[(usize, Vec<(u16, u128)>)],
        key: u16,
        state: State,
        paths: u128,
    ) -> Result<()> {
        work.charge(1)?;
        if let Some(((slot, reps), tail)) = slots.split_first() {
            self.visit(work, tail, key, state, paths)?;
            for &(id, mult) in reps {
                if state.picks.contains(&(id + 1)) {
                    continue;
                }
                let mark = *slot < 11 && self.reduces[id as usize];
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
                let next_paths = paths.checked_mul(mult).ok_or(Error::Budget)?;
                self.visit(work, tail, next_key, next, next_paths)?;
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
            bucket.paths = bucket.paths.checked_add(paths).ok_or(Error::Budget)?;
            add_simple(&mut bucket.points, completed, work)?;
        }
        Ok(())
    }
}

fn yang(pool: &Pool, effects: &[Stats], ids: &[u16], work: &mut Budget) -> Result<Factor> {
    let mut classes = BTreeMap::<[u32; 8], [Vec<State>; 2]>::new();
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
            add_simple(&mut entry.points, s, work)?;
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
                add_simple(&mut entry.points, best.ok_or(Error::Incomplete)?, work)?;
            }
        }
    }
    Ok(Factor::finalize(6144, unpack(bins), BTreeMap::new()))
}
