//! Direct, non-projectile selectors. The installed motion bank is checked before
//! reading an action. Occurrence and local contact remain distinct identifiers.
use super::{
    contact::{Art, Condition, Motion, Stance},
    tables::Tables,
    Issue, Result,
};
use crate::{
    archive::{Archive, Source},
    catalog::{long, word},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const BANK_DIGEST: &str = "4d9af9326c90213b3be8295fb5b065991c26c67c7895bc4fc86a1a638f956a4f";
pub const FAMILY_COUNT: usize = 18;
pub const fn is_bare_handed(family: u8) -> bool {
    family >= 16
}
// Archive 03 table 559 -> directory of archive 01. Ordinal, weapon token,
// parameter count and active style. Bound to the exact current motion bank.
// Families 0..16 are the 16 melee weapon classes; 16 = Samurai Bare-Handed (0x3C2E),
// 17 = Ninja Bare-Handed (0x3C2E), both bound to archive 01 ordinal 346 (365 actions).
const BINDINGS: [(usize, u32, usize, u8); FAMILY_COUNT] = [
    (446, 0x1909, 736, 0),
    (441, 0x5fff, 368, 1),
    (99, 0x6e73, 716, 0),
    (126, 0x5455, 392, 1),
    (411, 0x5095, 718, 0),
    (338, 0x1c17, 805, 0),
    (209, 0x2d3f, 409, 1),
    (193, 0x72b1, 742, 0),
    (352, 0x5e1b, 428, 1),
    (146, 0x027c, 475, 1),
    (283, 0x0d2f, 894, 0),
    (455, 0x17d6, 412, 1),
    (556, 0x04e6, 709, 0),
    (417, 0x2552, 416, 1),
    (266, 0x1302, 739, 0),
    (80, 0x33c9, 460, 1),
    (346, 0x3c2e, 365, 0),
    (346, 0x3c2e, 365, 1),
];
pub fn style(family: u8) -> Result<u8> {
    BINDINGS
        .get(usize::from(family))
        .map(|a| a.3)
        .ok_or(Issue::Eligibility)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rule {
    flags: u32,
    parent: u16,
    mode: u8,
    family: u8,
}
#[derive(Clone, Debug, Default)]
struct Rules {
    by_key: BTreeMap<u16, Rule>,
    listed: BTreeMap<u16, Vec<u16>>,
}
impl Rules {
    fn read(t: &Tables) -> Result<Self> {
        let mut table = Self::default();
        for row in t.skills.rows() {
            let key = word(row, 0x18);
            if key == 0 {
                continue;
            }
            if table
                .by_key
                .insert(
                    key,
                    Rule {
                        flags: long(row, 0x1c),
                        parent: word(row, 0x24),
                        mode: row[0xb9],
                        family: row[0xac],
                    },
                )
                .is_some()
            {
                return Err(Issue::Layout);
            }
            for i in [0x70, 0x74, 0x78] {
                let child = word(row, i);
                if child != 0 {
                    table.listed.entry(child).or_default().push(key);
                }
            }
        }
        Ok(table)
    }
    fn bind(&self, key: u16) -> Result<ArtLink> {
        if key == 0 {
            return Ok(ArtLink::default());
        }
        let raw = self.by_key.get(&key).ok_or(Issue::Layout)?;
        let mapped = if key == 0x40ba { 0x578b } else { key };
        let active = self.by_key.get(&mapped).ok_or(Issue::Layout)?;
        let parent = active.parent;
        let mode = self.by_key.get(&parent).unwrap_or(active).flags;
        let mut choices = BTreeSet::from([mapped]);
        if parent != 0 {
            choices.insert(parent);
        }
        if let Some(list) = self.listed.get(&mapped) {
            choices.extend(list);
        }
        let kind = if raw.flags & 0x8000 != 0 {
            Art::Hell
        } else if raw.parent != 0 && raw.mode == 0 {
            Art::Modified
        } else {
            Art::Normal
        };
        Ok(ArtLink {
            key,
            parent: raw.parent,
            family: raw.family,
            kind,
            martial: raw.mode == 0,
            hp: mode & 0x10_0000 != 0,
            matches: choices.into_iter().collect(),
        })
    }
    /// Exact PC 3.1.1.0 Arts Proficiency action gate `0x18BC18(param)`:
    /// - Nonnegative `param+0xDC`: skill table 351 row has `(flags & 0x400 != 0 && mode == 0)`
    ///   or is one of the two hardcoded exceptions `0x457F` / `0x8677`.
    /// - Negative `param+0xDC` (e.g. normal/unarmed attacks with `-1`): `param+0xF8` bit 21.
    fn arts_eligible(&self, param: &[u8]) -> bool {
        let dc = long(param, 0xdc);
        if dc & 0x8000_0000 != 0 {
            return long(param, 0xf8) & (1 << 21) != 0;
        }
        let key = (dc & 0xffff) as u16;
        if matches!(key, 0x457f | 0x8677) {
            return true;
        }
        self.by_key
            .get(&key)
            .is_some_and(|row| row.flags & 0x400 != 0 && row.mode == 0)
    }
}
#[derive(Clone, Debug)]
pub struct ArtLink {
    pub key: u16,
    pub parent: u16,
    pub family: u8,
    pub kind: Art,
    pub martial: bool,
    pub hp: bool,
    matches: Vec<u16>,
}
impl Default for ArtLink {
    fn default() -> Self {
        Self {
            key: 0,
            parent: 0,
            family: 255,
            kind: Art::None,
            martial: false,
            hp: false,
            matches: Vec::new(),
        }
    }
}
impl ArtLink {
    pub fn enhanced(&self, weapon_key: u16) -> bool {
        weapon_key != 0 && self.matches.contains(&weapon_key)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Fire,
    Water,
    Lightning,
    Wind,
}
impl Element {
    pub fn index(self) -> usize {
        match self {
            Self::Fire => 0,
            Self::Water => 1,
            Self::Lightning => 2,
            Self::Wind => 3,
        }
    }
    fn tag(tag: u8) -> Result<Option<Self>> {
        Ok(match tag {
            0 => Some(Self::Fire),
            1 => Some(Self::Water),
            2 => Some(Self::Lightning),
            22 => Some(Self::Wind),
            255 => None,
            _ => return Err(Issue::Unsupported),
        })
    }
}
#[derive(Clone, Debug)]
pub struct Contact {
    pub ordinal: u16,
    pub reference: u16,
    pub motion: Motion,
    pub first_frame: u16,
    pub uses_unarmed: bool,
    pub impact: u8,
    pub ignore_style: bool,
    pub element: Option<Element>,
    pub fixed_only: bool,
    pub second: bool,
    pub pierce: bool,
}
#[derive(Clone, Debug)]
pub struct Action {
    pub index: u16,
    pub number: u16,
    pub cost: i16,
    pub duration: i16,
    pub trigger: i16,
    pub art: ArtLink,
    pub airborne: bool,
    pub assassination: bool,
    pub shield_rear: bool,
    pub inherits: bool,
    pub attack_kind: u8,
    /// Native PC 3.1.1.0 `0x18BC18(param)` Arts Proficiency action eligibility gate.
    pub arts_eligible: bool,
    /// Native PC 3.1.1.0 `0x6C5B6C(param)` (`param+0xDC >= 0`) Arts Proficiency history scaling gate.
    /// Strong attacks & bare-handed strong attacks pass `0x18BC18` via `+0xF8` bit 21 with `param+0xDC = -1`,
    /// receiving only the base Arts Proficiency bonus (0 history).
    pub arts_history_eligible: bool,
    pub contacts: Vec<Contact>,
}
impl Action {
    /// Build contact conditions for `style` (0=Samurai, 1=Ninja) and explicit `stance`.
    /// Native `0x4EEF14` only populates packet stance when `style == 0` (Samurai);
    /// Ninja actions and airborne attacks have `Stance::None`.
    pub fn condition_for(
        &self,
        style: u8,
        stance: Stance,
        crucible: bool,
        compat_ninja_stance: bool,
    ) -> Condition {
        let effective_stance = if self.airborne || (style == 1 && !compat_ninja_stance) {
            Stance::None
        } else {
            stance
        };
        Condition {
            assassination: self.assassination,
            pierce: false,
            airborne: self.airborne,
            rear: self.shield_rear,
            action: self.art.key,
            attack_kind: self.attack_kind,
            martial: self.art.martial,
            stance: effective_stance,
            art: self.art.kind,
            hell_weapon: crucible,
        }
    }
    pub fn condition(&self, crucible: bool) -> Condition {
        self.condition_for(0, Stance::High, crucible, false)
    }
    pub fn contact(&self, local: u16) -> Result<&Contact> {
        self.contacts
            .iter()
            .find(|c| c.ordinal == local)
            .ok_or(Issue::Eligibility)
    }
}
#[derive(Clone, Debug)]
pub struct Book {
    pub family: u8,
    pub token: u32,
    pub style: u8,
    pub actions: Vec<Action>,
}
impl Book {
    pub fn load(exe: &Path, t: &Tables, family: u8) -> Result<Self> {
        let bank = Archive::read(exe, Source::AttackMotions).map_err(|_| Issue::Layout)?;
        if bank.digest != BANK_DIGEST {
            return Err(Issue::Conflict);
        }
        Self::from_bank(&bank, &Rules::read(t)?, family)
    }
    pub fn all(exe: &Path, t: &Tables) -> Result<Vec<Self>> {
        let bank = Archive::read(exe, Source::AttackMotions).map_err(|_| Issue::Layout)?;
        if bank.digest != BANK_DIGEST {
            return Err(Issue::Conflict);
        }
        let rules = Rules::read(t)?;
        (0..FAMILY_COUNT as u8)
            .map(|family| Self::from_bank(&bank, &rules, family))
            .collect()
    }
    fn from_bank(bank: &Archive, rules: &Rules, family: u8) -> Result<Self> {
        let &(ordinal, token, n, style) = BINDINGS
            .get(usize::from(family))
            .ok_or(Issue::Eligibility)?;
        let data = bank.bytes(ordinal).map_err(|_| Issue::Layout)?;
        let actions = parse(&data, n, rules)?;
        Ok(Self {
            family,
            token,
            style,
            actions,
        })
    }
    pub fn action(&self, i: u16) -> Result<&Action> {
        self.actions.get(usize::from(i)).ok_or(Issue::Eligibility)
    }
    pub fn count(&self) -> usize {
        self.actions.iter().map(|a| a.contacts.len()).sum()
    }
}

fn parse(data: &[u8], count: usize, rules: &Rules) -> Result<Vec<Action>> {
    if data.len() < 138 || long(data, 0) != 16 || usize::from(word(data, 136)) != count {
        return Err(Issue::Layout);
    }
    let mut sections = [&[][..]; 16];
    let mut end = 132;
    for (i, section) in sections.iter_mut().enumerate() {
        let p = long(data, 4 + i * 8) as usize;
        let n = long(data, 8 + i * 8) as usize;
        if p != end {
            return Err(Issue::Layout);
        }
        end = p.checked_add(n).ok_or(Issue::Layout)?;
        *section = data.get(p..end).ok_or(Issue::Layout)?;
    }
    let header = sections[0];
    if end != data.len()
        || header.len() < 64 + 2 * count
        || sections[1].len() != 336 * count
        || !sections[2].len().is_multiple_of(192)
    {
        return Err(Issue::Layout);
    }
    let mut offset = 64 + (2 * count).next_multiple_of(16);
    let mut out = Vec::with_capacity(count);
    for (i, param) in sections[1].as_chunks::<336>().0.iter().enumerate() {
        let n = usize::from(word(header, 64 + 2 * i));
        let bytes = header.get(offset..offset + n).ok_or(Issue::Layout)?;
        offset += n;
        if bytes.len() < 2 || bytes.len() < 2 + 2 * usize::from(word(bytes, 0)) {
            return Err(Issue::Layout);
        }
        let mut contacts = Vec::new();
        for j in 0..word(bytes, 0) {
            let reference = word(bytes, 2 + 2 * usize::from(j));
            let p = 192 * usize::from(reference);
            let b = sections[2].get(p..p + 192).ok_or(Issue::Layout)?;
            let physical = word(b, 16) as i16;
            let element = word(b, 18) as i16;
            if long(b, 72) & 128 != 0 || (physical <= 0 && element <= 0) {
                continue;
            }
            if physical < 0 || element < 0 {
                return Err(Issue::Unsupported);
            }
            contacts.push(Contact {
                ordinal: j,
                reference,
                motion: Motion {
                    physical: physical as u16,
                    element: element as u16,
                },
                first_frame: word(b, 8),
                uses_unarmed: b[4] & 128 != 0,
                impact: b[148],
                ignore_style: b[6] & 1 != 0,
                element: Element::tag(b[32])?,
                fixed_only: b[4] & 64 != 0,
                second: b[5] & 32 != 0,
                pierce: b[147] == 1,
            });
        }
        let key = word(param, 0xdc);
        let key = if key == u16::MAX || contacts.is_empty() {
            0
        } else {
            key
        };
        out.push(Action {
            index: i as u16,
            number: word(param, 12),
            cost: word(param, 22) as i16,
            duration: word(param, 20) as i16,
            trigger: word(param, 18) as i16,
            art: rules.bind(key)?,
            airborne: param[1] & 4 != 0,
            assassination: param[0xfc] & 8 != 0,
            shield_rear: param[0x19] & 8 != 0,
            inherits: param[0x1b] & 64 != 0,
            attack_kind: param[5] & 3,
            arts_eligible: rules.arts_eligible(param),
            arts_history_eligible: long(param, 0xdc) & 0x8000_0000 == 0,
            contacts,
        });
    }
    if offset != header.len() {
        return Err(Issue::Layout);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn truncated_cardinality_and_bad_sections_stop_before_rows() {
        for n in [0, 4, 127, 132, 137, 138, 200] {
            let mut record = vec![0; n];
            if n >= 4 {
                record[..4].copy_from_slice(&16u32.to_le_bytes());
            }
            assert!(matches!(
                parse(&record, 1, &Rules::default()),
                Err(Issue::Layout)
            ));
        }
        assert_eq!(style(2), Ok(0));
        assert_eq!(style(15), Ok(1));
        assert_eq!(style(16), Ok(0));
        assert_eq!(style(17), Ok(1));
        assert_eq!(style(18), Err(Issue::Eligibility));
    }
}
