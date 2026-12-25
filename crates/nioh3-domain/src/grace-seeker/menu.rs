//! One fixed item, PC 3.00.02 standard blacksmith. Inputs are table rows without headers.
use super::{dword, entry, word, Context, Record, CATALOG, EFFECT_ENTRY_COUNT};
use crate::effect::{
    effective_category_capacity, CATEGORY_CAPACITY_SLOTS, CATEGORY_ROW_BYTES,
    EFFECT_GROUP_ROW_BYTES, EFFECT_ROW_BYTES, ITEM_ROW_BYTES, LEVEL_CURVE_ROW_BYTES,
    MAX_CURVE_LEVEL, RARITY_ROLL_ROW_BYTES,
};
use std::collections::{HashMap, HashSet};
pub struct Tables<'a> {
    pub items: &'a [[u8; ITEM_ROW_BYTES]],
    pub effects: &'a [[u8; EFFECT_ROW_BYTES]],
    pub groups: &'a [[u8; EFFECT_GROUP_ROW_BYTES]],
    pub categories: &'a [[u8; CATEGORY_ROW_BYTES]],
    pub levels: &'a [[u8; LEVEL_CURVE_ROW_BYTES]],
    pub rarity: &'a [[u8; RARITY_ROLL_ROW_BYTES]],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuError {
    Layout,
    Item,
    MissingGroup,
    MissingEffect,
    Curve,
    Roll,
    Context,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionRow {
    pub effect: u16,
    pub group: u16,
    pub value: i32,
    pub roll: u8,
    pub category: u8,
    pub manual: bool,
}

#[derive(Clone, Copy)]
struct Group {
    cat: u16,
    mask: u64,
    disabled: bool,
    manual: bool,
}

pub(super) const fn cap_column(kind: u8, family: u32) -> Result<usize, MenuError> {
    match kind {
        1 => Ok(0),
        2 => Ok(1),
        3 => match family {
            0x7b7 => Ok(4),
            0x9a9 => Ok(6),
            0xdf9 => Ok(2),
            0x2b2f => Ok(3),
            0x2d32 => Ok(7),
            0x403b => Ok(5),
            _ => Err(MenuError::Item),
        },
        _ => Err(MenuError::Item),
    }
}

fn value(e: &[u8], curve: &[u8], roll: u8, secondary: bool) -> Result<i32, MenuError> {
    let scale = |off| {
        let k = word(e, off) as usize;
        if k >= 5 {
            Err(MenuError::Curve)
        } else {
            Ok(word(curve, 2 * k) as f32 * 0.001)
        }
    };
    let signed = |off| word(e, off) as i16 as f32;
    let t = roll as f32 * 0.01;
    let pct = if dword(e, 32) & 16 != 0 {
        ((roll as f32 - 80.) / 20.).max(0.)
    } else {
        t
    };
    let mut v = (signed(8) + scale(6)? * (signed(10) + (signed(12) - signed(10)) * pct)) as i32;
    if secondary {
        let extra = (scale(20)? * (signed(24) + (signed(26) - signed(24)) * t) + signed(22)) as i32;
        v = v.checked_add(extra).ok_or(MenuError::Curve)?;
    }
    Ok(v)
}

/// Resolve ordinary identities without requiring curves, capacity or fixed-group data.
struct Outgoing {
    groups: HashMap<u16, u16>,
    fixed: HashSet<u16>,
}
impl Outgoing {
    fn resolve(t: &Tables<'_>, item: &[u8; ITEM_ROW_BYTES]) -> Self {
        let mut fixed: HashSet<_> = t.items.iter().map(|row| word(row, 340)).collect();
        fixed.extend([word(item, 344), word(item, 346)]);
        fixed.extend(CATALOG.iter().map(|g| g.effect));
        let mut groups = HashMap::new();
        for row in t.effects.iter().skip(1) {
            let id = word(row, 0);
            if dword(row, 28) & 2 != 0 {
                fixed.insert(id);
            }
            groups.entry(id).or_insert(word(row, 2));
        }
        Self { groups, fixed }
    }
    fn selectable(&self, r: &Record, slot: usize) -> Result<bool, MenuError> {
        if slot >= EFFECT_ENTRY_COUNT {
            return Ok(false);
        }
        let at = entry(slot);
        let group = word(r, at);
        let raw = dword(r, at + 4);
        if group == 0 && matches!(raw, 0 | u32::MAX) {
            return Ok(false);
        }
        let id = u16::try_from(raw).map_err(|_| MenuError::MissingEffect)?;
        if group == 0 || self.groups.get(&id) != Some(&group) {
            return Err(MenuError::MissingEffect);
        }
        Ok(editable(r, slot) && !self.fixed.contains(&id))
    }
}

impl Tables<'_> {
    pub fn editable_mask(&self, r: &Record, grace: usize) -> Result<u8, MenuError> {
        let Some(item) = self.items.iter().find(|row| word(*row, 338) == word(r, 0)) else {
            // A Grace-only record has no outgoing ordinary identity to resolve.
            return if (0..EFFECT_ENTRY_COUNT).any(|i| i != grace && editable(r, i)) {
                Err(MenuError::Item)
            } else {
                Ok(0)
            };
        };
        if !super::supported_family(item[386], dword(item, 96)) {
            return Err(MenuError::Item);
        }
        let outgoing = Outgoing::resolve(self, item);
        let mut mask = 0;
        for i in 0..EFFECT_ENTRY_COUNT {
            if i != grace && outgoing.selectable(r, i)? {
                mask |= 1 << i;
            }
        }
        Ok(mask)
    }
}

/// Precomputed for one item, level and rarity. Reuse across branches.
pub struct Menu {
    item: u16,
    level: u16,
    rarity: u8,
    kind: u8,
    fixed_mask: u64,
    caps: [u16; CATEGORY_CAPACITY_SLOTS],
    groups: HashMap<u16, Group>,
    outgoing: Outgoing,
    choices: Vec<OptionRow>,
}

impl Menu {
    pub fn prepare(t: &Tables<'_>, r: &Record, ctx: Context) -> Result<Self, MenuError> {
        if !matches!(ctx.version, (3, 0, 2) | (3, 1, 1))
            || ctx.difficulty != 4
            || !matches!(r[48], 4 | 5)
            || word(r, 12) != 0
        {
            return Err(MenuError::Context);
        }
        let roll = 99u8;
        let item = word(r, 0);
        let it = t
            .items
            .iter()
            .find(|x| word(*x, 338) == item)
            .ok_or(MenuError::Item)?;
        let kind = it[386];
        let col = word(it, 348) as usize;
        let flags = dword(it, 176);
        if !super::supported_family(kind, dword(it, 96)) || kind != ctx.item_type || col >= 64 {
            return Err(MenuError::Item);
        }
        let family = dword(it, 96);
        let cap_col = cap_column(kind, family)?;
        let rarity = r[48];
        let level = word(r, 6);
        let roll_table = t.rarity.get(rarity as usize).ok_or(MenuError::Layout)?;
        if dword(roll_table, 32) != u32::from(roll) + 1 {
            return Err(MenuError::Roll);
        }
        let curve = t
            .levels
            .get(
                (level as usize + if rarity == 5 { 10 } else { 0 })
                    .min(usize::from(MAX_CURVE_LEVEL)),
            )
            .ok_or(MenuError::Curve)?;
        let mut caps = [0; CATEGORY_CAPACITY_SLOTS];
        if t.categories.is_empty() {
            return Err(MenuError::Layout);
        }
        for row in t.categories {
            let key = word(row, 8) as usize;
            if key < CATEGORY_CAPACITY_SLOTS {
                let max = word(row, 24 + 2 * rarity as usize);
                caps[key] =
                    effective_category_capacity(key as u16, max, word(row, 38 + 6 * cap_col));
            }
        }
        let mut groups = HashMap::new();
        for row in t.groups {
            groups.entry(word(row, 12)).or_insert(Group {
                cat: word(row, 36),
                mask: u64::from_le_bytes(row[84..92].try_into().unwrap()),
                disabled: row[109] == 1,
                manual: dword(row, 104) != 0,
            });
        }
        let outgoing = Outgoing::resolve(t, it);
        let effect_groups = &outgoing.groups;
        for g in &CATALOG {
            if effect_groups.get(&g.effect) != Some(&g.group) {
                return Err(MenuError::Layout);
            }
        }
        let fixed_effect = word(it, 340);
        let fixed_mask = if fixed_effect == 0 {
            0
        } else {
            let group_key = effect_groups
                .get(&fixed_effect)
                .ok_or(MenuError::MissingEffect)?;
            groups.get(group_key).ok_or(MenuError::MissingGroup)?.mask
        };
        // Score once per item. Other slots only affect group admission, never group ranking.
        // Model assumption: keep one highest unsigned-cast value per group.
        let mut best = HashMap::<u16, usize>::new();
        let mut choices = Vec::<OptionRow>::new();
        for e in t.effects.iter().skip(1) {
            let id = word(e, 0);
            let key = word(e, 2);
            let f = dword(e, 28);
            if key == 0
                || id == 0
                || f & 0x40 == 0
                || f & 0x12 != 0
                || dword(e, 32) & 8 != 0
                || word(e, 88 + col * 2) == 0
                || (f & 4 != 0 && flags & 0x800 == 0)
                || (f & 8 != 0 && flags & 0x1000 == 0)
            {
                continue;
            }
            let group = groups.get(&key).ok_or(MenuError::MissingGroup)?;
            if group.disabled || group.mask & fixed_mask != 0 {
                continue;
            }
            let v = value(e, curve, roll, kind == 3 && family == 0x2d32)?;
            let row = OptionRow {
                effect: id,
                group: key,
                value: v,
                roll,
                category: (group.cat & 63) as u8,
                manual: group.manual,
            };
            if let Some(&i) = best.get(&key) {
                if (v as u32) > (choices[i].value as u32) {
                    choices[i] = row;
                }
            } else {
                best.insert(key, choices.len());
                choices.push(row);
            }
        }
        Ok(Self {
            item,
            level,
            rarity,
            kind,
            fixed_mask,
            caps,
            groups,
            outgoing,
            choices,
        })
    }
    /// All possible rows, including manual-gated rows. Search skips those
    /// because these input tables do not prove the player has unlocked them.
    pub fn options(
        &self,
        r: &Record,
        slot: usize,
        ctx: Context,
    ) -> Result<Vec<OptionRow>, MenuError> {
        if self.item != word(r, 0)
            || self.level != word(r, 6)
            || self.rarity != r[48]
            || self.kind != ctx.item_type
            || !matches!(ctx.version, (3, 0, 2) | (3, 1, 1))
            || ctx.difficulty != 4
            || word(r, 12) != 0
        {
            return Err(MenuError::Context);
        }
        if !self.outgoing.selectable(r, slot)? {
            return Ok(vec![]);
        }
        let mut masks = self.fixed_mask;
        let mut taken = HashSet::new();
        let mut remaining = self.caps;
        for i in 0..EFFECT_ENTRY_COUNT {
            let a = entry(i);
            let group = word(r, a);
            if group == 0 {
                continue;
            }
            let effect = u16::try_from(dword(r, a + 4)).map_err(|_| MenuError::MissingEffect)?;
            if self.outgoing.groups.get(&effect) != Some(&group) {
                return Err(MenuError::MissingEffect);
            }
            taken.insert(group);
            if i == slot {
                continue;
            }
            let g = self.groups.get(&group).ok_or(MenuError::MissingGroup)?;
            masks |= g.mask;
            if let Some(cap) = remaining.get_mut(g.cat as usize) {
                *cap = cap.saturating_sub(1);
            }
        }
        Ok(self
            .choices
            .iter()
            .copied()
            .filter(|c| {
                let g = self.groups[&c.group];
                !taken.contains(&c.group)
                    && masks & g.mask == 0
                    && remaining.get(g.cat as usize) != Some(&0)
            })
            .collect())
    }
}

/// Native marker eligibility alone never authorizes replacement.
pub(super) fn editable(r: &Record, slot: usize) -> bool {
    if slot >= EFFECT_ENTRY_COUNT {
        return false;
    }
    let a = entry(slot);
    word(r, a) != 0 && dword(r, a + 4) != u32::MAX && r[a + 13] & 64 == 0 && r[a + 14] & 7 == 0
}

pub(super) fn apply(r: &mut Record, slot: usize, x: OptionRow) {
    let a = entry(slot);
    r[a..a + 2].copy_from_slice(&x.group.to_le_bytes());
    r[a + 4..a + 8].copy_from_slice(&u32::from(x.effect).to_le_bytes());
    r[a + 8..a + 12].copy_from_slice(&x.value.to_le_bytes());
    r[a + 12] = x.roll;
    r[a + 13] = (r[a + 13] & 192) | (x.category & 63);
}
