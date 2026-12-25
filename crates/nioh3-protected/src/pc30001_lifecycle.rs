//! Held-state compatibility against the installed PC3 lifecycle.
use super::{long, word, Equipment};
use nioh3_domain::equipment::{
    is_fixed_entry, Finding, RecordAudit, DEFILED_RECORD_FLAG, DEFILE_SUPPRESS_GRACE_REROLL_FLAG,
    FIXED_LEVEL_RECORD_FLAG, ROLE_ENTRY_MASK, SET_BONUS_PLUS_FLAG, SPECIAL_RECORD_FLAGS,
    STAR_ENTRY_FLAG,
};
use nioh3_pc30001::equipment_rules::{self as eq, AuthoredEffect, AuthoredRewardDescriptor, Grade};

const STOREHOUSE_BYTES: usize = 0xE8;
const BAG_BYTES: usize = 0xF0;
const CRUCIBLE: u32 = 1 << 20;
const FORGED: u32 = 1 << 8;
const UNRESOLVED_TAIL: u32 = 0xFFFF_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BirthOrigin {
    OrdinaryLoot,
    CrucibleConversion,
    SoulCoreDrop,
    Forge,
    AuthoredRegistry(u16),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefilementState {
    Clear,
    GearMarked { level: u8 },
    CorePendingClear,
    InvalidEncoding,
}

impl DefilementState {
    pub(crate) fn read(item: &[u8; 416], flags: u32, level: u8) -> Self {
        match (flags & DEFILED_RECORD_FLAG != 0, item[0x182], level) {
            (false, _, 0) => Self::Clear,
            (true, 9, 0) => Self::CorePendingClear,
            (true, 1..=3, 0..=3) if !eq::secondary(item) => Self::GearMarked { level },
            _ => Self::InvalidEncoding,
        }
    }
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GraceRerollPolicy {
    Allowed,
    Suppressed,
}

#[cfg_attr(not(test), allow(dead_code))]
impl GraceRerollPolicy {
    pub(crate) fn from_flags(flags: u32) -> Self {
        if flags & DEFILE_SUPPRESS_GRACE_REROLL_FLAG != 0 {
            Self::Suppressed
        } else {
            Self::Allowed
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ValueDiagnostic {
    pub(crate) slot: usize,
    pub(crate) lane: &'static str,
    pub(crate) roll: u8,
    pub(crate) expected_value: Option<i32>,
    pub(crate) familiarity_mismatch: bool,
    pub(crate) out_of_range: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValueLevelLane {
    EquipmentBirth,
    CoreBirth,
    WholeRecordRenormalization,
    AuthoredMaterializer,
}

impl ValueLevelLane {
    const fn as_str(self) -> &'static str {
        match self {
            Self::EquipmentBirth => "equipment_birth",
            Self::CoreBirth => "core_birth",
            Self::WholeRecordRenormalization => "whole_record_renormalization",
            Self::AuthoredMaterializer => "authored_materializer",
        }
    }
    fn value_level(self, mode: u8, level: u16, flags: u32, grade: Grade) -> u16 {
        let fixed = flags & FIXED_LEVEL_RECORD_FLAG != 0;
        match self {
            Self::CoreBirth => level,
            Self::EquipmentBirth
            | Self::WholeRecordRenormalization
            | Self::AuthoredMaterializer
                if fixed =>
            {
                0
            }
            Self::AuthoredMaterializer if mode == 9 => level,
            Self::EquipmentBirth
            | Self::WholeRecordRenormalization
            | Self::AuthoredMaterializer => grade.value_level(level),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SoulCoreStarTransition {
    BirthOrReroll,
    ShrineCoreReroll,
    MissingRerollCounter,
    Invalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FreshBudget(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AppendWindow(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CountRoute {
    Fresh,
    CrucibleAppend,
    ForgePromotion,
    ExtraLockAppend,
    OutsideWindows,
}

/// Observed shapes with an open writer or predecessor. These routes can leave
/// specific constraints pending after every occupied slot passes identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenHeldRoute {
    None,
    ArmorForgeMarkers,
    ArmorGraceQuote,
    AccessoryPenance,
    CrucibleZeroRoll,
    RangedStarCache,
    CoreLowerGradeCache,
    EarlyGearPool,
}

impl OpenHeldRoute {
    fn admits(self, finding: &Finding, state: &EquipmentState<'_>) -> bool {
        let slot = if let Finding::ValueNotNatural { slot, .. }
        | Finding::RollOutOfRange { slot, .. }
        | Finding::NotInPool { slot } = finding
        {
            state
                .occupied()
                .find_map(|(i, entry)| (i == *slot).then_some(entry))
        } else {
            None
        };
        match (self, finding) {
            (
                Self::AccessoryPenance
                | Self::CrucibleZeroRoll
                | Self::RangedStarCache
                | Self::CoreLowerGradeCache,
                Finding::ValueNotNatural { .. },
            ) => slot.is_some_and(|slot| {
                slot.roll() <= 100
                    && (matches!(self, Self::AccessoryPenance | Self::CoreLowerGradeCache)
                        || slot.marked_star())
            }),
            (Self::CrucibleZeroRoll, Finding::RollOutOfRange { roll: 0, .. }) => {
                slot.is_some_and(|slot| long(slot.effect, 0x1C) & 0x10 != 0)
            }
            (Self::AccessoryPenance, Finding::NotInPool { .. }) => {
                slot.is_some_and(|slot| slot.entry[14] & 0x40 != 0 || state.has_unresolved_tail())
            }
            (Self::ArmorForgeMarkers, Finding::NotInPool { .. }) => {
                slot.is_some_and(|slot| is_fixed_entry(slot.entry) && slot.marked_star())
            }
            (Self::ArmorGraceQuote, Finding::NotInPool { .. }) => slot.is_some_and(|slot| {
                slot.roll() == 99 && slot.entry[14] & 2 != 0 && long(slot.effect, 0x1C) & 2 != 0
            }),
            (
                Self::EarlyGearPool,
                Finding::NotInPool { .. }
                | Finding::CategoryCapacity { .. }
                | Finding::StarBelowRarity { .. }
                | Finding::MissingInnate { .. },
            ) => true,
            (Self::EarlyGearPool, Finding::EffectCount { expected, actual }) => actual < expected,
            _ => false,
        }
    }
}

#[derive(Clone, Copy)]
enum SlotIdentityIntegrity<'a> {
    Empty,
    UnresolvedRepresentation,
    Resolved(ResolvedSlot<'a>),
    Invalid,
}

#[derive(Clone, Copy)]
struct ResolvedSlot<'a> {
    id: u16,
    entry: &'a [u8; 24],
    effect: &'a [u8; 216],
}

impl ResolvedSlot<'_> {
    fn roll(self) -> u8 {
        self.entry[12]
    }

    fn marked_star(self) -> bool {
        self.entry[14] & STAR_ENTRY_FLAG != 0
    }

    fn star_row(self) -> bool {
        self.effect[0x20] & 8 != 0
    }

    fn shrine_offer(self, grade: u8) -> bool {
        self.star_row()
            && self.entry[13] & 0x40 == 0
            && self.entry[14] & 3 == 0
            && long(self.effect, 0x1C) & 0x200 == 0
            && word(self.effect, 0x58 + 2 * 54) > 0
            && f32::from_bits(long(self.effect, 0x28 + 4 * usize::from(grade))) > 0.0
    }
}

struct EquipmentState<'a> {
    record: &'a [u8],
    template: &'a [u8; 416],
    flags: u32,
    slots: [SlotIdentityIntegrity<'a>; 7],
}

impl<'a> EquipmentState<'a> {
    fn mode(&self) -> u8 {
        self.template[0x182]
    }

    fn occupied(&self) -> impl Iterator<Item = (usize, ResolvedSlot<'a>)> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| match slot {
                SlotIdentityIntegrity::Resolved(slot) => Some((index, *slot)),
                SlotIdentityIntegrity::Empty
                | SlotIdentityIntegrity::UnresolvedRepresentation
                | SlotIdentityIntegrity::Invalid => None,
            })
    }

    fn has(&self, id: u16) -> bool {
        self.occupied().any(|(_, slot)| slot.id == id)
    }

    fn crucible(&self) -> bool {
        self.flags & CRUCIBLE != 0
    }

    fn has_unresolved_tail(&self) -> bool {
        self.slots
            .iter()
            .any(|slot| matches!(slot, SlotIdentityIntegrity::UnresolvedRepresentation))
    }

    fn open_held_route(&self, grade: Grade, origin: BirthOrigin) -> OpenHeldRoute {
        match (grade.get(), self.mode(), origin) {
            (4, 1..=2, BirthOrigin::CrucibleConversion)
                if self
                    .occupied()
                    .any(|(_, slot)| slot.roll() == 0 && long(slot.effect, 0x1C) & 0x10 != 0) =>
            {
                OpenHeldRoute::CrucibleZeroRoll
            }
            (4, 2, BirthOrigin::OrdinaryLoot) => OpenHeldRoute::RangedStarCache,
            (4, 3, BirthOrigin::OrdinaryLoot | BirthOrigin::Forge)
                if eq::secondary(self.template) =>
            {
                OpenHeldRoute::AccessoryPenance
            }
            (4, 3, BirthOrigin::Forge)
                if self.occupied().any(|(_, slot)| {
                    slot.id == word(self.template, 0x154)
                        && !is_fixed_entry(slot.entry)
                        && slot.entry[14] & 1 == 0
                }) =>
            {
                OpenHeldRoute::ArmorForgeMarkers
            }
            (4, 3, BirthOrigin::OrdinaryLoot) => OpenHeldRoute::ArmorGraceQuote,
            (3, 9, BirthOrigin::SoulCoreDrop)
                if self
                    .occupied()
                    .filter(|(_, slot)| slot.marked_star())
                    .count()
                    <= 1 =>
            {
                OpenHeldRoute::CoreLowerGradeCache
            }
            (0..=3, 1..=3, BirthOrigin::OrdinaryLoot)
                if self
                    .occupied()
                    .any(|(_, slot)| slot.marked_star() && slot.star_row()) =>
            {
                OpenHeldRoute::EarlyGearPool
            }
            _ => OpenHeldRoute::None,
        }
    }

    fn origin(&self, equipment: &Equipment) -> BirthOrigin {
        if self.flags & SPECIAL_RECORD_FLAGS != 0 {
            let mut candidates = equipment
                .r
                .authored_rewards
                .iter()
                .filter(|row| self.matches_descriptor(row));
            return match (candidates.next(), candidates.next()) {
                (Some(row), None) => BirthOrigin::AuthoredRegistry(row.key),
                _ => BirthOrigin::Unknown,
            };
        }
        match (self.mode(), self.crucible(), self.flags & FORGED != 0) {
            (9, false, false) => BirthOrigin::SoulCoreDrop,
            (1..=2, true, false) => BirthOrigin::CrucibleConversion,
            (1..=3, false, true) => BirthOrigin::Forge,
            (1..=3, false, false) => BirthOrigin::OrdinaryLoot,
            _ => BirthOrigin::Unknown,
        }
    }

    fn matches_descriptor(&self, row: &AuthoredRewardDescriptor) -> bool {
        // The pinned manual registry branch uses the explicit vector. Random
        // generation and the authored Hell overlay need their own witnesses.
        if row.branch != 1
            || row.seed != 0
            || row.hell_choice != 0
            || self.crucible()
            || row.item != word(self.record, 0)
            || row.grade != u32::from(self.record[0x30])
            || row.level != 0 && row.level != u32::from(word(self.record, 6))
            || i32::from(row.reinforcement) != i32::from(word(self.record, 10))
            || self.has_unresolved_tail()
        {
            return false;
        }
        let mut declared = row.declared().peekable();
        if declared.peek().is_none() {
            return false;
        }
        let mut fixed = [
            word(self.template, 0x154),
            word(self.template, 0x158),
            word(self.template, 0x15A),
        ];
        for (_, slot) in self.occupied() {
            let saved = AuthoredEffect {
                id: u32::from(slot.id),
                roll: slot.roll(),
            };
            if declared.peek() == Some(&saved) {
                declared.next();
            } else if let Some((_, template_effect)) = fixed
                .iter_mut()
                .enumerate()
                .find(|(_, id)| **id == slot.id)
                .filter(|(index, _)| {
                    is_fixed_entry(slot.entry)
                        && if *index == 0 {
                            slot.roll() == 0 && slot.entry[14] & 1 != 0
                        } else {
                            slot.roll() <= 100 && slot.entry[14] & 3 == 0
                        }
                })
            {
                *template_effect = 0;
            } else {
                return false;
            }
        }
        declared.next().is_none()
    }

    fn budgets(&self, rarity: &[u8; 248]) -> (FreshBudget, AppendWindow) {
        let base = long(rarity, 0x34) as usize;
        let innates = eq::innate(self.template)
            .into_iter()
            .filter(|id| *id != 0)
            .count();
        let set = usize::from(word(self.template, 0x154) != 0);
        let fresh = if self.mode() == 9 {
            long(rarity, 0x40) as usize
        } else {
            base + innates + set
        };
        let locks = self.record[0x34..0xDC]
            .as_chunks::<24>()
            .0
            .iter()
            .filter(|entry| is_fixed_entry(*entry))
            .count();
        (FreshBudget(fresh), AppendWindow(base + locks))
    }

    fn count_route(
        &self,
        origin: BirthOrigin,
        grade: Grade,
        fresh: FreshBudget,
        append: AppendWindow,
    ) -> CountRoute {
        let occupied = self.occupied().count();
        if fresh.0 == occupied {
            return CountRoute::Fresh;
        }
        if grade.get() != 5 || append.0 != occupied {
            return CountRoute::OutsideWindows;
        }
        if origin == BirthOrigin::CrucibleConversion && occupied == 5 {
            return CountRoute::CrucibleAppend;
        }
        let set = word(self.template, 0x154);
        if origin == BirthOrigin::Forge
            && occupied == 5
            && self.flags & SET_BONUS_PLUS_FLAG != 0
            && set != 0
            && self.has(set)
        {
            return CountRoute::ForgePromotion;
        }
        let innate = eq::innate(self.template);
        let mut extra_locks = self.occupied().filter(|(_, slot)| {
            is_fixed_entry(slot.entry) && !innate.contains(&slot.id) && slot.id != set
        });
        let extra_lock_matches = extra_locks.next().is_some_and(|(_, slot)| {
            slot.entry[14] & 3 == 0 && slot.marked_star() && slot.star_row()
        }) && extra_locks.next().is_none();
        if self.mode() == 3
            && !eq::secondary(self.template)
            && fresh.0 == 6
            && occupied == 7
            && extra_lock_matches
            && innate
                .into_iter()
                .filter(|id| *id != 0)
                .all(|id| self.has(id))
            && (if set != 0 {
                self.has(set)
            } else {
                self.occupied()
                    .any(|(_, slot)| long(slot.effect, 0x1C) & 2 != 0 && slot.entry[14] & 2 != 0)
            })
        {
            CountRoute::ExtraLockAppend
        } else {
            CountRoute::OutsideWindows
        }
    }

    fn core_stars(&self, grade: Grade, audit: &mut RecordAudit) -> SoulCoreStarTransition {
        let mut count = 0;
        let mut valid = true;
        let mut all_offers = true;
        let innates = eq::innate(self.template);
        let mut star_slots = Vec::new();
        for (index, slot) in self.occupied().filter(|(_, slot)| slot.marked_star()) {
            count += 1;
            star_slots.push(index);
            all_offers &= !innates.contains(&slot.id) && slot.shrine_offer(grade.get());
            if !slot.star_row() {
                audit
                    .findings
                    .push(Finding::StarFlagMismatch { slot: index });
                valid = false;
            }
            if grade.get() < 2 {
                audit
                    .findings
                    .push(Finding::StarBelowRarity { slot: index });
                valid = false;
            }
        }
        if grade.get() < 2 {
            return if count == 0 {
                SoulCoreStarTransition::BirthOrReroll
            } else {
                SoulCoreStarTransition::Invalid
            };
        }
        if grade.get() == 2 {
            return match count {
                0 => SoulCoreStarTransition::BirthOrReroll,
                1 if valid && all_offers && word(self.record, 0x0C) > 0 => {
                    SoulCoreStarTransition::ShrineCoreReroll
                }
                1 => {
                    if word(self.record, 0x0C) == 0 {
                        for &slot in &star_slots {
                            audit.findings.push(Finding::StarBelowRarity { slot });
                        }
                    } else if valid {
                        for &slot in &star_slots {
                            let invalid_offer = self.occupied().any(|(i, s)| {
                                i == slot && (innates.contains(&s.id) || !s.shrine_offer(2))
                            });
                            if invalid_offer {
                                audit.findings.push(Finding::NotInPool { slot });
                            }
                        }
                    }
                    SoulCoreStarTransition::Invalid
                }
                _ => {
                    audit.findings.push(Finding::SoulCoreStarsExceedLimit);
                    SoulCoreStarTransition::Invalid
                }
            };
        }
        match count {
            0..=1 if valid => SoulCoreStarTransition::BirthOrReroll,
            2 if valid && all_offers && word(self.record, 0x0C) > 0 => {
                SoulCoreStarTransition::ShrineCoreReroll
            }
            2 if valid && all_offers => {
                audit.findings.push(Finding::SoulCoreTwoStarsWithoutReroll);
                SoulCoreStarTransition::MissingRerollCounter
            }
            2 => {
                if valid {
                    for &slot in &star_slots {
                        let invalid_offer = self.occupied().any(|(i, s)| {
                            i == slot && (innates.contains(&s.id) || !s.shrine_offer(grade.get()))
                        });
                        if invalid_offer {
                            audit.findings.push(Finding::NotInPool { slot });
                        }
                    }
                    if word(self.record, 0x0C) == 0 {
                        audit.findings.push(Finding::SoulCoreTwoStarsWithoutReroll);
                    }
                }
                SoulCoreStarTransition::Invalid
            }
            _ => {
                if count >= 3 {
                    audit.findings.push(Finding::SoulCoreStarsExceedLimit);
                }
                SoulCoreStarTransition::Invalid
            }
        }
    }

    fn value_findings_detailed(
        &self,
        equipment: &Equipment,
        grade: Grade,
        origin: BirthOrigin,
        familiar: bool,
    ) -> (Vec<Finding>, Vec<ValueDiagnostic>) {
        let lanes: &[ValueLevelLane] = match origin {
            BirthOrigin::AuthoredRegistry(_) => &[ValueLevelLane::AuthoredMaterializer],
            BirthOrigin::SoulCoreDrop => &[
                ValueLevelLane::CoreBirth,
                ValueLevelLane::WholeRecordRenormalization,
            ],
            BirthOrigin::OrdinaryLoot
            | BirthOrigin::CrucibleConversion
            | BirthOrigin::Forge
            | BirthOrigin::Unknown => &[ValueLevelLane::EquipmentBirth],
        };
        lanes
            .iter()
            .map(|lane| {
                let level = lane.value_level(self.mode(), word(self.record, 6), self.flags, grade);
                let mut findings = Vec::new();
                let mut diags = Vec::new();
                for (index, slot) in self.occupied() {
                    let roll = slot.roll();
                    if roll > 100 {
                        findings.push(Finding::ValueNotNatural {
                            slot: index,
                            value: long(slot.entry, 8),
                        });
                        diags.push(ValueDiagnostic {
                            slot: index,
                            lane: lane.as_str(),
                            roll,
                            expected_value: None,
                            familiarity_mismatch: false,
                            out_of_range: true,
                        });
                        continue;
                    }
                    let want_fam = familiar && slot.entry[14] & 16 != 0;
                    match equipment.r.normalize_slot(
                        slot.id,
                        roll,
                        level,
                        want_fam,
                        eq::secondary(self.template),
                    ) {
                        Ok(value) if eq::slot_matches(slot.entry, value) => {}
                        Ok(value) => {
                            let fam_mismatch = (slot.entry[14] & 16 != 0) != value.familiarity;
                            findings.push(Finding::ValueNotNatural {
                                slot: index,
                                value: long(slot.entry, 8),
                            });
                            diags.push(ValueDiagnostic {
                                slot: index,
                                lane: lane.as_str(),
                                roll,
                                expected_value: Some(value.value),
                                familiarity_mismatch: fam_mismatch,
                                out_of_range: false,
                            });
                        }
                        Err(_) => {
                            findings.push(Finding::ValueNotNatural {
                                slot: index,
                                value: long(slot.entry, 8),
                            });
                            diags.push(ValueDiagnostic {
                                slot: index,
                                lane: lane.as_str(),
                                roll,
                                expected_value: None,
                                familiarity_mismatch: false,
                                out_of_range: false,
                            });
                        }
                    }
                }
                (findings, diags)
            })
            .min_by_key(|(findings, _)| findings.len())
            .unwrap_or_default()
    }
}

fn read_slot<'a>(
    equipment: &'static Equipment,
    index: usize,
    entry: &'a [u8; 24],
    storehouse: bool,
    audit: &mut RecordAudit,
) -> SlotIdentityIntegrity<'a> {
    let id = long(entry, 4);
    let group = word(entry, 0);
    if id == u32::MAX {
        return SlotIdentityIntegrity::Empty;
    }
    if storehouse && id == UNRESOLVED_TAIL && group == 0 {
        audit.unverified.push(Finding::UnknownEffect {
            slot: index,
            effect_id: id,
        });
        return SlotIdentityIntegrity::UnresolvedRepresentation;
    }
    let Some((id, effect)) = u16::try_from(id)
        .ok()
        .and_then(|id| equipment.r.effect(id).ok().map(|effect| (id, effect)))
    else {
        audit.findings.push(Finding::UnknownEffect {
            slot: index,
            effect_id: id,
        });
        return SlotIdentityIntegrity::Invalid;
    };
    let expected_group = word(effect, 2);
    if group != expected_group
        || !equipment
            .r
            .group(expected_group)
            .is_ok_and(|row| entry[13] & 63 == (word(row, 36) & 63) as u8)
    {
        let original = equipment
            .rules()
            .effect_marker(id)
            .filter(|(expected, _)| *expected == group)
            .map(|_| id)
            .or_else(|| {
                equipment
                    .r
                    .effect
                    .rows()
                    .iter()
                    .find_map(|row| (word(row, 2) == group).then(|| word(row, 0)))
            });
        audit.findings.push(Finding::ReplacedEffect {
            slot: index,
            recorded_group: group,
            original,
        });
        return SlotIdentityIntegrity::Invalid;
    }
    SlotIdentityIntegrity::Resolved(ResolvedSlot { id, entry, effect })
}

pub(super) fn birth_value_level(mode: u8, level: u16, flags: u32, grade: Grade) -> u16 {
    let lane = if mode == 9 {
        ValueLevelLane::CoreBirth
    } else {
        ValueLevelLane::EquipmentBirth
    };
    lane.value_level(mode, level, flags, grade)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Purification {
    #[default]
    Ineligible,
    FiveAffixCandidate,
    Compatible,
}

impl Purification {
    pub(super) fn finalize(self, audit: &mut RecordAudit, replayed: bool) -> Self {
        if replayed && audit.findings.is_empty() {
            audit.unverified.push(Finding::UnverifiedAcquisition);
        }
        if self == Self::FiveAffixCandidate
            && audit.findings.is_empty()
            && audit.unverified == [Finding::CrucibleR5FiveEffectWindow]
        {
            audit.unverified.pop();
            Self::Compatible
        } else {
            Self::Ineligible
        }
    }
}

impl EquipmentState<'_> {
    fn five_affix_shape(&self, equipment: &Equipment, shape: &RecordAudit) -> bool {
        use nioh3_domain::equipment::SlotRole;
        let roles = |role| shape.roles.iter().filter(|&&r| r == Some(role)).count();
        let mut innates = eq::innate(self.template).into_iter().filter(|&id| id != 0);
        matches!(self.mode(), 1 | 2)
            && self.crucible()
            && self.flags & (FORGED | SPECIAL_RECORD_FLAGS) == 0
            && DefilementState::read(self.template, self.flags, self.record[0xe])
                == DefilementState::Clear
            && word(self.record, 0x10) != 0
            && word(self.record, 0x12) == 0
            && word(self.template, 0x154) == 0
            && innates.next().is_some_and(|id| !self.has(id))
            && innates.next().is_none()
            && equipment
                .r
                .rarity(4)
                .is_ok_and(|r| self.budgets(r).0 == FreshBudget(5))
            && shape.findings.contains(&Finding::EffectCount {
                expected: 6,
                actual: 5,
            })
            && roles(SlotRole::Hell) == 1
            && roles(SlotRole::Random) == 3
            && roles(SlotRole::Grace) == 1
            && self.slots.iter().enumerate().all(|(i, slot)| {
                let entry = &self.record[0x34 + i * 24..][..24];
                entry[13] & 0x40 == 0
                    && if i < 5 {
                        matches!(slot, SlotIdentityIntegrity::Resolved(_)) && word(entry, 0) != 0
                    } else {
                        matches!(slot, SlotIdentityIntegrity::Empty)
                            && word(entry, 0) == 0
                            && entry[14] & ROLE_ENTRY_MASK == 0
                    }
            })
    }
}

pub(crate) fn adjudicate(equipment: &'static Equipment, record: &[u8]) -> RecordAudit {
    let (mut audit, _, _, candidate) = adjudicate_detailed(equipment, record);
    candidate.finalize(&mut audit, false);
    audit
}

pub(super) fn adjudicate_detailed(
    equipment: &'static Equipment,
    record: &[u8],
) -> (RecordAudit, Vec<ValueDiagnostic>, Vec<usize>, Purification) {
    let mut audit = RecordAudit::default();
    if !matches!(record.len(), BAG_BYTES | STOREHOUSE_BYTES) {
        audit.findings.push(Finding::UnknownItem);
        return (audit, Vec::new(), Vec::new(), Purification::Ineligible);
    }
    let slots = std::array::from_fn(|index| {
        let entries = record[0x34..0xDC].as_chunks::<24>().0;
        read_slot(
            equipment,
            index,
            &entries[index],
            record.len() == STOREHOUSE_BYTES,
            &mut audit,
        )
    });
    if !audit.findings.is_empty() {
        return (audit, Vec::new(), Vec::new(), Purification::Ineligible);
    }
    let item_id = word(record, 0);
    let Ok(template) = equipment.r.item(item_id) else {
        audit.unverified.push(Finding::UnknownItem);
        return (audit, Vec::new(), Vec::new(), Purification::Ineligible);
    };
    let Ok(grade) = Grade::new(record[0x30]) else {
        audit.findings.push(Finding::UnsupportedRarity);
        return (audit, Vec::new(), Vec::new(), Purification::Ineligible);
    };
    let Ok(rarity) = equipment.r.rarity(grade.get()) else {
        audit.findings.push(Finding::UnsupportedRarity);
        return (audit, Vec::new(), Vec::new(), Purification::Ineligible);
    };
    let flags = long(record, 0x18);
    let state = EquipmentState {
        record,
        template,
        flags,
        slots,
    };
    let origin = state.origin(equipment);
    let level = word(record, 6);
    let plus = word(record, 10);
    let hell_skill = word(record, 0x10);
    let enhanced_skill = word(record, 0x12);
    if !(1..=eq::STORED_LEVEL_CAP).contains(&level) || word(record, 8) > eq::STORED_LEVEL_CAP {
        audit.findings.push(Finding::InvalidLevel);
    }
    if plus > 120 || plus > 0 && grade.get() < 3 {
        audit.findings.push(Finding::InvalidPlus);
    }
    if (state.crucible() || hell_skill != 0)
        && equipment
            .check_hell(item_id, level, state.crucible(), hell_skill, flags)
            .is_err()
    {
        audit.findings.push(Finding::InvalidHellSkill);
    }
    if enhanced_skill != 0
        && equipment
            .check_enhanced_skill(
                item_id,
                grade.get(),
                state.crucible(),
                enhanced_skill,
                flags,
            )
            .is_err()
    {
        audit.findings.push(Finding::InvalidEnhancedSkill);
    }
    match DefilementState::read(template, flags, record[0x0E]) {
        DefilementState::Clear | DefilementState::CorePendingClear => {}
        DefilementState::GearMarked { .. } => {
            audit.unverified.push(Finding::DefiledStateUnverified)
        }
        DefilementState::InvalidEncoding => audit.findings.push(Finding::InvalidDefiledState),
    }
    match eq::set_bonus_plus_check(template, grade.get(), flags) {
        eq::SetBonusPlusCheck::Valid => {}
        eq::SetBonusPlusCheck::Missing => audit.unverified.push(Finding::SetBonusPlusMissing),
        eq::SetBonusPlusCheck::Invalid => audit.findings.push(Finding::InvalidSetBonusPlus),
    }
    let cap = eq::familiarity_cap(template, grade.get());
    let familiarity = long(record, 0x14);
    if familiarity > cap {
        audit.findings.push(Finding::InvalidFamiliarity);
    }
    let familiar = cap > 0 && (familiarity > 0 || flags & 1 != 0);
    let open_route = state.open_held_route(grade, origin);
    // D/P2: Audit +0x0E role bits (0x01 Set, 0x02 Grace) and count actual
    // Grace IDs even if unmarked. Skip unresolved storehouse tails (0xFFFF_0000)
    // and never inspect 0x08 (0x59D0C0 lock bug) or PC 2.02 padding residue.
    let raw_entries = record[0x34..0xDC].as_chunks::<24>().0;
    let mut grace_slots = Vec::new();
    for (index, slot) in state.slots.iter().enumerate() {
        match slot {
            SlotIdentityIntegrity::Empty => {
                let actual = raw_entries[index][14] & ROLE_ENTRY_MASK;
                if actual != 0 {
                    audit.findings.push(Finding::RoleMarkerMismatch {
                        slot: index,
                        expected: 0,
                        actual,
                    });
                }
            }
            SlotIdentityIntegrity::UnresolvedRepresentation | SlotIdentityIntegrity::Invalid => {}
            SlotIdentityIntegrity::Resolved(resolved) => {
                let actual = resolved.entry[14] & ROLE_ENTRY_MASK;
                match equipment.classify_effect_role(template, resolved.id) {
                    Ok((role, _)) => {
                        let expected = role.flag_bits();
                        if role == nioh3_save::character::SlotRole::Grace {
                            grace_slots.push(index);
                        }
                        if actual != expected {
                            let finding = Finding::RoleMarkerMismatch {
                                slot: index,
                                expected,
                                actual,
                            };
                            if open_route == OpenHeldRoute::ArmorForgeMarkers
                                && resolved.id == word(template, 0x154)
                            {
                                audit.unverified.push(finding);
                            } else {
                                audit.findings.push(finding);
                            }
                        }
                    }
                    Err(_) => {
                        audit.unverified.push(Finding::UnknownEffect {
                            slot: index,
                            effect_id: u32::from(resolved.id),
                        });
                    }
                }
            }
        }
    }
    let grace_slot_count = grace_slots.len();
    if grace_slot_count > 1 {
        audit
            .findings
            .push(Finding::MultipleGraces { slots: grace_slots });
    }
    let (value_findings, value_diags) =
        state.value_findings_detailed(equipment, grade, origin, familiar);
    for finding in value_findings {
        if open_route.admits(&finding, &state) {
            audit.unverified.push(finding);
        } else {
            audit.findings.push(finding);
        }
    }

    if matches!(origin, BirthOrigin::AuthoredRegistry(_)) {
        // The authored materializer recomputes the marker for every occupied slot.
        for (index, slot) in state.occupied() {
            if slot.marked_star() != slot.star_row() {
                audit
                    .findings
                    .push(Finding::StarFlagMismatch { slot: index });
            }
        }
        return (audit, value_diags, Vec::new(), Purification::Ineligible);
    }
    let core_stars = (state.mode() == 9).then(|| state.core_stars(grade, &mut audit));
    let (fresh, append) = state.budgets(rarity);
    let count_route = state.count_route(origin, grade, fresh, append);
    if origin == BirthOrigin::Unknown {
        audit.unverified.push(Finding::UnverifiedRoute);
    }
    let rules = equipment.rules();
    let occupied = state
        .slots
        .map(|slot| matches!(slot, SlotIdentityIntegrity::Resolved(_)));
    let shape = rules.audit_pc3_structure(record, fresh.0, occupied);
    let grace_catalog: Vec<(u16, u16)> = nioh3_domain::grace_seeker::blacksmith_catalog()
        .iter()
        .map(|g| (g.effect, g.group))
        .collect();
    let mut temperable = [false; 7];
    let mut allowed_grace = false;
    let mut blacksmith_grace_slots = Vec::new();
    for (index, slot) in state.occupied() {
        let entry = &raw_entries[index];
        let is_grace = long(slot.effect, 0x1C) & 2 != 0;
        let natural_grace = is_grace
            && equipment.grace_allows(template, slot.effect, grade.get(), state.crucible());
        let smith_catalog_match = is_grace
            && grace_slot_count == 1
            && word(template, 0x154) == 0
            && nioh3_domain::grace_seeker::check_blacksmith_grace_slot(
                nioh3_domain::grace_seeker::BlacksmithGraceCheckInput {
                    item_type: template[386],
                    family: long(template, 0x60),
                    rarity: grade.get(),
                    effect_id: slot.id,
                    group: word(entry, 0),
                    roll: entry[12],
                    byte_0d: entry[13],
                    byte_0e: entry[14],
                },
            )
            .is_ok()
            && eq::blacksmith_offer_shape_with_graces(&equipment.r, record, index, &grace_catalog);
        // Manual Shura defilement sets bit 30 (0x4000_0000), which suppresses
        // R5 Grace rerolling at 0x1EE41E8 during ShuraPurify (0x1EE400C) while
        // 0x25015B8 skips Grace slots and 0x1EE43EC clears bits 10 and 30 on exit.
        let purified_r4_grace = is_grace
            && !natural_grace
            && grade.get() == 5
            && grace_slot_count == 1
            && word(template, 0x154) == 0
            && matches!(state.mode(), 1..=3)
            && !eq::secondary(template)
            && state.flags & (FORGED | SPECIAL_RECORD_FLAGS) == 0
            && DefilementState::read(template, state.flags, record[0x0E]) == DefilementState::Clear
            && slot.roll() == 0
            && !slot.marked_star()
            && !is_fixed_entry(entry)
            && entry[14] & ROLE_ENTRY_MASK == nioh3_save::character::SlotRole::Grace.flag_bits()
            && equipment.grace_allows(template, slot.effect, 4, state.crucible());
        allowed_grace |= natural_grace || smith_catalog_match || purified_r4_grace;
        temperable[index] = if is_grace {
            smith_catalog_match || eq::blacksmith_offer_shape(&equipment.r, record, index)
        } else {
            eq::blacksmith_offer_shape(&equipment.r, record, index)
        };
        if is_grace && !natural_grace {
            let finding = Finding::NotInPool { slot: index };
            if smith_catalog_match {
                blacksmith_grace_slots.push(index);
            } else if !purified_r4_grace && !shape.findings.contains(&finding) && !temperable[index]
            {
                if open_route.admits(&finding, &state)
                    || eq::secondary(template)
                        && (0..grade.get()).any(|old| {
                            equipment.grace_allows(template, slot.effect, old, state.crucible())
                        })
                {
                    audit.unverified.push(finding);
                } else {
                    audit.findings.push(finding);
                }
            }
        }
    }
    // Leave the count uncertainty in place until acquisition has also been checked.
    let candidate = if count_route == CountRoute::CrucibleAppend
        && fresh == FreshBudget(6)
        && append == AppendWindow(5)
        && allowed_grace
        && state.five_affix_shape(equipment, &shape)
    {
        Purification::FiveAffixCandidate
    } else {
        Purification::Ineligible
    };
    audit.unverified.extend(shape.unverified);
    for finding in shape.findings {
        if let Finding::EffectCount { .. } = finding {
            match count_route {
                CountRoute::CrucibleAppend => {
                    audit.unverified.push(Finding::CrucibleR5FiveEffectWindow);
                    continue;
                }
                CountRoute::ForgePromotion | CountRoute::ExtraLockAppend => {
                    audit.unverified.push(finding);
                    continue;
                }
                CountRoute::Fresh | CountRoute::OutsideWindows => {}
            }
        }
        if let Finding::NotInPool { slot } = finding {
            let shrine_admits = matches!(
                core_stars,
                Some(
                    SoulCoreStarTransition::ShrineCoreReroll
                        | SoulCoreStarTransition::MissingRerollCounter
                )
            ) && state.occupied().any(|(index, entry)| {
                index == slot && entry.marked_star() && entry.shrine_offer(grade.get())
            });
            if temperable[slot] || shrine_admits || audit.findings.contains(&finding) {
                continue;
            }
        }
        let earlier_accessory_grade = matches!(
            finding,
            Finding::NotInPool { .. } | Finding::RollOutOfRange { .. }
        ) && eq::secondary(template)
            && matches!(grade.get(), 4 | 5)
            && rules.item(item_id).is_some_and(|item| {
                crate::equipment_rules::penance_carry(rules, item, record, &shape.roles, &finding)
            });
        let unknown_authored_constraint =
            flags & SPECIAL_RECORD_FLAGS != 0 && !rules.is_invariant_violation(record, &finding);
        if open_route.admits(&finding, &state)
            || unknown_authored_constraint
            || earlier_accessory_grade
        {
            audit.unverified.push(finding);
        } else {
            audit.findings.push(finding);
        }
    }
    audit.roles = shape.roles;
    blacksmith_grace_slots.sort_unstable();
    blacksmith_grace_slots.dedup();
    (audit, value_diags, blacksmith_grace_slots, candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grace_reroll_policy_tracks_bit_30_independently_of_defilement_state() {
        let mut item = [0; 416];
        item[0x182] = 1;
        for (flags, expected_state, expected_policy) in [
            (0u32, DefilementState::Clear, GraceRerollPolicy::Allowed),
            (
                DEFILE_SUPPRESS_GRACE_REROLL_FLAG,
                DefilementState::Clear,
                GraceRerollPolicy::Suppressed,
            ),
            (
                DEFILED_RECORD_FLAG,
                DefilementState::GearMarked { level: 0 },
                GraceRerollPolicy::Allowed,
            ),
            (
                DEFILED_RECORD_FLAG | DEFILE_SUPPRESS_GRACE_REROLL_FLAG,
                DefilementState::GearMarked { level: 0 },
                GraceRerollPolicy::Suppressed,
            ),
        ] {
            assert_eq!(DefilementState::read(&item, flags, 0), expected_state);
            assert_eq!(GraceRerollPolicy::from_flags(flags), expected_policy);
        }
    }

    #[test]
    fn defilement_is_a_mode_specific_flag_and_level_pair() {
        for (mode, subtype, eligible, core) in [
            (1, 0, true, false),
            (2, 0, true, false),
            (3, 0, true, false),
            (3, 0x2D32, false, false),
            (9, 0, false, true),
            (0x12, 0, false, false),
        ] {
            let mut item = [0; 416];
            item[0x182] = mode;
            item[0x60..0x64].copy_from_slice(&u32::to_le_bytes(subtype));
            for level in 0..=4 {
                let unmarked = if level == 0 {
                    DefilementState::Clear
                } else {
                    DefilementState::InvalidEncoding
                };
                assert_eq!(DefilementState::read(&item, 0, level), unmarked);
                let marked = if eligible && level <= 3 {
                    DefilementState::GearMarked { level }
                } else if core && level == 0 {
                    DefilementState::CorePendingClear
                } else {
                    DefilementState::InvalidEncoding
                };
                assert_eq!(
                    DefilementState::read(&item, DEFILED_RECORD_FLAG, level),
                    marked
                );
            }
        }
    }
}
