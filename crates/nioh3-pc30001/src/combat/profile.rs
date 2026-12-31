//! Read one owned profile. No world, clan or temporary status is implicitly enabled.
use super::{item::Stats, tables::Tables, Issue, Result};
use crate::{
    catalog::{long, word},
    Resources,
};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug)]
pub struct Actor {
    pub stage: u8,
    pub level: u32,
    pub attributes: Stats,
    pub roster: [[u32; 2]; 2],
    pub threshold: u16,
    pub prestige: Vec<[u16; 2]>,
    pub ranks: Vec<[u16; 3]>,
    /// Verified save-backed static bonuses (e.g., Shura Jade Attack/Defense).
    pub extra_lines: Vec<(u16, u32)>,
    /// Verified save-backed style-specific static bonuses (e.g., selected Clan benefits per style).
    pub style_lines: [Vec<(u16, u32)>; 2],
    /// Verified save-backed unarmed base attack inputs (`0x6DF759E5` & `0x2EC1E76C`).
    /// Synthetic fixtures default to `(180, 30)` matching the controlled `2442` unarmed anchor.
    pub unarmed_level: u32,
    pub unarmed_upgrade: u32,
    /// Verified save-backed Mystic Art assignments (`0xE6DE8251`, rows 0..16: `[primary, secondary]`).
    pub mystic_assignments: [[u16; 2]; 16],
}
impl Default for Actor {
    fn default() -> Self {
        Self {
            stage: 3,
            level: 400,
            attributes: [100, 25, 50, 200, 130, 25, 82],
            roster: [[0, 0], [0, 0]],
            threshold: 0,
            prestige: Vec::new(),
            ranks: Vec::new(),
            extra_lines: Vec::new(),
            style_lines: [Vec::new(), Vec::new()],
            unarmed_level: 180,
            unarmed_upgrade: 30,
            mystic_assignments: [[0; 2]; 16],
        }
    }
}

const FIELDS: [(u32, usize); 6] = [
    (0x9ec71ec4, 4),
    (0x31f58c89, 8),
    (0x7e167570, 4),
    (0xb412c027, 1),
    (0xd8bd6f8c, 1),
    (0x99641529, 1),
];

/// The registry carries six typed, length-prefixed values per entry.
pub fn read_spirits(ids: [u32; 2], registry: &[u8]) -> Result<[[u32; 2]; 2]> {
    if registry.len() != 8580 || long(registry, 0) != 128 {
        return Err(Issue::Layout);
    }
    let mut found = BTreeMap::new();
    for row in registry[4..].as_chunks::<67>().0 {
        let mut p = 0;
        let mut id = 0;
        let mut level = 0;
        for (j, (key, n)) in FIELDS.into_iter().enumerate() {
            if long(row, p) != key || long(row, p + 4) as usize != n {
                return Err(Issue::Layout);
            }
            if j == 0 {
                id = long(row, p + 8);
            }
            if j == 2 {
                level = long(row, p + 8);
            }
            p += 8 + n;
        }
        if id != 0 && found.insert(id, level).is_some() {
            return Err(Issue::Conflict);
        }
    }
    let mut out = [[0; 2]; 2];
    for (entry, id) in out.iter_mut().zip(ids) {
        *entry = match id {
            0 => [0, 0],
            1 => [1, found.get(&1).copied().unwrap_or(1)],
            _ => [id, *found.get(&id).ok_or(Issue::Layout)?],
        };
    }
    Ok(out)
}

#[derive(Clone, Debug, Default)]
pub(super) struct Spirit {
    pub flat: [u32; 2],
    pub lines: Vec<(u16, u32)>,
}
fn spirit_amount(entry: &[u8; 256], p: usize, rate: u16) -> Result<u32> {
    let slope = long(entry, p + 4);
    let delta = (slope as f32) * (rate as f32) * 0.001;
    long(entry, p).checked_add(delta as u32).ok_or(Issue::Range)
}

impl Actor {
    pub(super) fn spirit(&self, t: &Tables, side: usize) -> Result<Spirit> {
        let [id, lv] = *self.roster.get(side).ok_or(Issue::Layout)?;
        let mut effect = Spirit::default();
        if id == 0 {
            return Ok(effect);
        }
        let entry = t.spirit(id)?;
        let level = t
            .spirit_levels
            .row(lv as usize)
            .map_err(|_| Issue::Unsupported)?;
        effect.flat = [
            spirit_amount(entry, 0x5c, word(level, 0x16))?,
            spirit_amount(entry, 0x64, word(level, 0x18))?,
        ];
        if id > 1 {
            for j in 0..6 {
                let k = word(entry, 0x6c + j * 12);
                if k == 0 || self.threshold < word(entry, 0xc6 + j * 4) {
                    continue;
                }
                let col = word(entry, 0xc4 + j * 4);
                let rate = if col < 6 {
                    word(level, 0x2a + usize::from(col) * 2)
                } else {
                    1
                };
                effect
                    .lines
                    .push((k, spirit_amount(entry, 0x70 + j * 12, rate)?));
            }
        }
        Ok(effect)
    }
    pub fn has_skill(&self, key: u16) -> bool {
        key != 0
            && self
                .ranks
                .iter()
                .any(|&[k, n, on]| k == key && n != 0 && on != 0)
    }
    /// Extract emitted `(group, value)` pairs for the primary (`slot == 0`) or secondary (`slot == 1`)
    /// Mystic Art assigned to `family` (`0..16`) in `0xE6DE8251`, matching native `0x3199AC` / `0x59A248`.
    pub fn mystic_groups(&self, t: &Tables, family: u8, slot: usize) -> Result<Vec<(u16, u32)>> {
        if family >= 16 || slot >= 2 {
            return Ok(Vec::new());
        }
        let skill = self.mystic_assignments[usize::from(family)][slot];
        if skill == 0 {
            return Ok(Vec::new());
        }
        let Some(row) = t
            .skills
            .rows()
            .iter()
            .find(|r| word(r.as_slice(), 24) == skill)
        else {
            return Ok(Vec::new());
        };
        if row[0xb9] != 1 || long(row, 28) & 1 == 0 {
            return Ok(Vec::new());
        }
        let effect = t.skill_level(skill)?;
        let mut out = Vec::new();
        for off in [0x40, 0x4c, 0x58] {
            let group = word(effect, off);
            if group != 0 {
                out.push((group, long(effect, off + 8)));
            }
        }
        Ok(out)
    }
    pub fn skills(
        &self,
        r: &Resources,
        t: &Tables,
        style: u8,
        family: u8,
    ) -> Result<Vec<(u16, u32)>> {
        if style > 1 || family >= 18 {
            return Err(Issue::Layout);
        }
        let titles: HashMap<_, _> = self.prestige.iter().map(|&[k, v]| (k, v)).collect();
        if titles.len() != self.prestige.len() || titles.values().any(|&x| x > 30) {
            return Err(Issue::Layout);
        }
        let mut out = Vec::new();
        let mut known = 0usize;
        for row in r.prestige_bonuses.rows() {
            if let Some(&n) = titles.get(&word(row, 128)) {
                known += 1;
                if n > 0 {
                    out.push((word(row, 136), long(row, 4 + 4 * usize::from(n))));
                }
            }
        }
        if known != titles.len() {
            return Err(Issue::Layout);
        }
        let ranks: HashMap<_, _> = self
            .ranks
            .iter()
            .filter_map(|&[k, n, on]| (n != 0 && on != 0).then_some((k, u32::from(n))))
            .collect();
        for row in t.skills.rows() {
            let k = word(row, 24);
            let Some(&n) = ranks.get(&k) else { continue };
            let effect = t.skill_level(k)?;
            if n != long(effect, 4) {
                continue;
            }
            let flags = long(row, 28);
            let tag = row[0xac];
            let eligible = tag == 21 + style
                || tag == 23
                || (tag < 21 && ((family < 16 && tag == family) || flags & 64 != 0));
            let offsets: &[usize] = match row[0xb9] {
                0 if word(effect, 0x64) != 0 => &[0x64, 0x70],
                1 if flags & 1 == 0 && eligible => &[0x40, 0x4c, 0x58],
                _ => &[],
            };
            for &off in offsets {
                let group = word(effect, off);
                if group != 0 {
                    out.push((group, long(effect, off + 8)));
                }
            }
        }
        if family < 16 {
            out.extend(self.mystic_groups(t, family, 0)?);
        }
        out.extend_from_slice(&self.extra_lines);
        if let Some(lines) = self.style_lines.get(usize::from(style)) {
            out.extend_from_slice(lines);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_requires_exact_tags_and_unique_identities() {
        let mut data = vec![0; 8580];
        data[0..4].copy_from_slice(&128u32.to_le_bytes());
        for row in data[4..].as_chunks_mut::<67>().0 {
            let mut pos = 0;
            for (key, n) in FIELDS {
                row[pos..pos + 4].copy_from_slice(&key.to_le_bytes());
                row[pos + 4..pos + 8].copy_from_slice(&(n as u32).to_le_bytes());
                pos += 8 + n;
            }
        }
        assert_eq!(read_spirits([2, 0], &data), Err(Issue::Layout));
        data[12] = 2;
        data[40] = 50;
        assert_eq!(read_spirits([2, 0], &data), Ok([[2, 50], [0, 0]]));
        data[79] = 2;
        assert_eq!(read_spirits([2, 0], &data), Err(Issue::Conflict));
        data[4] ^= 1;
        assert_eq!(read_spirits([2, 0], &data), Err(Issue::Layout));
    }
}
