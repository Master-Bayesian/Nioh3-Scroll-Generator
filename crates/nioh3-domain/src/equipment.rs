//! Natural-generation rules for owned equipment and soul-core records.
//!
//! PC v2.02 live evidence (`docs/knowledge/V082_LIVE_CHARACTER_EQUIPMENT_RESEARCH_20260926.md`):
//! the game builds equipment effects with the same `generate_effects` and value
//! normalization as scrolls, so an effect's legal raw values at a given level and
//! rarity are exactly the values the scroll formula yields over that rarity's
//! roll range. The slot layout, pools and exclusions below were read from the
//! tables and confirmed against every captured natural drop.
//!
//! This module only *describes* what natural generation can produce. It never
//! refuses a modded edit; callers decide whether to allow one.

use std::collections::{BTreeMap, BTreeSet};

use crate::effect::{
    effective_category_capacity, f32_add, f32_div, f32_mul, trunc_f32, EffectDefinition,
    EffectError, EffectTableBytes, EffectTableIndex, CATEGORY_CAPACITY_SLOTS, GRACE_EFFECT_FLAG,
    ITEM_ROW_BYTES,
};
use crate::equipment_constraints::{
    item_flags_allow, replacement_flags_allow, AffixKey, AffixState, Placement,
    PossibleEnvironments, RandomSlot, StarPolicy,
};

/// One owned-equipment record.
pub const EQUIPMENT_RECORD_BYTES: usize = 0xF0;
/// First effect entry; entries are 0x18 bytes, seven per record.
pub const EFFECT_ENTRY_OFFSET: usize = 0x34;
pub const EFFECT_ENTRY_BYTES: usize = 0x18;
pub const EFFECT_ENTRY_COUNT: usize = 7;
/// Effect-row flag carried only by effects the hell conversion draws.
pub const HELL_EFFECT_FLAG: u32 = 0x10;
/// Normalization flag of a star (green ✦) effect row.
pub const STAR_NORMALIZATION_FLAG: u32 = 0x08;
/// Entry byte `+0xE` bit marking a fixed set effect.
pub const SET_ENTRY_FLAG: u8 = 0x01;
/// Entry byte `+0xE` bit marking a Grace effect.
pub const GRACE_ENTRY_FLAG: u8 = 0x02;
/// Entry byte `+0xE` low two bits storing the slot role (`0x01` Set, `0x02` Grace).
pub const ROLE_ENTRY_MASK: u8 = SET_ENTRY_FLAG | GRACE_ENTRY_FLAG;
/// Entry byte `+0xE` bit the builder sets for a star effect.
pub const STAR_ENTRY_FLAG: u8 = 0x04;
/// Entry byte `+0xE` bit `0x5518A8` sets when a nonzero familiarity bonus was added.
pub const FAMILIARITY_ENTRY_FLAG: u8 = 0x10;
/// Entry byte +0xE bit choosing the skill-restricted lottery for this slot.
pub const SKILL_RESTRICTED_ENTRY_FLAG: u8 = 0x40;
/// Record byte `+0x1A` marking a hell weapon.
pub const HELL_RECORD_FLAG: u8 = 0x10;
/// Random effects per natural record, by rarity 0..=5 (innate, set and grace excluded).
///
/// Read from 1,406 records of the owner's PC v2.02 inventory; rarity 5 follows
/// the pattern but has no sample yet.
pub const RANDOM_EFFECT_COUNT: [usize; 6] = [1, 2, 2, 3, 3, 4];
/// Weight column the game substitutes for restricted slots (`NativeWeightContext`).
pub const RESTRICTED_WEIGHT_SLOT: usize = 0x29;
/// Lowest rarity whose items without a set carry a grace (恩宠) in the last slot.
pub const GRACE_MIN_RARITY: u8 = 4;
const ACCESSORY_ELEMENTAL_CATEGORY: u16 = 31;
/// Draws per roll lottery operand (RVA 0x110A275: two `draw_int(46)` draws).
const ROLL_DRAW_SPAN: u32 = 46;
const MAX_ROLL_LOTTERY: usize = 101;

/// The item-table fields the equipment rules read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EquipmentItem {
    pub item_id: u16,
    /// `+0xB0`: gates effect flags 0x04/0x08 and marks hell-capable weapons (0x02).
    pub item_flags: u32,
    /// `+0x15C` low half: the effect-row lottery weight column.
    pub weight_slot: u16,
    /// `+0x154`: the fixed set effect, placed in the last slot.
    pub set_effect: Option<u16>,
    /// `+0x158` and `+0x15A`: fixed innate effects, placed first (soul cores use both).
    pub innate_effects: [Option<u16>; 2],
    /// `+0x58`: the key the hell martial-skill table matches.
    pub weapon_type_key: u16,
    /// `+0x182`: 1 or 2 for weapons the hell conversion may pick.
    pub hell_class: u8,
    category_column: usize,
    random_slot: RandomSlot,
}

impl EquipmentItem {
    fn parse(row: &[u8]) -> Option<Self> {
        if row.len() < ITEM_ROW_BYTES {
            return None;
        }
        let u16_at = |offset: usize| u16::from_le_bytes([row[offset], row[offset + 1]]);
        let u32_at = |offset: usize| {
            u32::from_le_bytes([
                row[offset],
                row[offset + 1],
                row[offset + 2],
                row[offset + 3],
            ])
        };
        let nonzero = |value: u16| (value != 0).then_some(value);
        Some(Self {
            item_id: u16_at(0x152),
            item_flags: u32_at(0xB0),
            weight_slot: u16_at(0x15C),
            set_effect: nonzero(u16_at(0x154)),
            innate_effects: [nonzero(u16_at(0x158)), nonzero(u16_at(0x15A))],
            weapon_type_key: u16_at(0x58),
            hell_class: row[0x182],
            category_column: crate::equipment_generation::capacity_column(row),
            random_slot: RandomSlot::for_item(u32_at(0x60), u32_at(0xB0), u16_at(0x15C)),
        })
    }

    fn has_secondary_value(&self) -> bool {
        self.category_column == crate::effect::ACCESSORY_CATEGORY_COLUMN
    }

    /// The public Stone of Penance picker checks both mode and equipment subtype.
    pub fn accessory(&self) -> bool {
        self.hell_class == 3 && self.has_secondary_value()
    }

    /// The native item mode selects the soul-core slot layout and lottery.
    pub fn soul_core(&self) -> bool {
        self.hell_class == 9
    }

    pub fn needs_random_slot_skill_state(&self) -> bool {
        self.random_slot == RandomSlot::SkillRestricted
    }

    /// Whether the hell conversion (`+0x2285E58`) may pick this item.
    pub fn hell_capable(&self) -> bool {
        matches!(self.hell_class, 1 | 2) && self.item_flags & 0x02 != 0
    }

    /// Raw hundredths cap returned by `0x552668` for this item and rarity.
    /// Weapons carry familiarity at all rarities; non-accessory armor only at R4/R5.
    pub fn familiarity_cap(&self, rarity: u8) -> u32 {
        const WEAPON_CAPS: [u32; 6] = [30_000, 55_000, 75_000, 90_000, 99_900, 99_900];
        if matches!(self.hell_class, 1 | 2) {
            WEAPON_CAPS.get(usize::from(rarity)).copied().unwrap_or(0)
        } else if self.hell_class == 3 && !self.has_secondary_value() && matches!(rarity, 4 | 5) {
            99_900
        } else {
            0
        }
    }

    /// Whether `0x552668` gives this item a nonzero familiarity cap at `rarity`.
    pub fn can_carry_familiarity(&self, rarity: u8) -> bool {
        self.familiarity_cap(rarity) > 0
    }
}

/// One effect a random slot may naturally hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolEffect {
    pub effect_id: u16,
    /// A star row drawn in a slot promoted before the effect lottery.
    pub star: bool,
}

/// One raw value an effect can naturally take, with its roll probability.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegalValue {
    pub value: i32,
    pub roll_min: u8,
    pub roll_max: u8,
    /// Probability of this value among all rolls at this rarity.
    pub probability: f64,
    /// Probability of a value at least this good (1.0 for the worst value).
    pub top_fraction: f64,
}

/// What natural generation places in one slot of a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotRole {
    Innate,
    Hell,
    Random,
    Set,
    Grace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotEligibility {
    Eligible,
    OutsideRandomPool,
    OutsideHellRoute,
}

fn slot_eligibility(
    role: SlotRole,
    effect_id: u16,
    hell: bool,
    random_pool: &[PoolEffect],
    hell_pool: &[u16],
) -> SlotEligibility {
    match role {
        SlotRole::Hell if !hell || !hell_pool.contains(&effect_id) => {
            SlotEligibility::OutsideHellRoute
        }
        SlotRole::Random
            if !random_pool
                .iter()
                .any(|effect| effect.effect_id == effect_id) =>
        {
            SlotEligibility::OutsideRandomPool
        }
        SlotRole::Innate | SlotRole::Set | SlotRole::Grace | SlotRole::Hell | SlotRole::Random => {
            SlotEligibility::Eligible
        }
    }
}

/// One finding about a record. A finding means "natural drop generation does
/// not produce this"; none of them blocks an edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    UnknownItem,
    UnsupportedRarity,
    UnverifiedRoute,
    SkillStateRequired {
        slot: usize,
    },
    MultipleSkillSlots,
    RewardRequiresContent,
    UnverifiedAcquisition,
    InvalidLevel,
    InvalidPlus,
    InvalidFamiliarity,
    InvalidHellSkill,
    InvalidEnhancedSkill,
    InvalidSetBonusPlus,
    SetBonusPlusMissing,
    CrucibleR5FiveEffectWindow,
    InvalidDefiledState,
    DefiledStateUnverified,
    EnhancedSkillDeadRoll,
    EffectCount {
        expected: usize,
        actual: usize,
    },
    UnknownEffect {
        slot: usize,
        effect_id: u32,
    },
    MissingInnate {
        expected: u16,
    },
    MissingSet {
        expected: u16,
    },
    MissingGrace,
    /// A set, grace or innate effect the item does not naturally carry.
    UnexpectedFixed {
        slot: usize,
    },
    NotInPool {
        slot: usize,
    },
    HellEffectOnNormal {
        slot: usize,
    },
    MissingHellEffect,
    HellOnIneligibleItem,
    StarBelowRarity {
        slot: usize,
    },
    MultipleStars,
    SoulCoreTwoStarsWithoutReroll,
    SoulCoreStarsExceedLimit,
    StarFlagMismatch {
        slot: usize,
    },
    RoleMarkerMismatch {
        slot: usize,
        expected: u8,
        actual: u8,
    },
    MultipleGraces {
        slots: Vec<usize>,
    },
    GroupConflict {
        slot: usize,
        other: usize,
    },
    CategoryCapacity {
        slot: usize,
        other: Option<usize>,
        limit: u16,
    },
    ValueNotNatural {
        slot: usize,
        value: u32,
    },
    /// A star value above the base formula: the unmodelled optional addition
    /// (`+0x5712D8`) can explain it, so it is reported as unverified.
    ValueAboveFormula {
        slot: usize,
        value: u32,
    },
    RollOutOfRange {
        slot: usize,
        roll: u8,
    },
    /// The entry's group marker (`+0x00`) or category bits (`+0x0D`) belong to
    /// another effect: only the id was replaced, which slot normalization never
    /// leaves behind. `original` is an effect of the recorded group.
    ReplacedEffect {
        slot: usize,
        recorded_group: u16,
        original: Option<u16>,
    },
}

/// Record flag bits at `+0x18` whose items follow authored-constructor rules
/// (`0x0040_0000`, set by `0xDE3358`, which the hell conversion also skips).
/// Note: `0x0002_0000` (bit 17) is the inventory Favourite mark, NOT a smith flag.
pub const SPECIAL_RECORD_FLAGS: u32 = 0x0040_0000;

pub const DEFILED_RECORD_FLAG: u32 = 0x0000_0400;
/// Record flag bit 30 at `+0x18`: suppresses R5 Grace reroll on purification.
pub const DEFILE_SUPPRESS_GRACE_REROLL_FLAG: u32 = 0x4000_0000;
pub const SET_BONUS_PLUS_FLAG: u32 = 0x0008_0000;
pub const FIXED_LEVEL_RECORD_FLAG: u32 = 0x0020_0000;

/// The append writer only counts occupied, fixed entries with a real group.
pub fn is_fixed_entry(entry: &[u8]) -> bool {
    entry.len() >= 14 && (entry[0] != 0 || entry[1] != 0) && entry[0x0D] & 0x40 != 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuditRoute {
    Standard,
    Alternate,
}

impl AuditRoute {
    fn from_flags(flags: u32) -> Self {
        if flags & SPECIAL_RECORD_FLAGS != 0 {
            Self::Alternate
        } else {
            Self::Standard
        }
    }
}

#[derive(Clone, Copy)]
enum AuditProfile {
    Pc2,
    Pc3 {
        fresh_budget: usize,
        occupied: [bool; EFFECT_ENTRY_COUNT],
    },
}

impl AuditProfile {
    fn legacy(self) -> bool {
        matches!(self, Self::Pc2)
    }
}

/// The audit of one record against natural drop generation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecordAudit {
    /// Differences natural generation cannot explain.
    pub findings: Vec<Finding>,
    /// Differences the modelled rules cannot decide (special items, optional
    /// value additions); neither natural nor unnatural.
    pub unverified: Vec<Finding>,
    /// The role each occupied slot plays, in slot order.
    pub roles: Vec<Option<SlotRole>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordVerdict {
    Natural,
    Unverified,
    Unnatural,
}

impl RecordAudit {
    pub fn natural(&self) -> bool {
        self.classify() == RecordVerdict::Natural
    }

    pub fn classify(&self) -> RecordVerdict {
        match (self.findings.is_empty(), self.unverified.is_empty()) {
            (false, _) => RecordVerdict::Unnatural,
            (true, false) => RecordVerdict::Unverified,
            (true, true) => RecordVerdict::Natural,
        }
    }

    pub fn verdict(&self) -> &'static str {
        match self.classify() {
            RecordVerdict::Natural => "natural",
            RecordVerdict::Unverified => "unverified",
            RecordVerdict::Unnatural => "unnatural",
        }
    }
}
/// Hell martial-skill rows read live from `[[Nioh3.exe+0x45B9E30]+0x5A8]` (PC v2.02):
/// `(skill id, weapon-type key, minimum level)`. Every row has weight 10.
pub const HELL_SKILLS_V202: [(u16, u16, u16); 43] = [
    (0xA148, 7191, 1),
    (0xDD8A, 7191, 1),
    (0xD3A9, 7191, 1),
    (0xA475, 21589, 1),
    (0xF9B9, 21589, 1),
    (0x5638, 28275, 1),
    (0xAA7C, 28275, 1),
    (0x9778, 28275, 1),
    (0xB623, 3375, 1),
    (0xD227, 3375, 1),
    (0x3881, 3375, 1),
    (0x0606, 24575, 1),
    (0x6F70, 24575, 1),
    (0xC0C1, 6409, 1),
    (0x3435, 6409, 1),
    (0xAC06, 6409, 1),
    (0xBB9F, 29361, 1),
    (0xC6EA, 29361, 1),
    (0x26D6, 29361, 1),
    (0x8D12, 20629, 1),
    (0x885C, 20629, 1),
    (0x29F4, 24091, 1),
    (0x3FB9, 24091, 1),
    (0x532E, 24091, 1),
    (0x409F, 636, 1),
    (0xE10B, 636, 1),
    (0x6EB6, 636, 1),
    (0x3A0F, 9554, 1),
    (0x7E6A, 9554, 1),
    (0x99C0, 1254, 1),
    (0x653C, 1254, 1),
    (0x2ABB, 6102, 1),
    (0x6122, 6102, 1),
    (0xD6F9, 6102, 1),
    (0x749E, 11583, 1),
    (0x59BF, 11583, 1),
    (0x410A, 11583, 1),
    (0x5841, 4866, 1),
    (0x60A3, 13257, 1),
    (0x99AF, 4866, 1),
    (0xC67A, 13257, 1),
    (0x490D, 4866, 1),
    (0x35C5, 13257, 1),
];

/// Optional addition branch in native `0x5518A8` (`R8B` familiarity / `R9B` accessory).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectAddition {
    None,
    Familiarity,
    Accessory,
}

/// Exact PC v2.02 entry normalizer value calculation (`0x5518A8`, `0x551A48`, `0x550484`, `0x551B40`).
/// Returns `(stored_value, familiarity_flag_set)`.
pub(crate) fn equipment_effect_value_with_addition(
    index: &EffectTableIndex,
    effect_id: u32,
    roll: u8,
    value_level: u16,
    addition: EffectAddition,
) -> Result<(i32, bool), EffectError> {
    let clamped_roll = roll.min(100);
    let base = index.resolved_effect_value(effect_id, clamped_roll, value_level)?;
    let [fam_sel, fam_base, fam_slope, acc_sel, acc_base, acc_low, acc_high] =
        index.effect_u32(effect_id)?.addition_fields;
    match addition {
        EffectAddition::None => Ok((base, false)),
        EffectAddition::Familiarity => {
            let scale = index.curve_scale(value_level.min(500), fam_sel as u16)?;
            let bonus = i32::from(fam_base) + (scale * i32::from(fam_slope)) / 1000;
            Ok((base.wrapping_add(bonus), bonus != 0))
        }
        EffectAddition::Accessory => {
            let scale = index.curve_scale(value_level.min(500), acc_sel as u16)?;
            let t = f32::from(clamped_roll) * f32::from_bits(0x3c23_d70a);
            let span = (i32::from(acc_high) - i32::from(acc_low)) as f32 * t + f32::from(acc_low);
            let bonus = (scale as f32 * f32::from_bits(0x3a83_126f) * span + f32::from(acc_base))
                .trunc() as i32;
            Ok((base.wrapping_add(bonus), false))
        }
    }
}

/// The value formula shared by audit, legal-value choices, and record building.
pub(crate) fn equipment_effect_value(
    index: &EffectTableIndex,
    effect_id: u32,
    roll: u8,
    value_level: u16,
    secondary: bool,
) -> Result<i32, EffectError> {
    let addition = if secondary {
        EffectAddition::Accessory
    } else {
        EffectAddition::None
    };
    equipment_effect_value_with_addition(index, effect_id, roll, value_level, addition)
        .map(|(value, _)| value)
}

/// Equipment rules over one exact table bundle.
#[derive(Debug, Clone)]
pub struct EquipmentRules<'a> {
    index: &'a EffectTableIndex,
    items: BTreeMap<u16, EquipmentItem>,
    graces: BTreeSet<u16>,
    effects_by_group: BTreeMap<u16, Vec<u16>>,
    /// Probability of each roll lottery value 0..=100.
    lottery: [f64; MAX_ROLL_LOTTERY],
}

fn draw_distribution() -> [u32; ROLL_DRAW_SPAN as usize] {
    // Every u16 output of the LCG maps through the binary32 draw at RVA 0x56C6A8.
    // The same binary32 steps as `sequence::random_int`, applied to each u16.
    let mut counts = [0u32; ROLL_DRAW_SPAN as usize];
    for raw in 0..=u16::MAX {
        let random_float = f32::from(raw) * (1.0f64 / 65536.0) as f32;
        let scaled = random_float * ROLL_DRAW_SPAN as f32;
        let value = (scaled as u32).min(ROLL_DRAW_SPAN - 1);
        counts[value as usize] += 1;
    }
    counts
}

fn lottery_distribution() -> [f64; MAX_ROLL_LOTTERY] {
    let draws = draw_distribution();
    let total = 65_536f64 * 65_536f64;
    let mut lottery = [0f64; MAX_ROLL_LOTTERY];
    for (first, first_count) in draws.iter().enumerate() {
        for (second, second_count) in draws.iter().enumerate() {
            let value = first + second + if first == second { 10 } else { 0 };
            lottery[value] += f64::from(*first_count) * f64::from(*second_count) / total;
        }
    }
    lottery
}

/// The roll byte one lottery value yields for a rarity row (RVA 0x110A275).
fn roll_for_lottery(minimum: u32, maximum: u32, lottery: u32) -> Result<u8, EffectError> {
    if minimum >= maximum {
        return Ok((minimum & 0xFF) as u8);
    }
    let span = maximum.wrapping_sub(minimum);
    let scaled = f32_div(f32_mul(lottery as f32, span as f32), 100.0f32);
    let result = trunc_f32(f32_add(minimum as f32, scaled), "roll_percentile")?;
    Ok((result & 0xFF) as u8)
}

fn progress_bucket(threshold: u16) -> usize {
    match threshold {
        0..=6999 => 0,
        7000..=7999 => 1,
        8000..=8999 => 2,
        _ => 3,
    }
}

impl<'a> EquipmentRules<'a> {
    /// Build the rules from the table index, the full item table and the grace ids.
    pub fn new(
        index: &'a EffectTableIndex,
        item_table: &EffectTableBytes,
        grace_effects: impl IntoIterator<Item = u32>,
    ) -> Self {
        let mut items = BTreeMap::new();
        for row_index in 0..item_table.row_count() {
            if let Some(item) = item_table.row(row_index).and_then(EquipmentItem::parse) {
                items.entry(item.item_id).or_insert(item);
            }
        }
        let mut effects_by_group: BTreeMap<u16, Vec<u16>> = BTreeMap::new();
        for effect in &index.effects_in_row_order {
            effects_by_group
                .entry(effect.group_key)
                .or_default()
                .push(effect.effect_id);
        }
        Self {
            index,
            items,
            graces: grace_effects
                .into_iter()
                .filter_map(|id| u16::try_from(id).ok())
                .chain(
                    index
                        .effects_in_row_order
                        .iter()
                        .filter(|effect| effect.flags & GRACE_EFFECT_FLAG != 0)
                        .map(|effect| effect.effect_id),
                )
                .collect(),
            effects_by_group,
            lottery: lottery_distribution(),
        }
    }

    pub fn item(&self, item_id: u16) -> Option<&EquipmentItem> {
        self.items.get(&item_id)
    }

    pub fn effect_definitions(&self) -> impl Iterator<Item = &EffectDefinition> {
        self.index
            .effects_by_id
            .values()
            .filter(|e| e.effect_id != 0)
    }

    pub fn set_effects(&self) -> BTreeSet<u16> {
        self.items
            .values()
            .filter_map(|item| item.set_effect)
            .collect()
    }

    pub fn graces(&self) -> impl Iterator<Item = u16> + '_ {
        self.graces.iter().copied()
    }

    pub fn effect(&self, effect_id: u16) -> Option<&EffectDefinition> {
        self.index.effects_by_id.get(&effect_id)
    }

    /// Whether any playthrough reaches the row's progress gate.
    fn progress_reachable(&self, effect: &EffectDefinition) -> bool {
        let bucket = progress_bucket(effect.progress_threshold);
        (1..=5u8).any(|playthrough| {
            self.index
                .playthrough_progress(playthrough)
                .map(|progress| progress[bucket] >= u32::from(effect.progress_threshold))
                .unwrap_or(false)
        })
    }

    fn weighted_for(&self, effect: &EffectDefinition, item: &EquipmentItem) -> bool {
        item_flags_allow(effect.flags, item.item_flags)
            && effect.type_multipliers.iter().any(|value| *value > 0.0)
            && self.progress_reachable(effect)
    }

    /// Effects an ordinary (unmarked) random slot can hold.
    pub fn random_pool(&self, item: &EquipmentItem, rarity: u8) -> Vec<PoolEffect> {
        self.random_pool_in(item, rarity, RandomSlot::ItemColumn(item.weight_slot))
    }

    /// Effects with weight in the one marked slot, before filtering by skills.
    pub fn skill_pool(&self, item: &EquipmentItem, rarity: u8) -> Vec<PoolEffect> {
        if !item.needs_random_slot_skill_state() {
            return Vec::new();
        }
        self.random_pool_in(item, rarity, RandomSlot::SkillRestricted)
    }

    fn random_pool_in(
        &self,
        item: &EquipmentItem,
        rarity: u8,
        slot: RandomSlot,
    ) -> Vec<PoolEffect> {
        self.index
            .effects_in_row_order
            .iter()
            .filter(|effect| {
                effect.effect_id != 0
                    && effect.flags & (0x40 | 0x80) != 0
                    && effect.slot_weight(slot.weight_column()) != 0
                    && (slot != RandomSlot::SkillRestricted
                        || self
                            .index
                            .groups_by_key
                            .get(&effect.group_key)
                            .is_some_and(|group| group.skill_key != 0))
                    && self.weighted_for(effect, item)
                    && effect.rarity_weight(rarity) > 0.0
            })
            .map(|effect| PoolEffect {
                effect_id: effect.effect_id,
                star: effect.normalization_flags & STAR_NORMALIZATION_FLAG != 0,
            })
            .collect()
    }

    /// Hell-only effects the conversion may place in a hell weapon's first slot.
    pub fn hell_pool(&self, item: &EquipmentItem) -> Vec<u16> {
        self.index
            .effects_in_row_order
            .iter()
            .filter(|effect| {
                effect.flags & HELL_EFFECT_FLAG != 0
                    && effect.flags & (0x40 | 0x80) != 0
                    && self.weighted_for(effect, item)
            })
            .map(|effect| effect.effect_id)
            .collect()
    }

    /// Hell martial skills natural conversion can give this item at this level.
    pub fn hell_skills(&self, item: &EquipmentItem, level: u16) -> Vec<u16> {
        HELL_SKILLS_V202
            .iter()
            .filter(|(_, key, minimum)| *key == item.weapon_type_key && level >= *minimum)
            .map(|(skill, _, _)| *skill)
            .collect()
    }

    /// The role natural generation gives each slot, in slot order.
    ///
    /// Innate effects first, then [`RANDOM_EFFECT_COUNT`] random effects; from
    /// rarity [`GRACE_MIN_RARITY`] one more slot holds a grace, or a random
    /// effect when the item has a set; a set effect comes last. Soul cores carry
    /// `min(2, rarity + 1)` innate effects and random ones up to 1, 2, 3, 4, 5,
    /// 5 entries by rarity (so three random at rarity 4 and 5). The hell
    /// conversion replaces the first innate effect with a hell-only effect; a
    /// hell weapon without innate effects has no hell slot.
    pub fn slot_roles(
        &self,
        item: &EquipmentItem,
        rarity: u8,
        hell: bool,
    ) -> Option<Vec<SlotRole>> {
        let random = *RANDOM_EFFECT_COUNT.get(usize::from(rarity))?;
        let innate: Vec<u16> = item.innate_effects.iter().flatten().copied().collect();
        let mut roles = Vec::new();
        if item.soul_core() {
            // Rarity +0x40: the entries a soul core fills, innate ones first.
            const SOUL_CORE_ENTRIES: [usize; 6] = [1, 2, 3, 4, 5, 5];
            let innate_count = innate.len().min(usize::from(rarity) + 1);
            roles.extend(std::iter::repeat_n(SlotRole::Innate, innate_count));
            roles.extend(std::iter::repeat_n(
                SlotRole::Random,
                SOUL_CORE_ENTRIES
                    .get(usize::from(rarity))?
                    .saturating_sub(innate_count),
            ));
            return Some(roles);
        }
        roles.extend(innate.iter().map(|_| SlotRole::Innate));
        if hell {
            if let Some(first) = roles.first_mut() {
                *first = SlotRole::Hell;
            }
        }
        roles.extend(std::iter::repeat_n(SlotRole::Random, random));
        if rarity >= GRACE_MIN_RARITY {
            roles.push(if item.set_effect.is_some() {
                SlotRole::Random
            } else {
                SlotRole::Grace
            });
        }
        if item.set_effect.is_some() {
            roles.push(SlotRole::Set);
        }
        Some(roles)
    }

    /// Every raw value natural generation gives this effect, best value last.
    pub fn legal_values(
        &self,
        effect_id: u16,
        rarity: u8,
        level: u16,
    ) -> Result<Vec<LegalValue>, EffectError> {
        self.legal_values_for_item(None, effect_id, rarity, level)
    }

    /// Value and familiarity-flag pair written by `0x5518A8` for an item record.
    pub fn normalized_value_for_item(
        &self,
        item: Option<&EquipmentItem>,
        effect_id: u16,
        roll: u8,
        rarity: u8,
        level: u16,
        familiarity_active: bool,
    ) -> Result<(i32, bool), EffectError> {
        let canonical_level = if item.is_some_and(EquipmentItem::soul_core) {
            level
        } else {
            level.min(crate::equipment_generation::STORED_LEVEL_CAP)
        };
        let value_level =
            crate::equipment_generation::equipment_value_level(canonical_level, rarity);
        let addition = if item.is_some_and(EquipmentItem::has_secondary_value) {
            EffectAddition::Accessory
        } else if familiarity_active && item.is_some_and(|i| i.can_carry_familiarity(rarity)) {
            EffectAddition::Familiarity
        } else {
            EffectAddition::None
        };
        equipment_effect_value_with_addition(
            self.index,
            u32::from(effect_id),
            roll,
            value_level,
            addition,
        )
    }

    pub fn legal_values_for_item(
        &self,
        item: Option<&EquipmentItem>,
        effect_id: u16,
        rarity: u8,
        level: u16,
    ) -> Result<Vec<LegalValue>, EffectError> {
        self.legal_values_for_item_with_familiarity(item, effect_id, rarity, level, false)
    }

    pub fn legal_values_for_item_with_familiarity(
        &self,
        item: Option<&EquipmentItem>,
        effect_id: u16,
        rarity: u8,
        level: u16,
        familiarity_active: bool,
    ) -> Result<Vec<LegalValue>, EffectError> {
        let row = self.index.rarity_generation(rarity)?;
        let mut by_value: BTreeMap<i32, (u8, u8, f64)> = BTreeMap::new();
        for (lottery, probability) in self.lottery.iter().enumerate() {
            if *probability == 0.0 {
                continue;
            }
            let roll = roll_for_lottery(
                row.minimum_roll_percent,
                row.maximum_roll_percent,
                lottery as u32,
            )?;
            let (value, _) = self.normalized_value_for_item(
                item,
                effect_id,
                roll,
                rarity,
                level,
                familiarity_active,
            )?;
            let entry = by_value.entry(value).or_insert((roll, roll, 0.0));
            entry.0 = entry.0.min(roll);
            entry.1 = entry.1.max(roll);
            entry.2 += probability;
        }
        let mut values: Vec<LegalValue> = by_value
            .into_iter()
            .map(|(value, (roll_min, roll_max, probability))| LegalValue {
                value,
                roll_min,
                roll_max,
                probability,
                top_fraction: 0.0,
            })
            .collect();
        // Higher rolls give better values; order by roll so "best" is last even
        // for effects whose raw value falls as the roll rises.
        values.sort_by_key(|value| value.roll_max);
        let mut remaining = values.iter().map(|value| value.probability).sum::<f64>();
        for value in &mut values {
            value.top_fraction = remaining;
            remaining -= value.probability;
        }
        Ok(values)
    }

    /// Whether `roll` is reachable at this rarity.
    pub fn roll_reachable(&self, rarity: u8, roll: u8) -> Result<bool, EffectError> {
        let row = self.index.rarity_generation(rarity)?;
        for (lottery, probability) in self.lottery.iter().enumerate() {
            if *probability != 0.0
                && roll_for_lottery(
                    row.minimum_roll_percent,
                    row.maximum_roll_percent,
                    lottery as u32,
                )? == roll
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The value one roll yields; the value a legal edit writes for a chosen roll.
    pub fn value_for_roll(&self, effect_id: u16, roll: u8, level: u16) -> Result<i32, EffectError> {
        self.index
            .resolved_effect_value(u32::from(effect_id), roll, level)
    }

    /// An effect's group and conflict masks: two drawn effects exclude each
    /// other when they share a group or any mask bit (`is_compatible`).
    pub fn conflict_key(&self, effect_id: u16) -> Option<(u16, [u32; 2])> {
        let group = self.index.group_for_effect(effect_id)?;
        Some((
            group.group_key,
            [group.conflict_mask_0, group.conflict_mask_1],
        ))
    }

    /// The same per-rarity and item-column limits used by the native draw.
    pub fn category_limits(&self, item: &EquipmentItem, rarity: u8) -> Option<BTreeMap<u16, u16>> {
        if usize::from(rarity) >= RANDOM_EFFECT_COUNT.len() {
            return None;
        }
        Some(
            self.index
                .categories_by_key
                .values()
                .filter(|category| usize::from(category.category_key) < CATEGORY_CAPACITY_SLOTS)
                .map(|category| {
                    let key = category.category_key;
                    (
                        key,
                        effective_category_capacity(
                            key,
                            category.rarity_capacities[usize::from(rarity)],
                            category.equipment_capacities[item.category_column],
                        ),
                    )
                })
                .collect(),
        )
    }

    pub fn effect_category(&self, effect_id: u16) -> Option<u16> {
        Some(self.index.group_for_effect(effect_id)?.category_key)
    }

    /// Associated skill key for a skill-restricted effect group, if any.
    pub fn effect_skill_key(&self, effect_id: u16) -> Option<u16> {
        let key = self.index.group_for_effect(effect_id)?.skill_key;
        (key != 0).then_some(key)
    }

    /// The group and category bits slot normalization writes for an effect
    /// (entry `+0x00` and the low six bits of `+0x0D`).
    pub fn effect_marker(&self, effect_id: u16) -> Option<(u16, u8)> {
        let group = self.effect(effect_id)?.group_key;
        let category = self.index.groups_by_key.get(&group)?.category_key;
        Some((group, (category & 0x3F) as u8))
    }

    /// Group peers of an effect (its ordinary, star and hell variants).
    pub fn group_peers(&self, effect_id: u16) -> &[u16] {
        self.effect(effect_id)
            .and_then(|effect| self.effects_by_group.get(&effect.group_key))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Audit one 0xF0 record against natural drop generation.
    ///
    /// Necessary constraints that remain valid after supported equipment writes.
    pub fn is_invariant_violation(&self, record: &[u8], finding: &Finding) -> bool {
        let authored = record
            .get(0x18..0x1C)
            .and_then(|bytes| bytes.try_into().ok())
            .is_some_and(|bytes| u32::from_le_bytes(bytes) & SPECIAL_RECORD_FLAGS != 0);
        match finding {
            Finding::ReplacedEffect { .. }
            | Finding::UnknownEffect { .. }
            | Finding::UnsupportedRarity
            | Finding::StarFlagMismatch { .. }
            | Finding::RoleMarkerMismatch { .. }
            | Finding::MultipleGraces { .. }
            | Finding::MultipleSkillSlots
            | Finding::HellOnIneligibleItem
            | Finding::ValueNotNatural { .. }
            | Finding::SoulCoreTwoStarsWithoutReroll
            | Finding::SoulCoreStarsExceedLimit => true,
            // Category capacity is enforced by fresh generation, ordinary blacksmith
            // tempering (0x20CBB0C), Stone of Penance (0x218ED9C), and soul-core replacement.
            // Only authored fixed rewards (0x400000) can declare template categories outside budgets.
            Finding::CategoryCapacity {
                slot,
                other: Some(other),
                limit: 1,
            } if self.has_locked_accessory_category(record, *other)
                && self.category_at(record, *slot) == Some(ACCESSORY_ELEMENTAL_CATEGORY) =>
            {
                true
            }
            Finding::CategoryCapacity { .. } => !authored,
            _ => false,
        }
    }

    fn category_at(&self, record: &[u8], slot: usize) -> Option<u16> {
        let entry = record
            .get(EFFECT_ENTRY_OFFSET..)?
            .as_chunks::<EFFECT_ENTRY_BYTES>()
            .0
            .get(slot)?;
        let id = u16::try_from(u32::from_le_bytes(entry.get(4..8)?.try_into().ok()?)).ok()?;
        self.effect_category(id)
    }

    fn has_locked_accessory_category(&self, record: &[u8], slot: usize) -> bool {
        let Some(item) = record
            .first_chunk::<2>()
            .and_then(|id| self.item(u16::from_le_bytes(*id)))
        else {
            return false;
        };
        let Some(entry) = record
            .get(EFFECT_ENTRY_OFFSET..)
            .and_then(|entries| entries.as_chunks::<EFFECT_ENTRY_BYTES>().0.get(slot))
        else {
            return false;
        };
        let id = u16::try_from(u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]])).ok();
        item.accessory()
            && id.is_some()
            && item.innate_effects.contains(&id)
            && entry[0xD] & 0x40 != 0
            && entry[0xE] & 3 == 0
            && self.category_at(record, slot) == Some(ACCESSORY_ELEMENTAL_CATEGORY)
    }

    /// Slots are classified by content, not position: the game keeps every
    /// effect when a record is reordered, so only the counts of innate, hell,
    /// set, grace and random effects and each effect's pool and value matter.
    pub fn audit(&self, record: &[u8]) -> RecordAudit {
        self.audit_record(record, AuditProfile::Pc2)
    }

    /// Pool, role, count, category and roll constraints for the PC3 lifecycle.
    /// The caller owns PC3 identity, Core star transitions and numeric lanes.
    pub fn audit_pc3_structure(
        &self,
        record: &[u8],
        fresh_budget: usize,
        occupied: [bool; EFFECT_ENTRY_COUNT],
    ) -> RecordAudit {
        self.audit_record(
            record,
            AuditProfile::Pc3 {
                fresh_budget,
                occupied,
            },
        )
    }

    fn audit_record(&self, record: &[u8], profile: AuditProfile) -> RecordAudit {
        let mut audit = RecordAudit::default();
        let legacy = profile.legacy();
        let minimum = if legacy {
            EQUIPMENT_RECORD_BYTES
        } else {
            EFFECT_ENTRY_OFFSET + EFFECT_ENTRY_COUNT * EFFECT_ENTRY_BYTES
        };
        if record.len() < minimum {
            audit.findings.push(Finding::UnknownItem);
            return audit;
        }
        let item_id = u16::from_le_bytes([record[0], record[1]]);
        let level = u16::from_le_bytes([record[6], record[7]]);
        let familiarity =
            u32::from_le_bytes([record[0x14], record[0x15], record[0x16], record[0x17]]);
        let rarity = record[0x30];
        let flags = u32::from_le_bytes([record[0x18], record[0x19], record[0x1A], record[0x1B]]);
        let hell = record[0x1A] & HELL_RECORD_FLAG != 0;
        let route = if legacy {
            AuditRoute::from_flags(flags)
        } else {
            AuditRoute::Standard
        };
        let Some(item) = self.item(item_id).copied() else {
            audit.unverified.push(Finding::UnknownItem);
            return audit;
        };
        let Some(expected_roles) = self.slot_roles(&item, rarity, hell) else {
            audit.findings.push(Finding::UnsupportedRarity);
            return audit;
        };
        let value_level = if item.soul_core() {
            crate::equipment_generation::equipment_value_level(level, rarity)
        } else if flags & FIXED_LEVEL_RECORD_FLAG != 0 {
            crate::equipment_generation::equipment_value_level(0, rarity)
        } else {
            crate::equipment_generation::equipment_value_level(
                level.min(crate::equipment_generation::STORED_LEVEL_CAP),
                rarity,
            )
        };
        let mut structural: Vec<Finding> = Vec::new();
        let mut values: Vec<Finding> = Vec::new();
        let mut unverified: Vec<Finding> = Vec::new();
        // Findings no special route explains: the game rewrites an entry's group
        // marker whenever it writes the entry, blacksmith replacements included.
        let mut definite: Vec<Finding> = Vec::new();

        if hell && !item.hell_capable() {
            structural.push(Finding::HellOnIneligibleItem);
        }
        let entries: Vec<(usize, u32, u32, u8, u8)> = (0..EFFECT_ENTRY_COUNT)
            .filter_map(|slot| {
                let entry = &record[EFFECT_ENTRY_OFFSET + slot * EFFECT_ENTRY_BYTES..]
                    [..EFFECT_ENTRY_BYTES];
                let effect_id = u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]);
                let occupied = match profile {
                    AuditProfile::Pc2 => effect_id != u32::MAX,
                    AuditProfile::Pc3 { occupied, .. } => occupied[slot],
                };
                occupied.then(|| {
                    let value = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]);
                    (slot, effect_id, value, entry[0xC], entry[0xE])
                })
            })
            .collect();
        let expected_count = match profile {
            AuditProfile::Pc2 => expected_roles.len(),
            AuditProfile::Pc3 { fresh_budget, .. } => fresh_budget,
        };
        if expected_count != entries.len() {
            let count = Finding::EffectCount {
                expected: expected_count,
                actual: entries.len(),
            };
            // With no eligible skill, the second lottery miss clears the
            // marked destination before the original normalizer compacts it.
            if item.needs_random_slot_skill_state()
                && entries.len() + 1 == expected_count
                && entries
                    .iter()
                    .all(|entry| entry.4 & SKILL_RESTRICTED_ENTRY_FLAG == 0)
            {
                unverified.push(count);
            } else {
                structural.push(count);
            }
        }
        let count = |role: SlotRole| expected_roles.iter().filter(|r| **r == role).count();
        let innate: Vec<u16> = item.innate_effects.iter().flatten().copied().collect();
        let expected_innate: Vec<u16> = innate
            .iter()
            .copied()
            .skip(count(SlotRole::Hell))
            .take(count(SlotRole::Innate))
            .collect();
        let ordinary_pool = self.random_pool(&item, rarity);
        let skill_pool = self.skill_pool(&item, rarity);
        let hell_pool = self.hell_pool(&item);
        let mut skill_slots = 0;
        let mut innate_seen: Vec<u16> = Vec::new();
        let mut environments = PossibleEnvironments::unknown();
        let (mut hell_seen, mut set_seen, mut grace_seen, mut stars) = (0, 0, 0, 0);
        for (slot, effect_id, value, roll, entry_flags) in entries.iter().copied() {
            let Some(effect) = u16::try_from(effect_id).ok().and_then(|id| self.effect(id)) else {
                definite.push(Finding::UnknownEffect { slot, effect_id });
                audit.roles.push(None);
                continue;
            };
            let id = effect.effect_id;
            let skill_slot = item.needs_random_slot_skill_state()
                && entry_flags & SKILL_RESTRICTED_ENTRY_FLAG != 0;
            let pool = if skill_slot {
                &skill_pool
            } else {
                &ordinary_pool
            };
            let role = if expected_innate.contains(&id) && !innate_seen.contains(&id) {
                innate_seen.push(id);
                SlotRole::Innate
            } else if Some(id) == item.set_effect {
                set_seen += 1;
                SlotRole::Set
            } else if self.graces.contains(&id) {
                grace_seen += 1;
                SlotRole::Grace
            } else if effect.flags & HELL_EFFECT_FLAG != 0
                && ((hell && hell_seen < count(SlotRole::Hell))
                    || !pool.iter().any(|entry| entry.effect_id == id))
            {
                hell_seen += 1;
                SlotRole::Hell
            } else {
                SlotRole::Random
            };
            audit.roles.push(Some(role));
            if skill_slot && role == SlotRole::Random {
                skill_slots += 1;
            }
            let entry =
                &record[EFFECT_ENTRY_OFFSET + slot * EFFECT_ENTRY_BYTES..][..EFFECT_ENTRY_BYTES];
            let recorded_group = u16::from_le_bytes([entry[0], entry[1]]);
            let category_matches = self
                .index
                .groups_by_key
                .get(&effect.group_key)
                .is_none_or(|group| entry[0xD] & 0x3F == (group.category_key & 0x3F) as u8);
            if legacy && (recorded_group != effect.group_key || !category_matches) {
                definite.push(Finding::ReplacedEffect {
                    slot,
                    recorded_group,
                    original: self
                        .index
                        .effects_by_id
                        .values()
                        .find(|other| other.group_key == recorded_group)
                        .map(|other| other.effect_id),
                });
            }
            let marked = entry_flags & STAR_ENTRY_FLAG != 0;
            let star_row = effect.normalization_flags & STAR_NORMALIZATION_FLAG != 0;
            let star_policy = if item.soul_core() && role == SlotRole::Random {
                StarPolicy::PreserveSlotMarker
            } else {
                StarPolicy::Generated
            };
            if (legacy || !item.soul_core()) && !star_policy.marker_matches(star_row, marked) {
                definite.push(Finding::StarFlagMismatch { slot });
            }
            if legacy
                && star_policy == StarPolicy::PreserveSlotMarker
                && marked != star_row
                && !replacement_flags_allow(effect.flags, true)
            {
                structural.push(Finding::NotInPool { slot });
            }
            let counts_as_star = star_policy.counts_as_star(star_row, marked);
            stars += usize::from(counts_as_star);
            if (legacy || !item.soul_core())
                && star_row
                && counts_as_star
                && effect.rarity_weight(rarity) == 0.0
            {
                structural.push(Finding::StarBelowRarity { slot });
            }
            match slot_eligibility(role, id, hell, pool, &hell_pool) {
                SlotEligibility::Eligible => {
                    // A generated record has one runtime lane. Soul-core
                    // replacements can happen later with a different lane.
                    if !item.soul_core()
                        && matches!(role, SlotRole::Hell | SlotRole::Random)
                        && !environments.narrow(effect.flags)
                    {
                        structural.push(Finding::NotInPool { slot });
                    }
                }
                SlotEligibility::OutsideHellRoute => {
                    structural.push(Finding::HellEffectOnNormal { slot });
                }
                SlotEligibility::OutsideRandomPool => {
                    structural.push(Finding::NotInPool { slot });
                }
            }
            if !legacy {
                if !matches!(role, SlotRole::Set | SlotRole::Grace)
                    && !matches!(self.roll_reachable(rarity, roll), Ok(true))
                {
                    values.push(Finding::RollOutOfRange { slot, roll });
                }
                continue;
            }
            let familiarity_marked = entry_flags & FAMILIARITY_ENTRY_FLAG != 0;
            let slot_addition = if item.has_secondary_value() {
                EffectAddition::Accessory
            } else if familiarity_marked {
                EffectAddition::Familiarity
            } else {
                EffectAddition::None
            };
            let familiarity_allowed = !familiarity_marked
                || (!item.has_secondary_value()
                    && item.can_carry_familiarity(rarity)
                    && (familiarity > 0 || flags & 1 != 0));
            if matches!(role, SlotRole::Set | SlotRole::Grace) {
                let expected = equipment_effect_value_with_addition(
                    self.index,
                    effect_id,
                    0,
                    value_level,
                    slot_addition,
                );
                if !familiarity_allowed
                    || !matches!(expected, Ok((expected, applied)) if expected as u32 == value && applied == familiarity_marked)
                {
                    definite.push(Finding::ValueNotNatural { slot, value });
                }
                continue;
            }
            if !matches!(self.roll_reachable(rarity, roll), Ok(true)) {
                values.push(Finding::RollOutOfRange { slot, roll });
            }
            let normalized = equipment_effect_value_with_addition(
                self.index,
                effect_id,
                roll,
                value_level,
                slot_addition,
            );
            if !familiarity_allowed
                || !matches!(normalized, Ok((expected, applied)) if expected as u32 == value && applied == familiarity_marked)
            {
                definite.push(Finding::ValueNotNatural { slot, value });
            }
        }
        if skill_slots > 1 {
            definite.push(Finding::MultipleSkillSlots);
        }
        for expected in &expected_innate {
            if !innate_seen.contains(expected) {
                structural.push(Finding::MissingInnate {
                    expected: *expected,
                });
            }
        }
        if count(SlotRole::Hell) > hell_seen {
            structural.push(Finding::MissingHellEffect);
        }
        if let Some(set) = item.set_effect {
            if set_seen == 0 {
                structural.push(Finding::MissingSet { expected: set });
            }
        }
        if count(SlotRole::Grace) > grace_seen {
            structural.push(Finding::MissingGrace);
        }
        for (position, role) in audit.roles.iter().enumerate() {
            let excess = match role {
                Some(SlotRole::Set) => set_seen > count(SlotRole::Set),
                Some(SlotRole::Grace) => grace_seen > count(SlotRole::Grace),
                _ => false,
            };
            if excess {
                structural.push(Finding::UnexpectedFixed {
                    slot: entries[position].0,
                });
            }
        }
        if (legacy || !item.soul_core()) && stars > 1 {
            structural.push(Finding::MultipleStars);
        }
        // Apply the same transitions as the generator. Physical slots may
        // be reordered, so replay the role order and keep original slot IDs.
        let limits = self.category_limits(&item, rarity).unwrap_or_default();
        let mut affixes = AffixState::new(std::array::from_fn(|key| {
            limits.get(&(key as u16)).copied()
        }));
        for placement in [
            Placement::SetOrGrace,
            Placement::Hell,
            Placement::Innate,
            Placement::Random,
        ] {
            for ((slot, id, ..), role) in entries.iter().zip(&audit.roles) {
                let actual = match role {
                    Some(SlotRole::Innate) => Placement::Innate,
                    Some(SlotRole::Set | SlotRole::Grace) => Placement::SetOrGrace,
                    Some(SlotRole::Hell) => Placement::Hell,
                    Some(SlotRole::Random) => Placement::Random,
                    None => continue,
                };
                if actual != placement {
                    continue;
                }
                let Some(group) = u16::try_from(*id)
                    .ok()
                    .and_then(|id| self.index.group_for_effect(id))
                else {
                    continue;
                };
                let key = AffixKey::from(group);
                let admission = affixes.check(placement, key);
                if let Some(other) = admission.conflict {
                    structural.push(Finding::GroupConflict { slot: *slot, other });
                }
                if let Some(capacity) = admission.capacity {
                    let finding = Finding::CategoryCapacity {
                        slot: *slot,
                        other: capacity.first_slot,
                        limit: capacity.limit,
                    };
                    if self.is_invariant_violation(record, &finding) {
                        definite.push(finding);
                    } else {
                        structural.push(finding);
                    }
                }
                affixes.observe_group(*slot, placement, key);
                affixes.consume_category(*slot, placement, key.category);
            }
        }
        audit.findings.extend(definite);
        match route {
            AuditRoute::Standard => {
                audit.findings.extend(structural);
                audit.findings.extend(values);
            }
            AuditRoute::Alternate => {
                // Authored fixed rewards (`0x0040_0000`) may carry authored slot counts,
                // manual fixed effects, multiple stars, or authored rolls. When an authored
                // item already obeys all standard constraints and values, do not manufacture
                // a fake `UnverifiedRoute` warning.
                if !structural.is_empty() || !values.is_empty() {
                    if !unverified.contains(&Finding::UnverifiedRoute) {
                        unverified.push(Finding::UnverifiedRoute);
                    }
                    unverified.extend(structural);
                    unverified.extend(values);
                }
            }
        }
        audit.unverified = unverified;
        audit
    }
}

#[test]
fn fixed_entry_needs_group_and_marker() {
    let mut entry = [0; 24];
    assert!(!is_fixed_entry(&entry[..13]));
    entry[0x0D] = 0x40;
    assert!(!is_fixed_entry(&entry));
    entry[1] = 1;
    assert!(is_fixed_entry(&entry));
    entry[0x0D] = 0x80;
    assert!(!is_fixed_entry(&entry));
}
