//! Equipment effect generation from a seed, as the game does it (PC v2.0.2.0).
//!
//! Mirrors `generate_effects` (+0x557F34) for weapons, armor, accessories and
//! soul cores on the reward route (all drop-source context fields zero), then
//! the record builder (+0x5515FC). Checked byte for byte against the game's
//! own code run offline on a snapshot of the running game, across every item
//! kind, rarity 0..=5, difficulties 1..=5 and every progress threshold.
//!
//! The player state the game reads is the current difficulty (the "type
//! class", context `+0x20`) and that difficulty's progress vector (context
//! `+0x24`). A grace-bias effect equipped by the player (key `0xB11A`) and the
//! two runtime predicates are taken as absent, which is one natural state.
//!
//! Hell weapons come from `convert_to_hell` (+0x2287870), which regenerates a
//! dropped weapon from its own seed at the rarity +0x9F070C(4) gives, with
//! context `+0x14 = 3` and the drop manager's `+0x23/+0x25` bits in `+0x08`
//! (zero in the hell scrolls observed). Type 3 changes one thing: the first
//! innate effect becomes a weighted draw over hell-only effects (+0x558275).

use std::collections::{BTreeSet, HashMap};

use crate::effect::{EffectError, EffectResourceBytes, EffectTableIndex, WeightedEffectCandidate};
pub use crate::equipment_constraints::EffectEnvironment;
#[path = "equipment_blacksmith.rs"]
mod blacksmith;
#[path = "equipment_penance.rs"]
mod penance;
use crate::equipment_constraints::{replacement_flags_allow, AffixState, Placement, RandomSlot};
use crate::rng::LcgStream;
use crate::sequence::random_int;
pub use blacksmith::BlacksmithChoice;
pub use penance::PenanceDeposit;

/// Effect id of an empty entry.
pub const EMPTY_ENTRY: u32 = 0xFFFF_FFFF;
/// Seeds a generation can start from: the u16 stored at record `+0x22`.
pub const SEED_COUNT: u32 = 0x1_0000;
/// In-memory and save equipment records share this size and layout.
pub const GENERATED_RECORD_BYTES: usize = 0xF0;

/// PC3 equipment record flag, applied once the final birth rarity is known.
pub const SET_BONUS_PLUS_FLAG: u32 = 0x0008_0000;
/// Game param `0x98FE`: rarity 5 values use the level plus this.
pub const RARITY5_VALUE_LEVEL_BONUS: u16 = 10;

pub(crate) fn equipment_value_level(stored_level: u16, rarity: u8) -> u16 {
    if rarity >= 5 {
        stored_level.saturating_add(RARITY5_VALUE_LEVEL_BONUS)
    } else {
        stored_level
    }
}
/// The highest stored level (+0x5515AC).
pub const STORED_LEVEL_CAP: u16 = 180;
/// Game param `0xA6D1`: difficulty 5 weight of an effect bound to another area.
const AREA_OTHER_MULTIPLIER: f32 = 0.5;
/// Item `+0x60` of the accessory kind whose values add `+0x550484`.
const SECONDARY_VALUE_KIND: u32 = 0x2D32;
const SOUL_CORE_MODE: u8 = 9;
const MAX_SOUL_CORE_OFFERS: usize = 5;
const SCROLL_MODE: u8 = 0x12;
/// Effect-row flag (`+0x1C`) of the effects the hell conversion draws.
const HELL_EFFECT_FLAG: u32 = 0x10;
/// Native entry +0x0E selects the accessory's skill-restricted pool.
const SKILL_SLOT_FLAG: u8 = 0x40;
const SKILL_SLOT_CATEGORY: u8 = 26;

/// One PC v2.02 kind-2 skill referenced by the 52 skill-restricted accessories.
///
/// Reconstructed from `STONE_TABLE_130` (`+0x40`, `+0x54`, `+0x7C`) and primary
/// skill-tree assets (`03.bin` `0x0113` and `0x23A1`), verified against native
/// `0x5531F0` / `0x5549E8` / `0x5545AC` / `0x554E6C`.
#[derive(Debug, Clone, Copy)]
struct RestrictedAccessorySkillRule {
    key: u16,
    /// `STONE_TABLE_130 +0x40`: nonzero (4) allows unlearned candidate admission;
    /// zero allows admission only when already learned.
    candidate_eligible: bool,
    /// `STONE_TABLE_130 +0x54`: required mission journal key (`0x5E2C_51C8` tag `0xE2B8_A671`).
    mission_gate: u32,
    /// `STONE_TABLE_130 +0x7C & 1`: requires DLC grant 8.
    requires_dlc8: bool,
    /// Primary skill-tree parent sets; any single set whose parents are all learned satisfies `0x554E6C`.
    primary_parent_sets: &'static [&'static [u16]],
}

const RESTRICTED_ACCESSORY_SKILLS_V202: [RestrictedAccessorySkillRule; 44] = [
    RestrictedAccessorySkillRule {
        key: 0x0C56,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x5D92]],
    },
    RestrictedAccessorySkillRule {
        key: 0x0E60,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x346D], &[0xFF57]],
    },
    RestrictedAccessorySkillRule {
        key: 0x1A53,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0xB84C], &[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x1C80,
        candidate_eligible: true,
        mission_gate: 0x9BE4,
        requires_dlc8: false,
        primary_parent_sets: &[&[0xF78B, 0xAE65]],
    },
    RestrictedAccessorySkillRule {
        key: 0x1F00,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: true,
        primary_parent_sets: &[&[0x005F]],
    },
    RestrictedAccessorySkillRule {
        key: 0x29E3,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x805C], &[0xFF57]],
    },
    RestrictedAccessorySkillRule {
        key: 0x2B3E,
        candidate_eligible: true,
        mission_gate: 0x9BE4,
        requires_dlc8: true,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x2C06,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x2F53,
        candidate_eligible: true,
        mission_gate: 0x9BE4,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x70E0, 0x3222]],
    },
    RestrictedAccessorySkillRule {
        key: 0x3222,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x6C2F]],
    },
    RestrictedAccessorySkillRule {
        key: 0x346D,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x3714,
        candidate_eligible: true,
        mission_gate: 0x9BE4,
        requires_dlc8: false,
        primary_parent_sets: &[&[0xAE65, 0x3222]],
    },
    RestrictedAccessorySkillRule {
        key: 0x40EE,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x4632,
        candidate_eligible: true,
        mission_gate: 0xE18C,
        requires_dlc8: false,
        primary_parent_sets: &[&[0xA098]],
    },
    RestrictedAccessorySkillRule {
        key: 0x4A65,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x5CA4,
        candidate_eligible: true,
        mission_gate: 0xE18C,
        requires_dlc8: false,
        primary_parent_sets: &[&[0xA098]],
    },
    RestrictedAccessorySkillRule {
        key: 0x5D92,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x346D]],
    },
    RestrictedAccessorySkillRule {
        key: 0x63D2,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x6C05,
        candidate_eligible: true,
        mission_gate: 0x9BE4,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x3222]],
    },
    RestrictedAccessorySkillRule {
        key: 0x6C2F,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x70E0,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x6C2F]],
    },
    RestrictedAccessorySkillRule {
        key: 0x714C,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x805C,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x86D2,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: true,
        primary_parent_sets: &[&[0xEAFE]],
    },
    RestrictedAccessorySkillRule {
        key: 0x87A9,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0x99D8,
        candidate_eligible: true,
        mission_gate: 0xE18C,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x1A53]],
    },
    RestrictedAccessorySkillRule {
        key: 0x9B3B,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xA098,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0xFA50], &[0xFF57]],
    },
    RestrictedAccessorySkillRule {
        key: 0xAE65,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x6C2F]],
    },
    RestrictedAccessorySkillRule {
        key: 0xB236,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0xDDD0], &[0xD48F]],
    },
    RestrictedAccessorySkillRule {
        key: 0xB84C,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x805C], &[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xB9BB,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0xFA50]],
    },
    RestrictedAccessorySkillRule {
        key: 0xBE2E,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xC580,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: true,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xD48F,
        candidate_eligible: true,
        mission_gate: 0xD759,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x346D, 0x5D92], &[0x346D]],
    },
    RestrictedAccessorySkillRule {
        key: 0xDDD0,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0xD48F]],
    },
    RestrictedAccessorySkillRule {
        key: 0xE469,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xE7E2,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: true,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xE816,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xEAFE,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xF6C0,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xF6F8,
        candidate_eligible: false,
        mission_gate: 0,
        requires_dlc8: true,
        primary_parent_sets: &[&[]],
    },
    RestrictedAccessorySkillRule {
        key: 0xF78B,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[0x6C2F]],
    },
    RestrictedAccessorySkillRule {
        key: 0xFA50,
        candidate_eligible: true,
        mission_gate: 0,
        requires_dlc8: false,
        primary_parent_sets: &[&[], &[0x346D]],
    },
];

/// Compute the exact set of kind-2 skill keys admitted by native `0x5531F0`
/// for the marked slot of skill-restricted accessories (PC v2.02 retail primary trees).
pub fn admitted_accessory_skills(
    learned: &BTreeSet<u16>,
    mission_journal: &BTreeSet<u32>,
    has_dlc8: bool,
) -> BTreeSet<u16> {
    let mut admitted = BTreeSet::new();
    for rule in RESTRICTED_ACCESSORY_SKILLS_V202 {
        if learned.contains(&rule.key) {
            admitted.insert(rule.key);
            continue;
        }
        if !rule.candidate_eligible {
            continue;
        }
        if rule.requires_dlc8 && !has_dlc8 {
            continue;
        }
        if rule.mission_gate != 0 && !mission_journal.contains(&rule.mission_gate) {
            continue;
        }
        if rule
            .primary_parent_sets
            .iter()
            .any(|parents| parents.iter().all(|parent| learned.contains(parent)))
        {
            admitted.insert(rule.key);
        }
    }
    admitted
}
/// The rarity `convert_to_hell` asks +0x9F070C for.
const HELL_RARITY: u8 = 4;

fn u16_at(row: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([row[offset], row[offset + 1]])
}

fn u32_at(row: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        row[offset],
        row[offset + 1],
        row[offset + 2],
        row[offset + 3],
    ])
}

fn f32_at(row: &[u8], offset: usize) -> f32 {
    f32::from_bits(u32_at(row, offset))
}

/// What the game reads from the player when it generates an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerState {
    /// Difficulty 1..=5.
    pub type_class: u8,
    /// Progress of that difficulty: three counters and their maximum.
    pub progress: [u32; 4],
}

/// Affix inputs passed by an enemy/drop caller after decoding its source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropAffixContext {
    /// Context +0x18, compared to effect row +0x56 at difficulty 5.
    pub area_selector: u32,
    /// The effect flag lane selected by the runtime predicates.
    pub environment: EffectEnvironment,
    pub promotion: DropPromotion,
}

/// The player's preferred grace and the adjusted chance from the native stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropGracePreference {
    pub effect_id: u16,
    pub threshold: u32,
}

/// Entitlement checked by the PC v2.02 reward selector for a candidate item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardEdition(u16);

impl RewardEdition {
    pub const BASE: Self = Self(0);
    pub const DLC8: Self = Self(1 << 8);

    pub fn is_available(self, mut granted: impl FnMut(u8) -> bool) -> bool {
        (0..12).all(|id| self.0 & (1 << id) == 0 || granted(id))
    }
}

/// Regular attempts dispatched by 0x626AF4 for class 3/4. The emergency
/// retry after failed appends has different prerequisites and is excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentRewardAttempt {
    Guaranteed,
    DifficultyThreshold,
}

impl EquipmentRewardAttempt {
    pub fn threshold(self) -> u32 {
        match self {
            Self::Guaranteed => 10_000,
            Self::DifficultyThreshold => 2_000,
        }
    }

    pub fn available_for_kind(self, kind: u32) -> bool {
        match self {
            Self::Guaranteed => matches!(kind, 2 | 3),
            Self::DifficultyThreshold => kind != 2,
        }
    }
}

/// The three branches of the native promotion threshold at RVA 0x1114750.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DropPromotion {
    RarityDefault,
    Adjusted {
        add_source_bonus: bool,
        playthrough_multiplier: f32,
    },
    Override(u32),
}

impl DropPromotion {
    /// Decode the drop context's flags (+0x08) and override (+0x0C). The
    /// multiplier is required when the original reads the difficulty table.
    pub fn from_native_flags(
        flags: u32,
        override_threshold: u32,
        playthrough_multiplier: Option<f32>,
    ) -> Option<Self> {
        if flags & !7 != 0 {
            return None;
        }
        if flags & 4 != 0 {
            return Some(Self::Override(override_threshold));
        }
        if flags == 0 {
            return Some(Self::RarityDefault);
        }
        let multiplier = if flags & 1 != 0 {
            playthrough_multiplier.filter(|value| value.is_finite() && *value >= 0.0)?
        } else {
            1.0
        };
        Some(Self::Adjusted {
            add_source_bonus: flags & 2 != 0,
            playthrough_multiplier: multiplier,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum AffixSource {
    AwardOrForge,
    Drop(DropAffixContext),
}

impl AffixSource {
    fn environment(self) -> EffectEnvironment {
        match self {
            Self::AwardOrForge => EffectEnvironment::Standard,
            Self::Drop(context) => context.environment,
        }
    }

    fn area_selector(self) -> u32 {
        match self {
            Self::AwardOrForge => 0,
            Self::Drop(context) => context.area_selector,
        }
    }

    fn promotion_threshold(
        self,
        default_percent: f32,
        index: &EffectTableIndex,
    ) -> Result<u32, EffectError> {
        let promotion = match self {
            Self::AwardOrForge => DropPromotion::RarityDefault,
            Self::Drop(context) => context.promotion,
        };
        let adjusted_percent = match promotion {
            DropPromotion::RarityDefault => default_percent,
            DropPromotion::Adjusted {
                add_source_bonus,
                playthrough_multiplier,
            } => {
                let bonus = if add_source_bonus {
                    let row = index.optional_multiplier_row(0xA0D5)?;
                    row.base_value as f32 * row.multiplier
                } else {
                    0.0
                };
                (default_percent + bonus) * playthrough_multiplier
            }
            DropPromotion::Override(threshold) => return Ok(threshold),
        };
        Ok((adjusted_percent * 100.0) as u32)
    }
}

/// Confirmed inputs to the native soul-core replacement candidate pool.
/// The candidate lottery runs against the record before the replacement.
#[derive(Clone, Copy)]
pub struct SoulCoreReplacement<'a> {
    pub record: &'a [u8],
    pub slot: usize,
    pub player: PlayerState,
    pub environment: EffectEnvironment,
    /// Groups whose player entries pass RVA 0x216F320.
    pub unlocked_groups: &'a [u16],
}

/// A reroll candidate in the order in which the original game offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoulCoreOffer {
    pub effect_id: u16,
    pub roll: u8,
}

#[derive(Clone, Copy)]
struct SoulCoreOfferCandidate {
    effect_id: u16,
    group: u16,
    weight: u32,
}

/// One entry the generator leaves in the item descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneratedEntry {
    pub effect_id: u32,
    pub roll: u8,
    /// `+0x0D`: category in the low six bits, `0x40` fixed, `0x80` marked.
    pub marker: u8,
    /// `+0x0E`: `1` set, `2` grace, `4` star, `8` marked, `0x20` soul-core mark.
    pub flags: u8,
}

impl GeneratedEntry {
    pub const EMPTY: Self = Self {
        effect_id: EMPTY_ENTRY,
        roll: 0,
        marker: 0,
        flags: 0,
    };

    fn category(&self) -> u16 {
        u16::from(self.marker & 0x3F)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GenerationError {
    UnknownItem(u16),
    /// Scrolls use the scroll generator.
    NotEquipment(u16),
    UnsupportedRarity(u8),
    UnsupportedDifficulty(u8),
    /// A restricted accessory requires live skill inputs.
    RestrictedSkillPool(u16),
    /// Only weapon and armor item modes enter the smith's forge generator.
    NotForgeable(u16),
    /// The hell conversion never picks this item.
    NotHellCapable(u16),
    /// The hell conversion gives this player state another rarity.
    UnsupportedHellRarity(u8),
    Table(EffectError),
}

impl From<EffectError> for GenerationError {
    fn from(error: EffectError) -> Self {
        Self::Table(error)
    }
}

#[derive(Debug, Clone, Copy)]
struct Group {
    key: u16,
    skill_key: u16,
    category: u16,
    masks: [u32; 2],
    /// Group `+0x08`: sorts the entry after random ones (grace, set).
    trailing: bool,
    smith_disabled: bool,
    smith_manual_cost: u32,
}

impl Group {
    fn affix(self) -> crate::equipment_constraints::AffixKey {
        crate::equipment_constraints::AffixKey {
            group: self.key,
            category: self.category,
            masks: self.masks,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RandomDrawPhase {
    PreferredCategory,
    Fallback,
}

/// The append call reuses the existing physical entries. The local group list
/// starts empty for both passes, while category budgets charge every old entry.
enum AffixPass {
    Fresh,
    Append([GeneratedEntry; 7]),
}

/// The tables the generator reads, indexed once.
pub struct EquipmentGenerator<'a> {
    resource: &'a EffectResourceBytes,
    index: &'a EffectTableIndex,
    items: HashMap<u16, usize>,
    effects: HashMap<u16, usize>,
    groups: HashMap<u16, Group>,
    count_multipliers: HashMap<u32, usize>,
}

impl<'a> EquipmentGenerator<'a> {
    pub fn new(resource: &'a EffectResourceBytes, index: &'a EffectTableIndex) -> Self {
        let mut items = HashMap::new();
        for row in 0..resource.item.row_count() {
            let raw = resource.item.row(row).unwrap_or_default();
            items.entry(u16_at(raw, 0x152)).or_insert(row);
        }
        let mut effects = HashMap::new();
        // Row 0 is never visited by the game's loops.
        for row in 1..resource.effect.row_count() {
            let raw = resource.effect.row(row).unwrap_or_default();
            effects.entry(u16_at(raw, 0)).or_insert(row);
        }
        let mut groups = HashMap::new();
        for row in 0..resource.effect_group.row_count() {
            let raw = resource.effect_group.row(row).unwrap_or_default();
            groups.entry(u16_at(raw, 0x0C)).or_insert(Group {
                key: u16_at(raw, 0x0C),
                skill_key: u16_at(raw, 0x14),
                category: u16_at(raw, 0x24),
                masks: [u32_at(raw, 0x54), u32_at(raw, 0x58)],
                trailing: u32_at(raw, 0x08) != 0,
                smith_disabled: raw[0x6D] == 1,
                smith_manual_cost: u32_at(raw, 0x68),
            });
        }
        let mut count_multipliers = HashMap::new();
        for row in 0..resource.category_count_multiplier.row_count() {
            let raw = resource
                .category_count_multiplier
                .row(row)
                .unwrap_or_default();
            count_multipliers.entry(u32_at(raw, 0x1C)).or_insert(row);
        }
        Self {
            resource,
            index,
            items,
            effects,
            groups,
            count_multipliers,
        }
    }

    fn item_row(&self, item_id: u16) -> Option<&'a [u8]> {
        self.items
            .get(&item_id)
            .and_then(|row| self.resource.item.row(*row))
    }

    /// Content required by the installed item row, including the two expansion
    /// weapon families. An unmapped index cannot witness an equipment origin.
    pub fn content_requirement(&self, item_id: u16) -> Option<RewardEdition> {
        let row = self.item_row(item_id)?;
        let mut edition = match row[0x185] {
            0x40 => RewardEdition::BASE,
            id @ (0..=5 | 7..=11) => RewardEdition(1 << id),
            _ => return None,
        };
        let expansion_weapon = row[0x182] == 1 && matches!(u32_at(row, 0x58), 0x1302 | 0x33C9);
        if row[0x186] != 0 || row[0x189] != 0 || expansion_weapon {
            edition.0 |= RewardEdition::DLC8.0;
        }
        Some(edition)
    }

    /// Positive-weight candidates of the standard 0x3D99 selector with an
    /// active F985 weapon or armor preference. Selection level belongs to
    /// the source actor or mission, independently of the stored item level.
    pub fn scroll_reward_candidate(
        &self,
        item_id: u16,
        player: PlayerState,
        selection_level: i32,
        acquired: bool,
    ) -> Option<(u8, RewardEdition)> {
        self.enemy_pool_candidate(item_id, player, selection_level, acquired, 4)
    }

    pub fn enemy_pool_candidate(
        &self,
        item_id: u16,
        player: PlayerState,
        selection_level: i32,
        acquired: bool,
        rarity: u8,
    ) -> Option<(u8, RewardEdition)> {
        let row = self.item_row(item_id)?;
        let item_flags = u32_at(row, 0xB0);
        let world_flags = u32_at(row, 0x84);
        // 0x9FDBF0 shares a level range for R4 and R5.
        let column = 0x164 + 4 * usize::from(rarity.min(4));
        let minimum_level = i32::from(i16::from_le_bytes([row[column], row[column + 1]]));
        let minimum_progress = i32::from_le_bytes(row[0x104..0x108].try_into().ok()?);
        // The optional node+0x12 and extra content-count guards do not occur
        // on the 1,501 equipment rows. Four named campaign items use other modes.
        if !matches!(player.type_class, 3 | 4)
            || rarity > 5
            || item_flags & 1 == 0
            || world_flags & 0xC0 != 0x80
            || (item_flags & 0x20 != 0 && !acquired)
            || row[0x108] & 0x80 != 0
            || minimum_progress > 0 && minimum_progress as u32 > player.progress[3]
            || minimum_level == 0
            || minimum_level > selection_level
            || row[0x187] != 0
            || row[0x188] != 0
            || row[0x18A] != 0
        {
            return None;
        }
        // Original manager+0x300 (member 992) and 0x1112400 use the
        // indices below as the F985 subtype, with a separate DLC test for 15/16.
        const MELEE: [u32; 16] = [
            0x1909, 0x6E73, 0x5095, 0x1C17, 0x2D3F, 0x72B1, 0x5E1B, 0x027C, 0x0D2F, 0x17D6, 0x04E6,
            0x5FFF, 0x5455, 0x2552, 0x1302, 0x33C9,
        ];
        const ARMOR: [u32; 5] = [0x0DF9, 0x2B2F, 0x07B7, 0x403B, 0x09A9];
        let subtype = match row[0x182] {
            1 => 1 + MELEE.iter().position(|&key| key == u32_at(row, 0x58))? as u8,
            // Ranged manager+0x340/member 57 has three enabled type keys.
            2 if matches!(u32_at(row, 0x5C), 0xE9EE | 0xC048 | 0xC745) => 17,
            3 if u32_at(row, 0x60) == 0x2D32 => 23,
            3 => 18 + ARMOR.iter().position(|&key| key == u32_at(row, 0x60))? as u8,
            _ => return None,
        };
        Some((subtype, self.content_requirement(item_id)?))
    }

    /// Ordered inclusive item ticket for the level-561 secondary reward.
    /// At this curve point every admitted R4 row is above both its ideal
    /// and upper endpoint and has unit weight. The native first row owns 0.
    pub fn reward_ticket_561(
        &self,
        item_id: u16,
        subtype: u8,
        player: PlayerState,
        rarity: u8,
        acquired: impl Fn(u16) -> bool,
        licensed: impl Fn(RewardEdition) -> bool,
    ) -> Option<(u32, u32, u32)> {
        let pool = self.reward_pool_561(subtype, player, rarity, acquired, licensed)?;
        let i = u32::try_from(pool.iter().position(|&(key, _)| key == item_id)?).ok()?;
        let total = u32::try_from(pool.len()).ok()?;
        Some((if i == 0 { 0 } else { i + 1 }, i + 1, total))
    }

    /// Physical 0x3D99 order. The whole queue must see the same character
    /// discoveries and content permissions, including weapons other than the target.
    pub fn reward_pool_561(
        &self,
        subtype: u8,
        player: PlayerState,
        rarity: u8,
        acquired: impl Fn(u16) -> bool,
        licensed: impl Fn(RewardEdition) -> bool,
    ) -> Option<Vec<(u16, bool)>> {
        let mut pool = Vec::new();
        for row in self
            .resource
            .item
            .rows
            .chunks_exact(self.resource.item.row_size)
        {
            let key = u16_at(row, 0x152);
            let Some((kind, edition)) =
                self.enemy_pool_candidate(key, player, 561, acquired(key), rarity)
            else {
                continue;
            };
            if kind != subtype || !licensed(edition) {
                continue;
            }
            let lane = usize::from(rarity.min(4)) * 4;
            if i16::from_le_bytes([row[0x166 + lane], row[0x167 + lane]]) >= 561
                || i32::from_le_bytes(row[0x9c + lane..0xa0 + lane].try_into().ok()?) > 561
            {
                return None;
            }
            pool.push((
                key,
                matches!(row[0x182], 1 | 2) && u32_at(row, 0xb0) & 2 != 0,
            ));
        }
        (!pool.is_empty()).then_some(pool)
    }

    fn effect_row(&self, effect_id: u32) -> Option<&'a [u8]> {
        let id = u16::try_from(effect_id).ok()?;
        self.effects
            .get(&id)
            .and_then(|row| self.resource.effect.row(*row))
    }

    fn group_of(&self, effect_row: &[u8]) -> Option<Group> {
        self.groups.get(&u16_at(effect_row, 2)).copied()
    }

    /// The same table as prepare(), for matching named PC2 catalog rows.
    pub fn item_facets(&self, id: u16) -> Option<(u8, u32, u32, u16)> {
        let r = self.item_row(id)?;
        let mode = r[0x182];
        let subtype = match mode {
            1 => u32_at(r, 0x58),
            2 => u32_at(r, 0x5c),
            3 => u32_at(r, 0x60),
            _ => 0,
        };
        Some((mode, subtype, u32_at(r, 0xb0) & 0x1800, u16_at(r, 0x154)))
    }

    /// Whether the item exists and generation supports it (not a scroll).
    pub fn supports(&self, item_id: u16) -> bool {
        self.item_row(item_id)
            .is_some_and(|row| row[0x182] != SCROLL_MODE)
    }

    /// Whether the hell conversion (+0x2285E58) may pick this item: item
    /// mode 1 or 2 and item flag `+0xB0` bit 0x02.
    pub fn hell_capable(&self, item_id: u16) -> bool {
        self.item_row(item_id)
            .is_some_and(|row| matches!(row[0x182], 1 | 2) && u32_at(row, 0xB0) & 2 != 0)
    }

    /// Whether the effect is one only the hell conversion draws.
    pub fn is_hell_effect(&self, effect_id: u32) -> bool {
        self.effect_row(effect_id)
            .is_some_and(|row| u32_at(row, 0x1C) & HELL_EFFECT_FLAG != 0)
    }

    /// The rarities a hell weapon converted in this player state can have.
    ///
    /// +0x9F070C(4) takes the highest rarity up to 4 whose progress gate
    /// (rarity row `+0x10`) the player has met, and turns 4 into 3 unless a
    /// player flag (+0x284944(0x7F)) is set; the flag is not modeled, so 3
    /// stays possible wherever 4 is.
    pub fn hell_rarities(&self, state: PlayerState) -> Vec<u8> {
        let gated = (1..=HELL_RARITY)
            .rev()
            .find(|rarity| {
                self.resource
                    .rarity_roll
                    .row(usize::from(*rarity))
                    .is_some_and(|row| {
                        let gate = u32_at(row, 0x10);
                        i64::from(gate) <= i64::from(state.progress[progress_bucket(gate)])
                    })
            })
            .unwrap_or(0);
        if gated == HELL_RARITY {
            vec![3, HELL_RARITY]
        } else {
            vec![gated]
        }
    }

    /// Everything about one item, rarity and player state that does not
    /// depend on the seed, ready for many seeds.
    pub fn prepare(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
    ) -> Result<PreparedItem<'_, 'a>, GenerationError> {
        self.prepare_with(
            item_id,
            rarity,
            state,
            AffixSource::AwardOrForge,
            false,
            None,
        )
    }

    /// Generate a fresh reward using the admitted installed kind-two skill keys
    /// (the union of learned and eligible skills) for the marked accessory slot.
    pub fn prepare_reward_with_skills(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
        admitted_skills: &BTreeSet<u16>,
    ) -> Result<PreparedItem<'_, 'a>, GenerationError> {
        self.prepare_with(
            item_id,
            rarity,
            state,
            AffixSource::AwardOrForge,
            false,
            Some(admitted_skills),
        )
    }

    /// Project the initial grace draw for a fresh skill-restricted accessory.
    /// The later random slots need live inputs and are outside this projection.
    pub fn restricted_accessory_grace_lottery(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
    ) -> Option<RewardGraceLottery> {
        let item = self.item_row(item_id)?;
        let slot =
            RandomSlot::for_item(u32_at(item, 0x60), u32_at(item, 0xB0), u16_at(item, 0x15C));
        if slot != RandomSlot::SkillRestricted
            || u16_at(item, 0x154) != 0
            || !(4..=5).contains(&rarity)
            || !(1..=5).contains(&state.type_class)
        {
            return None;
        }
        Some(RewardGraceLottery(self.grace_weights(state, rarity)))
    }

    fn grace_weights(&self, state: PlayerState, rarity: u8) -> Vec<(u32, u32)> {
        (1..self.resource.effect.row_count())
            .filter_map(|row| self.resource.effect.row(row))
            .filter(|raw| u32_at(raw, 0x1C) & crate::effect::GRACE_EFFECT_FLAG != 0)
            .filter_map(|raw| {
                let weight = (base_weight(raw, state, rarity, 0) * 1000.0) as u32;
                (weight != 0).then(|| (u32::from(u16_at(raw, 0)), weight))
            })
            .collect()
    }

    /// The smith calls the same lottery with default affix inputs, for modes 1 through 3.
    pub fn prepare_forge(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
    ) -> Result<PreparedItem<'_, 'a>, GenerationError> {
        if self
            .item_row(item_id)
            .is_some_and(|row| !matches!(row[0x182], 1..=3))
        {
            return Err(GenerationError::NotForgeable(item_id));
        }
        self.prepare(item_id, rarity, state)
    }

    /// Replay the lottery for a drop whose source inputs are known.
    /// This does not infer the source or runtime state from an owned record.
    pub fn prepare_drop(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
        context: DropAffixContext,
    ) -> Result<PreparedItem<'_, 'a>, GenerationError> {
        self.prepare_with(
            item_id,
            rarity,
            state,
            AffixSource::Drop(context),
            false,
            None,
        )
    }

    /// Replay the drop with a known player grace preference at RVA 0x5577BC.
    pub fn prepare_drop_with_grace_preference(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
        context: DropAffixContext,
        preference: DropGracePreference,
    ) -> Result<PreparedItem<'_, 'a>, GenerationError> {
        let mut prepared = self.prepare_drop(item_id, rarity, state, context)?;
        prepared.bind_drop_grace(preference);
        Ok(prepared)
    }

    /// The same for a hell weapon: what `convert_to_hell` regenerates from
    /// the dropped weapon's seed at a rarity [`Self::hell_rarities`] allows.
    pub fn prepare_hell(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
    ) -> Result<PreparedItem<'_, 'a>, GenerationError> {
        self.prepare_hell_with(item_id, rarity, state, AffixSource::AwardOrForge)
    }

    /// Replay a conversion with source flags supplied by its caller.
    pub fn prepare_hell_drop(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
        environment: EffectEnvironment,
        promotion: DropPromotion,
    ) -> Result<PreparedItem<'_, 'a>, GenerationError> {
        let context = DropAffixContext {
            area_selector: 0,
            environment,
            promotion,
        };
        self.prepare_hell_with(item_id, rarity, state, AffixSource::Drop(context))
    }

    fn prepare_hell_with(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
        source: AffixSource,
    ) -> Result<PreparedItem<'_, 'a>, GenerationError> {
        if self.item_row(item_id).is_some() && !self.hell_capable(item_id) {
            return Err(GenerationError::NotHellCapable(item_id));
        }
        if (1..=5).contains(&state.type_class) && !self.hell_rarities(state).contains(&rarity) {
            return Err(GenerationError::UnsupportedHellRarity(rarity));
        }
        self.prepare_with(item_id, rarity, state, source, true, None)
    }

    /// Eligible rows before the five-option weighted draw at RVA 0x20CC724.
    /// Returns None when the source slot or original record cannot be bound.
    pub fn soul_core_replacement_pool(
        &self,
        request: SoulCoreReplacement<'_>,
    ) -> Option<Vec<WeightedEffectCandidate>> {
        Some(
            self.build_soul_core_offer_pool(request)?
                .into_iter()
                .map(|candidate| WeightedEffectCandidate {
                    effect_id: candidate.effect_id,
                    weight: i64::from(candidate.weight),
                })
                .collect(),
        )
    }

    /// Replay the original weighted draw from the pre-reroll record.
    pub fn soul_core_replacement_offers(
        &self,
        request: SoulCoreReplacement<'_>,
    ) -> Option<Vec<SoulCoreOffer>> {
        let record: &[u8; GENERATED_RECORD_BYTES] = request.record.try_into().ok()?;
        let rarity = self.resource.rarity_roll.row(usize::from(record[0x30]))?;
        let pool = self.build_soul_core_offer_pool(request)?;
        Some(draw_soul_core_offers(
            pool,
            u32_at(record, 0x20),
            u16_at(record, 0x0C),
            rarity,
        ))
    }

    /// Apply a paid 0x20C92B8 commit to the selected physical slot. Its group,
    /// category and displayed value are normalized. The slot's star marker survives.
    pub fn soul_core_commit(
        &self,
        request: SoulCoreReplacement<'_>,
        choice: SoulCoreOffer,
    ) -> Option<[u8; GENERATED_RECORD_BYTES]> {
        if request.slot >= 7 {
            return None;
        }
        let at = 0x34 + request.slot * 0x18;
        self.soul_core_successors(request)
            .into_iter()
            .find(|record| {
                u32_at(record, at + 4) == u32::from(choice.effect_id)
                    && record[at + 12] == choice.roll
            })
    }

    /// All outgoing paid-commit transitions from the actual ordered menu.
    pub fn soul_core_successors(
        &self,
        request: SoulCoreReplacement<'_>,
    ) -> Vec<[u8; GENERATED_RECORD_BYTES]> {
        let Ok(before) = <&[u8; GENERATED_RECORD_BYTES]>::try_from(request.record) else {
            return vec![];
        };
        let Some(offers) = self.soul_core_replacement_offers(request) else {
            return vec![];
        };
        offers
            .into_iter()
            .filter_map(|choice| {
                let mut after = *before;
                self.normalize_replacement(
                    &mut after,
                    request.slot,
                    choice.effect_id,
                    choice.roll,
                )?;
                let count = u16_at(before, 12).wrapping_add(1);
                after[12..14].copy_from_slice(&count.to_le_bytes());
                Some(after)
            })
            .collect()
    }

    /// Writer 0x5515D4 normalizes the selected affix while preserving its role.
    fn normalize_replacement(
        &self,
        after: &mut [u8; GENERATED_RECORD_BYTES],
        slot: usize,
        id: u16,
        roll: u8,
    ) -> Option<()> {
        let row = self.effect_row(u32::from(id))?;
        let group = self.group_of(row)?;
        let item = self.item_row(u16_at(after, 0))?;
        let secondary = item[0x182] == 3 && u32_at(item, 0x60) == SECONDARY_VALUE_KIND;
        let value = crate::equipment::equipment_effect_value(
            self.index,
            u32::from(id),
            roll,
            equipment_value_level(u16_at(after, 6), after[0x30]),
            secondary,
        )
        .ok()?;
        let at = 0x34 + 0x18 * slot;
        after[at..at + 2].copy_from_slice(&group.key.to_le_bytes());
        after[at + 4..at + 8].copy_from_slice(&u32::from(id).to_le_bytes());
        after[at + 8..at + 12].copy_from_slice(&value.to_le_bytes());
        after[at + 12] = roll;
        after[at + 13] = (after[at + 13] & 0xC0) | (group.category as u8 & 0x3F);
        Some(())
    }

    fn build_soul_core_offer_pool(
        &self,
        request: SoulCoreReplacement<'_>,
    ) -> Option<Vec<SoulCoreOfferCandidate>> {
        let record: &[u8; GENERATED_RECORD_BYTES] = request.record.try_into().ok()?;
        if request.slot >= 7 {
            return None;
        }
        let item_id = u16_at(record, 0);
        let item = self.item_row(item_id)?;
        if item[0x182] != SOUL_CORE_MODE {
            return None;
        }
        let rarity = record[0x30];
        let prepared = self.prepare(item_id, rarity, request.player).ok()?;
        let effect_ids = std::array::from_fn::<_, 7, _>(|slot| u32_at(record, 0x38 + slot * 0x18));
        let old_id = effect_ids[request.slot];
        if old_id == EMPTY_ENTRY
            || [0x158, 0x15A]
                .into_iter()
                .any(|offset| u32::from(u16_at(item, offset)) == old_id)
        {
            return None;
        }
        let old_group = self.group_of(self.effect_row(old_id)?)?.key;
        let mut state = AffixState::new(prepared.caps.map(|cap| Some(u16::from(cap))));
        for (slot, id) in effect_ids.into_iter().enumerate() {
            if slot == request.slot || id == EMPTY_ENTRY {
                continue;
            }
            let group = self.group_of(self.effect_row(id)?)?;
            if group.key != 0 {
                state.observe_group(slot, Placement::Random, group.affix());
                state.consume_category(slot, Placement::Random, group.category);
            }
        }
        let column = usize::from(u16_at(item, 0x15C));
        let item_flags = u32_at(item, 0xB0);
        let mut candidates = Vec::new();
        for row in self
            .resource
            .effect
            .rows
            .chunks(self.resource.effect.row_size)
            .skip(1)
        {
            let flags = u32_at(row, 0x1C);
            if !request.environment.allows(flags, item_flags) {
                continue;
            }
            let Some(group) = self.group_of(row) else {
                continue;
            };
            if group.key == 0
                || group.key == old_group
                || !replacement_flags_allow(flags, request.unlocked_groups.contains(&group.key))
                || !state.check(Placement::Random, group.affix()).allowed()
            {
                continue;
            }
            let slot_weight = if column < 0x40 {
                u16_at(row, 0x58 + 2 * column)
            } else {
                0
            };
            let weight = (f32::from(slot_weight)
                * 100.0
                * base_weight(row, request.player, rarity, 0)) as u32;
            if weight != 0 {
                candidates.push(SoulCoreOfferCandidate {
                    effect_id: u16_at(row, 0),
                    group: group.key,
                    weight,
                });
            }
        }
        Some(candidates)
    }

    fn prepare_with(
        &self,
        item_id: u16,
        rarity: u8,
        state: PlayerState,
        source: AffixSource,
        hell: bool,
        admitted_skills: Option<&BTreeSet<u16>>,
    ) -> Result<PreparedItem<'_, 'a>, GenerationError> {
        let item = self
            .item_row(item_id)
            .ok_or(GenerationError::UnknownItem(item_id))?;
        let mode = item[0x182];
        if mode == SCROLL_MODE {
            return Err(GenerationError::NotEquipment(item_id));
        }
        if rarity > 5 {
            return Err(GenerationError::UnsupportedRarity(rarity));
        }
        if !(1..=5).contains(&state.type_class) {
            return Err(GenerationError::UnsupportedDifficulty(state.type_class));
        }
        let rarity_row = self
            .resource
            .rarity_roll
            .row(usize::from(rarity))
            .ok_or(GenerationError::UnsupportedRarity(rarity))?;
        let soul_core = mode == SOUL_CORE_MODE;
        let column = capacity_column(item);
        let mut categories = Vec::new();
        let mut caps = [0u8; 32];
        let mut max_key = 0usize;
        for row in 0..self.resource.category.row_count() {
            let raw = self.resource.category.row(row).unwrap_or_default();
            let key = u16_at(raw, 8);
            let rarity_cap = u16_at(raw, 0x18 + 2 * usize::from(rarity));
            let column_cap = u16_at(raw, 0x24 + 6 * column + 2);
            let cap = rarity_cap.min(column_cap);
            if usize::from(key) < caps.len() {
                caps[usize::from(key)] =
                    crate::effect::effective_category_capacity(key, rarity_cap, column_cap) as u8;
            }
            max_key = max_key.max(usize::from(key));
            let multipliers = self
                .count_multipliers
                .get(&u32::from(u16_at(raw, 0x24 + 6 * column + 4)))
                .and_then(|row| self.resource.category_count_multiplier.row(*row))
                .map(|row| std::array::from_fn(|index| f32_at(row, 4 * index)));
            categories.push(CategoryChoice {
                key,
                cap,
                weight: u16_at(raw, 0x24 + 6 * column),
                multipliers,
            });
        }
        let item_flags = u32_at(item, 0xB0);
        let item_column = u16_at(item, 0x15C);
        let skill_slot = RandomSlot::for_item(u32_at(item, 0x60), item_flags, item_column)
            == RandomSlot::SkillRestricted;
        if skill_slot && admitted_skills.is_none() {
            return Err(GenerationError::RestrictedSkillPool(item_id));
        }
        let admitted_skills = admitted_skills.filter(|_| skill_slot);
        let weight_column = usize::from(item_column);
        let environment = source.environment();
        let source_weight = |row: &[u8]| base_weight(row, state, rarity, source.area_selector());
        let mut pool = Vec::new();
        let mut skill_pool = Vec::new();
        let mut hell_pool = Vec::new();
        for row in 1..self.resource.effect.row_count() {
            let raw = self.resource.effect.row(row).unwrap_or_default();
            let flags = u32_at(raw, 0x1C);
            let Some(group) = self.group_of(raw) else {
                continue;
            };
            // +0x5582EB: no category cap or weight column, only the base weight.
            if hell && flags & HELL_EFFECT_FLAG != 0 && environment.allows(flags, item_flags) {
                let weight = (source_weight(raw) * 100.0) as u32;
                if weight != 0 {
                    hell_pool.push(Candidate {
                        effect_id: u16_at(raw, 0),
                        group,
                        star: false,
                        weight,
                    });
                }
            }
            if group.category >= 32 || !environment.allows(flags, item_flags) {
                continue;
            }
            let base_weight = source_weight(raw);
            let candidate = |column| {
                let slot = if column < 0x40 {
                    u16_at(raw, 0x58 + 2 * column)
                } else {
                    0
                };
                let weight = (f32::from(slot) * 100.0 * base_weight) as u32;
                (weight != 0).then(|| Candidate {
                    effect_id: u16_at(raw, 0),
                    group,
                    star: u32_at(raw, 0x20) & 8 != 0,
                    weight,
                })
            };
            pool.extend(candidate(weight_column));
            if group.skill_key != 0
                && admitted_skills.is_some_and(|keys| keys.contains(&group.skill_key))
            {
                skill_pool.extend(candidate(RandomSlot::SkillRestricted.weight_column()));
            }
        }
        let mut innates = Vec::new();
        let innate_count = if soul_core {
            u32_at(rarity_row, 0x38)
        } else {
            2
        };
        for (position, offset) in [0x158usize, 0x15A].into_iter().enumerate() {
            if position as u32 >= innate_count {
                break;
            }
            let id = u16_at(item, offset);
            if id != 0 {
                let group = self
                    .effect_row(u32::from(id))
                    .map(|row| (row, self.group_of(row)));
                innates.push((position, id, group.map(|(_, group)| group)));
            }
        }
        let set_effect = u16_at(item, 0x154);
        let special_group = if set_effect != 0 {
            self.effect_row(u32::from(set_effect))
                .and_then(|row| self.group_of(row))
        } else {
            None
        };
        let promotion = if soul_core {
            (0x54, 0xD8)
        } else {
            (0x50, 0xD4)
        };
        Ok(PreparedItem {
            generator: self,
            item_id,
            item,
            rarity,
            state,
            soul_core,
            rarity_row,
            slot_count: u32_at(rarity_row, if soul_core { 0x40 } else { 0x34 }),
            marked: u32_at(rarity_row, if soul_core { 0x3C } else { 0x28 }),
            maybe_marked: if soul_core {
                0
            } else {
                u32_at(rarity_row, 0x2C)
            },
            marker_percent: u32_at(rarity_row, 0x5C),
            promotion_trials: u32_at(rarity_row, promotion.0),
            promotion_threshold: source
                .promotion_threshold(f32_at(rarity_row, promotion.1), self.index)?,
            environment,
            categories,
            count_slots: max_key + 1,
            caps,
            pool,
            skill_slot,
            skill_pool,
            graces: RewardGraceLottery(self.grace_weights(state, rarity)),
            grace_preference: None,
            area_selector: source.area_selector(),
            innates,
            set_effect,
            special_group,
            hell_pool: hell.then_some(hell_pool),
        })
    }
}

/// +0x5591E8: which progress counter an effect or rarity gate reads.
fn progress_bucket(gate: u32) -> usize {
    match gate {
        0..=0x1B57 => 0,
        0x1B58..=0x1F3F => 1,
        0x1F40..=0x2327 => 2,
        _ => 3,
    }
}

/// +0x2FAB8C: the category-table column of the item's kind.
pub(crate) fn capacity_column(item: &[u8]) -> usize {
    match item[0x182] {
        1 => 0,
        2 => 1,
        3 => match u32_at(item, 0x60) {
            0x7B7 => 4,
            0x9A9 => 6,
            0xDF9 => 2,
            0x2B2F => 3,
            0x2D32 => crate::effect::ACCESSORY_CATEGORY_COLUMN,
            0x403B => 5,
            _ => 0,
        },
        9 => 8,
        0x12 => 9,
        _ => 0,
    }
}

/// The float +0x558F3C and +0x5590E0 share: progress gate x difficulty x
/// rarity x (difficulty 5 only) area multiplier, in the game's order.
fn base_weight(effect: &[u8], state: PlayerState, rarity: u8, area: u32) -> f32 {
    let gate = u16_at(effect, 0x54);
    let bucket = progress_bucket(u32::from(gate));
    let mut weight = if state.progress[bucket] >= u32::from(gate) {
        1.0f32
    } else {
        0.0
    };
    let kind = match state.type_class {
        3 => 0x48,
        4 => 0x4C,
        5 => 0x50,
        _ => 0x44,
    };
    weight *= f32_at(effect, kind);
    weight *= f32_at(effect, 0x28 + 4 * usize::from(rarity));
    if state.type_class >= 5 && u16_at(effect, 0x56) != 0 {
        // Game params 0x415 and 0xA6D1.
        weight *= if area == u32::from(u16_at(effect, 0x56)) {
            2.0
        } else {
            AREA_OTHER_MULTIPLIER
        };
    }
    weight
}

struct CategoryChoice {
    key: u16,
    cap: u16,
    weight: u16,
    multipliers: Option<[f32; 7]>,
}

#[derive(Clone, Copy)]
struct Candidate {
    effect_id: u16,
    group: Group,
    star: bool,
    weight: u32,
}

fn next_float(rng: &mut LcgStream) -> f32 {
    f32::from(rng.u16()) * (1.0 / 65536.0)
}

fn draw(rng: &mut LcgStream, count: u32) -> u32 {
    random_int(rng, count).unwrap_or(0)
}

/// +0x623660(0, total) over the weights in order; `None` when nothing fits.
fn lottery(rng: &mut LcgStream, weights: impl Iterator<Item = u32> + Clone) -> Option<usize> {
    let total = weights.clone().fold(0u32, u32::wrapping_add);
    let mut ticket = if total > 0 {
        draw(rng, total.wrapping_add(1))
    } else {
        0
    };
    for (position, weight) in weights.enumerate() {
        if ticket <= weight {
            return Some(position);
        }
        ticket -= weight;
    }
    None
}

fn roll_for_rarity(rarity_row: &[u8], rng: &mut LcgStream) -> u8 {
    let low = u32_at(rarity_row, 0x1C);
    let high = u32_at(rarity_row, 0x20);
    if low >= high {
        return high as u8;
    }
    let first = draw(rng, 46);
    let second = draw(rng, 46);
    let lottery = first + second + if first == second { 10 } else { 0 };
    ((high - low) as f32 * lottery as f32 / 100.0 + low as f32) as u32 as u8
}

fn draw_soul_core_offers(
    mut remaining: Vec<SoulCoreOfferCandidate>,
    seed_word: u32,
    reroll_count: u16,
    rarity: &[u8],
) -> Vec<SoulCoreOffer> {
    let mut rng = LcgStream::new(seed_word.wrapping_add(u32::from(reroll_count)));
    // The native routine advances once before drawing the first offer.
    draw(&mut rng, SEED_COUNT);
    let mut offers = Vec::with_capacity(MAX_SOUL_CORE_OFFERS);
    for _ in 0..MAX_SOUL_CORE_OFFERS {
        let Some(position) = lottery(&mut rng, remaining.iter().map(|row| row.weight)) else {
            break;
        };
        let selected = &remaining[position];
        offers.push(SoulCoreOffer {
            effect_id: selected.effect_id,
            roll: roll_for_rarity(rarity, &mut rng),
        });
        let group = selected.group;
        remaining.retain(|candidate| candidate.group != group);
    }
    offers
}

/// One item at one rarity for one player state.
pub struct RewardGraceLottery(Vec<(u32, u32)>);

impl RewardGraceLottery {
    pub fn draw_for_seed(&self, seed: u16) -> Option<u32> {
        self.draw(&mut LcgStream::new(u32::from(seed) << 16 | 1))
    }

    fn draw(&self, rng: &mut LcgStream) -> Option<u32> {
        lottery(rng, self.0.iter().map(|grace| grace.1)).map(|position| self.0[position].0)
    }
}

pub struct PreparedItem<'g, 'a> {
    generator: &'g EquipmentGenerator<'a>,
    item_id: u16,
    item: &'a [u8],
    rarity: u8,
    state: PlayerState,
    soul_core: bool,
    rarity_row: &'a [u8],
    slot_count: u32,
    marked: u32,
    maybe_marked: u32,
    marker_percent: u32,
    promotion_trials: u32,
    promotion_threshold: u32,
    environment: EffectEnvironment,
    categories: Vec<CategoryChoice>,
    count_slots: usize,
    caps: [u8; 32],
    pool: Vec<Candidate>,
    skill_slot: bool,
    skill_pool: Vec<Candidate>,
    graces: RewardGraceLottery,
    grace_preference: Option<DropGracePreference>,
    area_selector: u32,
    /// `(position, effect id, row's group)` of item `+0x158` (0) and `+0x15A` (1).
    innates: Vec<(usize, u16, Option<Option<Group>>)>,
    set_effect: u16,
    special_group: Option<Group>,
    /// Hell-only effects in row order when this is a hell conversion.
    hell_pool: Option<Vec<Candidate>>,
}

impl PreparedItem<'_, '_> {
    /// Conservative support for a fresh reward. Promotion changes the draw
    /// lane, and final exchange only permutes slots. Never use display pools.
    pub fn possible_effects(&self) -> impl Iterator<Item = u32> + '_ {
        self.pool
            .iter()
            .chain(&self.skill_pool)
            .chain(self.hell_pool.iter().flatten())
            .map(|c| u32::from(c.effect_id))
            .chain(self.innates.iter().map(|(_, id, _)| u32::from(*id)))
            .chain((self.set_effect != 0).then_some(u32::from(self.set_effect)))
            .chain(self.possible_graces())
    }
    pub fn possible_graces(&self) -> impl Iterator<Item = u32> + '_ {
        self.graces
            .0
            .iter()
            .filter(|_| self.set_effect == 0 && self.rarity >= 4 && !self.soul_core)
            .map(|(id, _)| *id)
    }

    pub fn item_id(&self) -> u16 {
        self.item_id
    }

    pub fn rarity(&self) -> u8 {
        self.rarity
    }

    /// Whether this generates a hell weapon.
    pub fn hell(&self) -> bool {
        self.hell_pool.is_some()
    }

    fn group_of_entry(&self, entry: &GeneratedEntry) -> Option<Group> {
        if entry.effect_id == EMPTY_ENTRY {
            return None;
        }
        self.generator
            .effect_row(entry.effect_id)
            .and_then(|row| self.generator.group_of(row))
    }

    /// +0x2F9AB4.
    fn allocate_categories(
        &self,
        rng: &mut LcgStream,
        entries: &mut [GeneratedEntry; 7],
        count: usize,
        counts: &mut Vec<u32>,
    ) {
        counts.clear();
        counts.resize(self.count_slots.max(64), 0);
        for entry in entries.iter_mut().take(count) {
            let Some(group) = self.group_of_entry(entry) else {
                continue;
            };
            entry.marker = (entry.marker & 0xC0) | (group.category as u8 & 0x3F);
            if entry.flags & 3 == 0 {
                counts[usize::from(group.category)] += 1;
            }
        }
        for entry in entries.iter_mut().take(count) {
            if entry.effect_id != EMPTY_ENTRY {
                continue;
            }
            if entry.flags & SKILL_SLOT_FLAG != 0 {
                entry.marker = (entry.marker & 0xC0) | SKILL_SLOT_CATEGORY;
                counts[usize::from(SKILL_SLOT_CATEGORY)] += 1;
                continue;
            }
            let mut keys = Vec::with_capacity(self.categories.len());
            let mut weights = Vec::with_capacity(self.categories.len());
            for category in &self.categories {
                let current = counts[usize::from(category.key)];
                if u32::from(category.cap) <= current {
                    continue;
                }
                let multiplier = category.multipliers.map_or(1.0, |values| {
                    values[if current < 7 { current as usize } else { 0 }]
                });
                keys.push(category.key);
                weights.push((f32::from(category.weight) * multiplier) as u32);
            }
            if let Some(position) = lottery(rng, weights.iter().copied()) {
                let key = keys[position];
                entry.marker = (entry.marker & 0xC0) | (key as u8 & 0x3F);
                if entry.flags & 3 == 0 {
                    counts[usize::from(key)] += 1;
                }
            }
        }
    }

    /// +0x1114750, with the caller's effective promotion threshold.
    fn promote(&self, rng: &mut LcgStream, entries: &mut [GeneratedEntry; 7], count: usize) {
        let mut promoted = 0u32;
        for _ in 0..self.promotion_trials {
            let ticket = ((next_float(rng) * 10000.0) as u32).min(9999);
            if ticket < self.promotion_threshold {
                promoted += 1;
            }
        }
        if self.state.type_class < 3 || promoted == 0 {
            return;
        }
        let mut order = [0usize, 1, 2, 3, 4, 5, 6];
        for position in 0..7 {
            let swap = ((next_float(rng) * 7.0) as usize).min(6);
            order.swap(position, swap);
        }
        let mut done = 0;
        for index in order {
            if index >= count {
                continue;
            }
            let entry = &mut entries[index];
            if entry.marker & 0x40 != 0 || entry.flags & 3 != 0 {
                continue;
            }
            entry.flags |= 4;
            done += 1;
            if done == promoted {
                return;
            }
        }
    }

    /// Bind a reachable preference from the source before the first grace draw.
    /// Returns false when the native positive-weight gate skips that draw.
    pub fn bind_drop_grace(&mut self, preference: DropGracePreference) -> bool {
        let eligible = self.rarity >= 4
            && !self.soul_core
            && self.set_effect == 0
            && self
                .generator
                .effect_row(u32::from(preference.effect_id))
                .is_some_and(|row| {
                    base_weight(row, self.state, self.rarity, self.area_selector) > 0.0
                });
        self.grace_preference = eligible.then_some(preference);
        eligible
    }

    fn choose_grace(&self, rng: &mut LcgStream) -> Option<u32> {
        if let Some(preference) = self.grace_preference {
            if draw(rng, 10_000) < preference.threshold {
                return Some(u32::from(preference.effect_id));
            }
        }
        self.graces.draw(rng)
    }

    /// The seven entries the game generates from `seed` (record `+0x22`).
    pub fn generate(&self, seed: u16) -> [GeneratedEntry; 7] {
        self.roll_entries(seed, AffixPass::Fresh)
    }

    fn roll_entries(&self, seed: u16, pass: AffixPass) -> [GeneratedEntry; 7] {
        let mut rng = LcgStream::new(u32::from(seed) << 16 | 1);
        let (mut entries, append) = match pass {
            AffixPass::Fresh => ([GeneratedEntry::EMPTY; 7], false),
            AffixPass::Append(entries) => (entries, true),
        };
        let occupied = entries
            .iter()
            .filter(|entry| entry.effect_id != EMPTY_ENTRY)
            .count();
        let fixed = entries
            .iter()
            .filter(|e| e.effect_id != EMPTY_ENTRY && e.marker & 0x40 != 0)
            .count();
        let already_marked = entries
            .iter()
            .any(|e| e.effect_id != EMPTY_ENTRY && e.marker & 0x80 != 0);
        let mut counts = Vec::new();
        let mut next = occupied;
        let mut slot_count = self.slot_count as usize + fixed;
        let mut affixes = AffixState::new(self.caps.map(|cap| Some(u16::from(cap))));
        let mut special = None;
        if self.set_effect != 0 && !append {
            entries[next] = GeneratedEntry {
                effect_id: u32::from(self.set_effect),
                roll: 0,
                marker: 0x40,
                flags: 1,
            };
            next += 1;
            slot_count += 1;
            special = self.special_group;
        } else if self.set_effect == 0 && self.rarity >= 4 && !self.soul_core {
            if let Some(grace) = self.choose_grace(&mut rng) {
                if let Some(entry) = entries.get_mut(next) {
                    *entry = GeneratedEntry {
                        effect_id: grace,
                        roll: 0,
                        marker: entry.marker,
                        flags: entry.flags | 2,
                    };
                    next += 1;
                }
                special = self
                    .generator
                    .effect_row(grace)
                    .and_then(|row| self.generator.group_of(row));
            }
        }
        if let Some(group) = special {
            affixes.observe_group(0, Placement::SetOrGrace, group.affix());
        }
        for (position, id, row) in self.innates.iter().filter(|_| !append) {
            if let (0, Some(hell_pool)) = (position, &self.hell_pool) {
                // +0x558275: a hell-only effect with a drawn roll, not fixed.
                let picks: Vec<&Candidate> = hell_pool
                    .iter()
                    .filter(|candidate| {
                        affixes
                            .check(Placement::Hell, candidate.group.affix())
                            .allowed()
                    })
                    .collect();
                if !picks.is_empty() {
                    if let Some(position) =
                        lottery(&mut rng, picks.iter().map(|candidate| candidate.weight))
                    {
                        let candidate = picks[position];
                        entries[next] = GeneratedEntry {
                            effect_id: u32::from(candidate.effect_id),
                            roll: roll_for_rarity(self.rarity_row, &mut rng),
                            marker: candidate.group.category as u8 & 0x3F,
                            flags: 0,
                        };
                        affixes.observe_group(next, Placement::Hell, candidate.group.affix());
                        next += 1;
                    }
                }
            } else if let Some(group) = row {
                entries[next] = GeneratedEntry {
                    effect_id: u32::from(*id),
                    roll: u32_at(self.rarity_row, 0x20) as u8,
                    marker: 0x40,
                    flags: 0,
                };
                if let Some(group) = group {
                    affixes.observe_group(next, Placement::Innate, group.affix());
                }
                next += 1;
            }
            if !self.soul_core {
                slot_count += 1;
            }
        }
        for _ in 0..self.marked {
            if next >= 7 || already_marked {
                break;
            }
            entries[next].marker |= 0x80;
            if self.skill_slot {
                entries[next].flags |= SKILL_SLOT_FLAG;
            }
            next += 1;
        }
        for _ in 0..self.maybe_marked {
            if next >= 7 {
                break;
            }
            if draw(&mut rng, 100) < self.marker_percent {
                entries[next].marker |= 0x80;
            }
            next += 1;
        }
        if self.environment == EffectEnvironment::Alternate {
            for entry in &mut entries {
                entry.marker &= !0x80;
            }
        }
        let slot_count = slot_count.min(7);
        self.allocate_categories(&mut rng, &mut entries, slot_count, &mut counts);
        self.promote(&mut rng, &mut entries, slot_count);
        let mut draw_phase = RandomDrawPhase::PreferredCategory;
        let mut wiped = false;
        let mut picks: Vec<usize> = Vec::with_capacity(self.pool.len().max(self.skill_pool.len()));
        let mut index = 0;
        while index < slot_count {
            if entries[index].effect_id == EMPTY_ENTRY {
                let entry = entries[index];
                let pool = if entry.flags & SKILL_SLOT_FLAG != 0 {
                    &self.skill_pool
                } else {
                    &self.pool
                };
                picks.clear();
                for (position, candidate) in pool.iter().enumerate() {
                    let category = candidate.group.category;
                    if entry.flags & 4 != 0 {
                        if !candidate.star {
                            continue;
                        }
                    } else if (draw_phase == RandomDrawPhase::PreferredCategory
                        && entry.category() != 0
                        && entry.category() != category)
                        || candidate.star
                    {
                        continue;
                    }
                    if !affixes
                        .check(Placement::Random, candidate.group.affix())
                        .allowed()
                    {
                        continue;
                    }
                    picks.push(position);
                }
                let chosen = lottery(
                    &mut rng,
                    picks.iter().map(|position| pool[*position].weight),
                )
                .map(|position| pool[picks[position]]);
                match chosen {
                    None if draw_phase == RandomDrawPhase::PreferredCategory => {
                        entries[index].flags &= !4;
                        draw_phase = RandomDrawPhase::Fallback;
                        continue;
                    }
                    None => {
                        entries[index] = GeneratedEntry {
                            effect_id: EMPTY_ENTRY,
                            ..GeneratedEntry::EMPTY
                        };
                        wiped = true;
                    }
                    Some(candidate) => {
                        let roll = roll_for_rarity(self.rarity_row, &mut rng);
                        let entry = &mut entries[index];
                        entry.roll = roll;
                        entry.effect_id = u32::from(candidate.effect_id);
                        affixes.observe_group(index, Placement::Random, candidate.group.affix());
                        let category = candidate.group.category;
                        if entry.category() != category {
                            entry.marker = (entry.marker & 0xC0) | (category as u8 & 0x3F);
                            for later in index + 1..slot_count {
                                if entries[later].category() == category {
                                    entries[later].marker &= 0xC0;
                                    self.allocate_categories(
                                        &mut rng,
                                        &mut entries,
                                        slot_count,
                                        &mut counts,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            let entry = entries[index];
            if entry.flags & 3 == 0 {
                affixes.consume_category(index, Placement::Random, entry.category());
            }
            draw_phase = RandomDrawPhase::PreferredCategory;
            index += 1;
        }
        if wiped {
            // 0x558B80 compacts entries whose first word (normalized group) is
            // nonzero. Only entries carried in from a previous pass have one.
            entries[occupied..].fill(GeneratedEntry::EMPTY);
            if self.skill_slot && !append {
                return entries;
            }
        }
        // +0x627ADC: mark one unfixed entry. The game marks entry `pick`
        // itself, not the pick-th eligible entry.
        let percent = u32_at(self.rarity_row, 0x60) * 100;
        if draw(&mut rng, 10000) < percent {
            let eligible = entries
                .iter()
                .filter(|entry| entry.marker & 0x40 == 0 && entry.flags & 3 == 0)
                .count() as u32;
            if eligible > 0 {
                let pick = if eligible > 1 {
                    draw(&mut rng, eligible)
                } else {
                    0
                };
                entries[pick as usize].flags |= 8;
            }
        }
        if self.soul_core {
            // +0x2286FAC: rarity +0x68 is zero in every row, so it only draws.
            let percent = u32_at(self.rarity_row, 0x68) * 100;
            if draw(&mut rng, 10000) < percent {
                let eligible: Vec<usize> = (0..7)
                    .filter(|index| {
                        let entry = entries[*index];
                        entry.marker & 0x40 == 0
                            && entry.flags & 3 == 0
                            && self
                                .generator
                                .effect_row(entry.effect_id)
                                .is_some_and(|row| u32_at(row, 0x20) & 2 != 0)
                    })
                    .collect();
                if !eligible.is_empty() {
                    let pick = if eligible.len() > 1 {
                        draw(&mut rng, eligible.len() as u32)
                    } else {
                        0
                    };
                    entries[eligible[pick as usize]].flags |= 0x20;
                }
            }
        }
        entries
    }

    /// Run the append-mode lottery (0x557F34, R9B=1) on an existing accessory,
    /// then rebuild its physical slots at the level chosen by the deposit.
    /// The caller must witness the menu, return header and original precursor.
    pub fn stone_append(
        &self,
        before: &[u8; GENERATED_RECORD_BYTES],
        level: u16,
        plus: u16,
    ) -> Option<[u8; GENERATED_RECORD_BYTES]> {
        if self.item[0x182] != 3
            || u32_at(self.item, 0x60) != SECONDARY_VALUE_KIND
            || self.item_id != u16_at(before, 0)
            || u16_at(before, 0x20) != 1
            || self.rarity < 4
            || (self.rarity <= before[0x30] && before[0x30] != 5)
        {
            return None;
        }
        let mut entries = [GeneratedEntry::EMPTY; 7];
        let mut empty = false;
        for (index, entry) in entries.iter_mut().enumerate() {
            let at = 0x34 + 0x18 * index;
            if u16_at(before, at) == 0 {
                empty = true;
                if u32_at(before, at + 4) != EMPTY_ENTRY {
                    return None;
                }
            } else if empty {
                return None;
            }
            // Even an empty old slot can carry the native 0x627ADC mark.
            *entry = GeneratedEntry {
                effect_id: u32_at(before, at + 4),
                roll: before[at + 12],
                marker: before[at + 13],
                flags: before[at + 14],
            };
        }
        let seed = u16_at(before, 0x22);
        let result = self.roll_entries(seed, AffixPass::Append(entries));
        self.build_record(&result, seed, level, plus).ok()
    }

    /// +0x5515FC without a serial: the in-memory record of a generated item.
    /// Save records share the layout (the inventory adds key, serial, the new
    /// marker and the set words).
    pub fn build_record(
        &self,
        entries: &[GeneratedEntry; 7],
        seed: u16,
        level: u16,
        plus: u16,
    ) -> Result<[u8; GENERATED_RECORD_BYTES], GenerationError> {
        let generator = self.generator;
        let item = self.item;
        let mode = item[0x182];
        let mut record = [0u8; GENERATED_RECORD_BYTES];
        record[0..2].copy_from_slice(&self.item_id.to_le_bytes());
        record[2..4].copy_from_slice(&self.item_id.to_le_bytes());
        record[4..6].copy_from_slice(&1u16.to_le_bytes());
        let flags: u32 = 2 | if matches!(mode, 1 | 2 | 3 | 9) {
            0
        } else {
            0x20_0000
        };
        record[0x18..0x1C].copy_from_slice(&flags.to_le_bytes());
        let stored_level = if flags & 0x20_0000 != 0 {
            level
        } else {
            level.min(STORED_LEVEL_CAP)
        };
        record[6..8].copy_from_slice(&stored_level.to_le_bytes());
        record[8..0x0A].copy_from_slice(&level.to_le_bytes());
        let plus = if self.rarity > 2 { plus } else { 0 };
        record[0x0A..0x0C].copy_from_slice(&plus.to_le_bytes());
        record[0x0F] = 0x40;
        record[0x20..0x24].copy_from_slice(&(u32::from(seed) << 16 | 1).to_le_bytes());
        record[0x28..0x30].fill(0xFF);
        record[0x30] = self.rarity;
        let value_level = equipment_value_level(stored_level, self.rarity);
        let secondary = mode == 3 && u32_at(item, 0x60) == SECONDARY_VALUE_KIND;
        let mut built: Vec<([u8; 0x18], u32)> = Vec::with_capacity(7);
        for entry in entries {
            let mut raw = [0u8; 0x18];
            raw[4..8].copy_from_slice(&entry.effect_id.to_le_bytes());
            raw[0x0C] = entry.roll;
            raw[0x0D] = entry.marker;
            raw[0x0E] = entry.flags;
            let row = if entry.effect_id == EMPTY_ENTRY {
                None
            } else {
                generator.effect_row(entry.effect_id)
            };
            if let Some(row) = row {
                let roll = entry.roll.min(100);
                raw[0x0C] = roll;
                raw[0..2].copy_from_slice(&u16_at(row, 2).to_le_bytes());
                if let Some(group) = generator.group_of(row) {
                    raw[0x0D] = (raw[0x0D] & 0xC0) | (group.category as u8 & 0x3F);
                }
                let value = crate::equipment::equipment_effect_value(
                    generator.index,
                    entry.effect_id,
                    roll,
                    value_level,
                    secondary,
                )?;
                raw[0x0E] &= 0xEF;
                raw[8..0x0C].copy_from_slice(&value.to_le_bytes());
                raw[0x0E] = (raw[0x0E] & !4) | ((u32_at(row, 0x20) >> 1) as u8 & 4);
            }
            built.push((raw, self.sort_key(entry.effect_id)));
        }
        // +0x551C54: exchange sort by key, repeated until nothing moves.
        let mut swapped = true;
        while swapped {
            swapped = false;
            for first in 0..7 {
                for second in first + 1..7 {
                    if built[second].1 < built[first].1 {
                        built.swap(first, second);
                        swapped = true;
                    }
                }
            }
        }
        for (position, (raw, _)) in built.iter().enumerate() {
            let at = 0x34 + position * 0x18;
            record[at..at + 0x18].copy_from_slice(raw);
        }
        Ok(record)
    }

    /// The class-three shrine level-only transaction (0x1D8575C -> 0x20C8630).
    /// Owning the source already supplies its group level. The selector adds
    /// ten and caps at 170. A higher saved group or player stat can extend
    /// other cases; this witness uses no such assumption.
    pub fn shrine_level_after(
        &self,
        entries: &[GeneratedEntry; 7],
        original: &[u8; GENERATED_RECORD_BYTES],
        wanted: u16,
    ) -> Option<[u8; GENERATED_RECORD_BYTES]> {
        let old = u16_at(original, 6);
        if !self.soul_core
            || self.state.type_class != 3
            || wanted <= old
            || wanted > old.saturating_add(10).min(170)
            || u32_at(original, 0x18) & 0x20_0000 != 0
        {
            return None;
        }
        let mut after = self
            .build_record(
                entries,
                u16_at(original, 0x22),
                wanted,
                u16_at(original, 10),
            )
            .ok()?;
        after[8..10].copy_from_slice(&original[8..10]);
        Some(after)
    }

    /// The record `convert_to_hell` leaves: [`Self::build_record`], then the
    /// hell flag (+0x2287694 sets record `+0x18` bit 20) and the martial skill
    /// +0x2286D6C drew at `+0x10`.
    pub fn build_hell_record(
        &self,
        entries: &[GeneratedEntry; 7],
        seed: u16,
        level: u16,
        plus: u16,
        skill: u16,
    ) -> Result<[u8; GENERATED_RECORD_BYTES], GenerationError> {
        let mut record = self.build_record(entries, seed, level, plus)?;
        record[0x10..0x12].copy_from_slice(&skill.to_le_bytes());
        record[0x1A] |= 0x10;
        Ok(record)
    }

    /// Keys of +0x551C54: innate first, random next, grace and set after,
    /// empty last.
    fn sort_key(&self, effect_id: u32) -> u32 {
        let Some(group) = self
            .generator
            .effect_row(effect_id)
            .and_then(|row| self.generator.group_of(row))
        else {
            return u32::MAX;
        };
        if effect_id == u32::from(u16_at(self.item, 0x158)) {
            1
        } else if effect_id == u32::from(u16_at(self.item, 0x15A)) {
            2
        } else if group.trailing || effect_id == 1 {
            u32::MAX - 1
        } else {
            3
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soul_core_offers_match_the_original_seeded_loop() {
        let catalog = [
            (101, 11, 10),
            (102, 12, 20),
            (103, 11, 5),
            (104, 13, 7),
            (105, 14, 9),
            (106, 15, 6),
            (107, 16, 25),
        ];
        let mut rarity = [0; 0x24];
        rarity[0x1C] = 40;
        rarity[0x20] = 90;
        let cases = [
            (
                1,
                0,
                [(101, 61), (107, 68), (102, 64), (105, 51), (104, 62)],
            ),
            (
                1,
                10,
                [(102, 54), (101, 65), (106, 66), (104, 53), (105, 72)],
            ),
            (
                0x1234_0001,
                7,
                [(107, 60), (101, 80), (102, 55), (106, 57), (105, 54)],
            ),
            (
                0xFFFF_FFFE,
                0xFFFF,
                [(101, 67), (107, 74), (102, 65), (106, 69), (104, 49)],
            ),
            (
                0,
                0,
                [(101, 60), (102, 80), (106, 70), (104, 60), (105, 47)],
            ),
        ];
        for (seed, counter, expected) in cases {
            let pool = catalog
                .into_iter()
                .map(|(effect_id, group, weight)| SoulCoreOfferCandidate {
                    effect_id,
                    group,
                    weight,
                })
                .collect();
            let actual: Vec<_> = draw_soul_core_offers(pool, seed, counter, &rarity)
                .into_iter()
                .map(|offer| (offer.effect_id, offer.roll))
                .collect();
            assert_eq!(actual, expected, "seed {seed:#x}, refresh count {counter}");
        }
    }

    #[test]
    fn empty_entries_sort_last() {
        assert_eq!(GeneratedEntry::EMPTY.effect_id, EMPTY_ENTRY);
        assert_eq!(GeneratedEntry::EMPTY.category(), 0);
    }
}

// The PC3 Shrine synchronizes the star bit from the *new* row. Keep this
// separate from the legacy replay/audit path which preserves slot markers.
#[path = "shrine_menu.rs"]
mod shrine_menu;
pub use shrine_menu::ShrineMenu;
