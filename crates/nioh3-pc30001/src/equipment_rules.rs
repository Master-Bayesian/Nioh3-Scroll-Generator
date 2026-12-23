//! B2 bounded equipment kernels. Callers provide player state and resolved gates.
//! No entitlement, payment, unlock or natural-drop inference is made here.
use crate::{
    catalog::{long, word},
    check,
    resources::{Resources, Table},
    Result,
};
use serde::{Deserialize, Serialize};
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthoredEffect {
    pub id: u32,
    pub roll: u8,
}

/// Explicit inputs to the archive 03 ordinal 483 registry dispatcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthoredRewardDescriptor {
    pub level: u32,
    pub seed: u32,
    pub grade: u32,
    pub entries: [AuthoredEffect; 7],
    pub reinforcement: i16,
    pub key: u16,
    pub item: u16,
    pub hell_choice: u8,
    pub branch: u8,
}

impl AuthoredRewardDescriptor {
    pub(crate) fn parse(row: &[u8; 92]) -> Self {
        Self {
            level: long(row, 4),
            seed: long(row, 8),
            grade: long(row, 12),
            entries: std::array::from_fn(|i| AuthoredEffect {
                id: long(row, 0x18 + 8 * i),
                roll: row[0x1C + 8 * i],
            }),
            reinforcement: word(row, 0x50) as i16,
            key: word(row, 0x52),
            item: word(row, 0x54),
            hell_choice: row[0x5A],
            branch: row[0x5B],
        }
    }

    pub fn declared(&self) -> impl Iterator<Item = AuthoredEffect> + '_ {
        self.entries
            .iter()
            .copied()
            .filter(|entry| entry.id != 0 && entry.id != u32::MAX)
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
pub fn effective_level(item: &[u8; 416], stored: u16, flags: u32) -> u16 {
    if flags & 0x20_0000 != 0 && item[386] != 9 {
        0
    } else {
        stored.min(STORED_LEVEL_CAP)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetBonusPlusCheck {
    Valid,
    Invalid,
    Missing,
}

pub fn set_bonus_plus_eligible(item: &[u8; 416], rarity: u8) -> bool {
    rarity == 5 && word(item, 0x154) != 0
}

pub fn set_bonus_plus_check(item: &[u8; 416], rarity: u8, flags: u32) -> SetBonusPlusCheck {
    use nioh3_save::character::SET_BONUS_PLUS_FLAG;
    match (
        set_bonus_plus_eligible(item, rarity),
        flags & SET_BONUS_PLUS_FLAG != 0,
    ) {
        (false, true) => SetBonusPlusCheck::Invalid,
        (true, false) => SetBonusPlusCheck::Missing,
        _ => SetBonusPlusCheck::Valid,
    }
}

/// Check whether a Grace effect ID/group pair passes the PC 3.0.2.0 table-level
/// gates (Grace flag, non-star, unlocked group, reachable tier weight, school,
/// Hell, and mode word) for Blacksmith tempering on `item`.
///
/// This deliberately does NOT require positive natural drop weight at `+0x28 + 4*rarity`.
pub fn blacksmith_grace_table_eligible(
    resources: &Resources,
    item: &[u8; 416],
    effect_id: u16,
    group_id: u16,
    hell: bool,
    mask: u8,
) -> bool {
    let (Ok(effect), Ok(group)) = (resources.effect(effect_id), resources.group(group_id)) else {
        return false;
    };
    if word(effect, 2) != group_id || group[0x6D] == 1 {
        return false;
    }
    let effect_flags = long(effect, 0x1C);
    let star = effect[0x20] & 8 != 0;
    let reachable_tier = [0x44, 0x48, 0x4C]
        .into_iter()
        .any(|offset| f32::from_bits(long(effect, offset)) > 0.0);
    effect_flags & 2 != 0
        && !star
        && reachable_tier
        && mode_gate(
            effect_flags,
            word(effect, 0x50),
            item_grace_kind(long(item, 0xB0)),
            hell,
            mask,
        )
}

/// Check the saved destination and quote roll for ordinary or Grace tempering.
/// The owned writer renormalizes the record, so the quote value is irrelevant.
pub fn blacksmith_offer_shape(resources: &Resources, record: &[u8], slot: usize) -> bool {
    blacksmith_offer_shape_with_graces(resources, record, slot, &[])
}

/// Same as [`blacksmith_offer_shape`], additionally accepting Graces present in
/// `grace_catalog` (exact `(effect_id, group_id)` pairs from `grace_seeker`) on
/// non-set, non-accessory R4/R5 weapons and armor even when natural rarity drop
/// weight `+0x28 + 4*rarity` is zero.
pub fn blacksmith_offer_shape_with_graces(
    resources: &Resources,
    record: &[u8],
    slot: usize,
    grace_catalog: &[(u16, u16)],
) -> bool {
    let Some(entry) = record
        .get(0x34..0xDC)
        .and_then(|entries| entries.as_chunks::<24>().0.get(slot))
    else {
        return false;
    };
    let Ok(id) = u16::try_from(long(entry, 4)) else {
        return false;
    };
    let (Ok(item), Ok(effect), Ok(rarity)) = (
        resources.item(word(record, 0)),
        resources.effect(id),
        resources.rarity(record[0x30]),
    ) else {
        return false;
    };
    let Ok(group) = resources.group(word(effect, 2)) else {
        return false;
    };
    if !matches!(item[386], 1..=3)
        || entry[13] & 0x40 != 0
        || entry[14] & 1 != 0
        || long(rarity, 0x20).checked_sub(1) != Some(u32::from(entry[12]))
        || group[0x6D] == 1
    {
        return false;
    }
    let effect_flags = long(effect, 0x1C);
    let star = effect[0x20] & 8 != 0;
    if entry[14] & 2 != 0 {
        let hell = long(record, 0x18) & 0x10_0000 != 0;
        let group_id = word(entry, 0);
        let in_smith_catalog = matches!(record[0x30], 4 | 5)
            && !secondary(item)
            && word(item, 0x154) == 0
            && entry[14] & 4 == 0
            && grace_catalog.contains(&(id, group_id))
            && blacksmith_grace_table_eligible(resources, item, id, group_id, hell, 7);
        if in_smith_catalog {
            return true;
        }
        // Fixed transition chains 4FB9 -> 7056 -> E121 and 7444 -> 2A1E -> AE01.
        let fixed_variant = matches!(id, 0x7056 | 0xE121 | 0x2A1E | 0xAE01);
        // Journey 5 can temper Grace tiers through tier 4. The record does
        // not carry the journey at the time of tempering.
        let reachable_tier = [0x44, 0x48, 0x4C]
            .into_iter()
            .any(|offset| f32::from_bits(long(effect, offset)) > 0.0);
        let pool = reachable_tier
            && mode_gate(
                effect_flags,
                word(effect, 0x50),
                item_grace_kind(long(item, 0xB0)),
                hell,
                7,
            )
            && f32::from_bits(long(effect, 0x28 + 4 * usize::from(record[0x30]))) > 0.0;
        if effect_flags & 2 == 0 || star != (entry[14] & 4 != 0) || !(pool || fixed_variant) {
            return false;
        }
    } else {
        let col = usize::from(word(item, 0x15C));
        if col >= 64
            || word(effect, 0x58 + 2 * col) == 0
            || star
            || entry[14] & 4 != 0
            || effect_flags & 0x10 != 0
            || effect_flags & 0xC0 == 0
            || effect_flags & 4 != 0 && long(item, 0xB0) & 0x800 == 0
            || effect_flags & 8 != 0 && long(item, 0xB0) & 0x1000 == 0
        {
            return false;
        }
    }

    true
}

pub fn slot_matches(entry: &[u8; 24], value: NormalizedSlot) -> bool {
    value.value as u32 == long(entry, 8)
        && value.familiarity == (entry[14] & 16 != 0)
        && value.group == word(entry, 0)
        && value.category & 63 == entry[13] & 63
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnhancedSkillBonusKind {
    #[serde(rename = "damage_50")]
    Damage50,
    #[serde(rename = "secondary_20")]
    Secondary20,
    #[serde(rename = "hell_override_no_extra")]
    HellOverrideNoExtra,
}
impl EnhancedSkillBonusKind {
    /// Classify `ord 351 +0x1C` flags per R2 (`0x2504408`) and R4 (`0x068E059`/`0x068E099`).
    pub fn from_flags(flags: u32) -> Option<Self> {
        if flags & 0x30_0000 == 0 {
            None
        } else if flags & 0x8000 != 0 {
            Some(Self::HellOverrideNoExtra)
        } else if flags & 0x10_0000 != 0 {
            Some(Self::Damage50)
        } else {
            Some(Self::Secondary20)
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Damage50 => "damage_50",
            Self::Secondary20 => "secondary_20",
            Self::HellOverrideNoExtra => "hell_override_no_extra",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnhancedSkill {
    pub skill: u16,
    pub family: u8,
    pub flags: u32,
    pub bonus_kind: EnhancedSkillBonusKind,
}
/// Map a melee item row (`item +0x182 == 1`) to its `0..=15` weapon family index
/// matching PC 3.00.01 `0x2504408` (`0x31ACF8` + `0x1B57C10`).
pub fn melee_family_index(item: &[u8; 416]) -> Option<u8> {
    if item[386] != 1 {
        return None;
    }
    match long(item, 0x58) {
        0x1909 => Some(0),
        0x5FFF => Some(1),
        0x6E73 => Some(2),
        0x5455 => Some(3),
        0x5095 => Some(4),
        0x1C17 => Some(5),
        0x2D3F => Some(6),
        0x72B1 => Some(7),
        0x5E1B => Some(8),
        0x027C => Some(9),
        0x0D2F => Some(10),
        0x17D6 => Some(11),
        0x04E6 => Some(12),
        0x2552 => Some(13),
        0x1302 => Some(14),
        0x33C9 => Some(15),
        _ => None,
    }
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
    /// Static `map_0x38` derived/child-art exclusion keys built by `0x1D8017C`
    /// from `stone_table_130` (`ord 351`) columns `+0x70`, `+0x74`, `+0x78`.
    pub fn enhanced_martial_art_exclusions(&self) -> BTreeSet<u16> {
        let mut excluded = BTreeSet::new();
        for row in self.stone_table_130.rows() {
            for offset in [0x70, 0x74, 0x78] {
                let child = word(row, offset);
                if child != 0 {
                    excluded.insert(child);
                }
            }
        }
        excluded
    }
    /// Exact legal `record +0x12` Enhanced Martial Arts pool across melee families `0..=15`,
    /// mirroring PC 3.00.01 `0x2504408` (which does not filter out `ord 351 +0x1C` bit `0x8000`).
    pub fn enhanced_martial_skills(&self) -> Vec<EnhancedSkill> {
        let exclusions = self.enhanced_martial_art_exclusions();
        let mut out = Vec::new();
        for row in self.stone_table_130.rows() {
            let family = row[0xAC] as i8;
            if !(0..16).contains(&family) {
                continue;
            }
            let flags = long(row, 0x1C);
            let Some(bonus_kind) = EnhancedSkillBonusKind::from_flags(flags) else {
                continue;
            };
            let skill = word(row, 0x18);
            if exclusions.contains(&skill) {
                continue;
            }
            out.push(EnhancedSkill {
                skill,
                family: family as u8,
                flags,
                bonus_kind,
            });
        }
        out
    }
    /// Legal Enhanced Martial Arts for a single item row; empty for non-melee items.
    pub fn enhanced_skills_for_item(&self, item: &[u8; 416]) -> Vec<EnhancedSkill> {
        let Some(family) = melee_family_index(item) else {
            return Vec::new();
        };
        self.enhanced_martial_skills()
            .into_iter()
            .filter(|entry| entry.family == family)
            .collect()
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
        self.exchange_tracking(item, slots, 0).map(|_| ())
    }

    /// Return the destination of one physical slot, even when two records are identical.
    pub fn exchange_tracking(
        &self,
        item: u16,
        slots: &mut [[u8; 24]; 7],
        tracked: usize,
    ) -> Result<usize> {
        if tracked >= slots.len() {
            return Err("slot index".into());
        }
        let origins = self.exchange_tracking_all(item, slots)?;
        origins
            .iter()
            .position(|&origin| origin == tracked)
            .ok_or_else(|| "slot index".into())
    }

    /// Sort all seven slots by native priority and return `origins`, where
    /// `origins[new_index]` is the original physical slot index before sorting.
    pub fn exchange_tracking_all(
        &self,
        item: u16,
        slots: &mut [[u8; 24]; 7],
    ) -> Result<[usize; 7]> {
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
        let mut origins = [0, 1, 2, 3, 4, 5, 6];
        for i in 0..7 {
            for j in i + 1..7 {
                if priorities[j] < priorities[i] {
                    slots.swap(i, j);
                    origins.swap(i, j);
                    priorities.swap(i, j)
                }
            }
        }
        Ok(origins)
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
    #[test]
    fn authored_reward_descriptor_reads_all_explicit_fields() {
        let mut raw = [0; 92];
        raw[4..8].copy_from_slice(&190u32.to_le_bytes());
        raw[8..12].copy_from_slice(&0xBEEF1234u32.to_le_bytes());
        raw[12..16].copy_from_slice(&5u32.to_le_bytes());
        for index in 0..7 {
            let offset = 0x18 + 8 * index;
            raw[offset..offset + 4].copy_from_slice(&(0x1234u32 + index as u32).to_le_bytes());
            raw[offset + 4] = (index * 10) as u8;
        }
        raw[0x50..0x52].copy_from_slice(&(-5i16).to_le_bytes());
        raw[0x52..0x54].copy_from_slice(&0x123Au16.to_le_bytes());
        raw[0x54..0x56].copy_from_slice(&0x4F00u16.to_le_bytes());
        raw[0x5A] = 2;
        raw[0x5B] = 1;
        let row = AuthoredRewardDescriptor::parse(&raw);
        assert_eq!((row.level, row.seed, row.grade), (190, 0xBEEF1234, 5));
        assert_eq!((row.key, row.item, row.reinforcement), (0x123A, 0x4F00, -5));
        assert_eq!((row.hell_choice, row.branch), (2, 1));
        assert_eq!(
            row.declared().collect::<Vec<_>>(),
            std::array::from_fn::<_, 7, _>(|index| {
                AuthoredEffect {
                    id: 0x1234 + index as u32,
                    roll: (index * 10) as u8,
                }
            })
        );
    }

    #[test]
    fn installed_authored_table_and_lifecycle_inputs() -> Result<()> {
        let Some(exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let r = Resources::load(&exe)?;
        assert!(r.exact_tables_match);
        assert_eq!(r.authored_rewards.len(), 1107);
        assert_eq!(r.authored_rewards[143].key, 0xA192);
        assert_eq!(r.authored_rewards[1106].key, 0xF377);
        assert_eq!(r.param(0x98FE)?, f32::from(RARITY5_VALUE_LEVEL_BONUS));
        for (grade, count) in [1, 2, 2, 3, 4, 5].into_iter().enumerate() {
            assert_eq!(long(r.rarity(grade as u8)?, 0x34), count);
        }
        Ok(())
    }

    #[test]
    fn fixed_level_and_set_bonus_plus_rules() -> Result<()> {
        let mut item = [0; 416];
        item[386] = 1;
        assert_eq!(effective_level(&item, 200, 0x20_0000), 0);
        assert_eq!(
            Grade::new(5)?.value_level(effective_level(&item, 200, 0x20_0000)),
            10
        );
        assert_eq!(
            Grade::new(4)?.value_level(effective_level(&item, 200, 0x20_0000)),
            0
        );
        assert_eq!(
            set_bonus_plus_check(&item, 5, 0x8_0000),
            SetBonusPlusCheck::Invalid
        );
        item[0x154] = 1;
        assert_eq!(
            set_bonus_plus_check(&item, 4, 0x8_0000),
            SetBonusPlusCheck::Invalid
        );
        assert_eq!(
            set_bonus_plus_check(&item, 5, 0),
            SetBonusPlusCheck::Missing
        );
        assert_eq!(
            set_bonus_plus_check(&item, 5, 0x8_0000),
            SetBonusPlusCheck::Valid
        );
        item[386] = 9;
        assert_eq!(effective_level(&item, 201, 0x20_0000), 200);
        Ok(())
    }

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
    #[test]
    fn enhanced_bonus_classification() {
        assert_eq!(EnhancedSkillBonusKind::from_flags(0x0000_0404), None);
        assert_eq!(
            EnhancedSkillBonusKind::from_flags(0x0010_0404),
            Some(EnhancedSkillBonusKind::Damage50)
        );
        assert_eq!(
            EnhancedSkillBonusKind::from_flags(0x0020_0404),
            Some(EnhancedSkillBonusKind::Secondary20)
        );
        assert_eq!(
            EnhancedSkillBonusKind::from_flags(0x0010_8404),
            Some(EnhancedSkillBonusKind::HellOverrideNoExtra)
        );
        assert_eq!(
            EnhancedSkillBonusKind::from_flags(0x0020_8000),
            Some(EnhancedSkillBonusKind::HellOverrideNoExtra)
        );
    }
    #[test]
    fn installed_enhanced_martial_arts_match_r2_q1() -> Result<()> {
        let Some(ref exe) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let r = Resources::load(exe)?;
        let exclusions = r.enhanced_martial_art_exclusions();
        assert_eq!(exclusions.len(), 60);

        let mut pre_melee = 0usize;
        let mut excluded_melee = 0usize;
        for row in r.stone_table_130.rows() {
            let family = row[0xAC] as i8;
            if (0..16).contains(&family) && long(row, 0x1C) & 0x30_0000 != 0 {
                pre_melee += 1;
                if exclusions.contains(&word(row, 0x18)) {
                    excluded_melee += 1;
                }
            }
        }
        assert_eq!(pre_melee, 406);
        assert_eq!(excluded_melee, 53);

        let legal = r.enhanced_martial_skills();
        assert_eq!(legal.len(), 353);
        let mut damage_50 = 0usize;
        let mut secondary_20 = 0usize;
        let mut hell_override = Vec::new();
        let mut by_family = [0usize; 16];
        for entry in &legal {
            by_family[usize::from(entry.family)] += 1;
            match entry.bonus_kind {
                EnhancedSkillBonusKind::Damage50 => damage_50 += 1,
                EnhancedSkillBonusKind::Secondary20 => secondary_20 += 1,
                EnhancedSkillBonusKind::HellOverrideNoExtra => hell_override.push(entry.skill),
            }
        }
        assert_eq!(damage_50, 267);
        assert_eq!(secondary_20, 84);
        hell_override.sort_unstable();
        assert_eq!(hell_override, vec![0x0606, 0x6EB6]);
        assert_eq!(
            by_family,
            [26, 16, 22, 15, 25, 22, 23, 29, 21, 33, 31, 20, 20, 17, 19, 14]
        );

        let q1_path = std::path::Path::new(
            "D:/Nioh3_v080_deliverables/deliverables/pc3-bot-knowledge/r2-ethereal-weapons-gear/q1_enhanced_martial_arts_exact.json",
        );
        if q1_path.exists() {
            let text = std::fs::read_to_string(q1_path).map_err(|e| e.to_string())?;
            let q1: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let parse_hex = |s: &str| -> Result<u16> {
                u16::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| e.to_string())
            };
            let parse_hex32 = |s: &str| -> Result<u32> {
                u32::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| e.to_string())
            };
            for fam in q1["families"].as_array().ok_or("missing families")? {
                let idx = fam["idx"].as_u64().ok_or("missing idx")? as u8;
                let expected: Vec<(u16, u32)> = fam["legal_skills"]
                    .as_array()
                    .ok_or("missing legal_skills")?
                    .iter()
                    .map(|s| {
                        Ok((
                            parse_hex(s["skill_id"].as_str().ok_or("missing skill_id")?)?,
                            parse_hex32(s["flag_0x1C"].as_str().ok_or("missing flag_0x1C")?)?,
                        ))
                    })
                    .collect::<Result<_>>()?;
                let actual: Vec<(u16, u32)> = legal
                    .iter()
                    .filter(|s| s.family == idx)
                    .map(|s| (s.skill, s.flags))
                    .collect();
                assert_eq!(actual, expected, "family {idx} mismatch");
            }
        }

        // Verify item-level lookup for every family and empty result for non-melee items.
        for family in 0u8..16 {
            let item = r
                .item
                .rows()
                .iter()
                .find(|row| melee_family_index(row) == Some(family))
                .ok_or("missing melee item for family")?;
            assert_eq!(
                r.enhanced_skills_for_item(item).len(),
                by_family[usize::from(family)]
            );
        }
        let non_melee = r
            .item
            .rows()
            .iter()
            .find(|row| row[386] != 1)
            .ok_or("missing non-melee item")?;
        assert!(r.enhanced_skills_for_item(non_melee).is_empty());
        // Check armor, ranged, accessory, soul core explicitly.
        for mode in [2u8, 3, 9] {
            if let Some(item) = r.item.rows().iter().find(|row| row[386] == mode) {
                assert!(r.enhanced_skills_for_item(item).is_empty(), "mode {mode}");
            }
        }

        // Verify localized skill name coverage in all 3 locales.
        let excluded_child = 0xC95E;
        assert!(exclusions.contains(&excluded_child));
        assert!(!legal.iter().any(|s| s.skill == excluded_child));
        let variants = [
            (
                0xCCF6,
                ["斩钉截铁（重）", "Swift Step (Heavy)", "斬釘截鉄（重）"],
            ),
            (
                0x5E25,
                ["震霆（雷）", "Thunder Roar (Lightning)", "震霆（雷）"],
            ),
        ];
        for (language, locale) in [
            crate::Locale::Chinese,
            crate::Locale::English,
            crate::Locale::Japanese,
        ]
        .into_iter()
        .enumerate()
        {
            let catalog = crate::Catalog::load(exe, locale)?;
            let missing: Vec<_> = legal
                .iter()
                .filter(|s| catalog.skills.get(&s.skill).is_none_or(|n| n.is_empty()))
                .map(|s| format!("{:#06X}", s.skill))
                .collect();
            assert!(
                missing.is_empty(),
                "missing localized names for {locale:?}: {missing:?}"
            );
            for (id, labels) in variants {
                assert!(legal.iter().any(|s| s.skill == id));
                assert_eq!(
                    crate::catalog::visible_message(&catalog.skills[&id]),
                    labels[language],
                    "{locale:?} {id:#06X}"
                );
            }
        }
        Ok(())
    }
}
