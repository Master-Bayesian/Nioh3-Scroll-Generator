//! Validation only. Deliberately independent, small Cartesian oracle.
//! The Studio worker has no reference to this example or this module.
use super::{Engine, Result};
use nioh3_pc30001::combat::solver::{Plan, Report, EMPTY, SLOTS};
use std::collections::BTreeMap;
pub(super) fn restrict(engine: &mut Engine<'_>, seed: u32) {
    let mut state = seed;
    let mut draw = |n: usize| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state as usize) % n
    };
    let d = &mut engine.domain;
    let mut sides = BTreeMap::new();
    for (i, ids) in d.slots[..11].iter().enumerate() {
        for &id in ids.iter().filter(|&&x| x != EMPTY) {
            let mark = d.marks[usize::from(id)];
            if mark.side != 0 {
                *sides.entry(mark.side).or_insert(0u16) |= 1 << i;
            }
        }
    }
    let targets: Vec<_> = sides
        .into_iter()
        .filter(|(_, m)| m.count_ones() >= 3)
        .map(|(s, _)| s)
        .collect();
    let target = if targets.is_empty() || seed.is_multiple_of(3) {
        0
    } else {
        targets[draw(targets.len())]
    };
    for (i, q) in d.slots.iter_mut().enumerate() {
        let original = d.base[i];
        let mut any = Vec::new();
        let mut special = Vec::new();
        for &id in q.iter() {
            if id == original {
                continue;
            }
            any.push(id);
            if id == EMPTY {
                continue;
            }
            let mark = d.marks[usize::from(id)];
            if (target != 0 && mark.side == target) || (i == 9 && mark.reduced && seed % 2 == 1) {
                special.push(id);
            }
        }
        q.clear();
        q.push(original);
        // Include direct hand switches and removals in addition to random items.
        let primary = any
            .iter()
            .copied()
            .filter(|&i| i != EMPTY && d.marks[usize::from(i)].attacks)
            .collect::<Vec<_>>();
        let ids = if i < 2 && !primary.is_empty() && !seed.is_multiple_of(4) {
            primary
        } else if (seed + i as u32).is_multiple_of(7) && any.contains(&EMPTY) {
            vec![EMPTY]
        } else if !special.is_empty() {
            special
        } else {
            any
        };
        if !ids.is_empty() {
            q.push(ids[draw(ids.len())]);
        }
        q.sort_unstable();
    }
}
pub(super) fn verify(e: &Engine<'_>, report: &Report) -> Result<u64> {
    let d = &e.domain;
    if d.slots.iter().any(|a| a.len() > 2) {
        return Err("unrestricted oracle".into());
    }
    let mut damage = [0; 4];
    let mut fewest = [usize::MAX; 4];
    let mut by = [0; SLOTS + 1];
    let mut count = 0u64;
    let mut p: Plan = d.base;
    let mut ix = [0; SLOTS];
    let baseline = e.evaluate(d.base, None).map_err(|x| format!("{x:?}"))?;
    let required = baseline.assembly.sets[usize::from(e.baseline.style)]
        .rewards(e.model.tables, false)
        .map_err(|x| format!("{x:?}"))?;
    loop {
        for i in 0..SLOTS {
            p[i] = d.slots[i][ix[i]];
        }
        let positions = [(0, 1), (8, 9), (11, 12)]
            .into_iter()
            .all(|(i, j)| p[i] == EMPTY || p[i] != p[j]);
        let kind = |k| {
            if k == EMPTY {
                None
            } else {
                d.marks[usize::from(k)].core_kind
            }
        };
        let type_ok =
            p[11..] == d.base[11..] || kind(p[11]).is_none() || kind(p[11]) != kind(p[12]);
        for hand in 0..2 {
            let can_attack = if d.bare_handed {
                p[hand] == EMPTY
            } else {
                p[hand] != EMPTY && d.marks[usize::from(p[hand])].attacks
            };
            if positions && type_ok && can_attack {
                count += 1;
                let row = e
                    .evaluate_at(p, hand, None)
                    .map_err(|x| format!("oracle {x:?}"))?;
                let y = row.line.total;
                let n = p.iter().zip(d.base).filter(|(a, b)| **a != *b).count();
                by[n] = by[n].max(y);
                let retained = row.assembly.sets[usize::from(e.baseline.style)]
                    .rewards(e.model.tables, false)
                    .map_err(|x| format!("{x:?}"))?;
                let all = required.iter().all(|r| {
                    retained
                        .iter()
                        .any(|s| r.id == s.id && r.plus_only == s.plus_only)
                });
                if all == row.line.lost_tiers {
                    return Err("tier membership".into());
                }
                let allow = [
                    true,
                    hand == e.baseline.hand && p[..11] == d.base[..11],
                    p[11..] == d.base[11..],
                    all,
                ];
                for (j, admit) in allow.into_iter().enumerate() {
                    if admit && (y > damage[j] || y == damage[j] && n < fewest[j]) {
                        damage[j] = y;
                        fewest[j] = n;
                    }
                }
            }
        }
        let mut i = 0;
        while i < SLOTS && ix[i] + 1 == d.slots[i].len() {
            ix[i] = 0;
            i += 1;
        }
        if i == SLOTS {
            break;
        }
        ix[i] += 1;
    }
    let changes = by
        .iter()
        .position(|&v| u64::from(v) * 100 >= u64::from(damage[0]) * 99)
        .ok_or("minimal")?;
    let l = &report.leads[0];
    let got = [
        l.best,
        l.same_gear.ok_or("same_gear")?,
        l.same_cores.ok_or("same_cores")?,
        l.same_sets.ok_or("same_sets")?,
    ]
    .map(|x| x.line.total);
    let used = [
        l.best,
        l.same_gear.ok_or("same_gear")?,
        l.same_cores.ok_or("same_cores")?,
        l.same_sets.ok_or("same_sets")?,
    ]
    .map(|x| usize::from(x.changes));
    if used != fewest {
        return Err(format!("wrong change counts: {used:?} vs {fewest:?}").into());
    }
    if count as u128 != report.volume
        || got != damage
        || usize::from(l.minimal.changes) != changes
        || l.minimal.line.total != by[changes]
    {
        return Err(format!(
            "expected {damage:?} / {changes}, {} ({count}), got {got:?} / {}, {} ({})",
            by[changes], l.minimal.changes, l.minimal.line.total, report.volume
        )
        .into());
    }
    Ok(count)
}
