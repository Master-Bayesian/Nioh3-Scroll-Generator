use super::*;
use factors::Factor;
pub(super) const DISCOUNT: u16 = 1 << 13;
// Only Yang is independent. A scroll can complete the same Grace as a weapon.
const TAIL: u16 = 3 << 11;
pub(super) const JOIN_SLOTS: u16 = (1 << 11) - 1;
const COMPACT_DISCOUNT: u16 = 1 << 11;
pub(super) const KEY_SPACE: usize = 1 << 12;
// Apply the same ceiling to all pending buckets combined before reducing a layer.
const FRONTIER_LIMIT: u64 = 700_000;

#[inline]
pub(super) fn join(left: u16, right: u16) -> Option<u16> {
    (left & right & ALL == 0).then_some(left | right)
}

#[inline]
pub(super) fn key_idx(key: u16) -> usize {
    ((key & JOIN_SLOTS)
        | if key & DISCOUNT != 0 {
            COMPACT_DISCOUNT
        } else {
            0
        }) as usize
}

#[derive(Debug)]
pub(super) struct Budget {
    remaining: u64,
    inserts: u64,
    pub rule: Pruning,
    pub extensions: u64,
    pub peak: u64,
    pub evaluated: u64,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            remaining: 120_000_000,
            inserts: FRONTIER_LIMIT,
            rule: Pruning::Equal,
            extensions: 0,
            peak: 0,
            evaluated: 0,
        }
    }
}
impl Budget {
    #[inline]
    pub(super) fn charge(&mut self, n: u64) -> Result<()> {
        self.remaining = self.remaining.checked_sub(n).ok_or(Error::Budget)?;
        Ok(())
    }
    #[inline]
    fn accept(&mut self, n: usize) -> Result<()> {
        self.inserts = self.inserts.checked_sub(n as u64).ok_or(Error::Budget)?;
        Ok(())
    }
    #[inline]
    fn charge_pairs(&mut self, left: usize, right: usize) -> Result<u64> {
        let pairs = (left as u64)
            .checked_mul(right as u64)
            .ok_or(Error::Budget)?;
        self.charge(pairs)?;
        Ok(pairs)
    }
    #[cfg(test)]
    pub(super) fn empty() -> Self {
        Self {
            remaining: 0,
            ..Self::default()
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Frontier {
    pub points: Vec<State>,
    // Multiplicity before pruning, independent of the retained representatives.
    pub paths: u128,
}

pub(super) type Bins = BTreeMap<u16, Frontier>;
#[derive(Clone)]
pub(super) struct Bucket {
    pub(super) key: u16,
    pub(super) front: Frontier,
}

pub(super) fn unpack(bins: Bins) -> Vec<Bucket> {
    bins.into_iter()
        .map(|(key, front)| Bucket { key, front })
        .collect()
}

pub(super) fn add_simple(
    points: &mut Vec<State>,
    candidate: State,
    work: &mut Budget,
) -> Result<()> {
    work.charge(points.len() as u64 + 1)?;
    work.extensions += 1;
    if points.iter().any(|x| x.dominates(&candidate, work.rule)) {
        return Ok(());
    }
    points.retain(|x| !candidate.dominates(x, work.rule));
    work.inserts = work.inserts.checked_sub(1).ok_or(Error::Budget)?;
    points.push(candidate);
    work.peak = work.peak.max(points.len() as u64);
    Ok(())
}

struct UbScratch {
    pos: [u16; KEY_SPACE],
}
impl UbScratch {
    fn new() -> Self {
        Self {
            pos: [u16::MAX; KEY_SPACE],
        }
    }
    #[inline]
    fn clear(&mut self, active: &[(u16, Stats)]) {
        for &(ki, _) in active {
            self.pos[ki as usize] = u16::MAX;
        }
    }
}

struct SparseUb {
    active: Vec<(u16, Stats)>,
    lookup: Vec<u16>,
}
impl SparseUb {
    fn from_active(active: Vec<(u16, Stats)>) -> Self {
        Self {
            active,
            lookup: Vec::new(),
        }
    }
    fn materialize(&mut self) {
        if self.lookup.is_empty() {
            let mut lut = vec![u16::MAX; KEY_SPACE];
            for (i, &(ki, _)) in self.active.iter().enumerate() {
                lut[ki as usize] = i as u16;
            }
            self.lookup = lut;
        }
    }
    #[inline]
    fn get(&self, ki: usize) -> Option<Stats> {
        let p = self.lookup[ki];
        if p == u16::MAX {
            None
        } else {
            Some(self.active[p as usize].1)
        }
    }
}

struct FactorUb {
    support: u16,
    has_discount: bool,
    entries: Vec<(u16, Stats)>,
    lut: Option<Box<[Option<Stats>]>>,
}
impl FactorUb {
    fn build(factor: &Factor) -> Self {
        let mut entries = Vec::with_capacity(factor.ordinary.len());
        for b in &factor.ordinary {
            if let Some(first) = b.front.points.first() {
                let mut u = first.stats;
                for p in &b.front.points[1..] {
                    u = u.join_upper(p.stats);
                }
                entries.push((b.key, u));
            }
        }
        let lut = if entries.len() > 16 {
            let mut table = vec![None; KEY_SPACE].into_boxed_slice();
            for &(k, st) in &entries {
                table[key_idx(k)] = Some(st);
            }
            Some(table)
        } else {
            None
        };
        Self {
            support: factor.support & JOIN_SLOTS,
            has_discount: factor.has_discount,
            entries,
            lut,
        }
    }
}

fn backward_step(
    next_ub: &SparseUb,
    fub: &FactorUb,
    prev_sup: u16,
    scratch: &mut UbScratch,
) -> SparseUb {
    let mut active: Vec<(u16, Stats)> = Vec::with_capacity(next_ub.active.len().min(512));
    let mut insert = |ki: usize, combined: Stats, scratch: &mut UbScratch| {
        let p = scratch.pos[ki];
        if p == u16::MAX {
            scratch.pos[ki] = active.len() as u16;
            active.push((ki as u16, combined));
        } else {
            let e = &mut active[p as usize].1;
            *e = e.join_upper(combined);
        }
    };

    let previous_support = prev_sup & JOIN_SLOTS;
    if let Some(ref lut) = fub.lut {
        for &(next_idx, rem) in &next_ub.active {
            let next_mask = next_idx & JOIN_SLOTS;
            let next_disc = (next_idx & COMPACT_DISCOUNT) != 0;
            let must = next_mask & !previous_support;
            if must & !fub.support != 0 {
                continue;
            }
            let can = next_mask & fub.support;
            let free = can & !must;
            let mut s = free;
            loop {
                let opt_mask = must | s;
                let prev_mask = next_mask & !opt_mask;
                if let Some(opt_stats) = lut[opt_mask as usize] {
                    let combined = rem.plus(opt_stats);
                    let ki = (prev_mask | if next_disc { COMPACT_DISCOUNT } else { 0 }) as usize;
                    insert(ki, combined, scratch);
                }
                if next_disc && fub.has_discount {
                    if let Some(opt_stats) = lut[(opt_mask | COMPACT_DISCOUNT) as usize] {
                        let combined = rem.plus(opt_stats);
                        insert(prev_mask as usize, combined, scratch);
                        insert((prev_mask | COMPACT_DISCOUNT) as usize, combined, scratch);
                    }
                }
                if s == 0 {
                    break;
                }
                s = (s - 1) & free;
            }
        }
    } else {
        for &(next_idx, rem) in &next_ub.active {
            let next_mask = next_idx & JOIN_SLOTS;
            let next_disc = (next_idx & COMPACT_DISCOUNT) != 0;
            for &(opt_key, opt_stats) in &fub.entries {
                let opt_mask = opt_key & JOIN_SLOTS;
                if opt_mask & !next_mask != 0 {
                    continue;
                }
                let prev_mask = next_mask & !opt_mask;
                if prev_mask & !previous_support != 0 {
                    continue;
                }
                let opt_disc = (opt_key & DISCOUNT) != 0;
                if opt_disc && !next_disc {
                    continue;
                }
                let combined = rem.plus(opt_stats);
                if next_disc {
                    if opt_disc {
                        insert(prev_mask as usize, combined, scratch);
                        insert((prev_mask | COMPACT_DISCOUNT) as usize, combined, scratch);
                    } else {
                        insert((prev_mask | COMPACT_DISCOUNT) as usize, combined, scratch);
                    }
                } else {
                    insert(prev_mask as usize, combined, scratch);
                }
            }
        }
    }

    scratch.clear(&active);
    SparseUb::from_active(active)
}

fn anchor_terminal_ub(
    anchor: &Factor,
    independent: &[Bucket],
    masks: &[u16],
    discount: bool,
    scratch: &mut UbScratch,
) -> SparseUb {
    let mut active: Vec<(u16, Stats)> = Vec::with_capacity(64);
    let mut insert = |ki: usize, combined: Stats, scratch: &mut UbScratch| {
        let p = scratch.pos[ki];
        if p == u16::MAX {
            scratch.pos[ki] = active.len() as u16;
            active.push((ki as u16, combined));
        } else {
            let e = &mut active[p as usize].1;
            *e = e.join_upper(combined);
        }
    };
    let indep_ub: Vec<(u16, Stats)> = independent
        .iter()
        .filter_map(|b| {
            let first = b.front.points.first()?;
            let mut u = first.stats;
            for p in &b.front.points[1..] {
                u = u.join_upper(p.stats);
            }
            Some((b.key, u))
        })
        .collect();
    for locked in anchor.hands.values() {
        for leaf in locked {
            let Some(first) = leaf.front.points.first() else {
                continue;
            };
            let mut lu = first.stats;
            for p in &leaf.front.points[1..] {
                lu = lu.join_upper(p.stats);
            }
            let leaf_mask = leaf.key & JOIN_SLOTS;
            let leaf_disc = (leaf.key & DISCOUNT) != 0;
            for &(s_key, s_stats) in &indep_ub {
                let s_tail = s_key & TAIL;
                let s_disc = (s_key & DISCOUNT) != 0;
                if (leaf_disc || s_disc) && !discount {
                    continue;
                }
                let combined = lu.plus(s_stats);
                for &m in masks {
                    if (m & TAIL) != s_tail {
                        continue;
                    }
                    let req_non_tail = m & !TAIL;
                    if leaf_mask & !req_non_tail != 0 {
                        continue;
                    }
                    let prev_mask = req_non_tail & !leaf_mask;
                    if discount {
                        if leaf_disc || s_disc {
                            insert(prev_mask as usize, combined, scratch);
                            insert((prev_mask | COMPACT_DISCOUNT) as usize, combined, scratch);
                        } else {
                            insert((prev_mask | COMPACT_DISCOUNT) as usize, combined, scratch);
                        }
                    } else {
                        insert(prev_mask as usize, combined, scratch);
                    }
                }
            }
        }
    }
    scratch.clear(&active);
    SparseUb::from_active(active)
}

fn reduce_frontier(
    candidates: &mut Vec<State>,
    rule: Pruning,
    open_axes: u8,
    work: &mut Budget,
) -> Result<Vec<State>> {
    if candidates.len() <= 1 {
        work.peak = work.peak.max(candidates.len() as u64);
        return Ok(std::mem::take(candidates));
    }

    if rule == Pruning::Strict && (open_axes & 0xfe == 0) {
        let mut items: Vec<(u32, f32, State)> = candidates
            .drain(..)
            .map(|s| (s.stats.0[0], s.stats.factor(), s))
            .collect();
        items.sort_unstable_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.total_cmp(&b.1))
                .then_with(|| b.2.tie(&a.2))
        });
        let mut out = Vec::with_capacity(items.len().min(32));
        let mut best_factor = f32::INFINITY;
        for (_, fac, st) in items {
            work.charge(1)?;
            if fac < best_factor {
                best_factor = fac;
                work.inserts = work.inserts.checked_sub(1).ok_or(Error::Budget)?;
                out.push(st);
            }
        }
        work.peak = work.peak.max(out.len() as u64);
        return Ok(out);
    }

    if rule == Pruning::Equal {
        candidates.sort_unstable_by(|a, b| a.stats.0.cmp(&b.stats.0).then_with(|| b.tie(a)));
        let mut out = Vec::with_capacity(candidates.len());
        let mut prev_stats: Option<Stats> = None;
        for st in candidates.drain(..) {
            work.charge(1)?;
            if prev_stats != Some(st.stats) {
                prev_stats = Some(st.stats);
                work.inserts = work.inserts.checked_sub(1).ok_or(Error::Budget)?;
                out.push(st);
            }
        }
        work.peak = work.peak.max(out.len() as u64);
        return Ok(out);
    }

    let mut tagged: Vec<(i64, f64, State)> = candidates
        .drain(..)
        .map(|s| {
            let cp = if rule == Pruning::Strict {
                s.stats.closed_prod(open_axes)
            } else {
                1.0
            };
            let mut score = i64::from(s.stats.0[0]);
            if rule == Pruning::Strict {
                if open_axes & ((1 << 1) | (1 << 2)) != 0 {
                    score += i64::from(s.stats.0[1] + s.stats.0[2]);
                }
                if open_axes & (1 << 3) != 0 {
                    score += i64::from(s.stats.0[3]);
                }
                if open_axes & (1 << 4) != 0 {
                    score += i64::from(s.stats.0[4]);
                }
                if open_axes & (1 << 5) != 0 {
                    score -= i64::from(s.stats.0[5]);
                }
                if open_axes & (1 << 6) != 0 {
                    score += i64::from(s.stats.0[6]);
                }
                if open_axes & (1 << 7) != 0 {
                    score += i64::from(s.stats.0[7]);
                }
                score += ((-cp.ln()) * 1000.0) as i64;
            } else {
                score += i64::from(
                    s.stats.0[1]
                        + s.stats.0[2]
                        + s.stats.0[3]
                        + s.stats.0[4]
                        + s.stats.0[6]
                        + s.stats.0[7],
                ) - i64::from(s.stats.0[5]);
            }
            (score, cp, s)
        })
        .collect();
    tagged.sort_unstable_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.2.stats.0[0].cmp(&a.2.stats.0[0]))
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| b.2.tie(&a.2))
    });

    let mut kept: Vec<(f64, State)> = Vec::with_capacity(tagged.len().min(32));
    for (_, cp, st) in tagged {
        work.charge(kept.len() as u64 + 1)?;
        if kept
            .iter()
            .any(|(xcp, x)| x.dominates_projected(*xcp, &st, cp, rule, open_axes))
        {
            continue;
        }
        kept.retain(|(xcp, x)| !st.dominates_projected(cp, x, *xcp, rule, open_axes));
        work.inserts = work.inserts.checked_sub(1).ok_or(Error::Budget)?;
        kept.push((cp, st));
    }
    work.peak = work.peak.max(kept.len() as u64);
    Ok(kept.into_iter().map(|(_, s)| s).collect())
}

#[derive(Clone, Copy)]
struct HandThresh {
    bal: f64,
    dmg: u32,
    eco: f32,
}

#[inline]
fn can_beat_any(state: &State, ub: Stats, thresh: HandThresh) -> bool {
    let max_stats = state.stats.plus(ub);
    if !max_stats.safe_monotone() {
        return true;
    }
    let max_b = max_stats.0[0];
    if max_b >= thresh.dmg {
        return true;
    }
    let min_f = max_stats.factor();
    if min_f <= thresh.eco {
        return true;
    }
    let max_bal = (1000.0 + f64::from(max_b)) / f64::from(min_f);
    max_bal >= thresh.bal
}

#[derive(Clone, Copy)]
struct BeamCell {
    key: u16,
    bal: (i32, State),
    dmg: (u32, State),
    eco: (i32, State),
}
#[inline]
fn fast_eco_proxy(s: Stats) -> i32 {
    (s.0[1] + s.0[2] + s.0[3] + s.0[4] + s.0[6] + s.0[7]) as i32 - s.0[5] as i32
}
impl BeamCell {
    #[inline]
    fn from_state(key: u16, s: State) -> Self {
        let ep = fast_eco_proxy(s.stats);
        let b = s.stats.0[0];
        Self {
            key,
            bal: (b as i32 + 3 * ep, s),
            dmg: (b, s),
            eco: (ep, s),
        }
    }
    #[inline]
    fn offer_bal(&mut self, s: State) {
        let score = s.stats.0[0] as i32 + 3 * fast_eco_proxy(s.stats);
        if score > self.bal.0 {
            self.bal = (score, s);
        }
    }
    #[inline]
    fn offer_dmg(&mut self, s: State) {
        let b = s.stats.0[0];
        if b > self.dmg.0
            || (b == self.dmg.0 && fast_eco_proxy(s.stats) > fast_eco_proxy(self.dmg.1.stats))
        {
            self.dmg = (b, s);
        }
    }
    #[inline]
    fn offer_eco(&mut self, s: State) {
        let ep = fast_eco_proxy(s.stats);
        if ep > self.eco.0 || (ep == self.eco.0 && s.stats.0[0] > self.eco.1.stats.0[0]) {
            self.eco = (ep, s);
        }
    }
}

struct FactorBeamOpts {
    entries: Vec<(u16, State, State, State, bool)>,
}
impl FactorBeamOpts {
    fn build(factor: &Factor) -> Self {
        let mut entries = Vec::with_capacity(factor.ordinary.len());
        for b in &factor.ordinary {
            if let Some(&first) = b.front.points.first() {
                if b.front.points.len() == 1 {
                    entries.push((b.key, first, first, first, true));
                } else {
                    let mut c = BeamCell::from_state(b.key, first);
                    for &s in &b.front.points[1..] {
                        c.offer_bal(s);
                        c.offer_dmg(s);
                        c.offer_eco(s);
                    }
                    let same = c.bal.1.stats == c.dmg.1.stats && c.bal.1.stats == c.eco.1.stats;
                    entries.push((b.key, c.bal.1, c.dmg.1, c.eco.1, same));
                }
            }
        }
        Self { entries }
    }
}

fn step_beam(
    prev: &[BeamCell],
    opts: &FactorBeamOpts,
    future_mask: u16,
    future_disc: bool,
    discount: bool,
    masks: &[u16],
    work: &mut Budget,
) -> Result<Vec<BeamCell>> {
    let mut index = [u16::MAX; KEY_SPACE];
    let mut out: Vec<BeamCell> = Vec::with_capacity(prev.len().min(256));
    for cell in prev {
        for &(opt_key, ob, od, oe, opt_same) in &opts.entries {
            if cell.key & opt_key & ALL != 0 {
                continue;
            }
            let key = cell.key | opt_key;
            if discount && !future_disc && (key & DISCOUNT == 0) {
                continue;
            }
            if !masks
                .iter()
                .any(|m| key & ALL & !m == 0 && m & !(future_mask | key) == 0)
            {
                continue;
            }
            let ki = key_idx(key);
            work.charge(1)?;
            let mb = cell.bal.1.merge(ob);
            if index[ki] == u16::MAX {
                let s = out.len();
                index[ki] = s as u16;
                let mut nc = BeamCell::from_state(key, mb);
                if !opt_same || cell.dmg.1.picks != cell.bal.1.picks {
                    nc.offer_dmg(cell.dmg.1.merge(od));
                }
                if !opt_same || cell.eco.1.picks != cell.bal.1.picks {
                    nc.offer_eco(cell.eco.1.merge(oe));
                }
                out.push(nc);
            } else {
                let nc = &mut out[index[ki] as usize];
                nc.offer_bal(mb);
                nc.offer_dmg(cell.dmg.1.merge(od));
                nc.offer_eco(cell.eco.1.merge(oe));
            }
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn seed_incumbents(
    shared: &[&Factor],
    anchors: &[&Factor],
    independent: &[Bucket],
    masks: &[u16],
    discount: bool,
    indep_disc: bool,
    winners: &mut BTreeMap<u16, Winners>,
    work: &mut Budget,
) -> Result<()> {
    if anchors.iter().all(|a| {
        a.hands
            .keys()
            .all(|id| winners.get(id).and_then(Winners::thresholds).is_some())
    }) {
        return Ok(());
    }
    let anchors_sup = anchors.iter().fold(TAIL, |m, f| m | f.support);
    let anchors_disc = anchors.iter().any(|f| f.has_discount) || indep_disc;
    let mut suffix_sup = vec![anchors_sup; shared.len() + 1];
    let mut suffix_disc = vec![anchors_disc; shared.len() + 1];
    for i in (0..shared.len()).rev() {
        suffix_sup[i] = suffix_sup[i + 1] | shared[i].support;
        suffix_disc[i] = suffix_disc[i + 1] || shared[i].has_discount;
    }
    let mut base = vec![BeamCell::from_state(0, State::default())];
    for (i, &f) in shared.iter().enumerate() {
        let opts = FactorBeamOpts::build(f);
        base = step_beam(
            &base,
            &opts,
            suffix_sup[i + 1],
            suffix_disc[i + 1],
            discount,
            masks,
            work,
        )?;
        if base.is_empty() {
            return Ok(());
        }
    }
    let anchor_opts: Vec<FactorBeamOpts> =
        anchors.iter().map(|a| FactorBeamOpts::build(a)).collect();

    #[allow(clippy::too_many_arguments)]
    fn seed_rec(
        prefix: &[BeamCell],
        anchors: &[&Factor],
        anchor_opts: &[FactorBeamOpts],
        independent: &[Bucket],
        masks: &[u16],
        discount: bool,
        indep_disc: bool,
        winners: &mut BTreeMap<u16, Winners>,
        work: &mut Budget,
    ) -> Result<()> {
        if anchors.len() == 1 {
            let anchor = anchors[0];
            for (&id, locked) in &anchor.hands {
                let win = winners.entry(id).or_default();
                for leaf in locked {
                    for p in prefix {
                        if leaf.key & p.key & ALL != 0 {
                            continue;
                        }
                        if !masks
                            .iter()
                            .any(|m| (m & !TAIL) == ((leaf.key | p.key) & ALL))
                        {
                            continue;
                        }
                        for suffix in independent {
                            let key = leaf.key | p.key | suffix.key;
                            if (key & DISCOUNT != 0) != discount || !masks.contains(&(key & ALL)) {
                                continue;
                            }
                            let reps = [p.bal.1, p.dmg.1, p.eco.1];
                            for &x in &reps {
                                for &y in &leaf.front.points {
                                    let joined = x.merge(y);
                                    for &z in &suffix.front.points {
                                        work.charge(1)?;
                                        work.evaluated += 1;
                                        win.offer(joined.merge(z));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            return Ok(());
        }
        let mid = anchors.len() / 2;
        let (left, right) = anchors.split_at(mid);
        let (left_opts, right_opts) = anchor_opts.split_at(mid);
        for (fold_a, fold_o, targ_a, targ_o) in [
            (right, right_opts, left, left_opts),
            (left, left_opts, right, right_opts),
        ] {
            let mut cur = prefix.to_vec();
            let t_sup = targ_a.iter().fold(TAIL, |m, f| m | f.support);
            let t_disc = targ_a.iter().any(|f| f.has_discount) || indep_disc;
            let mut f_sup = vec![t_sup; fold_a.len() + 1];
            let mut f_disc = vec![t_disc; fold_a.len() + 1];
            for i in (0..fold_a.len()).rev() {
                f_sup[i] = f_sup[i + 1] | fold_a[i].support;
                f_disc[i] = f_disc[i + 1] || fold_a[i].has_discount;
            }
            for i in 0..fold_a.len() {
                cur = step_beam(
                    &cur,
                    &fold_o[i],
                    f_sup[i + 1],
                    f_disc[i + 1],
                    discount,
                    masks,
                    work,
                )?;
                if cur.is_empty() {
                    break;
                }
            }
            if !cur.is_empty() {
                seed_rec(
                    &cur,
                    targ_a,
                    targ_o,
                    independent,
                    masks,
                    discount,
                    indep_disc,
                    winners,
                    work,
                )?;
            }
        }
        Ok(())
    }
    seed_rec(
        &base,
        anchors,
        &anchor_opts,
        independent,
        masks,
        discount,
        indep_disc,
        winners,
        work,
    )
}

#[allow(clippy::too_many_arguments)]
fn extend_exact(
    prev: &[Bucket],
    factor: &Factor,
    future_mask: u16,
    future_disc: bool,
    open_axes: u8,
    prev_open_axes: u8,
    discount: bool,
    masks: &[u16],
    bb_ubs: &[(&SparseUb, Option<HandThresh>)],
    work: &mut Budget,
) -> Result<Vec<Bucket>> {
    let mut index = [u16::MAX; KEY_SPACE];
    let mut out: Vec<Bucket> = Vec::with_capacity(prev.len().min(512));
    let mut contrib_count: Vec<u16> = Vec::with_capacity(prev.len().min(512));
    let mut pending_left = FRONTIER_LIMIT;
    let can_bb = work.rule != Pruning::Equal && !bb_ubs.is_empty();
    let axes_newly_closed = (prev_open_axes & !open_axes) & 0xfe != 0;

    for prefix in prev {
        work.charge(factor.ordinary.len() as u64)?;
        let prefix_has_pts = !prefix.front.points.is_empty();
        for option in &factor.ordinary {
            let Some(key) = join(prefix.key, option.key) else {
                continue;
            };
            if discount && !future_disc && (key & DISCOUNT == 0) {
                continue;
            }
            if !masks
                .iter()
                .any(|m| key & ALL & !m == 0 && m & !(future_mask | key) == 0)
            {
                continue;
            }
            let ki = key_idx(key);
            let slot = if index[ki] == u16::MAX {
                let s = out.len();
                index[ki] = s as u16;
                out.push(Bucket {
                    key,
                    front: Frontier::default(),
                });
                contrib_count.push(0);
                s
            } else {
                index[ki] as usize
            };
            let target = &mut out[slot].front;
            let paths = prefix
                .front
                .paths
                .checked_mul(option.front.paths)
                .ok_or(Error::Budget)?;
            target.paths = target.paths.checked_add(paths).ok_or(Error::Budget)?;

            if !prefix_has_pts || option.front.points.is_empty() {
                continue;
            }
            contrib_count[slot] =
                contrib_count[slot].saturating_add(option.front.points.len().min(2) as u16);

            if can_bb {
                let mut any_unchecked = false;
                let mut active_pairs: [Option<(Stats, HandThresh)>; 16] = [None; 16];
                let mut n_pairs = 0usize;
                for &(ub_tab, thresh) in bb_ubs {
                    let Some(u) = ub_tab.get(ki) else {
                        continue;
                    };
                    match thresh {
                        Some(t) if n_pairs < 16 => {
                            active_pairs[n_pairs] = Some((u, t));
                            n_pairs += 1;
                        }
                        Some(_) | None => {
                            any_unchecked = true;
                            break;
                        }
                    }
                }
                if !any_unchecked && n_pairs == 0 {
                    continue;
                }
                work.charge_pairs(prefix.front.points.len(), option.front.points.len())?;
                for &x in &prefix.front.points {
                    for &y in &option.front.points {
                        work.extensions += 1;
                        let merged = x.merge(y);
                        if any_unchecked
                            || active_pairs[..n_pairs]
                                .iter()
                                .flatten()
                                .any(|&(u, t)| can_beat_any(&merged, u, t))
                        {
                            pending_left = pending_left.checked_sub(1).ok_or(Error::Budget)?;
                            target.points.push(merged);
                        }
                    }
                }
            } else {
                // Charge the Cartesian product before allocating even its first point.
                let count =
                    work.charge_pairs(prefix.front.points.len(), option.front.points.len())?;
                pending_left = pending_left.checked_sub(count).ok_or(Error::Budget)?;
                target
                    .points
                    .try_reserve(count as usize)
                    .map_err(|_| Error::Budget)?;
                for &x in &prefix.front.points {
                    for &y in &option.front.points {
                        work.extensions += 1;
                        target.points.push(x.merge(y));
                    }
                }
            }
        }
    }

    for (b, &cc) in out.iter_mut().zip(&contrib_count) {
        // Translating a single already-reduced frontier by one constant state
        // preserves non-dominance whenever no new cost axes just closed.
        if b.front.points.len() <= 1 || (cc == 1 && !axes_newly_closed) {
            work.accept(b.front.points.len())?;
            work.peak = work.peak.max(b.front.points.len() as u64);
            continue;
        }
        b.front.points = reduce_frontier(&mut b.front.points, work.rule, open_axes, work)?;
    }
    Ok(out)
}

fn extend_paths_only(
    prev: &[Bucket],
    factor: &Factor,
    future_mask: u16,
    future_disc: bool,
    discount: bool,
    masks: &[u16],
    work: &mut Budget,
) -> Result<Vec<Bucket>> {
    let mut index = [u16::MAX; KEY_SPACE];
    let mut out: Vec<Bucket> = Vec::with_capacity(prev.len().min(512));
    for prefix in prev {
        work.charge(factor.ordinary.len() as u64)?;
        for option in &factor.ordinary {
            let Some(key) = join(prefix.key, option.key) else {
                continue;
            };
            if discount && !future_disc && (key & DISCOUNT == 0) {
                continue;
            }
            if !masks
                .iter()
                .any(|m| key & ALL & !m == 0 && m & !(future_mask | key) == 0)
            {
                continue;
            }
            let ki = key_idx(key);
            let slot = if index[ki] == u16::MAX {
                let s = out.len();
                index[ki] = s as u16;
                out.push(Bucket {
                    key,
                    front: Frontier::default(),
                });
                s
            } else {
                index[ki] as usize
            };
            let paths = prefix
                .front
                .paths
                .checked_mul(option.front.paths)
                .ok_or(Error::Budget)?;
            out[slot].front.paths = out[slot]
                .front
                .paths
                .checked_add(paths)
                .ok_or(Error::Budget)?;
        }
    }
    Ok(out)
}

fn extend_tail(
    prev: &[Bucket],
    factor: &Factor,
    future: u16,
    masks: &[u16],
    work: &mut Budget,
) -> Result<Vec<Bucket>> {
    let mut out = Bins::new();
    for prefix in prev {
        work.charge(factor.ordinary.len() as u64)?;
        for option in &factor.ordinary {
            let Some(key) = join(prefix.key, option.key) else {
                continue;
            };
            if !masks
                .iter()
                .any(|m| key & ALL & !m == 0 && m & !(future | key) == 0)
            {
                continue;
            }
            let target = out.entry(key).or_default();
            let paths = prefix
                .front
                .paths
                .checked_mul(option.front.paths)
                .ok_or(Error::Budget)?;
            target.paths = target.paths.checked_add(paths).ok_or(Error::Budget)?;
            for &x in &prefix.front.points {
                for &y in &option.front.points {
                    add_simple(&mut target.points, x.merge(y), work)?;
                }
            }
        }
    }
    Ok(unpack(out))
}

fn order_factors(factors: Vec<&Factor>, trailing_support: u16, trailing_axes: u8) -> Vec<&Factor> {
    let mut remaining = factors;
    let mut ordered = Vec::with_capacity(remaining.len());
    let mut seen_slots = 0u16;
    while !remaining.is_empty() {
        let mut best_i = 0usize;
        let mut best_key = (u32::MAX, i32::MAX, usize::MAX);
        for (i, &cand) in remaining.iter().enumerate() {
            let mut rem_sup = trailing_support;
            let mut rem_axes = trailing_axes;
            for (j, &other) in remaining.iter().enumerate() {
                if j != i {
                    rem_sup |= other.support;
                    rem_axes |= other.active_axes;
                }
            }
            let next_seen = seen_slots | cand.support;
            let open_slots = (next_seen & rem_sup).count_ones();
            let open_cost_axes = (rem_axes & 0xfe).count_ones() as i32;
            let key = (open_slots, open_cost_axes, cand.ordinary.len());
            if key < best_key {
                best_key = key;
                best_i = i;
            }
        }
        let chosen = remaining.remove(best_i);
        seen_slots |= chosen.support;
        ordered.push(chosen);
    }
    ordered
}

fn anchor_group_thresh(anchor: &Factor, winners: &BTreeMap<u16, Winners>) -> Option<HandThresh> {
    let mut bal = f64::INFINITY;
    let mut dmg = u32::MAX;
    let mut eco = 0.0f32;
    for &id in anchor.hands.keys() {
        let (hb, hd, he) = winners.get(&id)?.thresholds()?;
        bal = bal.min(hb);
        dmg = dmg.min(hd);
        eco = eco.max(he);
    }
    Some(HandThresh { bal, dmg, eco })
}

pub(super) fn combine(
    factors: &[Factor],
    masks: &[u16],
    fixed: Stats,
    discount: bool,
    winners: &mut BTreeMap<u16, Winners>,
    work: &mut Budget,
) -> Result<()> {
    // Only Yang positions never share a marker or an identity with
    // armor. Finish their short list once, after removing empty alternatives.
    let mut independent = vec![Bucket {
        key: 0,
        front: Frontier {
            points: vec![State {
                stats: fixed,
                ..State::default()
            }],
            paths: 1,
        },
    }];
    for f in factors.iter().filter(|f| f.support & TAIL != 0) {
        independent = extend_tail(&independent, f, ALL & !f.support, masks, work)?;
        if independent.is_empty() {
            return Ok(());
        }
    }
    let indep_axes = independent.iter().fold(0u8, |acc, b| {
        b.front
            .points
            .iter()
            .fold(acc, |a, s| a | s.stats.active_mask())
    });
    let indep_disc = independent.iter().any(|b| b.key & DISCOUNT != 0);

    let anchors: Vec<&Factor> = factors.iter().filter(|f| !f.hands.is_empty()).collect();
    if anchors.is_empty() {
        return Ok(());
    }
    let anchors_sup = anchors.iter().fold(TAIL, |m, f| m | f.support);
    let anchors_axes = anchors.iter().fold(indep_axes, |m, f| m | f.active_axes);
    let anchors_disc = anchors.iter().any(|f| f.has_discount) || indep_disc;

    let shared_raw: Vec<&Factor> = factors
        .iter()
        .filter(|f| f.hands.is_empty() && f.support & TAIL == 0)
        .collect();
    let shared = order_factors(shared_raw, anchors_sup, anchors_axes);

    if work.rule != Pruning::Equal {
        seed_incumbents(
            &shared,
            &anchors,
            &independent,
            masks,
            discount,
            indep_disc,
            winners,
            work,
        )?;
    }

    let mut prefix_sup = vec![0u16; shared.len() + 1];
    for i in 0..shared.len() {
        prefix_sup[i + 1] = prefix_sup[i] | shared[i].support;
    }

    let mut ub_scratch = UbScratch::new();
    let k = anchors.len();
    let anchor_ord_ubs: Vec<FactorUb> = if work.rule != Pruning::Equal {
        anchors.iter().map(|a| FactorUb::build(a)).collect()
    } else {
        Vec::new()
    };
    let shared_ord_ubs: Vec<FactorUb> = if work.rule != Pruning::Equal {
        shared.iter().map(|f| FactorUb::build(f)).collect()
    } else {
        Vec::new()
    };
    let anchor_term_ubs: Vec<SparseUb> = if work.rule != Pruning::Equal {
        anchors
            .iter()
            .map(|a| anchor_terminal_ub(a, &independent, masks, discount, &mut ub_scratch))
            .collect()
    } else {
        Vec::new()
    };

    let mut shared_ubs: Vec<Vec<SparseUb>> = Vec::new();
    if work.rule != Pruning::Equal {
        let all_shared_sup = prefix_sup[shared.len()];
        let mut end_layer = Vec::with_capacity(k);
        for (a_idx, term_ub) in anchor_term_ubs.iter().enumerate() {
            let mut ub = SparseUb::from_active(term_ub.active.clone());
            for (j, ord_ub) in anchor_ord_ubs.iter().enumerate() {
                if j != a_idx {
                    let mut valid_prev = all_shared_sup;
                    for (m, anchor_m) in anchors.iter().enumerate().skip(j + 1) {
                        if m != a_idx {
                            valid_prev |= anchor_m.support;
                        }
                    }
                    ub = backward_step(&ub, ord_ub, valid_prev, &mut ub_scratch);
                }
            }
            ub.materialize();
            end_layer.push(ub);
        }
        shared_ubs.resize_with(shared.len() + 1, Vec::new);
        shared_ubs[shared.len()] = end_layer;
        for i in (0..shared.len()).rev() {
            let mut prev_layer = Vec::with_capacity(k);
            for next_u in &shared_ubs[i + 1] {
                let mut u =
                    backward_step(next_u, &shared_ord_ubs[i], prefix_sup[i], &mut ub_scratch);
                if i > 0 {
                    u.materialize();
                }
                prev_layer.push(u);
            }
            shared_ubs[i] = prev_layer;
        }
    }

    let mut suffix_sup = vec![anchors_sup; shared.len() + 1];
    let mut suffix_disc = vec![anchors_disc; shared.len() + 1];
    let mut suffix_axes = vec![anchors_axes; shared.len() + 1];
    for i in (0..shared.len()).rev() {
        suffix_sup[i] = suffix_sup[i + 1] | shared[i].support;
        suffix_disc[i] = suffix_disc[i + 1] || shared[i].has_discount;
        suffix_axes[i] = suffix_axes[i + 1] | shared[i].active_axes;
    }

    let mut base = vec![Bucket {
        key: 0,
        front: Frontier {
            points: vec![State::default()],
            paths: 1,
        },
    }];
    let anchor_thresh: Vec<Option<HandThresh>> = anchors
        .iter()
        .map(|a| anchor_group_thresh(a, winners))
        .collect();

    for (i, &f) in shared.iter().enumerate() {
        let has_any_pts = base.iter().any(|b| !b.front.points.is_empty());
        if !has_any_pts {
            base = extend_paths_only(
                &base,
                f,
                suffix_sup[i + 1],
                suffix_disc[i + 1],
                discount,
                masks,
                work,
            )?;
        } else {
            let bb_slice: Vec<(&SparseUb, Option<HandThresh>)> = if work.rule != Pruning::Equal {
                (0..k)
                    .map(|a_idx| (&shared_ubs[i + 1][a_idx], anchor_thresh[a_idx]))
                    .collect()
            } else {
                Vec::new()
            };
            base = extend_exact(
                &base,
                f,
                suffix_sup[i + 1],
                suffix_disc[i + 1],
                suffix_axes[i + 1],
                suffix_axes[i],
                discount,
                masks,
                &bb_slice,
                work,
            )?;
        }
        if base.is_empty() {
            return Ok(());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_anchors(
        prefix: Vec<Bucket>,
        anchors: &[&Factor],
        anchor_ord_ubs: &[FactorUb],
        anchor_term_ubs: &[SparseUb],
        prefix_sup_so_far: u16,
        independent: &[Bucket],
        indep_axes: u8,
        indep_disc: bool,
        masks: &[u16],
        discount: bool,
        winners: &mut BTreeMap<u16, Winners>,
        ub_scratch: &mut UbScratch,
        work: &mut Budget,
    ) -> Result<()> {
        if anchors.len() == 1 {
            let anchor = anchors[0];
            let indep_ubs: Vec<Option<Stats>> = independent
                .iter()
                .map(|b| {
                    b.front.points.first().map(|first| {
                        let mut u = first.stats;
                        for p in &b.front.points[1..] {
                            u = u.join_upper(p.stats);
                        }
                        u
                    })
                })
                .collect();
            let can_bb = work.rule != Pruning::Equal;
            for (&id, locked) in &anchor.hands {
                let win = winners.entry(id).or_default();
                for leaf in locked {
                    let leaf_ub = leaf.front.points.first().map(|first| {
                        let mut u = first.stats;
                        for p in &leaf.front.points[1..] {
                            u = u.join_upper(p.stats);
                        }
                        u
                    });
                    work.charge(prefix.len() as u64)?;
                    for p in &prefix {
                        if leaf.key & p.key & ALL != 0 {
                            continue;
                        }
                        if !masks
                            .iter()
                            .any(|m| (m & !TAIL) == ((leaf.key | p.key) & ALL))
                        {
                            continue;
                        }
                        work.charge(independent.len() as u64)?;
                        for (s_idx, suffix) in independent.iter().enumerate() {
                            let key = leaf.key | p.key | suffix.key;
                            if (key & DISCOUNT != 0) != discount || !masks.contains(&(key & ALL)) {
                                continue;
                            }
                            let n = p
                                .front
                                .paths
                                .checked_mul(leaf.front.paths)
                                .ok_or(Error::Budget)?;
                            win.count = win
                                .count
                                .checked_add(
                                    n.checked_mul(suffix.front.paths).ok_or(Error::Budget)?,
                                )
                                .ok_or(Error::Budget)?;
                            let Some(s_ub) = indep_ubs[s_idx] else {
                                continue;
                            };
                            if p.front.points.is_empty() || leaf.front.points.is_empty() {
                                continue;
                            }
                            let ls_ub = leaf_ub.map(|lu| lu.plus(s_ub));
                            for &x in &p.front.points {
                                if can_bb {
                                    if let (Some(u), Some((tb, td, te))) = (ls_ub, win.thresholds())
                                    {
                                        if !can_beat_any(
                                            &x,
                                            u,
                                            HandThresh {
                                                bal: tb,
                                                dmg: td,
                                                eco: te,
                                            },
                                        ) {
                                            continue;
                                        }
                                    }
                                }
                                for &y in &leaf.front.points {
                                    let joined = x.merge(y);
                                    if can_bb {
                                        if let Some((tb, td, te)) = win.thresholds() {
                                            if !can_beat_any(
                                                &joined,
                                                s_ub,
                                                HandThresh {
                                                    bal: tb,
                                                    dmg: td,
                                                    eco: te,
                                                },
                                            ) {
                                                continue;
                                            }
                                        }
                                    }
                                    work.charge(suffix.front.points.len() as u64)?;
                                    for &z in &suffix.front.points {
                                        work.evaluated += 1;
                                        win.offer(joined.merge(z));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            return Ok(());
        }

        let mid = anchors.len() / 2;
        let (left, right) = anchors.split_at(mid);
        let (left_ord, right_ord) = if !anchor_ord_ubs.is_empty() {
            anchor_ord_ubs.split_at(mid)
        } else {
            (&[][..], &[][..])
        };
        let (left_term, right_term) = if !anchor_term_ubs.is_empty() {
            anchor_term_ubs.split_at(mid)
        } else {
            (&[][..], &[][..])
        };

        let run_branch = |mut cur: Vec<Bucket>,
                          fold_side: &[&Factor],
                          fold_ord: &[FactorUb],
                          target_side: &[&Factor],
                          target_ord: &[FactorUb],
                          target_term: &[SparseUb],
                          winners: &mut BTreeMap<u16, Winners>,
                          ub_scratch: &mut UbScratch,
                          work: &mut Budget|
         -> Result<()> {
            let t_sup = target_side.iter().fold(TAIL, |m, f| m | f.support);
            let t_axes = target_side
                .iter()
                .fold(indep_axes, |m, f| m | f.active_axes);
            let t_disc = target_side.iter().any(|f| f.has_discount) || indep_disc;

            let mut f_sup = vec![t_sup; fold_side.len() + 1];
            let mut f_axes = vec![t_axes; fold_side.len() + 1];
            let mut f_disc = vec![t_disc; fold_side.len() + 1];
            let mut f_psup = vec![prefix_sup_so_far; fold_side.len() + 1];
            for i in 0..fold_side.len() {
                f_psup[i + 1] = f_psup[i] | fold_side[i].support;
            }
            for i in (0..fold_side.len()).rev() {
                f_sup[i] = f_sup[i + 1] | fold_side[i].support;
                f_axes[i] = f_axes[i + 1] | fold_side[i].active_axes;
                f_disc[i] = f_disc[i + 1] || fold_side[i].has_discount;
            }

            if !cur.iter().any(|b| !b.front.points.is_empty()) {
                for (i, &f) in fold_side.iter().enumerate() {
                    cur = extend_paths_only(
                        &cur,
                        f,
                        f_sup[i + 1],
                        f_disc[i + 1],
                        discount,
                        masks,
                        work,
                    )?;
                    if cur.is_empty() {
                        return Ok(());
                    }
                }
                return solve_anchors(
                    cur,
                    target_side,
                    target_ord,
                    target_term,
                    f_psup[fold_side.len()],
                    independent,
                    indep_axes,
                    indep_disc,
                    masks,
                    discount,
                    winners,
                    ub_scratch,
                    work,
                );
            }

            let mut layer_ubs: Vec<Vec<SparseUb>> = Vec::new();
            let mut t_thresh: Vec<Option<HandThresh>> = Vec::new();
            if work.rule != Pruning::Equal {
                let tk = target_side.len();
                let mut end_ubs = Vec::with_capacity(tk);
                for (ti, term_ub) in target_term.iter().enumerate() {
                    let mut ub = SparseUb::from_active(term_ub.active.clone());
                    for (tj, ord_ub) in target_ord.iter().enumerate() {
                        if tj != ti {
                            let mut valid_prev = f_psup[fold_side.len()];
                            for (m, target_m) in target_side.iter().enumerate().skip(tj + 1) {
                                if m != ti {
                                    valid_prev |= target_m.support;
                                }
                            }
                            ub = backward_step(&ub, ord_ub, valid_prev, ub_scratch);
                        }
                    }
                    ub.materialize();
                    end_ubs.push(ub);
                    t_thresh.push(anchor_group_thresh(target_side[ti], winners));
                }
                layer_ubs.resize_with(fold_side.len() + 1, Vec::new);
                layer_ubs[fold_side.len()] = end_ubs;
                for i in (0..fold_side.len()).rev() {
                    let mut prev_l = Vec::with_capacity(tk);
                    for next_u in &layer_ubs[i + 1] {
                        let mut u = backward_step(next_u, &fold_ord[i], f_psup[i], ub_scratch);
                        if i > 0 {
                            u.materialize();
                        }
                        prev_l.push(u);
                    }
                    layer_ubs[i] = prev_l;
                }
            }

            for (i, &f) in fold_side.iter().enumerate() {
                if !cur.iter().any(|b| !b.front.points.is_empty()) {
                    cur = extend_paths_only(
                        &cur,
                        f,
                        f_sup[i + 1],
                        f_disc[i + 1],
                        discount,
                        masks,
                        work,
                    )?;
                } else {
                    let bb_slice: Vec<(&SparseUb, Option<HandThresh>)> =
                        if work.rule != Pruning::Equal {
                            (0..target_side.len())
                                .map(|ti| (&layer_ubs[i + 1][ti], t_thresh[ti]))
                                .collect()
                        } else {
                            Vec::new()
                        };
                    cur = extend_exact(
                        &cur,
                        f,
                        f_sup[i + 1],
                        f_disc[i + 1],
                        f_axes[i + 1],
                        f_axes[i],
                        discount,
                        masks,
                        &bb_slice,
                        work,
                    )?;
                }
                if cur.is_empty() {
                    return Ok(());
                }
            }
            solve_anchors(
                cur,
                target_side,
                target_ord,
                target_term,
                f_psup[fold_side.len()],
                independent,
                indep_axes,
                indep_disc,
                masks,
                discount,
                winners,
                ub_scratch,
                work,
            )
        };

        let prefix_clone = prefix.clone();
        run_branch(
            prefix_clone,
            right,
            right_ord,
            left,
            left_ord,
            left_term,
            winners,
            ub_scratch,
            work,
        )?;
        run_branch(
            prefix, left, left_ord, right, right_ord, right_term, winners, ub_scratch, work,
        )?;
        Ok(())
    }

    solve_anchors(
        base,
        &anchors,
        &anchor_ord_ubs,
        &anchor_term_ubs,
        prefix_sup[shared.len()],
        &independent,
        indep_axes,
        indep_disc,
        masks,
        discount,
        winners,
        &mut ub_scratch,
        work,
    )
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    #[test]
    fn abort_before_materializing_an_oversize_cross_product() {
        let mut work = Budget::default();
        let previous = [Bucket {
            key: 8,
            front: Frontier {
                paths: 1024,
                points: vec![State::default(); 1024],
            },
        }];
        let next = Factor {
            ordinary: vec![Bucket {
                key: 16,
                front: Frontier {
                    paths: 700,
                    points: vec![State::default(); 700],
                },
            }],
            hands: BTreeMap::new(),
            support: 16,
            active_axes: 0,
            has_discount: false,
        };
        let r = extend_exact(
            &previous,
            &next,
            0,
            false,
            0,
            0,
            false,
            &[24],
            &[],
            &mut work,
        );
        assert!(matches!(r, Err(Error::Budget)));
        assert_eq!(work.extensions, 0);
        assert_eq!(work.charge_pairs(262_144, 2048), Err(Error::Budget));
    }
}
