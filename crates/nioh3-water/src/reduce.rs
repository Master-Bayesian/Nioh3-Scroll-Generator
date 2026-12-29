use super::*;
use factors::Factor;
pub(super) const DISCOUNT: u16 = 1 << 13;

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
            inserts: 700_000,
            rule: Pruning::Equal,
            extensions: 0,
            peak: 0,
            evaluated: 0,
        }
    }
}
impl Budget {
    pub(super) fn charge(&mut self, n: u64) -> Result<()> {
        self.remaining = self.remaining.checked_sub(n).ok_or(Error::Budget)?;
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn empty() -> Self {
        Self {
            remaining: 0,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(super) struct Frontier {
    pub points: Vec<State>,
    // Multiplicity before pruning, independent of the retained representatives.
    pub paths: u128,
}

pub(super) type Bins = BTreeMap<u16, Frontier>;
pub(super) struct Bucket {
    key: u16,
    front: Frontier,
}

pub(super) fn unpack(bins: Bins) -> Vec<Bucket> {
    bins.into_iter()
        .map(|(key, front)| Bucket { key, front })
        .collect()
}

pub(super) fn add(points: &mut Vec<State>, candidate: State, work: &mut Budget) -> Result<()> {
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

fn extend(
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
            if prefix.key & option.key & ALL != 0 {
                continue;
            }
            let key = prefix.key | option.key;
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
                    add(&mut target.points, x.merge(y), work)?;
                }
            }
        }
    }
    Ok(unpack(out))
}

pub(super) fn combine(
    factors: &[Factor],
    masks: &[u16],
    fixed: Stats,
    discount: bool,
    winners: &mut BTreeMap<u16, Winners>,
    work: &mut Budget,
) -> Result<()> {
    // Scroll and Yang positions never share a marker or an identity with
    // armor. Finish their short list once, after removing empty alternatives.
    // A scroll can still change whether the discount hypothesis is valid.
    const TAIL: u16 = (1 << 10) | (3 << 11);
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
        independent = extend(&independent, f, ALL & !f.support, masks, work)?;
        if independent.is_empty() {
            return Ok(());
        }
    }

    // The held weapon belongs to exactly one factor. Reserve that factor
    // until the final join so one prefix table serves all hands in its group.
    for (anchor_id, anchor) in factors
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.hands.is_empty())
    {
        let mut others: Vec<_> = factors
            .iter()
            .enumerate()
            .filter_map(|(i, f)| (i != anchor_id && f.support & TAIL == 0).then_some(f))
            .collect();
        others.sort_by_key(|f| (f.neutral, f.ordinary.len()));
        let mut suffix = vec![anchor.support | TAIL; others.len() + 1];
        for i in (0..others.len()).rev() {
            suffix[i] = suffix[i + 1] | others[i].support;
        }
        let mut prefix = vec![Bucket {
            key: 0,
            front: Frontier {
                points: vec![State::default()],
                paths: 1,
            },
        }];
        for (i, other) in others.iter().enumerate() {
            prefix = extend(&prefix, other, suffix[i + 1], masks, work)?;
            if prefix.is_empty() {
                break;
            }
        }
        for (&id, locked) in &anchor.hands {
            let win = winners.entry(id).or_default();
            for leaf in locked {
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
                    for suffix in &independent {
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
                            .checked_add(n.checked_mul(suffix.front.paths).ok_or(Error::Budget)?)
                            .ok_or(Error::Budget)?;
                        for &x in &p.front.points {
                            work.charge(
                                leaf.front.points.len() as u64 * suffix.front.points.len() as u64,
                            )?;
                            for &y in &leaf.front.points {
                                let joined = x.merge(y);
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
    }
    Ok(())
}
