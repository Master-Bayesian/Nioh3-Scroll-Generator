//! PC 3.00.01 scroll consumers. The record's generation revision and
//! difficulty are separate inputs. Private fixtures exercise the original
//! game instructions with controlled scratch keys and a scoped random stream.
use crate::resources::{Resources, Table};
use crate::{
    archive::Archive,
    catalog::{long, rows, word},
    check, Result,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Revision {
    Original,
    Expanded,
}
impl Revision {
    pub fn read(value: u8) -> Result<Self> {
        match value {
            1 => Ok(Self::Original),
            2 => Ok(Self::Expanded),
            _ => Err("unknown scroll revision".into()),
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Original => 0,
            Self::Expanded => 1,
        }
    }
}
#[derive(Debug)]
pub struct Stream {
    state: u32,
    draws: u32,
}
impl Stream {
    pub fn new(state: u32) -> Self {
        Self { state, draws: 0 }
    }
    pub fn high_word(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(69069).wrapping_add(1);
        self.draws = self.draws.wrapping_add(1);
        self.state >> 16
    }
    pub fn state(&self) -> u32 {
        self.state
    }
    pub(crate) fn index(&mut self, len: u32) -> u32 {
        ((self.high_word() as f32 * (1.0 / 65536.0) * len as f32) as u32).min(len - 1)
    }
    fn ticket(&mut self, revision: Revision, total: u32) -> u32 {
        match revision {
            Revision::Original => self.index(total),
            Revision::Expanded => ((self.high_word() << 16) | self.high_word()) % total,
        }
    }
}
#[derive(Debug)]
struct RuleRow {
    key: u16,
    cost: f32,
    weights: [u16; 5],
    groups: [u16; 2],
    flags: u8,
}
#[derive(Debug)]
struct Pool {
    rules: Vec<RuleRow>,
    modes: Vec<(u8, u8)>,
    terrain: Vec<(u8, u16)>,
    mode_threshold: u32,
    cap: [u32; 2],
}
#[derive(Debug)]
pub struct ScrollMath {
    pub levels: Vec<(i32, i32)>,
    pub min_level: i32,
    pub max_level: i32,
    conflicts: BTreeMap<u16, u32>,
    pools: [Pool; 2],
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Selection {
    pub attempts: u8,
    pub mode: u8,
    pub terrain: u8,
    pub keys: [u16; 3],
    pub draws: u32,
}
fn optional(table: &Table<32>) -> Result<BTreeMap<u32, i32>> {
    let mut values = BTreeMap::new();
    for row in table.rows() {
        let base = long(row, 16) as i32;
        let factor = f32::from_bits(long(row, 24));
        check(factor.is_finite(), "optional factor")?;
        let value = if factor == 1.0 {
            base
        } else {
            (base as f32 * factor) as i32
        };
        check(
            values.insert(long(row, 20), value).is_none(),
            "duplicate threshold",
        )?;
    }
    Ok(values)
}
impl Pool {
    fn load(archive: &Archive, revision: Revision, values: &BTreeMap<u32, i32>) -> Result<Self> {
        let (rule, terrain, modes, low, high, threshold) = match revision {
            Revision::Original => ((1330, 301), (652, 20), 942, 0x21b9, 0x6b48, 0x3aa3),
            Revision::Expanded => ((220, 367), (1180, 24), 888, 0x5893, 0x8b2a, 0x3bc3),
        };
        let lookup = |k| {
            values
                .get(&k)
                .copied()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("unbound threshold")
        };
        let cap = [lookup(low)?, lookup(high)?];
        check(
            cap[0] > 0 && cap[1] >= cap[0] && cap[1] <= 255,
            "challenge limits",
        )?;
        let mode_threshold = lookup(threshold)?;
        let rules = rows(archive, rule.0, rule.1, 28, 0)?
            .as_chunks::<28>()
            .0
            .iter()
            .map(|r| RuleRow {
                key: word(r, 8),
                cost: f32::from_bits(long(r, 4)),
                weights: std::array::from_fn(|i| word(r, 10 + 2 * i)),
                groups: [word(r, 20), word(r, 22)],
                flags: r[24],
            })
            .collect::<Vec<_>>();
        check(rules.iter().all(|row| row.cost.is_finite()), "rule cost")?;
        let modes = rows(archive, modes, 7, 32, 0)?
            .as_chunks::<32>()
            .0
            .iter()
            .map(|r| (r[24], r[25]))
            .collect();
        let terrain = rows(archive, terrain.0, terrain.1, 12, 0)?
            .as_chunks::<12>()
            .0
            .iter()
            .map(|r| (r[8], word(r, 6)))
            .collect();
        Ok(Self {
            rules,
            modes,
            terrain,
            mode_threshold,
            cap,
        })
    }
}

impl ScrollMath {
    pub(crate) fn load(archive: &Archive) -> Result<Self> {
        Self::from_options(archive, &Resources::read_options(archive)?)
    }
    pub(crate) fn from_options(archive: &Archive, table: &Table<32>) -> Result<Self> {
        let rows_data = rows(archive, 1346, 43, 144, 0)?;
        let levels = rows_data
            .as_chunks::<144>()
            .0
            .iter()
            .map(|r| (i32::from(word(r, 88)), i32::from(word(r, 90))))
            .collect::<Vec<_>>();
        check(
            levels
                .windows(2)
                .all(|w| w[0].0 < w[1].0 && w[0].1 <= w[1].1),
            "level order",
        )?;
        let values = optional(table)?;
        let min_level = *values.get(&0xd3c3).ok_or("no lower bound")?;
        let max_level = *values.get(&0xd7c3).ok_or("no upper bound")?;
        check((min_level, max_level) == (156, 2635), "level bounds")?;
        let conflicts = rows(archive, 692, 36, 24, 0)?
            .as_chunks::<24>()
            .0
            .iter()
            .map(|r| (word(r, 8), long(r, 12)))
            .collect();
        let pools = [
            Pool::load(archive, Revision::Original, &values)?,
            Pool::load(archive, Revision::Expanded, &values)?,
        ];
        Ok(Self {
            levels,
            min_level,
            max_level,
            conflicts,
            pools,
        })
    }
    pub fn displayed(&self, raw: i32) -> i32 {
        let high = self.levels.partition_point(|p| p.0 <= raw);
        if high == 0 {
            return self.levels[0].1;
        }
        let (x, y) = self.levels[high - 1];
        let Some(&(end, b)) = self.levels.get(high) else {
            return y;
        };
        let factor = (raw - x) as f32 / (end - x) as f32;
        y + ((b - y) as f32 * factor) as i32
    }
    /// Mode lottery cut and inclusive challenge-capacity endpoints.
    pub fn search_thresholds(&self, revision: Revision) -> [u32; 3] {
        let pool = &self.pools[revision.index()];
        [pool.mode_threshold, pool.cap[0], pool.cap[1]]
    }

    /// Whether a rule conflict group applies to the selected revision.
    pub fn rule_conflict_active(&self, revision: Revision, key: u16) -> bool {
        self.conflicts
            .get(&key)
            .is_some_and(|f| f & (1 << revision.index()) != 0)
    }

    pub fn attempts(&self, revision: Revision, seed: u32) -> u8 {
        let [a, b] = self.pools[revision.index()].cap;
        let mask = 0x001f_c07f;
        let mut rng = Stream::new(((seed & mask) << 7) | ((seed >> 7) & mask));
        (a + rng.index(b - a + 1)) as u8
    }
    pub fn mode_terrain(&self, revision: Revision, difficulty: u8, seed: u32) -> Result<(u8, u8)> {
        check((1..=4).contains(&difficulty), "unknown difficulty")?;
        self.native_mode_terrain(revision, difficulty, seed)
    }
    /// Native probe accepts an extra column. Authored scroll types still map to 1..=4.
    pub fn native_mode_terrain(
        &self,
        revision: Revision,
        difficulty: u8,
        seed: u32,
    ) -> Result<(u8, u8)> {
        check((1..=5).contains(&difficulty), "unknown difficulty")?;
        let pool = &self.pools[revision.index()];
        let mut modes = Stream::new(((seed & 0x01e3_c78f) << 3) | ((seed >> 4) & 0xe1c387));
        let class = if modes.index(10_000) < pool.mode_threshold {
            2
        } else {
            u8::from(modes.index(2) == 0)
        };
        let mut candidates = pool.modes.iter().filter(|r| r.1 == class);
        let count = candidates.clone().count();
        check(count > 0, "no matching mode")?;
        let mode = candidates
            .nth(modes.index(count as u32) as usize)
            .ok_or("mode key")?
            .0;
        let mut terrain = Stream::new(((seed >> 14) & 0x3fff) | ((seed & 0x3fff) << 14));
        let mut choices = pool.terrain.iter().filter(|(_, f)| {
            f & 0x100 == 0 && (f & 0x200 == 0 || difficulty >= 4) && (class == 2 || f & 2 == 0)
        });
        let count = choices.clone().count();
        check(count > 0, "no matching terrain")?;
        let ground = choices
            .nth(terrain.index(count as u32) as usize)
            .ok_or("terrain key")?
            .0;
        Ok((mode, ground))
    }

    /// The caller supplies the enemy phase's blocked keys. Empty means the
    /// caller has proven no blocks or is explicitly running a control.
    pub fn select(
        &self,
        revision: Revision,
        difficulty: u8,
        seed: u32,
        blocked: &[u16],
    ) -> Result<Selection> {
        check((1..=4).contains(&difficulty), "unknown difficulty")?;
        self.native_select(revision, difficulty, seed, blocked)
    }
    pub fn native_select(
        &self,
        revision: Revision,
        difficulty: u8,
        seed: u32,
        blocked: &[u16],
    ) -> Result<Selection> {
        let (mode, terrain) = self.native_mode_terrain(revision, difficulty, seed)?;
        let pool = &self.pools[revision.index()];
        let mut rng = Stream::new(seed & 0x0fff_ffff);
        let budget = (1 + rng.index(5)) as f32;
        let mut remaining = budget;
        let mut picked: Vec<&RuleRow> = Vec::with_capacity(3);
        let mut candidates = Vec::with_capacity(pool.rules.len());
        let is_nioh = difficulty == 4 && seed & 0x1000_0000 == 0;
        let calamity = seed & 0x1000_0000 != 0 && seed & 0x2000_0000 == 0;
        let alternate = seed & 0x2000_0000 != 0;
        let mut keys = [0; 3];
        for (attempt, key) in keys.iter_mut().enumerate() {
            let mut best = if remaining == 0.0 { f32::MAX } else { 0.0 };
            let mut total = 0u32;
            candidates.clear();
            for r in &pool.rules {
                let f = r.flags;
                let w = u32::from(r.weights[usize::from(difficulty - 1)]);
                if w == 0
                    || f & 1 == 0
                    || (f & 14 != 0
                        && !(f & 2 != 0 && is_nioh
                            || f & 4 != 0 && calamity
                            || f & 8 != 0 && alternate))
                {
                    continue;
                }
                if blocked.contains(&r.key) || picked.iter().any(|p| p.key == r.key) {
                    continue;
                }
                if r.key != 0
                    && r.groups.iter().any(|&k| {
                        self.conflicts
                            .get(&k)
                            .is_some_and(|f| f & (1 << revision.index()) != 0)
                            && picked.iter().any(|p| p.groups.contains(&k))
                    })
                {
                    continue;
                }
                if attempt == 1 {
                    let delta = remaining - budget;
                    if delta < 0.0 && r.cost >= 0.0 || delta > 0.0 && r.cost <= 0.0 {
                        continue;
                    }
                } else if attempt == 2 {
                    if remaining < 0.0 && r.cost > 0.0 || remaining > 0.0 && r.cost < 0.0 {
                        continue;
                    }
                    let cost = r.cost.abs();
                    if remaining == 0.0 && cost > best
                        || remaining != 0.0 && (cost > remaining.abs() || cost < best)
                    {
                        continue;
                    }
                    if cost != best {
                        candidates.clear();
                        total = 0;
                        best = cost;
                    }
                }
                candidates.push((r, w));
                total += w;
            }
            if total == 0 {
                break;
            }
            let mut ticket = rng.ticket(revision, total);
            for &(r, w) in &candidates {
                if ticket < w {
                    *key = r.key;
                    picked.push(r);
                    remaining -= r.cost;
                    break;
                }
                ticket -= w;
            }
            if revision == Revision::Original && remaining == 0.0 {
                break;
            }
        }
        keys.sort_by_key(|&k| k == 0);
        Ok(Selection {
            attempts: self.attempts(revision, seed),
            mode,
            terrain,
            keys,
            draws: rng.draws,
        })
    }
}
