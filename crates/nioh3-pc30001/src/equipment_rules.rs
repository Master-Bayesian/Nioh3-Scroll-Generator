//! B2 bounded equipment kernels. Callers provide player state and resolved gates.
//! No entitlement, payment, unlock or natural-drop inference is made here.
use crate::{
    catalog::{long, word},
    check,
    resources::{Resources, Table},
    Result,
};
use std::collections::{BTreeMap, BTreeSet};

pub const STORED_LEVEL_CAP: u16 = 200;
pub const RARITY5_VALUE_LEVEL_BONUS: u16 = 10;
pub const PLUS_CAPS: [u16; 5] = [5, 15, 30, 100, 120];
pub const SHRINE_INCREASE_CAPS: [u16; 5] = [0, 5, 15, 100, 100];
pub const DIRECT_BASE: [u16; 6] = [160, 150, 160, 170, 190, 200];
pub const PENANCE_FLOORS: [u16; 6] = [0, 0, 160, 170, 190, 200];
pub const FAMILIARITY_CAPS: [u32; 6] = [30000, 55000, 75000, 90000, 99900, 99900];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grade(u8);
impl Grade {
    pub fn new(n: u8) -> Result<Self> {
        check(n <= 5, "unsupported grade")?;
        Ok(Self(n))
    }
    pub fn get(self) -> u8 {
        self.0
    }
    pub fn value_level(self, stored: u16) -> u16 {
        stored.min(STORED_LEVEL_CAP)
            + if self.0 == 5 {
                RARITY5_VALUE_LEVEL_BONUS
            } else {
                0
            }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct BuilderHeader {
    pub item: u16,
    pub raw_level: u16,
    pub stored_level: u16,
    pub grade: Grade,
    pub plus: u16,
}
impl BuilderHeader {
    /// Builder sanitization is separate from accepting a grade in an edit.
    pub fn new(item: u16, raw_level: u16, grade: u8, plus: u16) -> Self {
        let grade = Grade(if grade <= 5 { grade } else { 0 });
        Self {
            item,
            raw_level,
            grade,
            stored_level: raw_level.min(STORED_LEVEL_CAP),
            plus: if grade.0 >= 3 { plus } else { 0 },
        }
    }
}
pub fn write_level(old: u16, requested: u16, flags: u32) -> u16 {
    if flags & 0x200000 != 0 {
        old
    } else {
        requested.min(STORED_LEVEL_CAP)
    }
}
pub fn active_caps(journey: u8) -> Result<(u16, u16)> {
    check((1..=5).contains(&journey), "journey outside 1..5")?;
    let i = usize::from(journey - 1);
    Ok((PLUS_CAPS[i], SHRINE_INCREASE_CAPS[i]))
}
pub fn shrine_plus(journey: u8, proposed: u16) -> Result<u16> {
    Ok(proposed.min(active_caps(journey)?.0))
}
pub fn direct_level(journey: u8, increment: bool) -> Result<u16> {
    Ok(*DIRECT_BASE.get(journey as usize).ok_or("unknown journey")? + 10 * u16::from(increment))
}
pub fn penance_level(journey: u8, existing: u16, increment: bool) -> Result<u16> {
    Ok(existing.max(
        *PENANCE_FLOORS
            .get(journey as usize)
            .ok_or("unknown journey")?
            + 10 * u16::from(increment),
    ))
}
pub fn promotion_target(journey: u8) -> Result<u8> {
    match journey {
        2 | 3 => Ok(4),
        1 | 4 | 5 => Ok(5),
        _ => Err("no promotion".into()),
    }
}
pub fn stage_mask(flags: u32, depth: u8) -> u8 {
    if flags & 0x0400_0000 == 0 {
        1
    } else if depth > 20 {
        4
    } else {
        2
    }
}
pub fn context_bytes(mask: u8) -> [u8; 3] {
    [mask & 1, (mask >> 2) & 1, (mask >> 1) & 1]
}
// PC 3.00.01 0x2027AD..0x2027E2. Shared and unclassified items admit both schools.
pub fn item_grace_kind(school: u32) -> u32 {
    match school & 0x1800 {
        0x800 => 0,
        0x1000 => 1,
        _ => u32::MAX,
    }
}
#[test]
fn grace_kind_uses_only_school_bits() {
    for (bits, kind) in [(0, u32::MAX), (0x800, 0), (0x1000, 1), (0x1800, u32::MAX)] {
        assert_eq!(item_grace_kind(bits | 0x4001), kind);
    }
}
pub fn mode_gate(flags: u32, mode_word: u16, kind: u32, hell: bool, mask: u8) -> bool {
    !(flags & 4 != 0 && kind == 1 || flags & 8 != 0 && kind == 0 || flags & 0x800 != 0 && hell)
        && mode_word & u16::from(mask) & 7 != 0
}
pub fn progress_bin(n: i32) -> usize {
    [7000, 8000, 9000].partition_point(|&v| v <= n)
}
pub fn forge_rank(a: u16, b: u16) -> u16 {
    a.max(b)
}
pub fn temper_arguments(actual: u16, required: u16, secondary: bool, level: u16) -> (u8, u8, u16) {
    (u8::from(actual < required), u8::from(secondary), level)
}
pub fn secondary(item: &[u8; 416]) -> bool {
    item[386] == 3 && long(item, 96) == 0x2d32
}
pub fn innate(item: &[u8; 416]) -> [u16; 2] {
    [word(item, 344), word(item, 346)]
}
pub fn item_range(item: &[u8; 416], grade: Grade) -> [u16; 2] {
    let i = 356 + 4 * usize::from(grade.0.min(4));
    [word(item, i), word(item, i + 2)]
}
pub fn familiarity_cap(item: &[u8; 416], grade: u8) -> u32 {
    if matches!(item[386], 1 | 2) || item[386] == 3 && grade >= 4 && !secondary(item) {
        FAMILIARITY_CAPS[if grade > 5 { 0 } else { grade as usize }]
    } else {
        0
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NormalizedSlot {
    pub group: u16,
    pub category: u8,
    pub roll: u8,
    pub value: i32,
    pub familiarity: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct HellSkill {
    pub skill: u16,
    pub kind: u16,
    pub minimum: u16,
}
pub fn hell_eligible(item: &[u8; 416], flags: u32, passed_probability: bool) -> bool {
    passed_probability && matches!(item[386], 1 | 2) && flags & 0x400000 == 0 && item[176] & 2 != 0
}
pub fn hell_context(old: u32, byte23: u8, byte25: u8) -> (u32, u32) {
    (
        3,
        (old & !3) | u32::from(((byte23 & 1) << 1) | (byte25 & 1)),
    )
}
pub fn hell_route(state: u32) -> bool {
    state == 3
}
pub fn converted_flags(flags: u32) -> u32 {
    flags | 1 << 20
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    Open,
    Eight,
    Nine,
    Both,
}
impl Grant {
    pub fn from_flags(flags: u32) -> Self {
        match (flags & 1 != 0, flags & 2 != 0) {
            (false, false) => Self::Open,
            (true, false) => Self::Eight,
            (false, true) => Self::Nine,
            (true, true) => Self::Both,
        }
    }
    pub fn permits(self, eight: bool, nine: bool) -> bool {
        match self {
            Self::Open => true,
            Self::Eight => eight,
            Self::Nine => nine,
            Self::Both => eight && nine,
        }
    }
}
pub fn restricted_kind(kind: u8) -> bool {
    kind == 2
}
#[derive(Debug)]
pub struct RestrictedSkill {
    pub key: u16,
    pub route: u32,
    pub journal: u32,
    pub rank: u16,
    pub grant_flags: u32,
    /// Keep both trees distinct even when they contain the same skill.
    pub parents: BTreeMap<u16, Vec<u16>>,
}
impl RestrictedSkill {
    /// The caller resolves candidate membership with the player's current tree,
    /// journal and rank. The grant check here only applies to that candidate path.
    pub fn eligible(&self, learned: bool, candidate: bool, grant8: bool, grant9: bool) -> bool {
        learned || (candidate && Grant::from_flags(self.grant_flags).permits(grant8, grant9))
    }
}
pub type SkillTree = BTreeMap<u16, Vec<u16>>;
fn decode_tree(tree: &Table<24>) -> Result<SkillTree> {
    let mut ids = BTreeMap::new();
    for r in tree.rows() {
        check(
            ids.insert(long(r, 12), word(r, 4)).is_none(),
            "duplicate node",
        )?;
    }
    let mut out = BTreeMap::new();
    for r in tree.rows() {
        let tail = tree
            .suffix()
            .get(long(r, 0) as usize..)
            .ok_or("parent offset")?;
        let s = &tail[..tail
            .iter()
            .position(|&c| c == 0)
            .ok_or("parent terminator")?];
        let mut parents = vec![];
        if s != [27, 90] {
            for id in std::str::from_utf8(s)
                .map_err(|_| "parent string")?
                .split(':')
            {
                let id = id.parse::<u32>().map_err(|_| "parent number")?;
                parents.push(*ids.get(&id).ok_or("parent reference")?);
            }
        }
        check(
            out.insert(word(r, 4), parents).is_none(),
            "duplicate tree skill",
        )?;
    }
    Ok(out)
}
#[derive(Debug, Clone, Copy)]
pub struct SoulPrice {
    pub base: u32,
    pub level: u32,
    pub plus: u32,
}
impl SoulPrice {
    pub fn total(self) -> u32 {
        self.base + self.level + self.plus
    }
}
#[derive(Debug, Clone, Copy)]
pub struct ForgeRecipe {
    pub key: u32,
    pub item: u16,
    pub level_override: u32,
    pub materials: [(u32, u32); 4],
}
impl Resources {
    pub fn skill_trees(&self) -> Result<[(u16, SkillTree); 2]> {
        for (id, key) in [(0x8aee, 0x113), (0xb9d0, 0x23a1)] {
            check(
                self.tree_directory
                    .rows()
                    .iter()
                    .any(|r| word(r, 8) == id && word(r, 12) == key),
                "primary skill tree",
            )?;
        }
        Ok([
            (0x113, decode_tree(&self.tree_0113)?),
            (0x23a1, decode_tree(&self.tree_23a1)?),
        ])
    }
    pub fn restricted_skills(&self) -> Result<BTreeMap<u16, RestrictedSkill>> {
        let trees = self.skill_trees()?;
        let keys: BTreeSet<_> = self
            .effect_group
            .rows()
            .iter()
            .map(|r| word(r, 20))
            .collect();
        let mut out = BTreeMap::new();
        for r in self.stone_table_130.rows() {
            let key = word(r, 24);
            if !keys.contains(&key) || !restricted_kind(r[185]) {
                continue;
            }
            let parents = trees
                .iter()
                .filter_map(|(id, tree)| tree.get(&key).map(|p| (*id, p.clone())))
                .collect();
            let skill = RestrictedSkill {
                key,
                route: long(r, 64),
                journal: long(r, 84),
                rank: word(r, 162),
                grant_flags: long(r, 124),
                parents,
            };
            check(
                out.insert(key, skill).is_none(),
                "duplicate restricted skill",
            )?;
        }
        Ok(out)
    }
    pub fn recipes(&self) -> impl Iterator<Item = ForgeRecipe> + '_ {
        self.forge_recipes.rows().iter().map(|r| ForgeRecipe {
            key: long(r, 8),
            item: word(r, 12),
            level_override: long(r, 16),
            materials: std::array::from_fn(|i| (long(r, 24 + i * 8), long(r, 28 + i * 8))),
        })
    }
    pub fn hell_martial_skills(&self) -> impl Iterator<Item = HellSkill> + '_ {
        self.hell_skills.rows().iter().map(|r| HellSkill {
            skill: word(r, 24),
            kind: word(r, 26),
            minimum: word(r, 28),
        })
    }
    pub fn hell_grade(
        &self,
        grade: Grade,
        progress: [i32; 4],
        grant_count: u8,
        flag_7f: bool,
    ) -> Result<Grade> {
        let mut g = grade.0;
        while g > 0 {
            let need = long(self.rarity(g)?, 16) as i32;
            if progress[progress_bin(need)] >= need {
                break;
            }
            g -= 1;
        }
        if g == 5 && grant_count < 2 {
            g = 4
        }
        if g >= 4 && !flag_7f {
            g = 3
        }
        Grade::new(g)
    }
    pub fn soul_price(
        &self,
        grade: Grade,
        effective: u16,
        plus: u16,
        journey: u8,
    ) -> Result<SoulPrice> {
        let base = long(self.rarity(grade.0)?, 200);
        let plus = shrine_plus(journey, plus)?;
        if grade.0 < 3 {
            return Ok(SoulPrice {
                base,
                level: 0,
                plus: 0,
            });
        }
        Ok(SoulPrice {
            base,
            level: long(self.prices.row(usize::from(effective.min(200)))?, 20),
            plus: long(self.prices.row(plus.into())?, 24),
        })
    }
    pub fn penance_rarity(&self, g: Grade, ng: u8, n: u16) -> Result<Option<u32>> {
        check(ng <= 5, "unknown journey")?;
        if ng == 0 || g.0 == 5 || g.0 == 4 && matches!(ng, 2 | 3) {
            return Ok(None);
        }
        let x = self.param(0x69b9)? as i32 * (3 - i32::from(g.0));
        let y = self.param(0x77cd)? as i32 * i32::from(n);
        let chance = match ng {
            2 if n > 2 => 100 - x,
            2 | 4 => 80 + y - x,
            3 => 100 + y - x,
            _ => 100,
        };
        Ok(Some((chance as u32).min(100)))
    }
    pub fn penance_upgrade(&self, ng: u8, n: u16, plus: u16) -> Result<Option<u32>> {
        check(ng <= 5, "unknown journey")?;
        let (limit, base) = match ng {
            3 => (30, 200),
            4 => (100, 300),
            _ => (15, 100),
        };
        if ng == 0 || plus >= limit {
            return Ok(None);
        }
        let v = base + self.param(0xb6d0)? as i32 * i32::from(n)
            - self.param(0x6495)? as i32 * i32::from(plus);
        Ok(Some(v.max((i32::from(n) + 1) * 10).min(200) as u32))
    }
    pub fn scale(&self, col: u16, level: u16) -> u16 {
        if col >= 5 || level > 500 {
            return 0;
        }
        word(
            &self.level_curve.rows()[level as usize],
            2 * usize::from(col),
        )
    }
    /// Direct normalizer. The seven-slot writer passes Grade::value_level,
    /// while tempering passes effective level without the grade increment.
    pub fn normalize_slot(
        &self,
        id: u16,
        roll: u8,
        level: u16,
        familiar: bool,
        accessory: bool,
    ) -> Result<NormalizedSlot> {
        let x = self.effect(id)?;
        let roll = roll.min(100);
        let signed = |i| i32::from(word(x, i) as i16);
        let scale = |i| i32::from(self.scale(word(x, i), level));
        let interp = |i, t: f32| {
            let v = signed(i + 2);
            let lo = signed(i + 4);
            let hi = signed(i + 6);
            (v as f32 + (scale(i) as f32 * 0.001) * (lo as f32 + (hi - lo) as f32 * t)) as i32
        };
        let t = f32::from(roll) * 0.01;
        let upper = x[32] & 16 != 0;
        let base = if upper && roll < 80 {
            signed(8)
        } else {
            interp(
                6,
                if upper {
                    f32::from(roll - 80) / 20.0
                } else {
                    t
                },
            )
        };
        let bonus = if familiar && !accessory {
            signed(16) + scale(14) * signed(18) / 1000
        } else {
            0
        };
        let value = base + bonus + if accessory { interp(20, t) } else { 0 };
        let group = word(x, 2);
        Ok(NormalizedSlot {
            group,
            category: word(self.group(group)?, 36) as u8,
            roll,
            value,
            familiarity: bonus != 0,
        })
    }
    pub fn exchange(&self, item: u16, slots: &mut [[u8; 24]; 7]) -> Result<()> {
        let [a, b] = innate(self.item(item)?);
        let mut priorities = [0; 7];
        for (i, s) in slots.iter().enumerate() {
            let k = long(s, 4);
            priorities[i] = if k == u32::MAX {
                5
            } else if k == u32::from(a) {
                1
            } else if k == u32::from(b) {
                2
            } else if k == 1
                || long(
                    self.group(word(
                        self.effect(u16::try_from(k).map_err(|_| "effect width")?)?,
                        2,
                    ))?,
                    8,
                ) != 0
            {
                4
            } else {
                3
            };
        }
        for i in 0..7 {
            for j in i + 1..7 {
                if priorities[j] < priorities[i] {
                    slots.swap(i, j);
                    priorities.swap(i, j)
                }
            }
        }
        Ok(())
    }
}

impl NormalizedSlot {
    /// Preserve the destination's category flags and all unrelated slot bytes.
    pub fn apply(self, slot: &mut [u8; 24]) {
        slot[..2].copy_from_slice(&self.group.to_le_bytes());
        slot[8..12].copy_from_slice(&self.value.to_le_bytes());
        slot[12] = self.roll;
        slot[13] = (slot[13] & 0xc0) | (self.category & 63);
        slot[14] = (slot[14] & !16) | (u8::from(self.familiarity) << 4);
    }
}

impl HellSkill {
    /// The two deterministic gates before the +630 context-dependent draw.
    pub fn matches(self, item: &[u8; 416], effective: u16) -> bool {
        long(item, 0x58) == u32::from(self.kind) && effective >= self.minimum
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SoulLevel {
    pub level: u16,
    pub value: u32,
    pub level_cost: u32,
    pub plus_cost: u32,
}
#[derive(Clone, Copy, Debug)]
pub struct SoulCore {
    pub item: u16,
    pub yokai: u16,
    pub price_parameter: u32,
}
#[derive(Clone, Copy, Debug)]
pub struct CampaignBonus {
    pub key: u16,
    pub threshold: u16,
}
impl Resources {
    pub fn soul_levels(&self) -> impl Iterator<Item = SoulLevel> + '_ {
        self.prices.rows()[..=200]
            .iter()
            .enumerate()
            .map(|(i, r)| SoulLevel {
                level: i as u16,
                value: long(r, 8),
                level_cost: long(r, 20),
                plus_cost: long(r, 24),
            })
    }
    pub fn soul_rarity_prices(&self) -> impl Iterator<Item = [u32; 3]> + '_ {
        self.rarity_roll
            .rows()
            .iter()
            .map(|r| [long(r, 196), long(r, 200), long(r, 204)])
    }
    pub fn soul_cores(&self) -> Result<Vec<SoulCore>> {
        let mut items: BTreeMap<_, _> = self
            .core_items()
            .map(|r| (word(r, 384), word(r, 338)))
            .collect();
        self.subtype
            .rows()
            .iter()
            .map(|r| {
                let yokai = word(r, 12);
                Ok(SoulCore {
                    yokai,
                    item: items.remove(&yokai).ok_or("invalid core join")?,
                    price_parameter: long(r, 40),
                })
            })
            .collect()
    }
    pub fn campaign_thresholds(&self) -> impl Iterator<Item = CampaignBonus> + '_ {
        self.campaign_bonuses.rows().iter().map(|r| CampaignBonus {
            key: word(r, 136),
            threshold: word(r, 140),
        })
    }
    /// A missing stage selects the normal mask. An invalid row index is an error.
    pub fn equipment_mask(&self, mission_index: Option<usize>, depth: u8) -> Result<u8> {
        let flags = match mission_index {
            Some(i) => long(self.mission.row(i)?, 64),
            None => 0,
        };
        Ok(stage_mask(flags, depth))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn level_and_grade_boundaries() -> Result<()> {
        assert_eq!(Grade::new(5)?.value_level(u16::MAX), 210);
        assert_eq!(Grade::new(4)?.value_level(201), 200);
        assert!(Grade::new(6).is_err());
        assert_eq!(BuilderHeader::new(1, 210, 6, 8).plus, 0);
        assert_eq!(write_level(180, 200, 0x200000), 180);
        assert!(active_caps(0).is_err());
        assert_eq!(active_caps(5)?, (120, 100));
        assert_eq!(penance_level(4, 201, true)?, 201);
        Ok(())
    }
    #[test]
    fn grant_dispatch_and_hell_flags() {
        for flags in 0..4 {
            for held in 0..4 {
                assert_eq!(
                    Grant::from_flags(flags).permits(held & 1 != 0, held & 2 != 0),
                    flags & held == flags
                );
            }
        }
        let mut item = [0; 416];
        item[386] = 2;
        item[176] = 2;
        assert!(hell_eligible(&item, 0, true));
        assert!(!hell_eligible(&item, 0x400000, true));
        assert!(!hell_eligible(&item, 0, false));
        assert_eq!(hell_context(0xf1, 1, 0), (3, 0xf2));
    }
    #[test]
    fn normalized_slot_preserves_unrelated_bits() {
        let mut slot = [255; 24];
        let value = NormalizedSlot {
            group: 123,
            category: 5,
            roll: 100,
            value: -18,
            familiarity: false,
        };
        value.apply(&mut slot);
        assert_eq!(&slot[12..16], &[100, 197, 239, 255]);
        assert_eq!(long(&slot, 8) as i32, -18);
        assert_eq!(long(&slot, 4), u32::MAX);
        assert_eq!(word(&slot, 0), 123);
    }
}
