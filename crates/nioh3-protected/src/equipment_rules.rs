//! Natural-generation rules for equipment edits (PC v2.02 tables).
//!
//! Read-only: the rules describe what the game can produce so the editor can
//! offer legal choices and label modded ones. They never refuse an edit.

use std::path::Path;
use std::sync::OnceLock;

use nioh3_domain::effect::EffectTableIndex;
use nioh3_domain::equipment::{EquipmentRules, Finding, RecordAudit, SlotRole};
use serde_json::{json, Value};

use crate::HostError;

static RULES: OnceLock<Option<EquipmentRules<'static>>> = OnceLock::new();

fn load(data_root: &Path) -> Option<EquipmentRules<'static>> {
    let resource =
        nioh3_data::load_effect_resource_for_file_version(data_root, (2, 0, 2, 0)).ok()?;
    let index: &'static EffectTableIndex =
        Box::leak(Box::new(EffectTableIndex::from_resource(&resource).ok()?));
    let graces = resource
        .grace_maps
        .iter()
        .flat_map(|map| map.ranges.iter().map(|range| range.effect_id))
        .collect::<Vec<_>>();
    Some(EquipmentRules::new(index, &resource.item, graces))
}

/// The shared rules, loaded on first use; `None` when the tables are missing.
pub fn rules(data_root: &Path) -> Option<&'static EquipmentRules<'static>> {
    RULES.get_or_init(|| load(data_root)).as_ref()
}

/// Give each written effect the group marker and category bits slot
/// normalization would, so the game shows the new effect's icon.
pub fn fill_effect_markers(data_root: &Path, patch: &mut nioh3_save::character::EquipmentPatch) {
    let Some(rules) = rules(data_root) else {
        return;
    };
    for effect in &mut patch.effects {
        if let Some((group, category)) = u16::try_from(effect.effect_id)
            .ok()
            .and_then(|id| rules.effect_marker(id))
        {
            effect.group = Some(group);
            effect.category = Some(category);
        }
    }
}

/// Fill group/category markers AND sync the familiarity-bonus bit (`+0x0E & 0x10`)
/// and skill-slot bit (`+0x0E & 0x40`) against the record being edited.
pub fn fill_effect_markers_for_record(
    data_root: &Path,
    original: &[u8],
    patch: &mut nioh3_save::character::EquipmentPatch,
) {
    fill_effect_markers(data_root, patch);
    let Some(rules) = rules(data_root) else {
        return;
    };
    if original.len() < nioh3_domain::equipment::EQUIPMENT_RECORD_BYTES {
        return;
    }
    let item_id = u16::from_le_bytes([original[0], original[1]]);
    let Some(item) = rules.item(item_id) else {
        return;
    };
    let level = patch
        .level
        .unwrap_or_else(|| u16::from_le_bytes([original[6], original[7]]));
    let rarity = patch.rarity.unwrap_or(original[0x30]);
    let familiarity = patch.familiarity.unwrap_or_else(|| {
        u32::from_le_bytes([
            original[0x14],
            original[0x15],
            original[0x16],
            original[0x17],
        ])
    });
    let full_fam = u32::from_le_bytes([
        original[0x18],
        original[0x19],
        original[0x1A],
        original[0x1B],
    ]) & 1
        != 0;
    let can_fam = item.can_carry_familiarity(rarity) && (familiarity > 0 || full_fam);
    let random_pool = rules.random_pool(item, rarity);
    let skill_pool = rules.skill_pool(item, rarity);
    for effect in &mut patch.effects {
        if effect.effect_id == nioh3_save::character::EMPTY_EFFECT_ID {
            effect.familiarity_applied = Some(false);
            effect.skill_slot = Some(false);
            continue;
        }
        let Ok(id) = u16::try_from(effect.effect_id) else {
            continue;
        };
        let entry_offset = nioh3_domain::equipment::EFFECT_ENTRY_OFFSET
            + effect.index * nioh3_domain::equipment::EFFECT_ENTRY_BYTES;
        if entry_offset + nioh3_domain::equipment::EFFECT_ENTRY_BYTES > original.len() {
            continue;
        }
        let roll = effect.roll.unwrap_or(original[entry_offset + 0x0C]);
        let base = rules
            .normalized_value_for_item(Some(item), id, roll, rarity, level, false)
            .ok();
        let fam = if can_fam {
            rules
                .normalized_value_for_item(Some(item), id, roll, rarity, level, true)
                .ok()
        } else {
            None
        };
        if matches!(fam, Some((expected, true)) if expected as u32 == effect.value) {
            effect.familiarity_applied = Some(true);
        } else if !can_fam || matches!(base, Some((expected, _)) if expected as u32 == effect.value)
        {
            effect.familiarity_applied = Some(false);
        }
        if item.needs_random_slot_skill_state() {
            let in_skill = skill_pool.iter().any(|row| row.effect_id == id);
            let in_ordinary = random_pool.iter().any(|row| row.effect_id == id);
            if in_skill && !in_ordinary {
                effect.skill_slot = Some(true);
            } else if in_ordinary && !in_skill {
                effect.skill_slot = Some(false);
            }
        }
    }
}

fn role_name(role: SlotRole) -> &'static str {
    match role {
        SlotRole::Innate => "innate",
        SlotRole::Hell => "hell",
        SlotRole::Random => "random",
        SlotRole::Set => "set",
        SlotRole::Grace => "grace",
    }
}

pub(crate) fn finding_json(finding: &Finding) -> Value {
    match finding {
        Finding::UnknownItem => json!({ "code": "unknown_item" }),
        Finding::UnsupportedRarity => json!({ "code": "unsupported_rarity" }),
        Finding::UnverifiedRoute => json!({ "code": "unverified_route" }),
        Finding::SkillStateRequired { slot } => {
            json!({ "code": "skill_state_required", "slot": slot })
        }
        Finding::MultipleSkillSlots => json!({ "code": "multiple_skill_slots" }),
        Finding::UnverifiedAcquisition => json!({"code":"unverified_acquisition"}),
        Finding::InvalidLevel => json!({"code":"invalid_level"}),
        Finding::InvalidPlus => json!({"code":"invalid_plus"}),
        Finding::InvalidFamiliarity => json!({"code":"invalid_familiarity"}),
        Finding::InvalidHellSkill => json!({"code":"invalid_hell_skill"}),
        Finding::InvalidEnhancedSkill => json!({"code":"invalid_enhanced_skill"}),
        Finding::InvalidSetBonusPlus => json!({"code":"invalid_set_bonus_plus"}),
        Finding::SetBonusPlusMissing => json!({"code":"set_bonus_plus_missing"}),
        Finding::CrucibleR5FiveEffectWindow => json!({"code":"crucible_r5_five_effect_window"}),
        Finding::InvalidDefiledState => json!({"code":"invalid_defiled_state"}),
        Finding::DefiledStateUnverified => json!({"code":"defiled_state_unverified"}),
        Finding::EnhancedSkillDeadRoll => json!({"code":"enhanced_skill_dead_roll"}),
        Finding::RewardRequiresContent => json!({ "code": "reward_requires_dlc" }),
        Finding::EffectCount { expected, actual } => {
            json!({ "code": "effect_count", "expected": expected, "actual": actual })
        }
        Finding::UnknownEffect { slot, .. } => json!({ "code": "unknown_effect", "slot": slot }),
        Finding::MissingInnate { .. } => json!({ "code": "missing_innate" }),
        Finding::MissingSet { .. } => json!({ "code": "missing_set" }),
        Finding::MissingGrace => json!({ "code": "missing_grace" }),
        Finding::UnexpectedFixed { slot } => json!({ "code": "unexpected_fixed", "slot": slot }),
        Finding::NotInPool { slot } => json!({ "code": "not_in_pool", "slot": slot }),
        Finding::HellEffectOnNormal { slot } => {
            json!({ "code": "hell_effect_on_normal", "slot": slot })
        }
        Finding::MissingHellEffect => json!({ "code": "missing_hell_effect" }),
        Finding::HellOnIneligibleItem => json!({ "code": "hell_on_ineligible_item" }),
        Finding::StarBelowRarity { slot } => json!({ "code": "star_below_rarity", "slot": slot }),
        Finding::MultipleStars => json!({ "code": "multiple_stars" }),
        Finding::SoulCoreTwoStarsWithoutReroll => {
            json!({ "code": "soul_core_two_stars_without_reroll" })
        }
        Finding::SoulCoreStarsExceedLimit => json!({ "code": "soul_core_stars_exceed_limit" }),
        Finding::StarFlagMismatch { slot } => json!({ "code": "star_flag_mismatch", "slot": slot }),
        Finding::RoleMarkerMismatch {
            slot,
            expected,
            actual,
        } => json!({
            "code": "role_marker_mismatch",
            "slot": slot,
            "expected": expected,
            "actual": actual,
        }),
        Finding::MultipleGraces { slots } => json!({
            "code": "multiple_graces",
            "slot": slots.first().copied().unwrap_or(0),
            "slots": slots,
        }),
        Finding::GroupConflict { slot, other } => {
            json!({ "code": "group_conflict", "slot": slot, "other": other })
        }
        Finding::CategoryCapacity { slot, other, limit } => {
            let mut finding =
                json!({ "code": "category_capacity", "slot": slot, "expected": limit });
            if let Some(other) = other {
                finding["other"] = json!(other);
            }
            finding
        }
        Finding::ValueNotNatural { slot, .. } => {
            json!({ "code": "value_not_natural", "slot": slot })
        }
        Finding::ValueAboveFormula { slot, .. } => {
            json!({ "code": "value_above_formula", "slot": slot })
        }
        Finding::RollOutOfRange { slot, .. } => {
            json!({ "code": "roll_out_of_range", "slot": slot })
        }
        Finding::ReplacedEffect { slot, original, .. } => {
            json!({ "code": "replaced_effect", "slot": slot, "original": original })
        }
    }
}
/// Check the installed affix constraints without requiring an acquisition witness.
pub fn audit_json(data_root: &Path, record: &[u8]) -> Value {
    audit_with_drop_history(data_root, record, None, None)
}

pub(crate) fn record_audit_json(audit: &RecordAudit) -> Value {
    json!({
        "natural": audit.natural(),
        "verdict": audit.verdict(),
        "findings": audit.findings.iter().map(finding_json).collect::<Vec<_>>(),
        "unverified": audit.unverified.iter().map(finding_json).collect::<Vec<_>>(),
    })
}

/// Inventory verdict. Static compatibility is necessary for an ordinary
/// layout, but it cannot prove the item's exact seed or modification path.
pub fn audit_json_replayed(
    data_root: &Path,
    record: &[u8],
    progress: Option<&nioh3_save::character::GenerationProgress>,
) -> Value {
    audit_with_seed_replay(data_root, record, progress, None)
}

/// Use the original birth and mutation rules for exceptional layouts. Ordinary
/// records can pass the installed constraints without a saved acquisition witness.
pub fn audit_with_drop_history(
    data_root: &Path,
    record: &[u8],
    progress: Option<&nioh3_save::character::GenerationProgress>,
    unlocks: Option<&nioh3_save::character::EquipmentDropHistory>,
) -> Value {
    audit_with_policy(
        data_root,
        record,
        progress,
        unlocks,
        AuditPolicy::Constraints,
    )
}

/// An explicitly generated candidate still requires its full native replay evidence.
pub fn audit_with_seed_replay(
    data_root: &Path,
    record: &[u8],
    progress: Option<&nioh3_save::character::GenerationProgress>,
    unlocks: Option<&nioh3_save::character::EquipmentDropHistory>,
) -> Value {
    audit_with_policy(
        data_root,
        record,
        progress,
        unlocks,
        AuditPolicy::SeedReplay,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuditPolicy {
    Constraints,
    SeedReplay,
}

pub(crate) fn penance_carry(
    rules: &EquipmentRules<'_>,
    item: &nioh3_domain::equipment::EquipmentItem,
    record: &[u8],
    roles: &[Option<SlotRole>],
    finding: &Finding,
) -> bool {
    match finding {
        Finding::NotInPool { slot } => {
            let at = 0x38 + slot * 24;
            let effect = record
                .get(at..at + 4)
                .and_then(|raw| u16::try_from(u32::from_le_bytes(raw.try_into().ok()?)).ok());
            effect.is_some_and(|id| {
                (0..record[0x30]).any(|rarity| {
                    let entry_flags = record[at + 0x0A];
                    let pool = if entry_flags & nioh3_domain::equipment::SKILL_RESTRICTED_ENTRY_FLAG
                        != 0
                    {
                        rules.skill_pool(item, rarity)
                    } else {
                        rules.random_pool(item, rarity)
                    };
                    pool.iter().any(|row| row.effect_id == id)
                })
            })
        }
        Finding::RollOutOfRange { roll, .. } => {
            (0..record[0x30]).any(|rarity| matches!(rules.roll_reachable(rarity, *roll), Ok(true)))
        }
        Finding::GroupConflict { .. } => true,
        Finding::EffectCount { expected, actual } => {
            *actual > *expected && *actual <= nioh3_domain::equipment::EFFECT_ENTRY_COUNT
        }
        Finding::UnexpectedFixed { slot } => roles.get(*slot) == Some(&Some(SlotRole::Grace)),
        Finding::MultipleStars => {
            let star_count = (0..nioh3_domain::equipment::EFFECT_ENTRY_COUNT)
                .filter(|slot| {
                    let at = 0x34 + slot * 24;
                    record.get(at + 4..at + 8).is_some_and(|id| id != [0xFF; 4])
                        && record
                            .get(at + 0x0E)
                            .is_some_and(|f| f & nioh3_domain::equipment::STAR_ENTRY_FLAG != 0)
                })
                .count();
            star_count <= 2
        }
        Finding::UnknownItem
        | Finding::UnsupportedRarity
        | Finding::UnverifiedRoute
        | Finding::SkillStateRequired { .. }
        | Finding::MultipleSkillSlots
        | Finding::RewardRequiresContent
        | Finding::UnverifiedAcquisition
        | Finding::InvalidLevel
        | Finding::InvalidPlus
        | Finding::InvalidFamiliarity
        | Finding::InvalidHellSkill
        | Finding::InvalidEnhancedSkill
        | Finding::InvalidSetBonusPlus
        | Finding::SetBonusPlusMissing
        | Finding::CrucibleR5FiveEffectWindow
        | Finding::InvalidDefiledState
        | Finding::DefiledStateUnverified
        | Finding::EnhancedSkillDeadRoll
        | Finding::UnknownEffect { .. }
        | Finding::MissingInnate { .. }
        | Finding::MissingSet { .. }
        | Finding::MissingGrace
        | Finding::HellEffectOnNormal { .. }
        | Finding::MissingHellEffect
        | Finding::HellOnIneligibleItem
        | Finding::StarBelowRarity { .. }
        | Finding::SoulCoreTwoStarsWithoutReroll
        | Finding::SoulCoreStarsExceedLimit
        | Finding::StarFlagMismatch { .. }
        | Finding::RoleMarkerMismatch { .. }
        | Finding::MultipleGraces { .. }
        | Finding::CategoryCapacity { .. }
        | Finding::ValueNotNatural { .. }
        | Finding::ValueAboveFormula { .. }
        | Finding::ReplacedEffect { .. } => false,
    }
}
fn audit_with_policy(
    data_root: &Path,
    record: &[u8],
    progress: Option<&nioh3_save::character::GenerationProgress>,
    unlocks: Option<&nioh3_save::character::EquipmentDropHistory>,
    policy: AuditPolicy,
) -> Value {
    let Some(rules) = rules(data_root) else {
        return Value::Null;
    };
    let mut audit = rules.audit(record);
    if audit
        .findings
        .iter()
        .any(|finding| rules.is_invariant_violation(record, finding))
    {
        return record_audit_json(&audit);
    }
    let deposit_item = record
        .first_chunk::<2>()
        .and_then(|id| rules.item(u16::from_le_bytes(*id)))
        .filter(|item| item.accessory() && matches!(record.get(0x30), Some(4 | 5)));
    if policy == AuditPolicy::Constraints {
        // Apply proven PC v2.02 post-acquisition exceptions for ordinary blacksmith
        // tempering (0x20CBB0C) and Stone of Penance accessory upgrades (0x218ED9C).
        // Hard invariants (category capacity, markers, values, star flags, unknown IDs)
        // were already caught above and remain unnatural.
        let mut remaining = Vec::new();
        for finding in std::mem::take(&mut audit.findings) {
            let blacksmith_legal = matches!(finding, Finding::NotInPool { slot }
                if crate::equipment_seeds::may_be_blacksmith_result(data_root, record, slot));
            let penance_legal = deposit_item
                .is_some_and(|item| penance_carry(rules, item, record, &audit.roles, &finding));
            if !blacksmith_legal && !penance_legal {
                remaining.push(finding);
            }
        }
        audit.findings = remaining;
        if audit.findings.is_empty()
            && audit.unverified.is_empty()
            && unlocks.is_some()
            && matches!(
                crate::equipment_seeds::equipment_content_available(data_root, record, unlocks),
                Some(false)
            )
        {
            audit.unverified.push(Finding::RewardRequiresContent);
        }
        return record_audit_json(&audit);
    }
    use crate::equipment_seeds::{affix_reachability, AffixReachability};
    let writer = match affix_reachability(data_root, record, progress, unlocks) {
        AffixReachability::Verified(writer) => Some(writer.operation()),
        AffixReachability::AcquisitionPending(writer) => {
            let mut result = record_audit_json(&RecordAudit {
                findings: vec![],
                unverified: vec![Finding::UnverifiedAcquisition],
                roles: audit.roles,
            });
            result["affixes_replayed"] = json!(true);
            if let Some(name) = writer.operation() {
                result["native_operation"] = json!(name);
            }
            return result;
        }
        AffixReachability::RequiresContent => {
            let mut result = record_audit_json(&RecordAudit {
                findings: vec![],
                unverified: vec![Finding::RewardRequiresContent],
                roles: audit.roles,
            });
            result["affixes_replayed"] = json!(true);
            return result;
        }
        AffixReachability::Unverified => None,
    };
    if let Some(operation) = writer {
        let mut result = json!({"natural":true, "verdict":"natural", "findings":[],
            "unverified":[], "replayed":true});
        if let Some(name) = operation {
            result["native_operation"] = json!(name);
        }
        return result;
    }
    // A smith option or Stone of Penance carry may have zero initial rarity weight.
    // Without a replay, keep proven narrow post-acquisition candidates unverified
    // instead of falsely calling them unnatural in SeedReplay mode.
    for finding in std::mem::take(&mut audit.findings) {
        let depends_on_old_rarity = deposit_item.is_some_and(|item| match &finding {
            Finding::NotInPool { slot } => {
                let at = 0x38 + slot * 24;
                let effect = record
                    .get(at..at + 4)
                    .and_then(|raw| u16::try_from(u32::from_le_bytes(raw.try_into().ok()?)).ok());
                effect.is_some_and(|id| {
                    (0..record[0x30]).any(|rarity| {
                        let entry_flags = record[at + 0x0A];
                        let pool = if entry_flags
                            & nioh3_domain::equipment::SKILL_RESTRICTED_ENTRY_FLAG
                            != 0
                        {
                            rules.skill_pool(item, rarity)
                        } else {
                            rules.random_pool(item, rarity)
                        };
                        pool.iter().any(|row| row.effect_id == id)
                    })
                })
            }
            Finding::RollOutOfRange { roll, .. } => (0..record[0x30])
                .any(|rarity| matches!(rules.roll_reachable(rarity, *roll), Ok(true))),
            Finding::GroupConflict { .. }
            | Finding::MultipleStars
            | Finding::EffectCount { .. } => true,
            Finding::UnexpectedFixed { slot } => {
                audit.roles.get(*slot) == Some(&Some(SlotRole::Grace))
            }
            Finding::UnknownItem
            | Finding::UnsupportedRarity
            | Finding::UnverifiedRoute
            | Finding::SkillStateRequired { .. }
            | Finding::MultipleSkillSlots
            | Finding::RewardRequiresContent
            | Finding::UnverifiedAcquisition
            | Finding::InvalidLevel
            | Finding::InvalidPlus
            | Finding::InvalidFamiliarity
            | Finding::InvalidHellSkill
            | Finding::InvalidEnhancedSkill
            | Finding::InvalidSetBonusPlus
            | Finding::SetBonusPlusMissing
            | Finding::CrucibleR5FiveEffectWindow
            | Finding::InvalidDefiledState
            | Finding::DefiledStateUnverified
            | Finding::EnhancedSkillDeadRoll
            | Finding::UnknownEffect { .. }
            | Finding::MissingInnate { .. }
            | Finding::MissingSet { .. }
            | Finding::MissingGrace
            | Finding::HellEffectOnNormal { .. }
            | Finding::MissingHellEffect
            | Finding::HellOnIneligibleItem
            | Finding::StarBelowRarity { .. }
            | Finding::SoulCoreTwoStarsWithoutReroll
            | Finding::SoulCoreStarsExceedLimit
            | Finding::StarFlagMismatch { .. }
            | Finding::RoleMarkerMismatch { .. }
            | Finding::MultipleGraces { .. }
            | Finding::CategoryCapacity { .. }
            | Finding::ValueNotNatural { .. }
            | Finding::ValueAboveFormula { .. }
            | Finding::ReplacedEffect { .. } => false,
        });
        if depends_on_old_rarity
            || matches!(finding, Finding::NotInPool { slot }
            if crate::equipment_seeds::may_be_blacksmith_result(data_root, record, slot))
        {
            audit.unverified.push(finding);
        } else {
            audit.findings.push(finding);
        }
    }
    if audit.findings.is_empty() && !audit.unverified.contains(&Finding::UnverifiedRoute) {
        audit.unverified.push(Finding::UnverifiedRoute);
    }
    record_audit_json(&audit)
}

/// A new equipment record's content from an editor request.
///
/// Explicit slot indexes preserve gaps in manual drafts. Older requests use the
/// array position. Template position controls roll and skill eligibility.
/// PC3 derives marker roles from each actual effect ID, alongside its group and
/// category, and the roll its value comes from (the highest roll giving that
/// value, or 100 for a value natural generation never gives). The request is
/// not held to natural values: the preview audits the record like any edit.
pub fn new_equipment(
    data_root: &Path,
    params: &Value,
) -> Result<nioh3_save::character::NewEquipment, HostError> {
    new_equipment_for(data_root, params, None)
}
pub(crate) fn new_equipment_for(
    data_root: &Path,
    params: &Value,
    pc: Option<&'static crate::pc30001::Equipment>,
) -> Result<nioh3_save::character::NewEquipment, HostError> {
    build_equipment(data_root, params, pc, BuildPolicy::Manual).map(|(item, _)| item)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BuildPolicy {
    Manual,
    Loadout,
}

type EquipmentBuild = (nioh3_save::character::NewEquipment, Vec<&'static str>);

/// Only import may keep a known but non-natural combination. Both paths use
/// the same item index, slot markers, value normalization and binary writer.
pub(crate) fn new_equipment_for_loadout(
    data_root: &Path,
    params: &Value,
    pc: &'static crate::pc30001::Equipment,
) -> Result<EquipmentBuild, HostError> {
    build_equipment(data_root, params, Some(pc), BuildPolicy::Loadout)
}

fn build_equipment(
    data_root: &Path,
    params: &Value,
    pc: Option<&'static crate::pc30001::Equipment>,
    policy: BuildPolicy,
) -> Result<EquipmentBuild, HostError> {
    let mut violations = Vec::new();
    let mut report = |code: &'static str, check: Result<(), HostError>| -> Result<(), HostError> {
        if let Err(error) = check {
            if policy == BuildPolicy::Manual {
                return Err(error);
            }
            if !violations.contains(&code) {
                violations.push(code);
            }
        }
        Ok(())
    };
    use nioh3_save::character::{NewEntryRole, NewEquipment, NewEquipmentEffect, EMPTY_EFFECT_ID};
    let rules = match pc {
        Some(e) => {
            report(
                "equipment_field_out_of_range",
                crate::pc30001::validate(params),
            )?;
            e.rules()
        }
        None => loaded(data_root)?,
    };
    let item_id = param_u64(params, "item_id", u64::from(u16::MAX))? as u16;
    let rarity = param_u64(params, "rarity", 5)? as u8;
    let level = param_u64(params, "level", u64::from(u16::MAX))? as u16;
    let plus = params
        .get("plus")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(u64::from(u16::MAX)) as u16;
    let hell = params.get("hell").and_then(Value::as_bool).unwrap_or(false);
    let hell_skill = params
        .get("hell_skill")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(u64::from(u16::MAX)) as u16;
    let enhanced_skill = params
        .get("enhanced_skill")
        .map(|value| {
            value
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .ok_or_else(HostError::invalid_request)
        })
        .transpose()?;
    let item = rules.item(item_id).copied().ok_or_else(|| {
        HostError::rejected("This item cannot be added: it is not in the equipment tables")
    })?;
    if hell && !item.hell_capable() {
        report(
            "equipment_hell_ineligible",
            Err(HostError::rejected(
                "This item cannot be added as a hell weapon",
            )),
        )?;
    }
    if let Some(e) = pc {
        let ineligible = hell
            && (!item.hell_capable()
                || !nioh3_pc30001::equipment_rules::hell_eligible(
                    e.r.item(item_id).map_err(HostError::rejected)?,
                    0,
                    true,
                ));
        report(
            if ineligible {
                "equipment_hell_ineligible"
            } else {
                "equipment_hell_skill_invalid"
            },
            e.check_hell(item_id, level, hell, hell_skill, 0),
        )?;
        report(
            "equipment_enhanced_skill_invalid",
            e.check_enhanced_skill(item_id, rarity, hell, enhanced_skill.unwrap_or(0), 0),
        )?;
    } else if enhanced_skill.unwrap_or(0) != 0 {
        return Err(HostError::coded(
            "INVALID_ENHANCED_SKILL",
            "Enhanced martial arts require PC 3.x",
        ));
    }
    let roles = match rules.slot_roles(&item, rarity, hell) {
        Some(roles) => roles,
        None => {
            report(
                "equipment_rarity_slot_invalid",
                Err(HostError::rejected(
                    "This item cannot be added at this rarity",
                )),
            )?;
            Vec::new()
        }
    };
    let requested = params
        .get("effects")
        .and_then(Value::as_array)
        .ok_or_else(HostError::invalid_request)?;
    if requested.len() > nioh3_save::character::EQUIPMENT_EFFECT_COUNT {
        return Err(HostError::invalid_request());
    }
    let skill_pool = rules.skill_pool(&item, rarity);
    let random_pool = rules.random_pool(&item, rarity);
    let mut effects = std::array::from_fn(|_| None);
    for (position, effect) in requested.iter().enumerate() {
        let index = match effect.get("index") {
            Some(index) => index
                .as_u64()
                .and_then(|index| usize::try_from(index).ok())
                .ok_or_else(HostError::invalid_request)?,
            None => position,
        };
        let slot = effects
            .get_mut(index)
            .ok_or_else(HostError::invalid_request)?;
        if slot.is_some() {
            return Err(HostError::invalid_request());
        }
        let effect_id = effect
            .get("effect_id")
            .and_then(Value::as_u64)
            .and_then(|value| u16::try_from(value).ok())
            .ok_or_else(HostError::invalid_request)?;
        if u32::from(effect_id) == EMPTY_EFFECT_ID {
            return Err(HostError::invalid_request());
        }
        let value = effect
            .get("value")
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(HostError::invalid_request)?;
        let (group, category) = rules
            .effect_marker(effect_id)
            .ok_or_else(|| HostError::rejected(format!("Unknown effect {effect_id:#06x}")))?;
        if policy == BuildPolicy::Loadout && index >= roles.len() {
            report(
                "equipment_rarity_slot_invalid",
                Err(HostError::rejected("Slot exceeds rarity cap")),
            )?;
        }
        let structural_role = match roles.get(index).copied().unwrap_or(SlotRole::Random) {
            SlotRole::Innate => NewEntryRole::Innate,
            SlotRole::Hell => NewEntryRole::Hell,
            SlotRole::Random => NewEntryRole::Random,
            SlotRole::Grace => NewEntryRole::Grace,
            SlotRole::Set => NewEntryRole::Set,
        };
        let roll = match structural_role {
            NewEntryRole::Grace | NewEntryRole::Set => 0,
            NewEntryRole::Innate | NewEntryRole::Hell | NewEntryRole::Random => match pc {
                Some(e) => e
                    .values(effect_id, Some(item_id), rarity, level, false)
                    .ok(),
                None => rules
                    .legal_values_for_item(Some(&item), effect_id, rarity, level)
                    .ok(),
            }
            .and_then(|values| {
                values
                    .iter()
                    .find(|legal| i64::from(legal.value) == i64::from(value))
                    .map(|legal| legal.roll_max)
            })
            .unwrap_or(100),
        };
        let star = effect
            .get("star")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| {
                rules
                    .effect(effect_id)
                    .is_some_and(|definition| definition.normalization_flags & 0x08 != 0)
            });
        let skill_slot = structural_role == NewEntryRole::Random
            && item.needs_random_slot_skill_state()
            && skill_pool.iter().any(|entry| entry.effect_id == effect_id)
            && !random_pool.iter().any(|entry| entry.effect_id == effect_id);
        // Structural eligibility governs roll and skill state. PC3 markers
        // describe the actual ID even on a modded, out-of-template slot.
        let role = if let Some(equipment) = pc {
            use nioh3_save::character::SlotRole as Marker;
            let template = equipment.r.item(item_id).map_err(HostError::rejected)?;
            match equipment.classify_effect_role(template, effect_id)?.0 {
                Marker::Grace => NewEntryRole::Grace,
                Marker::Set => NewEntryRole::Set,
                Marker::Ordinary => match structural_role {
                    NewEntryRole::Grace | NewEntryRole::Set => NewEntryRole::Random,
                    NewEntryRole::Innate | NewEntryRole::Hell | NewEntryRole::Random => {
                        structural_role
                    }
                },
                Marker::Empty => {
                    return Err(HostError::coded(
                        "EQUIPMENT_EFFECT_ID_UNSUPPORTED",
                        "Empty manual effect",
                    ))
                }
            }
        } else {
            structural_role
        };
        *slot = Some(NewEquipmentEffect {
            role,
            effect_id: u32::from(effect_id),
            value,
            roll,
            star,
            skill_slot,
            group,
            category,
        });
    }
    let set_bonus_plus_eligible = pc
        .map(|e| e.r.item(item_id))
        .transpose()
        .map_err(HostError::rejected)?
        .is_some_and(|row| nioh3_pc30001::equipment_rules::set_bonus_plus_eligible(row, rarity));
    let set_bonus_plus = match params.get("set_bonus_plus") {
        Some(value) => {
            let requested = value.as_bool().ok_or_else(HostError::invalid_request)?;
            if requested && !set_bonus_plus_eligible {
                report(
                    "equipment_set_bonus_plus_invalid",
                    Err(HostError::rejected(
                        "Set Bonus+ is not valid for this item and rarity",
                    )),
                )?;
            }
            requested
        }
        None => set_bonus_plus_eligible,
    };
    let reroll_count = if let Some(equipment) = pc.filter(|_| item.soul_core()) {
        let total_stars = effects
            .iter()
            .flatten()
            .filter(|effect| effect.star)
            .count();
        let random_valid_stars = effects
            .iter()
            .enumerate()
            .skip(2)
            .filter(|(_, slot)| {
                slot.as_ref().is_some_and(|effect| {
                    effect.star
                        && u16::try_from(effect.effect_id)
                            .ok()
                            .and_then(|id| equipment.r.effect(id).ok())
                            .is_some_and(|row| row[0x20] & 8 != 0)
                })
            })
            .count();
        u16::from(
            total_stars == random_valid_stars
                && ((rarity >= 3 && random_valid_stars == 2)
                    || (rarity == 2 && random_valid_stars == 1)),
        )
    } else {
        0
    };
    Ok((
        NewEquipment {
            item_id,
            level,
            plus,
            rarity,
            hell,
            hell_skill,
            enhanced_skill,
            set_bonus_plus,
            reroll_count,
            effects,
        },
        violations,
    ))
}

fn param_u64(params: &Value, key: &str, max: u64) -> Result<u64, HostError> {
    params
        .get(key)
        .and_then(Value::as_u64)
        .filter(|value| *value <= max)
        .ok_or_else(|| HostError::rejected(format!("{key} is missing or out of range")))
}

fn loaded(data_root: &Path) -> Result<&'static EquipmentRules<'static>, HostError> {
    rules(data_root)
        .ok_or_else(|| HostError::rejected("Equipment rules are unavailable for this game version"))
}

pub(crate) fn definition_ids(rules: &EquipmentRules<'_>) -> Value {
    // Ordinal 901 +06..+1B. A single zero-valued roll proves nothing.
    let fixed_zero = rules.effect_definitions().filter(|e| {
        e.curve_selector == 0
            && e.base_value == 0
            && e.roll_low == 0
            && e.roll_high == 0
            && e.addition_fields == [0; 7]
    });
    json!({
        "supported": rules.effect_definitions().map(|e| e.effect_id).collect::<std::collections::BTreeSet<_>>(),
        "grace": rules.graces().collect::<Vec<_>>(),
        "set": rules.set_effects(),
        "fixed_zero": fixed_zero.map(|e| e.effect_id).collect::<std::collections::BTreeSet<_>>(),
    })
}

/// `save.equipment_rules`: what natural generation places in each slot of one item.
pub fn equipment_rules_json(data_root: &Path, params: &Value) -> Result<Value, HostError> {
    equipment_rules_json_for(data_root, params, None)
}
pub(crate) fn equipment_rules_json_for(
    data_root: &Path,
    params: &Value,
    pc: Option<&'static crate::pc30001::Equipment>,
) -> Result<Value, HostError> {
    rule_projection(data_root, params, pc, false)
}

fn rule_projection(
    data_root: &Path,
    params: &Value,
    pc: Option<&'static crate::pc30001::Equipment>,
    compact: bool,
) -> Result<Value, HostError> {
    let rules = match pc {
        Some(e) => {
            crate::pc30001::validate(params)?;
            e.rules()
        }
        None => loaded(data_root)?,
    };
    let item_id = param_u64(params, "item_id", u64::from(u16::MAX))? as u16;
    let rarity = param_u64(params, "rarity", 255)? as u8;
    let level = param_u64(params, "level", u64::from(u16::MAX))? as u16;
    let hell = params.get("hell").and_then(Value::as_bool).unwrap_or(false);
    let familiarity_active = params
        .get("familiarity_active")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let Some(item) = rules.item(item_id).copied() else {
        return Ok(json!({ "item_id": item_id, "known": false }));
    };
    let roles = rules
        .slot_roles(&item, rarity, hell)
        .map(|roles| roles.into_iter().map(role_name).collect::<Vec<_>>());
    // Keep the best value and its roll together. The greatest raw value is
    // not necessarily best for effects whose value decreases with the roll.
    let candidate = |effect_id: u16, star: bool| {
        let values = if let Some(e) = pc {
            e.values(effect_id, Some(item_id), rarity, level, familiarity_active)
                .unwrap_or_default()
        } else {
            rules
                .legal_values_for_item_with_familiarity(
                    Some(&item),
                    effect_id,
                    rarity.min(5),
                    level,
                    familiarity_active,
                )
                .unwrap_or_default()
        };
        let min = values.iter().map(|value| value.value).min().unwrap_or(0);
        let max = values.iter().map(|value| value.value).max().unwrap_or(0);
        let (group, masks) = rules.conflict_key(effect_id).unwrap_or((0, [0, 0]));
        if compact {
            let best = values.last();
            return json!([
                effect_id,
                star,
                best.map(|_| min),
                best.map(|_| max),
                group,
                masks[0],
                masks[1],
                best.map(|v| v.value),
                best.map(|v| v.roll_max),
                rules.effect_skill_key(effect_id)
            ]);
        }
        let mut entry = json!({
            "effect_id": effect_id,
            "star": star,
            "min": min,
            "max": max,
            "group": group,
            "masks": masks,
        });
        if let Some(best) = values.last() {
            entry["best"] = json!({ "value": best.value, "roll": best.roll_max });
        }
        if let Some(skill_key) = rules.effect_skill_key(effect_id) {
            entry["skill_key"] = json!(skill_key);
        }
        entry
    };
    let random_pool = rules.random_pool(&item, rarity);
    let random = random_pool
        .iter()
        .map(|effect| candidate(effect.effect_id, effect.star))
        .collect::<Vec<_>>();
    let mut skill_pool = rules.skill_pool(&item, rarity);
    if let Some(e) = pc {
        skill_pool.retain(|x| {
            rules
                .effect_skill_key(x.effect_id)
                .is_some_and(|k| e.skills.contains(&k))
        });
    }
    let skill_random = skill_pool
        .iter()
        .map(|effect| candidate(effect.effect_id, effect.star))
        .collect::<Vec<_>>();
    let hell_ids = rules.hell_pool(&item);
    let hell_pool = hell_ids
        .iter()
        .map(|&effect_id| candidate(effect_id, false))
        .collect::<Vec<_>>();
    let environment_by_effect: std::collections::BTreeMap<_, _> = random_pool
        .iter()
        .chain(&skill_pool)
        .map(|entry| entry.effect_id)
        .chain(hell_ids.iter().copied())
        .filter_map(|id| rules.effect(id).map(|effect| (id, (effect.flags >> 6) & 3)))
        .collect();
    let mut response = json!({
        "item_id": item_id,
        "known": true,
        "rarity": rarity,
        "level": level,
        "hell": hell,
        "hell_capable": item.hell_capable(),
        "soul_core": item.soul_core(),
        "familiarity_cap": item.familiarity_cap(rarity),
        "affix_context": {
            "skill_state_required": item.needs_random_slot_skill_state()
                && roles.as_ref().is_some_and(|roles| roles.contains(&"random")),
            "environment_by_effect": environment_by_effect,
        },
        "roles": roles,
        "innate": item.innate_effects.iter().flatten().collect::<Vec<_>>(),
        "set_effect": item.set_effect,
        "graces": rules.graces().collect::<Vec<_>>(),
        "hell_skills": rules.hell_skills(&item, level),
    });
    if compact {
        response["pools"] = json!({"random": random, "skill": skill_random, "hell": hell_pool});
    } else {
        response["definition_ids"] = definition_ids(rules);
        response["random_pool"] = Value::Array(random);
        response["skill_pool"] = Value::Array(skill_random);
        response["hell_pool"] = Value::Array(hell_pool);
    }
    if let Some(e) = pc {
        let row = e.r.item(item_id).map_err(HostError::rejected)?;
        response["hell_capable"] =
            json!(nioh3_pc30001::equipment_rules::hell_eligible(row, 0, true));
        response["hell_skills"] = json!(e.hell_skills(item_id, level));
        response["enhanced_skills"] = json!(e
            .enhanced_skills(item_id)
            .into_iter()
            .map(|s| json!({"skill": s.skill, "bonus_kind": s.bonus_kind.as_str()}))
            .collect::<Vec<_>>());
        response["set_bonus_plus_eligible"] = json!(
            nioh3_pc30001::equipment_rules::set_bonus_plus_eligible(row, rarity)
        );
        response["familiarity_cap"] =
            json!(nioh3_pc30001::equipment_rules::familiarity_cap(row, rarity));
        let mask = crate::pc30001::mask(params)?;
        let graces = projected_graces(e, row, rarity, mask, hell)?;
        let bs_graces = e.blacksmith_graces(row, rarity, hell);
        if !compact {
            let mut meta_ids = std::collections::BTreeSet::new();
            meta_ids.extend(item.innate_effects.into_iter().flatten());
            if let Some(s) = item.set_effect {
                meta_ids.insert(s);
            }
            meta_ids.extend(random_pool.iter().map(|effect| effect.effect_id));
            meta_ids.extend(skill_pool.iter().map(|effect| effect.effect_id));
            meta_ids.extend(hell_ids.iter().copied());
            meta_ids.extend(graces.iter().copied());
            meta_ids.extend(bs_graces.iter().copied());
            let effect_metadata: std::collections::BTreeMap<String, Value> = meta_ids
                .into_iter()
                .filter_map(|id| {
                    e.effect_metadata_json(id)
                        .map(|meta| (id.to_string(), meta))
                })
                .collect();
            response["effect_metadata"] = json!(effect_metadata);
            response["starred_effect_ids"] = json!(e.starred_effect_ids());
            response["known_effect_ranges"] = json!(e.known_effect_ranges());
        }
        response["graces"] = json!(graces);
        response["blacksmith_graces"] = json!(bs_graces);
        response["mode_mask"] = json!(mask);
        response["installed_rules"] = e
            .facts(item_id, rarity, level)
            .map_err(HostError::rejected)?;
    }
    if let Some(limits) = rules.category_limits(&item, rarity) {
        let innates = item.innate_effects.into_iter().flatten();
        let effects: std::collections::BTreeMap<_, _> = innates
            .clone()
            .chain(
                random_pool
                    .iter()
                    .chain(&skill_pool)
                    .map(|effect| effect.effect_id),
            )
            .chain(hell_ids)
            .filter_map(|id| rules.effect_category(id).map(|category| (id, category)))
            .collect();
        let fixed_keys: std::collections::BTreeMap<_, _> = innates
            .chain(item.set_effect)
            .chain(rules.graces())
            .filter_map(|id| {
                rules
                    .conflict_key(id)
                    .map(|(group, masks)| (id, [u32::from(group), masks[0], masks[1]]))
            })
            .collect();
        response["category_limits"] =
            json!({ "limits": limits, "effects": effects, "fixed_keys": fixed_keys });
    }
    Ok(response)
}

type Installed = &'static crate::pc30001::Equipment;

pub(crate) fn equipment_definitions(e: Installed) -> Value {
    e.definitions
        .get_or_init(|| {
            json!({
                "definitions_revision": e.r.parameter_digest(),
                "definition_ids": definition_ids(e.rules()),
                "starred_effect_ids": e.starred_effect_ids(),
            })
        })
        .clone()
}

fn projected_graces(
    e: Installed,
    row: &[u8; 416],
    rarity: u8,
    mask: u8,
    hell: bool,
) -> Result<std::collections::BTreeSet<u16>, HostError> {
    let mut graces = std::collections::BTreeSet::new();
    for type_class in 1..=5 {
        graces.extend(e.graces(
            row,
            rarity,
            mask,
            hell,
            nioh3_domain::equipment_generation::PlayerState {
                type_class,
                progress: [65535; 4],
            },
        )?);
    }
    Ok(graces)
}

// Only Grace varies with the mask. Bits 0..2 are R4 and 3..5 are R5.
fn comparison(
    e: Installed,
    id: u16,
    hell: bool,
    active: &Value,
    pools: &Value,
) -> Result<Value, HostError> {
    use std::collections::BTreeMap;
    let mut cache = e
        .comparisons
        .lock()
        .map_err(|_| HostError::rejected("PC3 cache unavailable"))?;
    if let Some(hit) = cache.get(&(id, hell)) {
        return Ok(hit.clone());
    }
    let rules = e.rules();
    let item = rules
        .item(id)
        .ok_or_else(|| HostError::rejected("Unknown equipment item"))?;
    let row = e.r.item(id).map_err(HostError::rejected)?;
    let mut random = BTreeMap::<u16, u8>::new();
    let mut skill = BTreeMap::<u16, u8>::new();
    let mut grace = BTreeMap::<u16, u8>::new();
    for rarity in [4, 5] {
        let shift = (rarity - 4) * 3;
        if active["rarity"] == rarity {
            for (pool, target) in [("random", &mut random), ("skill", &mut skill)] {
                for entry in pools[pool].as_array().into_iter().flatten() {
                    *target.entry(pool_id(&entry[0])?).or_default() |= 7 << shift;
                }
            }
        } else {
            for candidate in rules.random_pool(item, rarity) {
                *random.entry(candidate.effect_id).or_default() |= 7 << shift;
            }
            for candidate in rules.skill_pool(item, rarity) {
                if rules
                    .effect_skill_key(candidate.effect_id)
                    .is_some_and(|k| e.skills.contains(&k))
                {
                    *skill.entry(candidate.effect_id).or_default() |= 7 << shift;
                }
            }
        }
        for mask in [1, 2, 4] {
            let ids = if active["rarity"] == rarity && active["mode_mask"] == mask {
                active["graces"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(pool_id)
                    .collect::<Result<_, _>>()?
            } else {
                projected_graces(e, row, rarity, mask, hell)?
            };
            for effect in ids {
                *grace.entry(effect).or_default() |= mask << shift;
            }
        }
    }
    let pairs = |m: BTreeMap<u16, u8>| m.into_iter().collect::<Vec<_>>();
    let result = json!({"random":pairs(random),"skill":pairs(skill),"grace":pairs(grace),
        "hell":rules.hell_pool(item).into_iter().map(|id|(id,63)).collect::<Vec<_>>()});
    if cache.len() >= 24 {
        cache.pop_first();
    }
    cache.insert((id, hell), result.clone());
    Ok(result)
}

fn pool_id(v: &Value) -> Result<u16, HostError> {
    v.as_u64()
        .and_then(|id| u16::try_from(id).ok())
        .ok_or_else(|| HostError::rejected("Invalid pool identity"))
}

pub(crate) fn equipment_selection(
    root: &Path,
    params: &Value,
    e: Installed,
) -> Result<Value, HostError> {
    crate::pc30001::validate(params)?;
    let id = param_u64(params, "item_id", 65535)? as u16;
    let rarity = param_u64(params, "rarity", 5)? as u8;
    let level = param_u64(params, "level", 200)?;
    let row = e.r.item(id).map_err(HostError::rejected)?;
    let cap = nioh3_pc30001::equipment_rules::familiarity_cap(row, rarity);
    let familiarity = param_u64(params, "familiarity", u32::MAX.into())?;
    let eligible = params["adding"] == false && cap > 0 && familiarity > 0;
    let full = eligible && familiarity >= u64::from(cap);
    let mut input = params.clone();
    input["familiarity_active"] = json!(full);
    let mut rules = rule_projection(root, &input, Some(e), true)?;
    let pools = rules
        .as_object_mut()
        .and_then(|r| r.remove("pools"))
        .ok_or_else(|| HostError::rejected("Unknown equipment item"))?;
    let comparison = comparison(e, id, params["hell"] == true, &rules, &pools)?;
    let mut seen = [false; 7];
    let mut outcomes = Vec::new();
    let mut resolved = std::collections::BTreeMap::new();
    for slot in params["slots"]
        .as_array()
        .ok_or_else(HostError::invalid_request)?
    {
        let index = param_u64(slot, "index", 6)? as usize;
        if std::mem::replace(&mut seen[index], true) {
            return Err(HostError::rejected("Duplicate equipment slot"));
        }
        let effect = param_u64(slot, "effect_id", 65535)?;
        let active = eligible
            && (full || (slot["original_applied"] == true && slot["original_id"] == effect));
        let result = resolved.entry((effect, active)).or_insert_with(|| {
            effect_values_json_for(
                root,
                &json!({"item_id":id,"rarity":rarity,"level":level,
                "effect_id":effect,"familiarity_active":active}),
                Some(e),
            )
            .ok()
            .filter(|v| v["values"].as_array().is_some_and(|rows| !rows.is_empty()))
        });
        let mut outcome = json!({"index":index,"effect_id":effect,"familiarity_active":active,"state":"unavailable"});
        if let Some(entries) = result {
            outcome["state"] = json!("ready");
            outcome["entries"] = entries.clone();
        }
        outcomes.push(outcome);
    }
    Ok(
        json!({"definitions_revision":e.r.parameter_digest(),"rules":rules,"familiarity_active":full,
        "pools":pools,"comparison":comparison,"slots":outcomes}),
    )
}

/// `save.effect_values`: every raw value an effect naturally takes, worst first.
pub fn effect_values_json(data_root: &Path, params: &Value) -> Result<Value, HostError> {
    effect_values_json_for(data_root, params, None)
}
pub(crate) fn effect_values_json_for(
    data_root: &Path,
    params: &Value,
    pc: Option<&'static crate::pc30001::Equipment>,
) -> Result<Value, HostError> {
    let rules = match pc {
        Some(e) => {
            crate::pc30001::validate(params)?;
            e.rules()
        }
        None => loaded(data_root)?,
    };
    let effect_id = param_u64(params, "effect_id", u64::from(u16::MAX))? as u16;
    let rarity = param_u64(params, "rarity", 5)? as u8;
    let level = param_u64(params, "level", u64::from(u16::MAX))? as u16;
    let star = rules
        .effect(effect_id)
        .map(|effect| effect.normalization_flags & 0x08 != 0);
    let item = if params.get("item_id").is_some() {
        let id = param_u64(params, "item_id", u64::from(u16::MAX))? as u16;
        Some(
            rules
                .item(id)
                .ok_or_else(|| HostError::rejected("Unknown equipment item"))?,
        )
    } else {
        None
    };
    let familiarity_active = params
        .get("familiarity_active")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let values = match pc {
        Some(e) => e
            .values(
                effect_id,
                item.map(|i| i.item_id),
                rarity,
                level,
                familiarity_active,
            )
            .map_err(HostError::rejected)?,
        None => rules
            .legal_values_for_item_with_familiarity(
                item,
                effect_id,
                rarity,
                level,
                familiarity_active,
            )
            .map_err(|error| HostError::rejected(format!("{error:?}")))?,
    };
    let mut response = json!({
        "effect_id": effect_id,
        "rarity": rarity,
        "level": level,
        "star": star,
        "values": values
            .iter()
            .map(|value| json!({
                "value": value.value,
                "roll_min": value.roll_min,
                "roll_max": value.roll_max,
                "probability": value.probability,
                "top_fraction": value.top_fraction,
            }))
            .collect::<Vec<_>>(),
    });
    if let Some(e) = pc {
        use nioh3_pc30001::equipment_rules::{familiarity_cap, secondary, Grade};
        let row = item
            .map(|i| e.r.item(i.item_id))
            .transpose()
            .map_err(HostError::rejected)?;
        let value_level = Grade::new(rarity)
            .map_err(HostError::rejected)?
            .value_level(level);
        let familiar = row.is_some_and(|i| familiarity_cap(i, rarity) > 0);
        let accessory = row.is_some_and(secondary);
        // Include theoretical rolls separately. The probability list above
        // covers only outcomes reachable through the rarity lottery.
        for (name, active) in [("by_roll", false), ("by_roll_familiar", familiar)] {
            let rolls = (0..=100)
                .map(|roll| {
                    e.r.normalize_slot(effect_id, roll, value_level, active, accessory)
                        .map(|v| v.value)
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(HostError::rejected)?;
            response[name] = json!(rolls);
        }
    }
    Ok(response)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn data() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    /// Every samurai and ninja weapon type that can become a hell weapon has
    /// hell martial skills: the axe once had none because the captured table
    /// started four rows late (43 rows in the game, 39 captured).
    #[test]
    fn every_hell_capable_melee_weapon_type_has_hell_skills() {
        let names: Value = serde_json::from_str(
            &std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/workshop/item-names.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let mut types = std::collections::BTreeMap::<String, bool>::new();
        for (id, row) in names["items"].as_object().unwrap() {
            if row[1] != "武器" || !(row[3] == "武士武器" || row[3] == "忍者武器") {
                continue;
            }
            let rules = equipment_rules_json(
                &data(),
                &json!({ "item_id": id.parse::<u16>().unwrap(), "rarity": 4, "level": 170, "hell": true }),
            )
            .unwrap();
            if rules["hell_capable"] == true {
                let has = !rules["hell_skills"].as_array().unwrap().is_empty();
                *types
                    .entry(row[2].as_str().unwrap().to_string())
                    .or_default() |= has;
            }
        }
        assert_eq!(types.len(), 16, "{types:?}");
        let missing: Vec<_> = types.iter().filter(|(_, has)| !**has).collect();
        assert!(
            missing.is_empty(),
            "weapon types without hell skills: {missing:?}"
        );
    }

    #[test]
    fn a_katana_lists_its_slots_pools_and_hell_skills() {
        let rules = equipment_rules_json(
            &data(),
            &json!({ "item_id": 0x4BF7, "rarity": 4, "level": 170, "hell": true }),
        )
        .unwrap();
        assert_eq!(rules["known"], true);
        assert_eq!(rules["soul_core"], false);
        assert_eq!(
            rules["roles"],
            json!(["hell", "random", "random", "random", "grace"])
        );
        assert_eq!(rules["hell_skills"], json!([0xC0C1, 0x3435, 0xAC06]));
        assert!(rules["hell_pool"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["effect_id"] == 0x8641 && entry["max"].as_i64() > Some(0)));
        assert!(rules["random_pool"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["effect_id"] == 0x31D0 && entry["star"] == true));
        // Every drawn candidate carries its exclusion key; the star 武技精力伤害
        // shares group 0x9AE9 with its ordinary row.
        let pool = rules["random_pool"].as_array().unwrap();
        assert!(pool
            .iter()
            .all(|entry| entry["group"].is_u64() && entry["masks"].as_array().unwrap().len() == 2));
        assert!(pool
            .iter()
            .any(|entry| entry["effect_id"] == 0x31D0 && entry["group"] == 0x9AE9));
    }

    #[test]
    fn restricted_skill_state_and_runtime_lanes_are_projected_to_the_editor() {
        let rules = equipment_rules_json(
            &data(),
            &json!({ "item_id": 0x066A, "rarity": 4, "level": 170 }),
        )
        .unwrap();
        let context = &rules["affix_context"];
        assert_eq!(context["skill_state_required"], true);
        assert!(context["environment_by_effect"]
            .as_object()
            .unwrap()
            .values()
            .all(|mask| matches!(mask.as_u64(), Some(1..=3))));

        let ordinary_rules = equipment_rules_json(
            &data(),
            &json!({ "item_id": 0x8E02, "rarity": 4, "level": 170 }),
        )
        .unwrap();
        let context = &ordinary_rules["affix_context"];
        assert_eq!(context["skill_state_required"], false);
        assert_eq!(context["environment_by_effect"][0xE6FD.to_string()], 1);
    }

    #[test]
    fn written_effects_get_the_marker_the_blacksmith_writes() {
        // Live PC v2.02: a blacksmith replacement to 火枪伤害 0xB3DB wrote
        // group 0x90D7 and category bits 0x1B into the entry.
        let mut patch = nioh3_save::character::EquipmentPatch {
            effects: vec![nioh3_save::character::EquipmentEffectPatch {
                fixed_marker: Default::default(),
                index: 3,
                effect_id: 0xB3DB,
                value: 33,
                roll: Some(99),
                star: Some(false),
                role: None,
                group: None,
                category: None,
                familiarity_applied: None,
                skill_slot: None,
            }],
            ..Default::default()
        };
        fill_effect_markers(&data(), &mut patch);
        assert_eq!(patch.effects[0].group, Some(0x90D7));
        assert_eq!(patch.effects[0].category, Some(0x1B));
    }

    #[test]
    fn installed_compact_selection() -> Result<(), String> {
        let Some(path) = crate::pc30001_test_input::game() else {
            return Ok(());
        };
        let e = Box::leak(Box::new(crate::pc30001::Equipment::load(&path)?));
        let mut contract = crate::contract::Contract::load(&data().join("../packages/contracts"))?;
        contract.enable_pc30001()?;
        let definitions = equipment_definitions(e);
        let frame = |value: &Value| json!({"protocol":1,"ok":true,"id":"selection","result":value});
        assert!(contract.response_valid(&frame(&definitions)));
        let known = e
            .known_effect_ranges()
            .iter()
            .flat_map(|[lo, hi]| *lo..=*hi)
            .collect::<Vec<_>>();
        assert_eq!(definitions["definition_ids"]["supported"], json!(known));
        let mut cases = vec![];
        for (item, rarity, level, mode_mask) in [(31292, 5, 190, 1), (21631, 4, 200, 4)] {
            let slots = [26925,28297,13705,60566,59105,54115,26925].into_iter().enumerate().map(|(i,effect)|
                json!({"index":i,"effect_id":effect,"original_id":effect,"original_applied":i==0})).collect::<Vec<_>>();
            let mut params = json!({"item_id":item,"rarity":rarity,"mode_mask":mode_mask,"level":level,
                "hell":false,"adding":false,"familiarity":1,"slots":slots});
            for role in ["save", "runtime"] {
                assert!(contract.request_valid(&json!({"protocol":1,"id":"q","method":format!("{role}.equipment_selection"),"params":params})));
            }
            let result =
                equipment_selection(&data(), &params, e).map_err(|err| format!("{err:?}"))?;
            let bytes = serde_json::to_vec(&frame(&result)).unwrap().len();
            eprintln!("item {item} selection {bytes} bytes");
            assert!(bytes <= 128 * 1024);
            assert!(contract.response_valid(&frame(&result)));
            assert!(result["rules"].get("definition_ids").is_none());
            assert_eq!(
                result["definitions_revision"],
                definitions["definitions_revision"]
            );
            assert_eq!(
                result["slots"][0]["familiarity_active"],
                result["rules"]["familiarity_cap"] != 0
            );
            assert_eq!(result["slots"][6]["familiarity_active"], false);
            for (bit, (grade, mask)) in [(4, 1), (4, 2), (4, 4), (5, 1), (5, 2), (5, 4)]
                .into_iter()
                .enumerate()
            {
                let legacy = equipment_rules_json_for(
                    &data(),
                    &json!({"item_id":item,"level":level,"rarity":grade,"mode_mask":mask}),
                    Some(e),
                )
                .unwrap();
                for (pool, key) in [
                    ("random", "random_pool"),
                    ("skill", "skill_pool"),
                    ("hell", "hell_pool"),
                    ("grace", "graces"),
                ] {
                    let ids = |v: &Value| v.as_u64().unwrap();
                    let expected = legacy[key]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| {
                            if pool == "grace" {
                                ids(v)
                            } else {
                                ids(&v["effect_id"])
                            }
                        })
                        .collect::<std::collections::BTreeSet<_>>();
                    let actual = result["comparison"][pool]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|pair| ids(&pair[1]) & (1 << bit) != 0)
                        .map(|pair| ids(&pair[0]))
                        .collect::<std::collections::BTreeSet<_>>();
                    assert_eq!(actual, expected);
                }
            }
            cases.push(json!({"params":params,"result":result}));
            params["slots"][1]["index"] = json!(0);
            assert!(equipment_selection(&data(), &params, e).is_err());
        }
        if let Some(dir) = std::env::var_os("NIOH3_SELECTION_FIXTURE_DIR") {
            std::fs::write(
                Path::new(&dir).join("selection.json"),
                serde_json::to_vec(&json!({"definitions":definitions,"cases":cases})).unwrap(),
            )
            .map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    #[test]
    fn effect_values_carry_probabilities_best_last() {
        let values = effect_values_json(
            &data(),
            &json!({ "effect_id": 0x010A, "rarity": 4, "level": 170 }),
        )
        .unwrap();
        assert_eq!(values["star"], true);
        let list = values["values"].as_array().unwrap();
        assert_eq!(list.last().unwrap()["roll_max"], 100);
        assert!(list.iter().any(|value| value["value"] == 180));
    }

    #[test]
    fn familiarity_active_scales_weapon_values_and_leaves_accessories_unchanged() {
        let base = effect_values_json(
            &data(),
            &json!({ "item_id": 0x67AB, "effect_id": 0x6EFD, "rarity": 5, "level": 180 }),
        )
        .unwrap();
        let fam = effect_values_json(
            &data(),
            &json!({
                "item_id": 0x67AB,
                "effect_id": 0x6EFD,
                "rarity": 5,
                "level": 180,
                "familiarity_active": true
            }),
        )
        .unwrap();
        assert_eq!(
            base["values"].as_array().unwrap().last().unwrap()["value"],
            40
        );
        assert_eq!(
            fam["values"].as_array().unwrap().last().unwrap()["value"],
            44
        );

        let weapon_rules = equipment_rules_json(
            &data(),
            &json!({ "item_id": 0x67AB, "rarity": 5, "level": 180, "familiarity_active": true }),
        )
        .unwrap();
        assert_eq!(weapon_rules["familiarity_cap"], 99_900);

        // Accessories cannot carry familiarity: familiarity_cap is 0 and values stay base.
        let acc_rules = equipment_rules_json(
            &data(),
            &json!({ "item_id": 0xA05E, "rarity": 4, "level": 180, "familiarity_active": true }),
        )
        .unwrap();
        assert_eq!(acc_rules["familiarity_cap"], 0);
        let skill_3da6 = acc_rules["skill_pool"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["effect_id"] == 0x3DA6)
            .expect("0x3DA6 present in Yasakani skill_pool");
        assert_eq!(skill_3da6["skill_key"], 0x9B3B);
        let acc_base = effect_values_json(
            &data(),
            &json!({ "item_id": 0xA05E, "effect_id": 0x6EFD, "rarity": 4, "level": 180 }),
        )
        .unwrap();
        let acc_fam = effect_values_json(
            &data(),
            &json!({
                "item_id": 0xA05E,
                "effect_id": 0x6EFD,
                "rarity": 4,
                "level": 180,
                "familiarity_active": true
            }),
        )
        .unwrap();
        assert_eq!(acc_base["values"], acc_fam["values"]);
    }
}
