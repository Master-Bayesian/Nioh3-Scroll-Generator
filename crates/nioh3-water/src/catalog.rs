use super::*;

#[derive(Deserialize, Debug)]
struct RawTier {
    pieces: usize,
    plus_only: bool,
    cross_style: bool,
    reward_group_id: u16,
    base_value: u32,
    scale_per_1000: u32,
    level_column: usize,
}
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Grace,
    Set,
}
#[derive(Deserialize)]
struct RawSet {
    kind: Kind,
    tiers: Vec<RawTier>,
}
#[derive(Deserialize)]
struct Tables {
    sets: BTreeMap<u16, RawSet>,
    level_table: Vec<[u32; 5]>,
}
#[derive(Deserialize)]
struct Members {
    items: BTreeMap<u16, u16>,
}

#[derive(Debug)]
struct Tier {
    pieces: usize,
    plus: bool,
    cross: bool,
    axis: usize,
    values: Box<[u32; 201]>,
}
#[derive(Debug)]
pub(super) struct Set {
    pub(super) grace: bool,
    pub(super) level_invariant: bool,
    tiers: Vec<Tier>,
}
#[derive(Debug)]
pub(super) struct Catalog {
    sets: BTreeMap<u16, Set>,
    members: BTreeMap<u16, u16>,
}

impl Catalog {
    pub(super) fn load() -> Result<Self> {
        let raw: Tables =
            serde_json::from_str(include_str!("../../../apps/workshop/set-bonuses.json"))
                .map_err(|_| Error::InvalidCatalog)?;
        let members: Members =
            serde_json::from_str(include_str!("../../../apps/workshop/item-sets.json"))
                .map_err(|_| Error::InvalidCatalog)?;
        if raw.level_table.len() < 201 {
            return Err(Error::InvalidCatalog);
        }
        let mut sets = BTreeMap::new();
        for (marker, set) in raw.sets {
            let mut tiers = Vec::new();
            let mut level_invariant = true;
            for tier in set.tiers {
                let Some(axis) = Stats::axis(tier.reward_group_id) else {
                    continue;
                };
                if tier.level_column >= 5 || !(2..=7).contains(&tier.pieces) {
                    return Err(Error::InvalidCatalog);
                }
                let values = Box::new(std::array::from_fn(|level| {
                    let coeff = raw.level_table[level][tier.level_column];
                    tier.base_value
                        + (u64::from(coeff) * u64::from(tier.scale_per_1000) / 1000) as u32
                }));
                if values.iter().any(|&v| v != values[0]) {
                    level_invariant = false;
                }
                tiers.push(Tier {
                    axis,
                    pieces: tier.pieces,
                    plus: tier.plus_only,
                    cross: tier.cross_style,
                    values,
                });
            }
            // Retain empty sets. Only the first recognized marker can count.
            sets.insert(
                marker,
                Set {
                    grace: set.kind == Kind::Grace,
                    level_invariant,
                    tiers,
                },
            );
        }
        Ok(Self {
            sets,
            members: members.items,
        })
    }
    pub(super) fn marker(&self, row: &Item) -> Option<u16> {
        if row.level == 0 {
            return None;
        }
        let id = row
            .lines
            .iter()
            .find(|l| l.group != 0x38ba && self.sets.contains_key(&l.id))?
            .id;
        (self.sets[&id].grace || (row.mask & 1024 == 0 && self.members.get(&row.item) == Some(&id)))
            .then_some(id)
    }
    pub(super) fn reduces(row: &Item) -> bool {
        row.lines
            .iter()
            .any(|l| l.group == 0x38ba || matches!(l.id, 39430 | 21460))
    }
    pub(super) fn bank(&self, marker: u16) -> &Set {
        &self.sets[&marker]
    }
    pub(super) fn fixed_u64(&self, pool: &Pool) -> [u64; 8] {
        let mut stats = [0u64; 8];
        for &id in pool.current[24..].iter().flatten() {
            let line_stats = Stats::lines_u64(&pool.rows[id as usize]);
            for (dst, src) in stats.iter_mut().zip(line_stats) {
                *dst += src;
            }
        }
        let mut banks = BTreeMap::<u16, Vec<&Item>>::new();
        let mut discount = false;
        // When the other style is active it owns its scroll. Here the
        // inactive scroll contributes only its explicitly shared groups.
        for &id in pool.current[11..21].iter().flatten() {
            let row = &pool.rows[id as usize];
            discount |= Self::reduces(row);
            if let Some(marker) = self.marker(row) {
                banks.entry(marker).or_default().push(row);
            }
        }
        for (marker, rows) in banks {
            let rew = self
                .bank(marker)
                .reward_u64(rows.into_iter(), discount, true);
            for (dst, src) in stats.iter_mut().zip(rew) {
                *dst += src;
            }
        }
        stats
    }
}

impl Set {
    /// A tier whose threshold exceeds even a relaxed count cannot distinguish
    /// choices. Overestimate availability on purpose (e.g. two eligible hands).
    pub(super) fn upper_u64(&self, rows: &[&Item], discount: bool) -> Option<[u64; 8]> {
        let maximum = rows
            .iter()
            .fold(0u16, |mask, row| mask | row.mask)
            .count_ones() as usize;
        let capacity = |plus: bool| {
            if self.grace {
                if plus {
                    0
                } else {
                    maximum
                }
            } else {
                maximum.min(
                    rows.iter()
                        .filter(|r| !plus || r.enhanced)
                        .map(|r| r.item)
                        .collect::<BTreeSet<_>>()
                        .len(),
                )
            }
        };
        let caps = [capacity(false), capacity(true)];
        let mut upper = [0u64; 8];
        let mut possible = false;
        for tier in &self.tiers {
            if caps[usize::from(tier.plus)] + usize::from(discount) >= tier.pieces {
                upper[tier.axis] +=
                    u64::from(tier.values.iter().max().copied().unwrap_or_default());
                possible = true;
            }
        }
        possible.then_some(upper)
    }

    pub(super) fn reward_uniform(
        &self,
        count: usize,
        plus: usize,
        level: usize,
        discount: bool,
    ) -> Stats {
        let n = count.min(7);
        let p = plus.min(7);
        let lvl = level.min(200);
        let mut stats = Stats::default();
        for tier in &self.tiers {
            let required = tier.pieces - usize::from(discount);
            if (if tier.plus { p } else { n }) < required {
                continue;
            }
            stats.0[tier.axis] += tier.values[lvl];
        }
        stats
    }

    /// Same traversal, duplicate handling and top-seven rule as collectSets.
    pub(super) fn reward_u64<'a>(
        &self,
        rows: impl Iterator<Item = &'a Item>,
        discount: bool,
        cross: bool,
    ) -> [u64; 8] {
        let mut members = [(0u16, 0usize, false); 7];
        let mut n = 0;
        for row in rows {
            let level = usize::from(row.level.min(200));
            let plus = !self.grace && row.enhanced;
            let at = if !self.grace {
                members[..n].iter().position(|m| m.0 == row.item)
            } else {
                None
            };
            if let Some(i) = at {
                if level <= members[i].1 {
                    continue;
                }
                members[i].1 = level;
                members[i].2 |= plus;
            } else {
                n = (n + 1).min(7);
                members[n - 1] = (row.item, level, plus);
            }
            members[..n].sort_by_key(|m| std::cmp::Reverse(m.1));
        }
        let plus = members[..n].iter().filter(|m| m.2).count();
        let mut stats = [0u64; 8];
        for tier in &self.tiers {
            if cross && !tier.cross {
                continue;
            }
            let required = tier.pieces - usize::from(discount);
            if (if tier.plus { plus } else { n }) < required {
                continue;
            }
            let mean = members[..required].iter().map(|m| m.1).sum::<usize>() / required;
            stats[tier.axis] += u64::from(tier.values[mean]);
        }
        stats
    }

    pub(super) fn reward<'a>(
        &self,
        rows: impl Iterator<Item = &'a Item>,
        discount: bool,
        cross: bool,
    ) -> Stats {
        let r = self.reward_u64(rows, discount, cross);
        Stats(std::array::from_fn(|i| r[i] as u32))
    }
}
