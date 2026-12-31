//! A review owns only decoded recipes and opaque local choices. Re-read the
//! target and reconstruct every selected addition before admitting one plan.
use super::*;
use crate::loadout::{
    advertise_core_equip, decode_error, equip_preview_json, equivalent, equivalent_build,
    exact_scroll, fail, fits, invalid, occupied_scroll_effect, ordinal, parse, preset_preview_json,
    project_for_build, recipe, record_markers_clean, references, role, selection, stale, status,
    unsupported, write_error, write_readiness_json,
};
use crate::pc30001::{long, word};
use nioh3_domain::loadout::{
    encode_preset_name_utf16, resolve, Bank, Binding, CoreEquipBlocker, Coverage, Demand,
    EquipBlocker, Payload, PresetBlocker, PresetIndex, ReadOnlySnapshot, Role as ItemRole,
    WriteError, WriteReadiness, BUILD, BUILD_30101, MAX_RECORDS,
};
use nioh3_pc30001::{scroll_engine as sc, Resources};
use nioh3_save::loadout::{
    empty_preset_slots, prepare_loadout_preset, prepare_reviewed_loadout_equip, tag_ranges,
    validate_core_equip, validate_core_layout, validate_equip_layout, validate_hell_destinations,
    EquipScope, LoadoutPresetWritePlan, LocalBank, ResolvedLocalRef, VerifiedEquipTables,
    EQUIP_POSITIONS_COUNT,
};
use nioh3_save::transform::SaveTransformHost;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

mod combat;
mod read_scope;
mod water;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadIssue {
    Install,
    Context,
    Game,
    Revision,
    Selection,
    Banks,
    Active,
    Layout,
    Links,
    Alias,
    Role,
    Stage,
    Tables,
    Record,
    Pool,
    Catalog,
    Search,
    CombatActor,
    CombatItem,
    CombatGrowth,
    CombatEffect,
    CombatReplay,
    CombatAction,
    CombatMotions,
    CombatBudget,
    CombatCancelled,
    CombatInfeasible,
}

impl ReadIssue {
    fn error(self) -> HostError {
        fail(match self {
            Self::Install => "LOADOUT_READ_INSTALL",
            Self::Context => "LOADOUT_READ_CONTEXT",
            Self::Game => "LOADOUT_OPT_GAME",
            Self::Revision => "LOADOUT_OPT_REVISION",
            Self::Selection => "LOADOUT_OPT_SELECTION",
            Self::Banks => "LOADOUT_OPT_BANKS",
            Self::Active => "LOADOUT_OPT_ACTIVE",
            Self::Layout => "LOADOUT_OPT_LAYOUT",
            Self::Links => "LOADOUT_OPT_LINKS",
            Self::Alias => "LOADOUT_OPT_ALIAS",
            Self::Role => "LOADOUT_OPT_ROLE",
            Self::Stage => "LOADOUT_OPT_STAGE",
            Self::Tables => "LOADOUT_OPT_TABLES",
            Self::Record => "LOADOUT_OPT_RECORD",
            Self::Pool => "LOADOUT_OPT_POOL",
            Self::Catalog => "LOADOUT_OPT_CATALOG",
            Self::Search => "LOADOUT_OPT_SEARCH",
            Self::CombatActor => "LOADOUT_OPT_ACTOR",
            Self::CombatItem => "LOADOUT_OPT_ITEM",
            Self::CombatGrowth => "LOADOUT_OPT_GROWTH",
            Self::CombatEffect => "LOADOUT_OPT_EFFECT",
            Self::CombatReplay => "LOADOUT_OPT_REPLAY",
            Self::CombatAction => "LOADOUT_OPT_ACTION",
            Self::CombatMotions => "LOADOUT_OPT_MOTIONS",
            Self::CombatBudget => "LOADOUT_OPT_BUDGET",
            Self::CombatCancelled => "LOADOUT_OPT_CANCELLED",
            Self::CombatInfeasible => "LOADOUT_OPT_INFEASIBLE",
        })
    }
}

fn validate_optimizer_request(
    op: &str,
    params: &Value,
    current_game: bool,
    build: &str,
    selected: bool,
) -> Result<()> {
    if !current_game {
        return Err(ReadIssue::Game.error());
    }
    if build != BUILD_30101 {
        return Err(ReadIssue::Revision.error());
    }
    if op != "loadout_detail"
        || selected
        || params["selection"]["kind"] != "active"
        || !matches!(
            (params.get("water"), params.get("combat")),
            (Some(Value::Bool(true)), None) | (None, Some(Value::Object(_)))
        )
    {
        return Err(ReadIssue::Selection.error());
    }
    Ok(())
}

type Result<T> = std::result::Result<T, HostError>;
/// Positions 22 and 23 are the Yang cores, 24 to 29 the Yin cores.
const FIRST_YIN_POSITION: usize = 24;
pub(super) struct Review {
    token: String,
    resource_digest: String,
    expires: Instant,
    params: Value,
    package: Value,
    result: Value,
}
fn capacity() -> HostError {
    fail("LOADOUT_CAPACITY")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CreateExclusion {
    CapacityFull,
    ScrollInstallMismatch,
    EquipmentBuilderRejected,
    EquipmentEquivalenceMismatch,
    UnsupportedItem,
}

impl CreateExclusion {
    const fn as_str(self) -> &'static str {
        match self {
            Self::CapacityFull => "capacity_full",
            Self::ScrollInstallMismatch => "scroll_install_mismatch",
            Self::EquipmentBuilderRejected => "equipment_builder_rejected",
            Self::EquipmentEquivalenceMismatch => "equipment_equivalence_mismatch",
            Self::UnsupportedItem => "unsupported_item",
        }
    }

    fn into_host_error(self) -> HostError {
        match self {
            Self::CapacityFull => capacity(),
            Self::ScrollInstallMismatch
            | Self::EquipmentBuilderRejected
            | Self::EquipmentEquivalenceMismatch
            | Self::UnsupportedItem => unsupported(),
        }
    }
}

fn scroll_install_exclusion(error: nioh3_save::SaveReadError) -> CreateExclusion {
    use nioh3_save::SaveReadError;
    match error {
        SaveReadError::AllocationExhausted { .. }
        | SaveReadError::InsufficientContiguousSlots { .. }
        | SaveReadError::SlotOccupied { .. } => CreateExclusion::CapacityFull,
        SaveReadError::SaveLength { .. }
        | SaveReadError::SaveMagic
        | SaveReadError::InventoryRegionTruncated { .. }
        | SaveReadError::SlotIndex { .. }
        | SaveReadError::EmptyRecord { .. }
        | SaveReadError::TemplateUnavailable { .. }
        | SaveReadError::Playthrough { .. }
        | SaveReadError::UnmappedRecord { .. }
        | SaveReadError::SlotDirectory { .. }
        | SaveReadError::AccountDirectory { .. }
        | SaveReadError::DiscoveryRoot { .. }
        | SaveReadError::ContainerLength { .. }
        | SaveReadError::Io { .. }
        | SaveReadError::SaveChanged { .. }
        | SaveReadError::IntegrityMismatch { .. }
        | SaveReadError::UnknownIdentifier { .. }
        | SaveReadError::CommitUncertain { .. }
        | SaveReadError::CommitCompletedWithWarning { .. }
        | SaveReadError::ContainerAlreadyClear
        | SaveReadError::ContainerAlreadyEncrypted
        | SaveReadError::DecryptedMagic { .. }
        | SaveReadError::Record(_)
        | SaveReadError::FieldOutOfRange { .. }
        | SaveReadError::RecordLength { .. }
        | SaveReadError::RecordTypeZero
        | SaveReadError::SlotNotZeroed { .. }
        | SaveReadError::AllocationValue { .. }
        | SaveReadError::InvalidTransform { .. }
        | SaveReadError::ActiveReference
        | SaveReadError::BackupRequired
        | SaveReadError::ShuraJadeGain(_)
        | SaveReadError::LoadoutWrite(_)
        | SaveReadError::TamperedRecord { .. }
        | SaveReadError::PlanTargetMismatch { .. }
        | SaveReadError::InjectedFault { .. }
        | SaveReadError::UnresolvedTargetOperation { .. }
        | SaveReadError::AppendOnlyRepairRequired => CreateExclusion::ScrollInstallMismatch,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Family {
    Equipment,
    Scroll,
}
impl Family {
    fn name(self) -> &'static str {
        match self {
            Self::Equipment => "equipment",
            Self::Scroll => "scroll",
        }
    }
    fn of(r: ItemRole) -> Self {
        match r {
            ItemRole::Equipment | ItemRole::SoulCore => Self::Equipment,
            ItemRole::Scroll => Self::Scroll,
        }
    }
}
struct Target<'a> {
    inventory: &'a SaveInventory,
    view: &'a ReadOnlySnapshot,
    data: &'a Path,
    installed: &'a mut pc30001::Installed,
    build: &'static str,
}

fn initial_equip_blockers(plain: &[u8], coverage: Coverage) -> BTreeSet<EquipBlocker> {
    let mut blockers = BTreeSet::new();
    if !coverage.all_banks_read() || validate_equip_layout(plain).is_err() {
        blockers.insert(EquipBlocker::CoverageIncomplete);
    } else if !coverage.active_links_verified() {
        blockers.insert(EquipBlocker::EquipIncompatible);
    }
    blockers
}

fn equip_scope(params: &Value) -> Result<EquipScope> {
    match params.get("equip_scope") {
        None => Ok(EquipScope::EquipmentAndScrolls),
        Some(scope) if scope == "equipment_and_scrolls" => Ok(EquipScope::EquipmentAndScrolls),
        Some(scope) if scope == "equipment_scrolls_and_cores" => {
            Ok(EquipScope::EquipmentScrollsAndCores)
        }
        Some(_) => Err(invalid()),
    }
}

fn admit_equip(readiness: &WriteReadiness, scope: EquipScope) -> Result<()> {
    let (ready, blockers) = match scope {
        EquipScope::EquipmentAndScrolls => (
            readiness.equip_ready,
            readiness
                .equip_blockers
                .iter()
                .copied()
                .map(CoreEquipBlocker::Equipment)
                .collect::<Vec<_>>(),
        ),
        EquipScope::EquipmentScrollsAndCores => (
            readiness.equip_all_ready,
            readiness.equip_all_blockers.clone(),
        ),
    };
    // Preserve the legacy refusal precedence when several positions fail.
    for reason in [
        EquipBlocker::CoverageIncomplete,
        EquipBlocker::AmbiguousMatches,
        EquipBlocker::ItemsInStorage,
        EquipBlocker::EquipIncompatible,
        EquipBlocker::MissingItems,
        EquipBlocker::IneligibleItems,
        EquipBlocker::NoChanges,
        EquipBlocker::UnsupportedFeature,
    ] {
        let blocker = CoreEquipBlocker::Equipment(reason);
        if blockers.contains(&blocker) {
            return Err(write_error(blocker.write_error()));
        }
    }
    if let Some(reason) = blockers.first() {
        return Err(write_error(reason.write_error()));
    }
    if !ready {
        return Err(unsupported());
    }
    Ok(())
}

fn finish_equip_readiness(
    gear: &mut BTreeSet<EquipBlocker>,
    all: &mut BTreeSet<CoreEquipBlocker>,
    both_gear_sets_empty: bool,
    gear_unchanged: bool,
    check_cores: impl FnOnce() -> std::result::Result<bool, CoreEquipBlocker>,
) {
    // Snapshot actual gear failures before adding Scope 1's empty/no-op
    // outcomes. An unresolved core must never be projected as a clear.
    all.extend(gear.iter().copied().map(CoreEquipBlocker::Equipment));
    if all.is_empty() {
        match check_cores() {
            Err(reason) => {
                all.insert(reason);
            }
            Ok(false) if gear_unchanged => {
                all.insert(CoreEquipBlocker::Equipment(EquipBlocker::NoChanges));
            }
            Ok(_) => {}
        }
    }
    if both_gear_sets_empty {
        gear.insert(EquipBlocker::MissingItems);
    } else if gear.is_empty() && gear_unchanged {
        gear.insert(EquipBlocker::NoChanges);
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Candidates {
    targets: Vec<usize>,
    exact_count: usize,
    ineligible: bool,
    repaired: bool,
}

fn candidates(
    rec: &Value,
    role: ItemRole,
    inventory: &[nioh3_domain::loadout::Local],
    pc: Option<&crate::pc30001::Equipment>,
) -> Result<Candidates> {
    let mut targets = Vec::new();
    let mut exact = Vec::new();
    let mut ineligible = false;
    for (j, local) in inventory.iter().enumerate() {
        if (local.bank == Bank::ScrollMain) == (role == ItemRole::Scroll)
            && rec["item_id"] == local.payload.id()
        {
            let local_recipe = recipe(&local.payload, role)?;
            if !equivalent(rec, &local_recipe) {
                continue;
            }
            if local.payload.preset_eligible(role) {
                if role == ItemRole::Scroll && exact_scroll(rec, &local_recipe) {
                    exact.push(j);
                } else {
                    targets.push(j);
                }
            } else {
                ineligible = true;
            }
        }
    }
    if !exact.is_empty() || !targets.is_empty() {
        let exact_count = exact.len();
        exact.extend(targets);
        return Ok(Candidates {
            targets: exact,
            exact_count,
            ineligible,
            repaired: false,
        });
    }
    if role != ItemRole::Scroll {
        if let Some(pc) = pc.filter(|pc| !record_markers_clean(pc, rec)) {
            let mut clean_targets = Vec::new();
            for (j, local) in inventory.iter().enumerate() {
                if local.bank != Bank::ScrollMain && rec["item_id"] == local.payload.id() {
                    let local_recipe = recipe(&local.payload, role)?;
                    if equivalent_build(rec, &local_recipe)
                        && record_markers_clean(pc, &local_recipe)
                    {
                        if local.payload.preset_eligible(role) {
                            clean_targets.push(j);
                        } else {
                            ineligible = true;
                        }
                    }
                }
            }
            if !clean_targets.is_empty() {
                return Ok(Candidates {
                    targets: clean_targets,
                    ineligible,
                    repaired: true,
                    ..Default::default()
                });
            }
        }
    }
    Ok(Candidates {
        ineligible,
        ..Default::default()
    })
}

/// Exact scroll matches lead each row. Reserve only uncontested unique
/// preferences after explicit choices, keeping every fallback edge available.
fn resolve_candidates(
    edges: &[Vec<usize>],
    exact_counts: &[usize],
    chosen: &[(usize, usize)],
) -> Result<Vec<Demand>> {
    let mut choices = chosen.to_vec();
    let reserved: BTreeSet<_> = chosen.iter().map(|&(_, j)| j).collect();
    let mut claims = BTreeMap::<usize, Vec<usize>>::new();
    for (i, row) in edges.iter().enumerate() {
        if chosen.iter().any(|&(k, _)| k == i) {
            continue;
        }
        let mut exact = row[..exact_counts[i]]
            .iter()
            .filter(|j| !reserved.contains(*j));
        if let (Some(&j), None) = (exact.next(), exact.next()) {
            claims.entry(j).or_default().push(i);
        }
    }
    for (j, rows) in claims {
        if let [i] = rows.as_slice() {
            choices.push((*i, j));
        }
    }
    resolve(edges, &choices).map_err(decode_error)
}

fn admit_review(review: &Value, scope: &Value, family: Family) -> Result<()> {
    if review["counts"]["ambiguous"] != 0 {
        return Err(fail("LOADOUT_AMBIGUOUS"));
    }
    if scope != "all" && scope != family.name() {
        return Err(unsupported());
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Legality {
    Native,
    Rules,
    Unknown,
    Illegal,
}
impl Legality {
    const fn label(self) -> &'static str {
        match self {
            Self::Native => "verified_native",
            Self::Rules => "verified_rules",
            Self::Unknown => "unknown_legality",
            Self::Illegal => "illegal_modded",
        }
    }
}

#[derive(Debug)]
struct Assessment {
    audit: &'static str,
    legality: Legality,
    reasons: Vec<&'static str>,
}

impl Assessment {
    fn new(audit: &'static str, legality: Legality) -> Self {
        Self {
            audit,
            legality,
            reasons: Vec::new(),
        }
    }

    fn note(&mut self, code: &'static str) {
        if !self.reasons.contains(&code) && self.reasons.len() < 8 {
            self.reasons.push(code);
        }
    }

    fn add_notes(&mut self, repaired: bool, skipped: bool) {
        // Reserve space for both non-verdict notes before applying the wire cap.
        self.reasons
            .truncate(8 - usize::from(repaired) - usize::from(skipped));
        if repaired {
            self.note("markers_repaired");
        }
        if skipped {
            self.note("local_unpurified_skipped");
        }
    }

    fn violation(&mut self, code: &'static str) {
        self.legality = Legality::Illegal;
        self.note(code);
    }

    fn equipment(
        report: &Value,
        creation: Option<&'static str>,
        violations: &[&'static str],
    ) -> Self {
        let audit = creation.unwrap_or_else(|| crate::loadout::audit_label(report));
        let mut result = Self::new(audit, Legality::Unknown);
        for &reason in violations {
            result.violation(reason);
        }
        for finding in report["findings"].as_array().into_iter().flatten() {
            result.violation(match finding["code"].as_str() {
                Some("invalid_hell_skill") if violations.contains(&"equipment_hell_ineligible") => {
                    "equipment_hell_ineligible"
                }
                Some("invalid_hell_skill") => "equipment_hell_skill_invalid",
                Some("invalid_enhanced_skill") => "equipment_enhanced_skill_invalid",
                Some("invalid_set_bonus_plus" | "set_bonus_plus_missing") => {
                    "equipment_set_bonus_plus_invalid"
                }
                Some("unsupported_rarity" | "effect_count") => "equipment_rarity_slot_invalid",
                Some("invalid_level" | "invalid_plus" | "invalid_familiarity") => {
                    "equipment_field_out_of_range"
                }
                _ => "equipment_effect_illegal",
            });
        }
        if result.legality != Legality::Illegal {
            if report["verdict"] == "unnatural" {
                result.violation("equipment_effect_illegal");
            } else if creation == Some("replayed")
                && report["affixes_replayed"] == true
                && report["unverified"].as_array().is_some_and(|issues| {
                    issues
                        .iter()
                        .all(|issue| issue["code"] == "unverified_acquisition")
                })
            {
                // PC3 flags acquisition as unknown even when its generator
                // replayed every affix. Native evidence concerns the build.
                result.legality = Legality::Native;
            } else if report["natural"] == true
                && report["unverified"].as_array().is_some_and(Vec::is_empty)
            {
                result.legality = if creation == Some("replayed") {
                    Legality::Native
                } else {
                    Legality::Rules
                };
            } else {
                result.note("equipment_unverified_route");
            }
        }
        result
    }
}

type ScrollBytes = [u8; RECORD_BYTES];
type Creation<T> = std::result::Result<T, CreateExclusion>;

/// The portable format deliberately omits tails. Rebuild them from the
/// installed effect table, never from a donor or an imported group marker.
fn direct_scroll(
    r: &Resources,
    mut bytes: ScrollBytes,
    row: &Value,
    serial: u32,
) -> Creation<ScrollBytes> {
    let bad = CreateExclusion::UnsupportedItem;
    let number = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or(bad);
    let item = u16::try_from(number(&row["item_id"])?).map_err(|_| bad)?;
    let f = &row["fields"];
    let revision = u8::try_from(number(&f["revision"])?).map_err(|_| bad)?;
    let grade = u8::try_from(number(&f["rarity"])?).map_err(|_| bad)?;
    nioh3_pc30001::Revision::read(revision).map_err(|_| bad)?;
    sc::ScrollContext::new(item, grade).map_err(|_| bad)?;
    r.item(item).map_err(|_| bad)?;
    let level = number(&f["level"])? as u16;
    let recommended = number(&f["recommended_level"])? as u16;
    for (at, value) in [
        (0, item),
        (6, level),
        (8, level),
        (12, number(&f["completion_salt"])? as u16),
        (16, recommended),
        (18, recommended),
    ] {
        bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    for (at, value) in [
        (32, number(&f["seed"])?),
        (40, serial),
        (44, 0),
        (220, number(&f["transfer_count"])?),
    ] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[14] = 0;
    bytes[15] = revision;
    bytes[48] = grade;
    bytes[49] = number(&f["mirror_rarity"])? as u8;
    bytes[51] = number(&f["attempts"])? as u8;
    let effects = row["effects"]
        .as_array()
        .filter(|a| a.len() == 7 && occupied_scroll_effect(&a[0]))
        .ok_or(bad)?;
    let mut empty = false;
    for (slot, effect) in bytes[52..220]
        .as_chunks_mut::<24>()
        .0
        .iter_mut()
        .zip(effects)
    {
        slot.fill(0);
        if effect.is_null() {
            empty = true;
            slot[4..8].fill(255);
            continue;
        }
        let id = u16::try_from(number(&effect["effect_id"])?).map_err(|_| bad)?;
        if id == 0 || (empty && occupied_scroll_effect(effect)) {
            return Err(bad);
        }
        let def = r.effect(id).map_err(|_| bad)?;
        slot[4..6].copy_from_slice(&id.to_le_bytes());
        slot[12] = number(&effect["roll"])? as u8;
        if !occupied_scroll_effect(effect) {
            empty = true;
            continue;
        }
        let group = word(def, 2);
        let category = word(r.group(group).map_err(|_| bad)?, 36);
        slot[..2].copy_from_slice(&group.to_le_bytes());
        slot[8..12].copy_from_slice(&number(&effect["value"])?.to_le_bytes());
        slot[13] = (category as u8 & 63) | (u8::from(effect["fixed"] == true) << 6);
        slot[14] = if id == 1 {
            0x80
        } else {
            (long(def, 28) & 2) as u8
        } | (u8::from(effect["star"] == true) << 2);
        if item == sc::CALAMITY && long(def, 28) & 0x400 != 0 {
            slot[20..24].copy_from_slice(&sc::SPECIAL_POOL_TAIL_BIT.to_le_bytes());
        }
    }
    nioh3_save::codec::write_post_insertion_state(&bytes).map_err(scroll_install_exclusion)
}

fn slots(bytes: &ScrollBytes) -> &[[u8; 24]] {
    bytes[52..220].as_chunks::<24>().0
}

fn same_slot(a: &[u8; 24], b: &[u8; 24]) -> bool {
    if word(a, 0) == 0 || word(b, 0) == 0 {
        // A native replay must also reproduce dormant reroll inputs.
        return word(a, 0) == word(b, 0) && a[4..8] == b[4..8] && a[12] == b[12];
    }
    a[4..12] == b[4..12] && a[13] & 64 == b[13] & 64 && a[14] & 4 == b[14] & 4
}

fn fixed(slot: &[u8; 24]) -> bool {
    word(slot, 0) != 0 && (slot[13] & 64 != 0 || slot[14] & 2 != 0 || long(slot, 4) == 1)
}

// Preferred Grace and masterpiece drop context are absent from the package.
// Ordinary clears can move these occupants but cannot change their IDs.
fn reserved_effects(record: &ScrollBytes) -> impl Iterator<Item = u32> + '_ {
    slots(record)
        .iter()
        .filter(|s| word(*s, 0) != 0 && (s[14] & 2 != 0 || long(*s, 4) == 1))
        .map(|s| long(s, 4))
}

enum Reachability {
    Found(Box<ScrollBytes>),
    Exhausted,
    StateLimit,
    Unverifiable,
}

/// A painting can add a seventh effect and reorder the whole prefix in the
/// same clear. Before that exchange, only count occupants absent everywhere
/// in the target. Afterwards every mismatching physical slot costs a clear.
fn minimum_changes(r: &Resources, current: &ScrollBytes, goal: &ScrollBytes) -> usize {
    let source = slots(current);
    let target = slots(goal);
    let n = source.iter().take_while(|s| word(*s, 0) != 0).count();
    let can_paint = n < 7 && current[27] & 32 == 0 && r.painting_eligible(current[48], n);
    if can_paint {
        return source[..n]
            .iter()
            .filter(|s| !fixed(s) && !target.iter().any(|t| same_slot(s, t)))
            .count();
    }
    source
        .iter()
        .zip(target)
        .filter(|(s, t)| !fixed(s) && !same_slot(s, t))
        .count()
}

fn reach_scroll(r: &Resources, root: ScrollBytes, goal: &ScrollBytes, depth: u16) -> Reachability {
    use crate::scroll_completion::{evaluate_checked_step, validate_scroll_state, PoolIndex};
    use crate::scroll_route::DEFAULT_PRESERVATION_THRESHOLD;
    use std::collections::{HashSet, VecDeque};
    debug_assert!((1..=8).contains(&depth));
    // The same decision is recomputed during review, re-review and prepare.
    const STATE_LIMIT: usize = 8_000;
    let Ok(header) = validate_scroll_state(r, &root, false) else {
        return Reachability::Unverifiable;
    };
    let Ok(pool) = PoolIndex::build(r, header.ctx, header.mode) else {
        return Reachability::Unverifiable;
    };
    let mut seen = HashSet::from([root]);
    let mut queue = VecDeque::from([(root, depth)]);
    let mut incomplete = false;
    while let Some((current, left)) = queue.pop_front() {
        if minimum_changes(r, &current, goal) > usize::from(left) {
            continue;
        }
        // Attempt preservation and replenishment are not in the portable
        // history. Running out of attempts cannot prove an impossible build.
        if current[51] == 0 {
            incomplete = true;
            continue;
        }
        let Ok(plan) =
            evaluate_checked_step(r, Some(&pool), &current, DEFAULT_PRESERVATION_THRESHOLD)
        else {
            incomplete = true;
            continue;
        };
        for branch in plan.branches {
            if minimum_changes(r, &branch.record, goal) >= usize::from(left)
                || seen.contains(&branch.record)
            {
                continue;
            }
            if seen.len() >= STATE_LIMIT {
                return Reachability::StateLimit;
            }
            seen.insert(branch.record);
            if left > 1 {
                queue.push_back((branch.record, left - 1));
            } else if slots(&branch.record)
                .iter()
                .zip(slots(goal))
                .all(|(s, t)| same_slot(s, t))
            {
                return Reachability::Found(Box::new(branch.record));
            }
        }
    }
    if incomplete {
        Reachability::Unverifiable
    } else {
        Reachability::Exhausted
    }
}

/// The stage block draws from column 59 at stored level. Replacements
/// use the reveal/painting columns and the grade-adjusted value level.
fn scroll_rules(
    r: &Resources,
    record: &ScrollBytes,
    out: &mut Assessment,
) -> std::result::Result<(), String> {
    use crate::scroll_completion::PoolIndex;
    let item = word(record, 0);
    let level = word(record, 6);
    let seed = long(record, 32);
    let ctx = sc::ScrollContext::new(item, record[48])?;
    let revision = nioh3_pc30001::Revision::read(record[15])?;
    let (mode, _) = r
        .scroll_math
        .mode_terrain(revision, sc::playthrough(item)?, seed)?;
    let pool = PoolIndex::build(r, ctx, mode)?;
    let caps = r.capacities(ctx.grade);
    let mut used = [0u8; 32];
    let mut groups = Vec::new();
    let mut path_count = 0;
    let mut reserved = 0;
    let stage_count = r.stage_count(ctx.grade)?;
    let occupied = slots(record)
        .iter()
        .take_while(|s| word(*s, 0) != 0)
        .count();
    if slots(record)[occupied..].iter().any(|s| word(s, 0) != 0) {
        return Err("occupied slot after empty slot".into());
    }
    if !(stage_count..=stage_count + 1).contains(&occupied) {
        out.violation("scroll_field_out_of_range");
    }
    for (index, slot) in slots(record)[..occupied].iter().enumerate() {
        let id = word(slot, 4);
        let def = r.effect(id)?;
        let group = word(def, 2);
        let g = r.group(group)?;
        let (a, b) = (long(g, 84), long(g, 88));
        if groups
            .iter()
            .any(|&(other, x, y)| other == group || x & a != 0 || y & b != 0)
        {
            out.violation("scroll_conflict_group");
        }
        groups.push((group, a, b));
        let flags = long(def, 28);
        let special = flags & 0x400 != 0;
        let star = def[32] & 8 != 0;
        let grace = flags & 2 != 0;
        if (slot[13] & 64 != 0) != (index == 0) || (slot[14] & 2 != 0) != grace {
            out.violation("scroll_fixed_slot_mismatch");
        }
        if special {
            path_count += 1;
        }
        if (slot[20] & 1 != 0) != special
            || (special && item != sc::CALAMITY)
            || (slot[14] & 4 != 0) != star
        {
            out.violation("scroll_effect_pool_invalid");
        }
        if id == 1 || grace {
            reserved += 1;
            if grace
                && !r
                    .grace_pool(ctx.weight()?, sc::grace_mask(item, seed), u32::MAX, false)?
                    .iter()
                    .any(|&(key, _)| key == id)
            {
                out.violation("scroll_effect_pool_invalid");
            }
            if index == 0 || reserved > 1 {
                out.violation("scroll_fixed_slot_mismatch");
            }
        } else {
            let category = usize::from(word(g, 36));
            let count = used.get_mut(category).ok_or("unmapped category")?;
            *count += 1;
            if *count > caps[category] {
                out.violation("scroll_conflict_group");
            }
            let stage = r
                .candidates(
                    ctx,
                    sc::CandidateFilter {
                        column: 59,
                        old: None,
                        prior_groups: &[],
                        caps: &caps,
                        slot: sc::CandidateSlot::Stage(sc::SlotRequest {
                            special,
                            bonus: star,
                        }),
                    },
                )?
                .iter()
                .any(|&(key, _)| key == id);
            let replacement = index != 0
                && [false, true].iter().any(|&reveal| {
                    pool.bucket(reveal, special)
                        .iter()
                        .any(|entry| entry.id == id)
                });
            if !stage && !replacement {
                out.violation("scroll_effect_pool_invalid");
            }
        }
        let mut valid = false;
        for value_level in [level, ctx.grade.value_level(level)] {
            for roll in 0..=100 {
                if r.normalize_slot(id, roll, value_level, false, false)?.value as u32
                    == long(slot, 8)
                {
                    valid = true;
                    break;
                }
            }
            if valid {
                break;
            }
        }
        if !valid {
            out.violation("scroll_value_out_of_range");
        }
    }
    if path_count != usize::from(item == sc::CALAMITY)
        || (item == sc::CALAMITY && slots(record)[1][20] & 1 == 0)
    {
        out.violation("scroll_effect_pool_invalid");
    }
    Ok(())
}

fn assess_direct(
    r: &Resources,
    record: &ScrollBytes,
    row: &Value,
    unexhausted: bool,
) -> Assessment {
    let mut out = Assessment::new("modded", Legality::Rules);
    let math = &r.scroll_math;
    let item = word(record, 0);
    if !(1..=200).contains(&word(record, 6))
        || !(3..=5).contains(&record[48])
        || !(3..=5).contains(&record[49])
        || !matches!(record[15], 1 | 2)
        || !(math.min_level..=math.max_level).contains(&i32::from(word(record, 16)))
        || row["fields"]["playthrough"] != json!(nioh3_save::UserLayout::Pc30001.difficulty(item))
        || (item != sc::CALAMITY && long(record, 32) & 0x3000_0000 != 0)
        || slots(record).iter().any(|s| word(s, 0) != 0 && s[12] > 100)
    {
        out.violation("scroll_field_out_of_range");
    }
    let checked = scroll_rules(r, record, &mut out);
    if out.legality != Legality::Illegal {
        if checked.is_err() {
            out.legality = Legality::Unknown;
            out.note("scroll_legality_unverifiable");
        } else if unexhausted {
            out.note("scroll_reroll_unexhausted");
        }
    }
    out
}

fn select_scroll(
    r: &Resources,
    row: &Value,
    direct: ScrollBytes,
    replay_root: Option<ScrollBytes>,
) -> (ScrollBytes, Assessment) {
    let depth = word(&direct, 12);
    let native = || Assessment::new("replayed", Legality::Native);
    let finished = row["fields"]["finished"] == true;
    let held = pc30001::HeldScrollState::classify_with_finished(&direct, finished);
    // Merge, Eye, legacy shapes and dormant seed inputs have no exhaustive
    // history in the ordinary clear enumerator. Never infer impossibility here.
    if (1..=8).contains(&depth)
        && (held.is_history_dependent()
            || finished
            || direct[49] != direct[48]
            || slots(&direct)
                .iter()
                .any(|s| word(s, 0) == 0 && long(s, 4) != u32::MAX))
    {
        let mut result = Assessment::new("modded", Legality::Unknown);
        result.note("scroll_legality_unverifiable");
        return (direct, result);
    }
    if let Some(root) = replay_root {
        if depth == 0
            && row["fields"]["finished"] == false
            && direct[49] == direct[48]
            && recipe(&Payload(root), ItemRole::Scroll).is_ok_and(|drop| exact_scroll(row, &drop))
        {
            return (root, native());
        }
        if (1..=8).contains(&depth)
            && root[..2] == direct[..2]
            && root[15] == direct[15]
            && root[32..36] == direct[32..36]
            && root[48] == direct[48]
            && root[6..8] == direct[6..8]
            && reserved_effects(&root).eq(reserved_effects(&direct))
            && row["fields"]["playthrough"]
                == json!(nioh3_save::UserLayout::Pc30001.difficulty(word(&root, 0)))
        {
            match reach_scroll(r, root, &direct, depth) {
                Reachability::Found(record) => return (*record, native()),
                Reachability::Exhausted => {
                    let mut result = Assessment::new("modded", Legality::Illegal);
                    result.note("scroll_reroll_impossible");
                    return (direct, result);
                }
                Reachability::StateLimit | Reachability::Unverifiable => {}
            }
        }
    }
    (direct, assess_direct(r, &direct, row, depth > 0))
}

impl Target<'_> {
    fn equipment(
        &self,
        row: &Value,
        taken: &[usize],
    ) -> Creation<(CharacterEdit, Assessment, bool)> {
        let pc = self.installed.equipment;
        let plain = self.inventory.decrypted().as_bytes();
        let (key, serial) = equipment_reservations(plain, taken.len() + 1)
            .map_err(|_| CreateExclusion::CapacityFull)?
            .pop()
            .ok_or(CreateExclusion::CapacityFull)?;
        if self.view.inventory.iter().any(|x| {
            x.payload.identity().0 == u64::from(serial)
                || (x.bank != Bank::ScrollMain && x.payload.key() == key)
        }) {
            return Err(CreateExclusion::CapacityFull);
        }
        let slot_index =
            next_free_equipment_slot(plain, taken).ok_or(CreateExclusion::CapacityFull)?;
        let free =
            equipment_record(plain, slot_index).map_err(|_| CreateExclusion::CapacityFull)?;
        let f = &row["fields"];
        let mut request = json!({
            "item_id":row["item_id"], "rarity":f["rarity"], "level":f["level"], "plus":f["plus"],
            "hell":f["hell"], "hell_skill":f["hell_skill"], "enhanced_skill":f["enhanced_skill"],
            "set_bonus_plus":f["set_bonus_plus"], "seed":f["seed"]
        });
        let evaluate = |record: &[u8]| -> std::result::Result<(bool, bool), CreateExclusion> {
            let fields = equipment_fields(record)
                .map_err(|_| CreateExclusion::EquipmentEquivalenceMismatch)?;
            let p = Payload(
                record[..RECORD_BYTES]
                    .try_into()
                    .map_err(|_| CreateExclusion::EquipmentEquivalenceMismatch)?,
            );
            let target_role = role(row).map_err(|_| CreateExclusion::UnsupportedItem)?;
            let built_recipe = recipe(&p, target_role)
                .map_err(|_| CreateExclusion::EquipmentEquivalenceMismatch)?;
            let base_ok = !fields.worn
                && !fields.locked
                && !fields.favorite
                && p.identity().0 == u64::from(serial)
                && p.key() == key;
            if !base_ok {
                return Ok((false, false));
            }
            if equivalent(row, &built_recipe) {
                return Ok((true, false));
            }
            if equivalent_build(row, &built_recipe) && record_markers_clean(pc, &built_recipe) {
                return Ok((true, true));
            }
            Ok((false, false))
        };
        let seeded = || -> Result<Vec<u8>> {
            let state = crate::equipment_seeds::state_from_save(
                nioh3_save::character::generation_progress(plain).as_ref(),
                &request,
            )?;
            let learned = nioh3_save::character::learned_skill_keys(plain)
                .map(|keys| keys.intersection(&pc.skills).copied().collect());
            let generated = crate::equipment_seeds::generated_record_with_skills_for(
                self.data,
                &request,
                state,
                learned.as_ref(),
                Some(pc),
            )?;
            let record = nioh3_save::character::build_generated_equipment_record(
                free, &generated, key, serial,
            )
            .map_err(|_| unsupported())?;
            crate::equipment_seeds::check_pc3_install_parity(
                &generated,
                record.as_slice().try_into().map_err(|_| unsupported())?,
            )?;
            Ok(record)
        };
        let (record, verdict, markers_repaired, violations) = if let Some(record) =
            seeded().ok().filter(|r| evaluate(r) == Ok((true, false)))
        {
            (record, "replayed", false, Vec::new())
        } else {
            request
                .as_object_mut()
                .ok_or(CreateExclusion::UnsupportedItem)?
                .remove("seed");
            let effects = row["effects"]
                .as_array()
                .ok_or(CreateExclusion::UnsupportedItem)?;
            request["effects"] = Value::Array(
                    effects
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| !e.is_null())
                        .map(|(i, e)| {
                            json!({
                                "index":i, "effect_id":e["effect_id"], "value":e["value"], "star":e["star"]
                            })
                        })
                        .collect(),
                );
            let (new, violations) =
                crate::equipment_rules::new_equipment_for_loadout(self.data, &request, pc)
                    .map_err(|_| CreateExclusion::EquipmentBuilderRejected)?;
            let mut record = build_equipment_record(free, &new, key, serial)
                .map_err(|_| CreateExclusion::EquipmentBuilderRejected)?;
            // The manual writer clears the inactive skill lane. Both words
            // are independently serialized in the portable equipment recipe.
            record[16..18].copy_from_slice(&new.hell_skill.to_le_bytes());
            record[18..20].copy_from_slice(&new.enhanced_skill.unwrap_or_default().to_le_bytes());
            let (ok, repaired) = evaluate(&record)?;
            if !ok {
                return Err(CreateExclusion::EquipmentEquivalenceMismatch);
            }
            (record, "modded", repaired, violations)
        };
        let assessment = Assessment::equipment(
            &pc.audit(&record, verdict == "replayed"),
            Some(verdict),
            &violations,
        );
        Ok((
            CharacterEdit::AddEquipment {
                slot_index,
                expected_free: free.to_vec(),
                record,
                key,
                serial,
            },
            assessment,
            markers_repaired,
        ))
    }

    fn scroll(&mut self, row: &Value) -> Creation<(InstallRequest, Assessment)> {
        let pc = self.installed.equipment;
        let f = &row["fields"];
        let seed = param_u64(f, "seed").map_err(|_| CreateExclusion::UnsupportedItem)?;
        let item = param_u64(row, "item_id")
            .ok()
            .and_then(|n| u16::try_from(n).ok())
            .ok_or(CreateExclusion::UnsupportedItem)?;
        let ng =
            nioh3_save::inventory::mapped_category(item).ok_or(CreateExclusion::UnsupportedItem)?;
        let template = self
            .inventory
            .template_record_for_playthrough(ng)
            .ok()
            .or_else(|| self.inventory.template_record.clone())
            .ok_or(CreateExclusion::ScrollInstallMismatch)?;
        if nioh3_save::inventory::account_id_from_record(&template) != self.inventory.account_id {
            return Err(CreateExclusion::ScrollInstallMismatch);
        }
        let serial = self.inventory.next_generation_serial();
        let direct = direct_scroll(&pc.r, template.into_bytes(), row, serial)?;
        let transfer_count = long(&direct, 220);
        let params = json!({
            "record_type": item, "revision": f["revision"], "rarity": f["rarity"],
            "level": f["level"], "seed": seed, "playthrough": ng,
            "calamity_extra": item == sc::CALAMITY && seed & 0x2000_0000!=0
        });
        let drop_record = (word(&direct, 12) <= 8)
            .then(|| {
                let candidate = self.installed.preview(&params).ok()?;
                if candidate["installable"] != true {
                    return None;
                }
                let (mut record, _) = self
                    .installed
                    .install(
                        self.inventory,
                        &candidate,
                        word(&direct, 16),
                        transfer_count,
                    )
                    .ok()?;
                // Installation needs R4 stage one. Ordinary clears start from
                // the worker's finalized first-clear effects, at counter zero.
                if word(&direct, 12) > 0 && record[48] == 4 {
                    pc30001::Installed::write_effects(&mut record, &candidate["effects"]).ok()?;
                }
                record[44..48].fill(0);
                Some(record)
            })
            .flatten();
        let replay_root = drop_record
            .and_then(|record| nioh3_save::codec::write_post_insertion_state(&record).ok());
        let (selected, assessment) = select_scroll(&pc.r, row, direct, replay_root);
        // Keep the original stage-one install request for a fresh replay.
        let candidate_record =
            if assessment.legality == Legality::Native && word(&selected, 12) == 0 {
                drop_record.ok_or(CreateExclusion::ScrollInstallMismatch)?
            } else {
                selected
            };
        let p = Payload(
            nioh3_save::codec::write_post_insertion_state(&candidate_record)
                .map_err(scroll_install_exclusion)?,
        );
        if p.0[24] & 4 != 0 || p.identity().0 == 0 || p.identity().0 > u64::from(u32::MAX) {
            return Err(CreateExclusion::ScrollInstallMismatch);
        }
        Ok((
            InstallRequest {
                candidate_record,
                transfer_count,
            },
            assessment,
        ))
    }

    fn validate_scrolls(
        &self,
        requests: &[InstallRequest],
    ) -> std::result::Result<(), CreateExclusion> {
        let host = SaveTransformHost::register(&self.inventory.save_path)
            .map_err(|_| CreateExclusion::ScrollInstallMismatch)?;
        if host.plaintext() != self.inventory.decrypted().as_bytes() {
            return Err(CreateExclusion::ScrollInstallMismatch);
        }
        let staged = host
            .install_many(requests)
            .map_err(scroll_install_exclusion)?;
        for (request, installed) in requests.iter().zip(&staged.installed_records) {
            let p = Payload(*installed);
            if self
                .view
                .inventory
                .iter()
                .any(|x| x.payload.identity() == p.identity())
                || p.identity().0 == 0
                || p.identity().0 > u64::from(u32::MAX)
                || p.0[24] & 4 != 0
                || recipe(&p, ItemRole::Scroll)
                    .map_err(|_| CreateExclusion::ScrollInstallMismatch)?
                    != recipe(
                        &Payload(
                            nioh3_save::codec::write_post_insertion_state(
                                &request.candidate_record,
                            )
                            .map_err(|_| CreateExclusion::ScrollInstallMismatch)?,
                        ),
                        ItemRole::Scroll,
                    )
                    .map_err(|_| CreateExclusion::ScrollInstallMismatch)?
            {
                return Err(CreateExclusion::ScrollInstallMismatch);
            }
        }
        Ok(())
    }

    fn can_add(&self, family: Family, count: usize) -> bool {
        let plain = self.inventory.decrypted().as_bytes();
        let offset = self.inventory.decrypted().layout().generation_serial();
        self.view.coverage.all_banks_read()
            && plain[offset + 4..offset + 8] == [0; 4]
            && match family {
                Family::Equipment => {
                    self.view
                        .inventory
                        .iter()
                        .filter(|r| r.bank == Bank::Held)
                        .count()
                        + count
                        <= HELD_EQUIPMENT_LIMIT
                }
                Family::Scroll => self.inventory.next_slot_index.is_some_and(|i| {
                    (i..i + count).all(|j| self.inventory.empty_slots.contains(&j))
                }),
            }
    }

    /// A core worn only in a Yin slot is there for its talisman. Use a core the
    /// player already owns instead of adding one more copy per imported build.
    /// Exact matches keep priority, and one core never fills two slots.
    fn reuse_talisman_cores(
        &self,
        package: &Value,
        records: &[Value],
        assigned: &mut [Demand],
    ) -> Result<Vec<bool>> {
        let mut reused = vec![false; records.len()];
        let Some(tables) = self.installed.equipment.r.verified_core_tables() else {
            return Ok(reused);
        };
        // A one-item code asks for that very item, not for its talisman.
        if records.len() < 2 || !self.view.coverage.all_banks_read() {
            return Ok(reused);
        }
        let mut taken = BTreeSet::new();
        for demand in assigned.iter() {
            match demand {
                Demand::Assigned(j) => {
                    taken.insert(*j);
                }
                Demand::Available(choices) => taken.extend(choices.iter().copied()),
                Demand::Absent | Demand::Exhausted => {}
            }
        }
        for (i, rec) in records.iter().enumerate() {
            if !matches!(assigned[i], Demand::Absent | Demand::Exhausted) {
                continue;
            }
            let mut positions = (0..MAX_RECORDS)
                .filter(|&pos| references(package, pos) == &rec["ref"])
                .peekable();
            if positions.peek().is_none() || positions.any(|pos| pos < FIRST_YIN_POSITION) {
                continue;
            }
            let wanted = param_u64(rec, "item_id")? as u16;
            let best = self
                .view
                .inventory
                .iter()
                .enumerate()
                .filter(|(j, local)| {
                    local.bank != Bank::ScrollMain
                        && !taken.contains(j)
                        && local.payload.preset_eligible(ItemRole::SoulCore)
                        && local.payload.key() != 0
                        && self.view.owns_unique_identity(local.payload.identity().0)
                        && tables.covers_yin(wanted, local.payload.id())
                })
                // A stored core cannot be equipped directly, so prefer the bag.
                .max_by_key(|(j, local)| {
                    (
                        local.bank == Bank::Held,
                        tables.spell_rank(&local.payload.0),
                        std::cmp::Reverse(*j),
                    )
                });
            if let Some((j, _)) = best {
                taken.insert(j);
                assigned[i] = Demand::Assigned(j);
                reused[i] = true;
            }
        }
        Ok(reused)
    }

    /// The scroll a gear set wears now. `Err` means the slot is not readable.
    fn worn_scroll(&self, pos: usize) -> std::result::Result<Option<usize>, ()> {
        let code = nioh3_domain::loadout::CODES[pos % 11] as usize;
        let index = self.view.equipment[pos / 11][code];
        if index == nioh3_domain::loadout::EMPTY {
            return Ok(None);
        }
        self.view
            .inventory
            .iter()
            .position(|row| row.bank == Bank::ScrollMain && row.index == index as usize)
            .map(Some)
            .ok_or(())
    }

    fn review_with_readiness(
        &mut self,
        params: &Value,
        package: &Value,
    ) -> Result<(
        Value,
        WriteReadiness,
        [Option<ResolvedLocalRef>; MAX_RECORDS],
    )> {
        let records = package["records"].as_array().ok_or_else(invalid)?;
        let pc = self.installed.equipment;
        for i in 0..30 {
            let id = references(package, i);
            if id.is_null() {
                continue;
            }
            let rec = records
                .iter()
                .find(|r| r["ref"] == *id)
                .ok_or_else(invalid)?;
            if !fits(pc, param_u64(rec, "item_id")? as u16, i) {
                return Err(invalid());
            }
        }
        let mut edges = Vec::new();
        let mut exact_counts = Vec::new();
        let mut ineligible = Vec::new();
        let mut candidate_repaired = Vec::new();
        let mut unrevealed = Vec::new();
        for rec in records {
            let Candidates {
                targets,
                exact_count,
                ineligible: inactive,
                repaired,
            } = candidates(rec, role(rec)?, &self.view.inventory, Some(pc))?;
            // A newly inserted scroll is unrevealed. Keep it reserved to
            // avoid creating another copy on every re-import.
            let pending = inactive
                && targets.is_empty()
                && role(rec)? == ItemRole::Scroll
                && self.view.inventory.iter().any(|local| {
                    local.bank == Bank::ScrollMain
                        && rec["item_id"] == local.payload.id()
                        && long(&local.payload.0, 24) & nioh3_domain::loadout::UNPURIFIED_FLAG == 0
                        && recipe(&local.payload, ItemRole::Scroll)
                            .is_ok_and(|slot| equivalent(rec, &slot))
                });
            unrevealed.push(pending);
            edges.push(targets);
            exact_counts.push(exact_count);
            ineligible.push(inactive);
            candidate_repaired.push(repaired);
        }
        // Source digest pins all banks, including keys, high identity words and padding.
        let prefix = sha256_bytes(
            json!([
                self.build,
                params["save_id"],
                params["source_sha256"],
                params["package"]
            ])
            .to_string()
            .as_bytes(),
        );
        let choice = |i: usize, j: usize| sha256_bytes(format!("{prefix}/{i}/{j}").as_bytes());
        let mut chosen = Vec::new();
        for item in params["choices"].as_array().ok_or_else(invalid)? {
            let i = records
                .iter()
                .position(|r| r["ref"] == item["ref"])
                .ok_or_else(invalid)?;
            let j = edges[i]
                .iter()
                .find(|&&j| item["choice_ref"] == choice(i, j))
                .ok_or_else(stale)?;
            chosen.push((i, *j));
        }
        let mut assigned = resolve_candidates(&edges, &exact_counts, &chosen)?;
        let reused = self.reuse_talisman_cores(package, records, &mut assigned)?;
        // Manual additions derive their seed from the assigned serial. Simulate
        // the canonical batch in reference order and re-check the chosen subset.
        let mut inactive = 0;
        let mut held_slots = Vec::new();
        let mut families = BTreeSet::new();
        let mut rows = Vec::new();
        let mut excluded = Vec::new();
        let mut unchanged = Vec::new();
        let (mut matched, mut storage, mut missing, mut ambiguous, mut eligible) = (0, 0, 0, 0, 0);
        for (i, rec) in records.iter().enumerate() {
            let r = role(rec)?;
            let family = Family::of(r);
            let mut assessment = Assessment::new("unverified", Legality::Unknown);
            let mut create = None;
            let mut choices = Vec::new();
            let mut exclusion = None;
            let mut markers_repaired = false;
            let binding = if let Demand::Assigned(j) = assigned[i] {
                let local = &self.view.inventory[j];
                assessment = if r == ItemRole::Scroll {
                    let local_row = recipe(&local.payload, r)?;
                    let mut result = assess_direct(
                        &pc.r,
                        &local.payload.0,
                        &local_row,
                        word(&local.payload.0, 12) > 0,
                    );
                    result.audit = "unverified";
                    result
                } else {
                    let payload = &local.payload;
                    let ineligible = payload.is_hell()
                        && pc.r.item(payload.id()).is_ok_and(|item| {
                            !nioh3_pc30001::equipment_rules::hell_eligible(
                                item,
                                long(&payload.0, 24),
                                true,
                            )
                        });
                    let violations: &[&str] = if ineligible {
                        &["equipment_hell_ineligible"]
                    } else {
                        &[]
                    };
                    Assessment::equipment(&pc.audit(&payload.0, false), None, violations)
                };
                markers_repaired = candidate_repaired[i];
                if local.bank == Bank::Storage {
                    storage += 1;
                    Binding::StorageOnly
                } else {
                    matched += 1;
                    Binding::EquivalentLocalRecipe
                }
            } else if let Demand::Available(left) = &assigned[i] {
                ambiguous += 1;
                markers_repaired = candidate_repaired[i];
                choices = left.iter().map(|&j| choice(i, j)).collect();
                Binding::Ambiguous
            } else if assigned[i] == Demand::Exhausted || unrevealed[i] {
                exclusion = Some(if assigned[i] == Demand::Exhausted {
                    "reserved"
                } else {
                    inactive += 1;
                    "ineligible"
                });
                Binding::Unsupported
            } else if !self.view.coverage.all_banks_read() {
                exclusion = Some("unverified_coverage");
                Binding::UnverifiedCoverage
            } else {
                missing += 1;
                if !self.can_add(family, 1) {
                    exclusion = Some(CreateExclusion::CapacityFull.as_str());
                } else {
                    let result = match family {
                        Family::Equipment => {
                            let use_batch =
                                held_slots.len() < 16 && self.can_add(family, held_slots.len() + 1);
                            if use_batch {
                                match self.equipment(rec, &held_slots) {
                                    Ok((
                                        CharacterEdit::AddEquipment { slot_index, .. },
                                        label,
                                        repaired,
                                    )) => {
                                        held_slots.push(slot_index);
                                        Ok((label, repaired))
                                    }
                                    Ok(_) => Err(CreateExclusion::CapacityFull),
                                    Err(CreateExclusion::CapacityFull)
                                        if !held_slots.is_empty() =>
                                    {
                                        self.equipment(rec, &[])
                                            .map(|(_, label, repaired)| (label, repaired))
                                    }
                                    Err(err) => Err(err),
                                }
                            } else {
                                self.equipment(rec, &[])
                                    .map(|(_, label, repaired)| (label, repaired))
                            }
                        }
                        Family::Scroll => self.scroll(rec).and_then(|(req, report)| {
                            self.validate_scrolls(&[req])?;
                            Ok((report, false))
                        }),
                    };
                    match result {
                        Ok((label, repaired)) => {
                            assessment = label;
                            markers_repaired = repaired;
                            families.insert(family.name());
                            if params["scope"] == "all" || params["scope"] == family.name() {
                                create = Some(family.name());
                                eligible += 1
                            } else {
                                exclusion = Some("other_family");
                            }
                        }
                        Err(reason) => {
                            exclusion = Some(reason.as_str());
                        }
                    }
                }
                Binding::Missing
            };
            let id = ordinal(i);
            if create.is_none() {
                unchanged.push(id.clone());
                if matches!(
                    binding,
                    Binding::Missing | Binding::UnverifiedCoverage | Binding::Unsupported
                ) {
                    excluded.push(id.clone())
                }
            }
            assessment.add_notes(
                markers_repaired,
                binding == Binding::Missing && ineligible[i],
            );
            let mut row = json!({
                "ref": id, "status": status(binding), "audit": assessment.audit,
                "legality": assessment.legality.label(), "legality_reasons": assessment.reasons,
                "exclusion": exclusion, "eligible": create, "choices": choices,
                "markers_repaired": markers_repaired
            });
            if let (true, Demand::Assigned(j)) = (reused[i], &assigned[i]) {
                let local = &self.view.inventory[*j].payload;
                row["talisman_core"] = json!({
                    "item_id": local.id(), "level": word(&local.0, 6), "plus": word(&local.0, 10)
                });
            }
            rows.push(row);
        }

        let (readiness, resolved_positions) =
            self.compute_write_readiness(package, records, &assigned, &ineligible, &unrevealed)?;
        let result = json!({
            "rows": rows,
            "counts": {
                "matched": matched, "missing": missing, "storage": storage,
                "ambiguous": ambiguous, "eligible": eligible
            },
            "blocked": ambiguous > 0 || (eligible == 0 && matched + storage + inactive != records.len()),
            "unsupported": excluded,
            "unchanged": unchanged,
            "eligible_families": families,
            "write_readiness": write_readiness_json(&readiness),
        });
        Ok((result, readiness, resolved_positions))
    }

    fn review(&mut self, params: &Value, package: &Value) -> Result<Value> {
        Ok(self.review_with_readiness(params, package)?.0)
    }

    fn compute_write_readiness(
        &self,
        package: &Value,
        records: &[Value],
        assigned: &[Demand],
        ineligible: &[bool],
        unrevealed: &[bool],
    ) -> Result<(WriteReadiness, [Option<ResolvedLocalRef>; MAX_RECORDS])> {
        let plain = self.inventory.decrypted().as_bytes();
        let pc = self.installed.equipment;
        let empty_slots = empty_preset_slots(plain).map_err(write_error)?;
        let ranges = tag_ranges(plain).map_err(write_error)?;
        let bank_start = |tag: u32, expected_bytes: usize| -> Option<usize> {
            let r = ranges.get(&tag)?;
            if r.len() != 4 + expected_bytes {
                return None;
            }
            let cnt = u32::from_le_bytes(plain[r.start..r.start + 4].try_into().ok()?) as usize;
            (cnt == expected_bytes).then_some(r.start + 4)
        };
        let held_start = bank_start(0x938a61dd, 2500 * 240);
        let storage_start = bank_start(0xfe422a50, 4000 * 232);
        let scroll_start = bank_start(0xd73a7c7f, 400 * 232);

        let mut blockers: BTreeSet<PresetBlocker> = BTreeSet::new();
        let mut equip_blockers = initial_equip_blockers(plain, self.view.coverage);
        let mut equip_all_blockers = BTreeSet::new();
        if !self.view.coverage.all_banks_read() {
            blockers.insert(PresetBlocker::CoverageIncomplete);
        }
        if empty_slots.is_empty() {
            blockers.insert(PresetBlocker::NoEmptyPresetSlot);
        }

        let mut occupied_positions_count = 0usize;
        let mut equip_occupied_count = 0usize;
        let mut distinct_resolved: BTreeMap<(LocalBank, usize), bool> = BTreeMap::new();
        let mut seen_core_ids: BTreeSet<u64> = BTreeSet::new();
        let mut equip_style_held: [BTreeSet<usize>; 2] = [BTreeSet::new(), BTreeSet::new()];
        let mut resolved_positions: [Option<ResolvedLocalRef>; MAX_RECORDS] = Default::default();
        let magic = self.view.active.attributes[6];
        let learned_skills: BTreeSet<u16> = self
            .view
            .active
            .config
            .skills
            .iter()
            .map(|row| row[0])
            .collect();
        let hell_bindings = pc.r.hell_skill_binding_map();

        for (pos, resolved_slot) in resolved_positions.iter_mut().enumerate() {
            let id = references(package, pos);
            if id.is_null() {
                continue;
            }
            occupied_positions_count += 1;
            let is_equip_pos = pos < EQUIP_POSITIONS_COUNT;
            let mut unresolved = |reason| {
                if is_equip_pos {
                    equip_blockers.insert(reason);
                } else {
                    equip_all_blockers.insert(CoreEquipBlocker::Equipment(reason));
                }
            };
            if is_equip_pos {
                equip_occupied_count += 1;
            }
            let Some(rec_idx) = records.iter().position(|r| r["ref"] == *id) else {
                blockers.insert(PresetBlocker::MissingItems);
                unresolved(EquipBlocker::MissingItems);
                continue;
            };
            let resolved = match &assigned[rec_idx] {
                Demand::Available(_) => {
                    blockers.insert(PresetBlocker::AmbiguousMatches);
                    unresolved(EquipBlocker::AmbiguousMatches);
                    None
                }
                Demand::Exhausted => {
                    blockers.insert(PresetBlocker::MissingItems);
                    unresolved(EquipBlocker::MissingItems);
                    None
                }
                // The scroll is owned but still sealed. Direct equip keeps the
                // worn scroll, so the other slots do not wait for the reveal.
                // A preset cannot hold a sealed scroll and stays blocked.
                Demand::Absent if unrevealed[rec_idx] && is_equip_pos => {
                    blockers.insert(PresetBlocker::IneligibleItems);
                    match self.worn_scroll(pos) {
                        Ok(worn) => worn,
                        Err(()) => {
                            unresolved(EquipBlocker::IneligibleItems);
                            None
                        }
                    }
                }
                Demand::Absent => {
                    if ineligible[rec_idx] {
                        blockers.insert(PresetBlocker::IneligibleItems);
                        unresolved(EquipBlocker::IneligibleItems);
                    } else if self.view.coverage.all_banks_read() {
                        blockers.insert(PresetBlocker::MissingItems);
                        unresolved(EquipBlocker::MissingItems);
                    } else {
                        blockers.insert(PresetBlocker::CoverageIncomplete);
                        unresolved(EquipBlocker::CoverageIncomplete);
                    }
                    None
                }
                Demand::Assigned(local_idx) => Some(*local_idx),
            };
            match resolved {
                None => {}
                Some(local_idx) => {
                    let local = &self.view.inventory[local_idx];
                    let item_role = ItemRole::at(pos);
                    let bank_ok = match (item_role, local.bank) {
                        (ItemRole::Scroll, Bank::ScrollMain)
                        | (ItemRole::Equipment | ItemRole::SoulCore, Bank::Held | Bank::Storage) => {
                            true
                        }
                        (ItemRole::Scroll, Bank::Held | Bank::Storage)
                        | (ItemRole::Equipment | ItemRole::SoulCore, Bank::ScrollMain) => false,
                    };
                    let magic_ok = if pos >= 22 {
                        pc.r.soul_core_magic_threshold(pos - 22)
                            .is_some_and(|req| magic >= req)
                    } else {
                        true
                    };
                    let slot_style_ok = pc.r.item_fits_slot_and_style(local.payload.id(), pos);
                    let flag_ok = local.payload.preset_eligible(item_role);
                    let id64 = local.payload.identity().0;
                    let key = local.payload.key();
                    let local_bank = LocalBank::from_bank(local.bank);
                    let bank_slot = (local_bank, local.index);
                    let core_unique_ok = if pos >= 22 {
                        seen_core_ids.insert(id64)
                    } else {
                        true
                    };
                    let id_owner_ok = key != 0 && self.view.owns_unique_identity(id64);

                    if is_equip_pos {
                        if local.bank == Bank::Storage {
                            equip_blockers.insert(EquipBlocker::ItemsInStorage);
                        } else if !bank_ok || !slot_style_ok {
                            equip_blockers.insert(EquipBlocker::EquipIncompatible);
                        }
                        if !flag_ok || !id_owner_ok {
                            equip_blockers.insert(EquipBlocker::IneligibleItems);
                        }
                        if item_role == ItemRole::Equipment && local.bank == Bank::Held {
                            if !equip_style_held[pos / 11].insert(local.index) {
                                equip_blockers.insert(EquipBlocker::EquipIncompatible);
                            }
                            if pos % 11 < 2 && local.payload.is_hell() {
                                let hell_sk = local.payload.hell_skill();
                                if hell_sk != 0
                                    && !learned_skills.contains(&hell_sk)
                                    && hell_bindings.get(&hell_sk).is_none_or(|indices| {
                                        validate_hell_destinations(indices).is_err()
                                    })
                                {
                                    equip_blockers.insert(EquipBlocker::EquipIncompatible);
                                }
                            }
                        }
                    }

                    if !is_equip_pos {
                        if local.bank == Bank::Storage {
                            equip_all_blockers
                                .insert(CoreEquipBlocker::Equipment(EquipBlocker::ItemsInStorage));
                        }
                        if !bank_ok || !slot_style_ok {
                            equip_all_blockers.insert(CoreEquipBlocker::InvalidCore);
                        }
                        if !flag_ok {
                            equip_all_blockers.insert(CoreEquipBlocker::UnpurifiedCore);
                        }
                        if !magic_ok {
                            equip_all_blockers.insert(CoreEquipBlocker::InsufficientMagic);
                        }
                        if !core_unique_ok || !id_owner_ok {
                            equip_all_blockers.insert(CoreEquipBlocker::DuplicateIdentity);
                        }
                    }
                    if !bank_ok
                        || !flag_ok
                        || !slot_style_ok
                        || !magic_ok
                        || !core_unique_ok
                        || !id_owner_ok
                    {
                        blockers.insert(PresetBlocker::IneligibleItems);
                        continue;
                    }

                    let raw_slice = match local.bank {
                        Bank::Held => held_start.and_then(|base| {
                            let start = base + local.index * 240;
                            plain.get(start..start + 240)
                        }),
                        Bank::Storage => storage_start.and_then(|base| {
                            let start = base + local.index * 232;
                            plain.get(start..start + 232)
                        }),
                        Bank::ScrollMain => scroll_start.and_then(|base| {
                            let start = base + local.index * 232;
                            plain.get(start..start + 232)
                        }),
                    };
                    let Some(raw) = raw_slice.filter(|raw| raw[..0xe8] == local.payload.0) else {
                        blockers.insert(PresetBlocker::CoverageIncomplete);
                        if is_equip_pos {
                            equip_blockers.insert(EquipBlocker::CoverageIncomplete);
                        } else {
                            equip_all_blockers.insert(CoreEquipBlocker::MalformedLayout);
                        }
                        continue;
                    };

                    distinct_resolved.insert(bank_slot, local.payload.is_locked());
                    *resolved_slot = Some(ResolvedLocalRef {
                        bank: local_bank,
                        slot_index: local.index,
                        item_id: local.payload.id(),
                        inventory_key: key,
                        identity64: id64,
                        expected_record_sha256: nioh3_save::sha256_hex(raw),
                    });
                }
            }
        }

        if occupied_positions_count == 0 {
            blockers.insert(PresetBlocker::EmptyLoadout);
        }
        let both_gear_sets_empty = equip_occupied_count == 0
            && (0..EQUIP_POSITIONS_COUNT).all(|pos| {
                let code = nioh3_domain::loadout::CODES[pos % 11] as usize;
                self.view.equipment[pos / 11][code] == nioh3_domain::loadout::EMPTY
            });
        let gear_unchanged = (0..EQUIP_POSITIONS_COUNT).all(|pos| {
            let code = nioh3_domain::loadout::CODES[pos % 11] as usize;
            let target = resolved_positions[pos]
                .as_ref()
                .map(|r| r.slot_index as u32)
                .unwrap_or(nioh3_domain::loadout::EMPTY);
            target == self.view.equipment[pos / 11][code]
        });
        finish_equip_readiness(
            &mut equip_blockers,
            &mut equip_all_blockers,
            both_gear_sets_empty,
            gear_unchanged,
            || {
                let tables =
                    pc.r.verified_core_tables()
                        .ok_or(CoreEquipBlocker::UnsupportedTables)?;
                let cores =
                    std::array::from_fn(|i| resolved_positions[EQUIP_POSITIONS_COUNT + i].clone());
                validate_core_equip(plain, &cores, tables)
            },
        );

        let resolved_held_count = distinct_resolved
            .keys()
            .filter(|(bank, _)| *bank == LocalBank::Held)
            .count();
        let resolved_storage_count = distinct_resolved
            .keys()
            .filter(|(bank, _)| *bank == LocalBank::Storage)
            .count();
        let resolved_scroll_count = distinct_resolved
            .keys()
            .filter(|(bank, _)| *bank == LocalBank::ScrollMain)
            .count();
        let already_locked_count = distinct_resolved.values().filter(|&&locked| locked).count();
        let to_lock_count = distinct_resolved.len().saturating_sub(already_locked_count);

        let occupied_held = self
            .view
            .inventory
            .iter()
            .filter(|r| r.bank == Bank::Held)
            .count();
        if resolved_storage_count > HELD_EQUIPMENT_LIMIT.saturating_sub(occupied_held) {
            blockers.insert(PresetBlocker::StorehouseCapacity);
        }

        let preset_blockers: Vec<PresetBlocker> = blockers.into_iter().collect();
        let preset_ready = preset_blockers.is_empty();
        let equip_blockers: Vec<EquipBlocker> = equip_blockers.into_iter().collect();
        let equip_ready = equip_blockers.is_empty();
        Ok((
            WriteReadiness {
                empty_preset_slots: empty_slots,
                occupied_positions_count,
                resolved_held_count,
                resolved_storage_count,
                resolved_scroll_count,
                already_locked_count,
                to_lock_count,
                preset_ready,
                preset_blockers,
                equip_ready,
                equip_blockers,
                equip_all_ready: equip_all_blockers.is_empty(),
                equip_all_blockers: equip_all_blockers.into_iter().collect(),
            },
            resolved_positions,
        ))
    }
}

impl SaveApplication {
    pub(super) fn loadout(
        &mut self,
        op: &str,
        params: &Value,
        cancel: Option<&AtomicBool>,
    ) -> Result<Value> {
        let id = param_str(params, "save_id")?;
        let rejection = |reason: ReadIssue| {
            if matches!(op, "loadout_index" | "loadout_detail") {
                reason.error()
            } else {
                unsupported()
            }
        };
        let installed = self
            .source
            .installed()
            .filter(|s| {
                matches!(
                    s.file_version,
                    GameFileVersion(3, 0, 2, 0) | GameFileVersion(3, 1, 1, 0)
                )
            })
            .ok_or_else(|| rejection(ReadIssue::Install))?;
        if !matches!(installed.engine.context(), EngineContext::Production(p) if p.game_file_version == installed.file_version)
        {
            return Err(rejection(ReadIssue::Context));
        }
        let current_game = installed.file_version == GameFileVersion(3, 1, 1, 0);
        let pc = installed.equipment;
        let exe = installed.executable.clone();
        let (hash, inventory) = self.current_inventory(&id)?;
        let decrypted = inventory.decrypted();
        let save_revision = decrypted
            .as_bytes()
            .get(8..12)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u32::from_le_bytes);
        let build = match save_revision {
            Some(nioh3_save::user_layout::PC30101_REVISION) => BUILD_30101,
            _ => BUILD,
        };
        let view = nioh3_save::loadout::inspect(decrypted.as_bytes(), selection(params)?)
            .map_err(decode_error)?;
        if matches!(op, "loadout_index" | "loadout_detail") {
            let snapshot = sha256_bytes(format!("{build}/{id}/{hash}").as_bytes());
            let mut result =
                project_for_build(&view, params, &snapshot, Some(&hash), pc, &exe, build)?;
            if let Some(input) = params.get("combat") {
                validate_optimizer_request(
                    op,
                    params,
                    current_game,
                    build,
                    view.selected.is_some(),
                )?;
                result["loadout_detail"]["combat"] =
                    combat::project(&view, &pc.r, decrypted.as_bytes(), &exe, input, cancel)?;
            }
            if params.get("water").is_some() {
                validate_optimizer_request(
                    op,
                    params,
                    current_game,
                    build,
                    view.selected.is_some(),
                )?;
                result["loadout_detail"]["water"] =
                    water::project(&view, &pc.r, decrypted.as_bytes())?;
            }
            if op == "loadout_index"
                && pc.r.verified_core_tables().is_some()
                && validate_core_layout(decrypted.as_bytes()).is_ok()
            {
                advertise_core_equip(&mut result)?;
            }
            return Ok(result);
        }
        let previous = self.loadout_review.take();
        // Only the source hash is case-insensitive. Preserve review and
        // choice tokens verbatim, including during a saved review replay.
        let source = params["source_sha256"]
            .as_str()
            .ok_or_else(stale)?
            .to_ascii_lowercase();
        if source != hash.to_ascii_lowercase() {
            return Err(stale());
        }
        let path = &inventory.save_path;
        let host = self.host();
        if host
            .unresolved_target_operation(path)
            .map_err(|_| stale())?
            .is_some()
            || self.pending_refresh.contains_key(&id)
        {
            return Err(stale());
        }
        self.source.layout_gate(decrypted.layout(), true)?;
        let SaveSource::Pc30001(installed) = &mut self.source else {
            return Err(unsupported());
        };
        let mut target = Target {
            inventory: &inventory,
            view: &view,
            data: &self.data_root,
            installed,
            build,
        };
        if op == "loadout_review" {
            let package = parse(params["package"].as_str().ok_or_else(invalid)?)?;
            let mut params = params.clone();
            params["source_sha256"] = json!(source);
            let mut result = target.review(&params, &package)?;
            let resource_digest = pc.r.parameter_digest().to_owned();
            let token = sha256_bytes(
                format!(
                    "{build}/{resource_digest}/{}/{params}/{result}",
                    new_snapshot_id()
                )
                .as_bytes(),
            );
            self.loadout_review = Some(Review {
                token: token.clone(),
                resource_digest,
                expires: Instant::now() + PLAN_TTL,
                params,
                package,
                result: result.clone(),
            });
            result["review_ref"] = json!(token);
            result["expires_in_seconds"] = json!(PLAN_TTL.as_secs());
            return Ok(json!({"loadout_review":result}));
        }
        let review = previous
            .filter(|r| {
                r.token == params["review_ref"]
                    && r.resource_digest == pc.r.parameter_digest()
                    && Instant::now() < r.expires
                    && r.params["save_id"] == id
                    && r.params["source_sha256"] == source
            })
            .ok_or_else(stale)?;
        target.installed.check_write().map_err(|_| unsupported())?;
        if op == "prepare_loadout_preset" {
            let (fresh_review, readiness, resolved_positions) =
                target.review_with_readiness(&review.params, &review.package)?;
            if fresh_review != review.result {
                return Err(stale());
            }
            if params["lock_referenced_items"] != Value::Bool(true) {
                return Err(unsupported());
            }
            let preset_index = params["preset_index"]
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .filter(|&i| PresetIndex::new(i).is_some())
                .ok_or_else(|| write_error(WriteError::Reference))?;
            let raw_name = params["preset_name"]
                .as_str()
                .ok_or_else(|| write_error(WriteError::PresetNameInvalid))?;
            let (_, preset_name_utf16) = encode_preset_name_utf16(raw_name).map_err(write_error)?;

            if readiness
                .preset_blockers
                .contains(&PresetBlocker::CoverageIncomplete)
            {
                return Err(write_error(WriteError::CoverageIncomplete));
            }
            if readiness
                .preset_blockers
                .contains(&PresetBlocker::AmbiguousMatches)
            {
                return Err(write_error(WriteError::Ambiguous));
            }
            if readiness
                .preset_blockers
                .contains(&PresetBlocker::NoEmptyPresetSlot)
            {
                return Err(write_error(WriteError::PresetFull));
            }
            if !readiness.empty_preset_slots.contains(&preset_index) {
                return Err(write_error(WriteError::PresetOccupied));
            }
            if readiness
                .preset_blockers
                .contains(&PresetBlocker::EmptyLoadout)
                || readiness
                    .preset_blockers
                    .contains(&PresetBlocker::MissingItems)
                || readiness
                    .preset_blockers
                    .contains(&PresetBlocker::IneligibleItems)
            {
                return Err(write_error(WriteError::MissingItems));
            }
            if readiness
                .preset_blockers
                .contains(&PresetBlocker::StorehouseCapacity)
            {
                return Err(write_error(WriteError::Capacity));
            }
            if !readiness.preset_ready {
                return Err(write_error(WriteError::Unsupported));
            }

            let plain = inventory.decrypted().as_bytes();
            let utc_seconds = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| write_error(WriteError::Layout))?
                .as_secs();
            let raw_plan = LoadoutPresetWritePlan {
                expected_plaintext_sha256: nioh3_save::sha256_hex(plain),
                preset_index,
                preset_name_utf16,
                utc_seconds,
                positions: resolved_positions,
                lock_referenced_items: true,
                skill_order: Some(pc.r.skill_key_order()),
                prestige_order: Some(pc.r.prestige_key_order()),
                expected_preset_sha256: String::new(),
                expected_output_plaintext_sha256: String::new(),
            };
            let (frozen_plan, preview) =
                prepare_loadout_preset(plain, raw_plan).map_err(write_error)?;
            let save_plan = host
                .plan_loadout_preset(path, &hash, frozen_plan)
                .map_err(|err| {
                    if let nioh3_save::SaveReadError::LoadoutWrite(we) = err {
                        write_error(we)
                    } else {
                        stale()
                    }
                })?;
            return Ok(self.plan_payload(
                &id,
                &hash,
                "edit",
                save_plan,
                preset_preview_json(&preview),
            ));
        }
        if op == "prepare_loadout_equip" {
            let (fresh_review, readiness, resolved_positions) =
                target.review_with_readiness(&review.params, &review.package)?;
            if fresh_review != review.result {
                return Err(stale());
            }
            let scope = equip_scope(params)?;
            admit_equip(&readiness, scope)?;
            let plain = inventory.decrypted().as_bytes();
            let review_sha256 = sha256_bytes(
                json!([
                    scope,
                    id,
                    hash,
                    build,
                    save_revision,
                    review.token,
                    review.resource_digest,
                    fresh_review["write_readiness"]
                ])
                .to_string()
                .as_bytes(),
            );
            let all_hell_bindings = pc.r.hell_skill_binding_map();
            let mut hell_skill_bindings = BTreeMap::new();
            for pos in [0usize, 1, 11, 12] {
                if let Some(r) = &resolved_positions[pos] {
                    if let Some(local) = view
                        .inventory
                        .iter()
                        .find(|l| l.bank == Bank::Held && l.index == r.slot_index)
                    {
                        if local.payload.is_hell() {
                            let sk = local.payload.hell_skill();
                            if sk != 0 && !view.active.config.skills.iter().any(|row| row[0] == sk)
                            {
                                let indices = all_hell_bindings
                                    .get(&sk)
                                    .ok_or_else(|| write_error(WriteError::EquipIncompatible))?;
                                hell_skill_bindings.insert(sk, indices.clone());
                            }
                        }
                    }
                }
            }
            let tables = VerifiedEquipTables::from_installed_rows(
                pc.r.item.rows(),
                pc.r.stone_table_130.rows(),
                pc.r.skill_commands.rows(),
            )
            .map_err(write_error)?;
            let (frozen_plan, preview) = prepare_reviewed_loadout_equip(
                plain,
                &resolved_positions,
                hell_skill_bindings,
                &tables,
                scope,
                pc.r.verified_core_tables(),
                review_sha256,
            )
            .map_err(write_error)?;
            let save_plan = host
                .plan_loadout_equip(path, &hash, frozen_plan)
                .map_err(|err| {
                    if let nioh3_save::SaveReadError::LoadoutWrite(we) = err {
                        write_error(we)
                    } else {
                        stale()
                    }
                })?;
            return Ok(self.plan_payload(
                &id,
                &hash,
                "edit",
                save_plan,
                equip_preview_json(&preview),
            ));
        }
        if op != "prepare_loadout_items" {
            return Err(unsupported());
        }
        if target.review(&review.params, &review.package)? != review.result {
            return Err(stale());
        }
        let family = match params["family"].as_str() {
            Some("equipment") => Family::Equipment,
            Some("scroll") => Family::Scroll,
            _ => return Err(invalid()),
        };
        admit_review(&review.result, &review.params["scope"], family)?;
        let selected = params["selected_refs"]
            .as_array()
            .filter(|a| (1..=16).contains(&a.len()))
            .ok_or_else(invalid)?;
        let records = review.package["records"].as_array().ok_or_else(invalid)?;
        let mut indices = BTreeSet::new();
        for name in selected {
            let i = records
                .iter()
                .position(|r| r["ref"] == *name)
                .ok_or_else(invalid)?;
            if !indices.insert(i) || review.result["rows"][i]["eligible"] != family.name() {
                return Err(unsupported());
            }
        }
        if !target.can_add(family, indices.len()) {
            return Err(capacity());
        }
        let (kind, plan) = match family {
            Family::Equipment => {
                let mut taken = Vec::new();
                let mut edits = Vec::new();
                for i in indices {
                    let (edit, label, repaired) = target
                        .equipment(&records[i], &taken)
                        .map_err(CreateExclusion::into_host_error)?;
                    let CharacterEdit::AddEquipment { slot_index, .. } = &edit else {
                        return Err(unsupported());
                    };
                    if review.result["rows"][i]["audit"] != label.audit
                        || review.result["rows"][i]["legality"] != label.legality.label()
                        || review.result["rows"][i]["markers_repaired"] != repaired
                    {
                        return Err(stale());
                    }
                    taken.push(*slot_index);
                    edits.push(edit);
                }
                ("edit", host.plan_character_edit(path, &hash, edits))
            }
            Family::Scroll => {
                let requests = indices
                    .into_iter()
                    .map(|i| {
                        let (request, assessment) = target
                            .scroll(&records[i])
                            .map_err(CreateExclusion::into_host_error)?;
                        if review.result["rows"][i]["audit"] != assessment.audit
                            || review.result["rows"][i]["legality"] != assessment.legality.label()
                        {
                            return Err(stale());
                        }
                        Ok(request)
                    })
                    .collect::<Result<Vec<_>>>()?;
                target
                    .validate_scrolls(&requests)
                    .map_err(CreateExclusion::into_host_error)?;
                (
                    "install_many",
                    host.plan_install_many(path, &hash, requests),
                )
            }
        };
        let plan = plan.map_err(|_| stale())?;
        Ok(self.plan_payload(&id,&hash,kind,plan,json!({"loadout":{"family":family.name(),"count":selected.len(),"selected_refs":selected}})))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod service_tests {
    use super::*;
    use nioh3_domain::loadout::{Local, EMPTY, SCROLL_EQUIPPABLE_FLAG, UNPURIFIED_FLAG};

    #[test]
    fn scroll_exact_recipe_wins_over_build_equivalent_history() -> Result<()> {
        let mut p = Payload([0; RECORD_BYTES]);
        p.0[..2].copy_from_slice(&0xe604u16.to_le_bytes());
        p.0[24..28].copy_from_slice(&SCROLL_EQUIPPABLE_FLAG.to_le_bytes());
        let row = recipe(&p, ItemRole::Scroll)?;
        let local = |index, seed: u32| {
            let mut payload = p.clone();
            payload.0[32..36].copy_from_slice(&seed.to_le_bytes());
            Local {
                bank: Bank::ScrollMain,
                index,
                payload,
                worn: None,
            }
        };
        let list = [local(0, 42), local(1, 0), local(2, 81)];
        let found = candidates(&row, ItemRole::Scroll, &list, None)?;
        assert_eq!(found.targets, vec![1, 0, 2]);
        assert_eq!(
            resolve_candidates(&[found.targets], &[found.exact_count], &[])?,
            [Demand::Assigned(1)]
        );
        assert_eq!(
            candidates(&row, ItemRole::Scroll, &list[..1], None)?.targets,
            vec![0]
        );
        Ok(())
    }

    #[test]
    fn loadout_audit_distinguishes_replay_rules_unknown_and_findings() {
        let clean = json!({"natural":true,"verdict":"natural","findings":[],"unverified":[]});
        assert_eq!(
            Assessment::equipment(&clean, None, &[]).legality,
            Legality::Rules
        );
        assert_eq!(
            Assessment::equipment(&clean, Some("replayed"), &[]).legality,
            Legality::Native
        );
        let uncertain = json!({"verdict":"unverified","unverified":[{"code":"unverified_route"}]});
        let result = Assessment::equipment(&uncertain, None, &[]);
        assert_eq!(result.legality, Legality::Unknown);
        assert_eq!(result.reasons, ["equipment_unverified_route"]);
        let illegal = json!({"verdict":"unnatural","findings":[{"code":"not_in_pool"},{"code":"value_not_natural"}]});
        let report = Assessment::equipment(&illegal, None, &[]);
        assert_eq!(report.legality, Legality::Illegal);
        assert_eq!(report.reasons, ["equipment_effect_illegal"]);
        assert_eq!(report.audit, "unnatural");
    }

    #[test]
    fn loadout_builder_keeps_non_natural_combinations_and_rejects_unknown_ids(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
            return Ok(());
        }
        let pc = crate::pc30001::installed()?;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let base = json!({"item_id":0xd7a6,"rarity":4,"level":189,"effects":[]});
        for (field, value, reason) in [
            ("hell", json!(true), "equipment_hell_ineligible"),
            ("hell_skill", json!(1), "equipment_hell_skill_invalid"),
            (
                "enhanced_skill",
                json!(1),
                "equipment_enhanced_skill_invalid",
            ),
            (
                "set_bonus_plus",
                json!(true),
                "equipment_set_bonus_plus_invalid",
            ),
        ] {
            let mut request = base.clone();
            request[field] = value;
            assert!(crate::equipment_rules::new_equipment_for(&root, &request, Some(pc)).is_err());
            let (item, reasons) =
                crate::equipment_rules::new_equipment_for_loadout(&root, &request, pc)?;
            assert!(reasons.contains(&reason), "{reasons:?}");
            let record = build_equipment_record(&[0; 240], &item, 1, 2)?;
            assert_eq!(record.len(), 240);
            let report = Assessment::equipment(&pc.audit(&record, false), Some("modded"), &reasons);
            assert_eq!(report.legality, Legality::Illegal);
            assert_eq!(report.audit, "modded");
            assert!(report.reasons.contains(&reason));
        }
        let mut beyond_cap = base.clone();
        let innate = nioh3_pc30001::equipment_rules::innate(pc.r.item(0xd7a6)?)[0];
        beyond_cap["effects"] = json!([{"index":6,"effect_id":innate,"value":1}]);
        let (item, reasons) =
            crate::equipment_rules::new_equipment_for_loadout(&root, &beyond_cap, pc)?;
        assert!(reasons.contains(&"equipment_rarity_slot_invalid"));
        assert!(item.effects[6].is_some());
        let mut bad = base.clone();
        bad["effects"] = json!([{"effect_id":0,"value":0}]);
        assert!(crate::equipment_rules::new_equipment_for_loadout(&root, &bad, pc).is_err());
        for (field, value) in [("item_id", 0), ("rarity", 6)] {
            bad = base.clone();
            bad[field] = json!(value);
            assert!(crate::equipment_rules::new_equipment_for_loadout(&root, &bad, pc).is_err());
        }
        Ok(())
    }

    #[test]
    fn loadout_reroll_exact_depth_rules_path_and_clean_replacement(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
            return Ok(());
        };
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = std::env::temp_dir().join(format!("loadout-service-{}", new_snapshot_id()));
        let path = dir.join("123/SAVEDATA00/SAVEDATA.BIN");
        std::fs::create_dir_all(path.parent().ok_or("save directory")?)?;
        let mut plain = pc30001::loadout_fixture();
        let start = nioh3_save::UserLayout::Pc30001.scroll_start();
        for i in 0..5 {
            let at = start + i * RECORD_BYTES + 40;
            plain[at..at + 4].copy_from_slice(&(i as u32 + 1).to_le_bytes());
        }
        nioh3_save::patch_user_checksum(&mut plain)?;
        let encrypted = nioh3_save::encrypt_container(&plain)?;
        std::fs::write(&path, &encrypted)?;
        let inv = SaveInventory::load(&path, DecryptedSave::new(plain)?, false)?;
        let (a, b, c, d) = nioh3_runtime::file_version(exe.to_str().ok_or("executable")?)
            .map_err(|e| e.to_string())?
            .tuple();
        let mut app = SaveApplication::from_pc30001_with_contract(
            dir.join("state"),
            &repo.join("data"),
            exe.into(),
            GameFileVersion(a, b, c, d),
            &repo.join("packages/contracts"),
            None,
        )?;
        let SaveSource::Pc30001(installed) = &mut app.source else {
            return Err("engine".into());
        };
        let pc = installed.equipment;
        let mut view = ReadOnlySnapshot {
            headers: Vec::new(),
            active: Default::default(),
            selected: None,
            inventory: Vec::new(),
            coverage: Coverage::Complete,
            equipment: [[EMPTY; 17]; 2],
            cores: [EMPTY; 10],
            current_style: 0,
        };
        let data = repo.join("data");
        let mut drop = None;
        for seed in 0..64 {
            let tx = installed.preview(
                &json!({"seed":seed,"playthrough":5,"revision":2,"rarity":5,"level":200}),
            )?;
            let (candidate, _) =
                installed.install(&inv, &tx, pc.r.scroll_math.min_level as u16, 0)?;
            if candidate[51] >= 3 && slots(&candidate).iter().all(|slot| long(slot, 4) != 1) {
                drop = Some(nioh3_save::codec::write_post_insertion_state(&candidate)?);
                break;
            }
        }
        let root = drop.ok_or("three-attempt Calamity fixture")?;
        let mut target = Target {
            inventory: &inv,
            view: &view,
            data: &data,
            installed,
            build: BUILD,
        };
        let mut current = root;
        let mut requests = Vec::new();
        for k in 0..=3 {
            if k != 0 {
                let plan = crate::scroll_completion::evaluate_step(&pc.r, None, &current, 0)?;
                current = plan
                    .branches
                    .iter()
                    .find(|b| b.choice.is_some())
                    .ok_or("offer")?
                    .record;
            }
            if k == 2 {
                continue;
            }
            let row = recipe(&Payload(current), ItemRole::Scroll)?;
            let (request, result) = target.scroll(&row).map_err(|e| e.as_str())?;
            assert_eq!(result.legality, Legality::Native, "k={k}: {result:?}");
            assert_eq!(result.audit, "replayed");
            assert!(result.reasons.is_empty());
            assert_eq!(word(&request.candidate_record, 12), k);
            assert!(equivalent(
                &row,
                &recipe(&Payload(request.candidate_record), ItemRole::Scroll)?
            ));
            requests.push(request);
        }
        let mut row = recipe(&Payload(root), ItemRole::Scroll)?;
        row["fields"]["completion_salt"] = json!(1);
        for (revision, grade, finished, expected) in [
            (2, 5, false, pc30001::HeldScrollState::CarriedUnfinishedR5),
            (1, 4, true, pc30001::HeldScrollState::Rev1EyeDemotedR4),
        ] {
            let mut historical = row.clone();
            historical["fields"]["revision"] = json!(revision);
            historical["fields"]["rarity"] = json!(grade);
            historical["fields"]["finished"] = json!(finished);
            if !finished {
                historical["effects"][2]["effect_id"] = json!(1);
            }
            let (request, assessment) = target.scroll(&historical).map_err(|e| e.as_str())?;
            assert_eq!(
                pc30001::HeldScrollState::classify_with_finished(
                    &request.candidate_record,
                    finished
                ),
                expected
            );
            assert_eq!(assessment.legality, Legality::Unknown);
            assert_eq!(assessment.reasons, ["scroll_legality_unverifiable"]);
            assert_eq!(request.candidate_record[49], 5);
        }
        // The same depth on an ordinary fresh root can be disproven exhaustively.
        row["effects"][0]["value"] = json!(i32::MAX);
        let (request, result) = target.scroll(&row).map_err(|e| e.as_str())?;
        assert_eq!(result.legality, Legality::Illegal);
        assert_eq!(result.reasons, ["scroll_reroll_impossible"]);
        requests.push(request);
        row["fields"]["completion_salt"] = json!(30);
        let (_, result) = target.scroll(&row).map_err(|e| e.as_str())?;
        assert_eq!(result.legality, Legality::Illegal);
        assert!(result.reasons.contains(&"scroll_value_out_of_range"));
        row["effects"][0]["value"] = json!(long(&root, 60));
        let (request, result) = target.scroll(&row).map_err(|e| e.as_str())?;
        assert_eq!(result.legality, Legality::Rules, "{result:?}");
        assert_eq!(result.audit, "modded");
        assert_eq!(result.reasons, ["scroll_reroll_unexhausted"]);
        assert_eq!(slots(&request.candidate_record)[1][20] & 1, 1);
        requests.push(request);
        let mut conflict = row.clone();
        conflict["effects"][2] = row["effects"][1].clone();
        let (_, result) = target.scroll(&conflict).map_err(|e| e.as_str())?;
        assert_eq!(result.legality, Legality::Illegal);
        assert!(result.reasons.contains(&"scroll_conflict_group"));
        assert!(result.reasons.contains(&"scroll_effect_pool_invalid"));
        let mut unlocked = row.clone();
        unlocked["effects"][0]["fixed"] = json!(false);
        let (_, result) = target.scroll(&unlocked).map_err(|e| e.as_str())?;
        assert!(result.reasons.contains(&"scroll_fixed_slot_mismatch"));
        target.validate_scrolls(&requests).map_err(|e| e.as_str())?;
        for ptr in ["/item_id", "/effects/0/effect_id"] {
            let mut invalid = row.clone();
            *invalid.pointer_mut(ptr).ok_or("field")? = json!(0);
            assert!(target.scroll(&invalid).is_err());
        }
        let mut unpurified = Payload(root);
        // Mirror an already-present save slot serial instead of colliding with
        // the next free serial (`6`) allocated by `install_many`.
        unpurified.0[40..44].copy_from_slice(&1u32.to_le_bytes());
        unpurified.0[24..28]
            .copy_from_slice(&(SCROLL_EQUIPPABLE_FLAG | UNPURIFIED_FLAG).to_le_bytes());
        view.inventory.push(Local {
            bank: Bank::ScrollMain,
            index: 0,
            payload: unpurified,
            worn: None,
        });
        let Candidates {
            targets: edges,
            ineligible: inactive,
            ..
        } = candidates(&row, ItemRole::Scroll, &view.inventory, Some(pc))?;
        assert!(edges.is_empty() && inactive);
        let assigned = resolve(&[edges], &[]).map_err(decode_error)?;
        assert_eq!(assigned, [Demand::Absent]);
        let mut target = Target {
            inventory: &inv,
            view: &view,
            data: &data,
            installed,
            build: BUILD,
        };
        let (clean, mut report) = target.scroll(&row).map_err(|e| e.as_str())?;
        report.add_notes(false, inactive && assigned[0] == Demand::Absent);
        assert!(report.reasons.contains(&"local_unpurified_skipped"));
        assert_eq!(long(&clean.candidate_record, 24) & UNPURIFIED_FLAG, 0);
        target.validate_scrolls(&[clean]).map_err(|e| e.as_str())?;
        assert_eq!(std::fs::read(&path)?, encrypted);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}

#[cfg(test)]
mod core_scope_tests {
    use super::*;
    use nioh3_domain::loadout::EquipWritePreview;

    #[test]
    fn only_effective_scope_changes_control_noop_and_preparation() -> Result<()> {
        for empty in [false, true] {
            for (gear_unchanged, core_changed) in
                [(true, true), (true, false), (false, true), (false, false)]
            {
                if empty && !gear_unchanged {
                    continue;
                }
                let mut gear = BTreeSet::new();
                let mut all = BTreeSet::new();
                finish_equip_readiness(&mut gear, &mut all, empty, gear_unchanged, || {
                    Ok(core_changed)
                });
                assert_eq!(gear.is_empty(), !gear_unchanged);
                assert_eq!(all.is_empty(), !gear_unchanged || core_changed);
                if empty {
                    assert_eq!(gear, BTreeSet::from([EquipBlocker::MissingItems]));
                } else if gear_unchanged {
                    assert_eq!(gear, BTreeSet::from([EquipBlocker::NoChanges]));
                }
                let readiness = WriteReadiness {
                    empty_preset_slots: vec![],
                    occupied_positions_count: 1,
                    resolved_held_count: 1,
                    resolved_storage_count: 0,
                    resolved_scroll_count: 0,
                    already_locked_count: 0,
                    to_lock_count: 1,
                    preset_ready: false,
                    preset_blockers: vec![PresetBlocker::NoEmptyPresetSlot],
                    equip_ready: gear.is_empty(),
                    equip_blockers: gear.into_iter().collect(),
                    equip_all_ready: all.is_empty(),
                    equip_all_blockers: all.into_iter().collect(),
                };
                let wire = write_readiness_json(&readiness);
                for (params, expected) in [
                    (json!({}), !gear_unchanged),
                    (
                        json!({"equip_scope":"equipment_and_scrolls"}),
                        !gear_unchanged,
                    ),
                    (
                        json!({"equip_scope":"equipment_scrolls_and_cores"}),
                        !gear_unchanged || core_changed,
                    ),
                ] {
                    assert_eq!(
                        admit_equip(&readiness, equip_scope(&params)?).is_ok(),
                        expected
                    );
                }
                assert_eq!(wire["equip_all_ready"], !gear_unchanged || core_changed);
                assert_eq!(wire["equip_ready"], !gear_unchanged);
                assert_eq!(
                    wire["equip_all_blockers"],
                    if gear_unchanged && !core_changed {
                        json!(["no_changes"])
                    } else {
                        json!([])
                    }
                );
            }
        }
        Ok(())
    }

    #[test]
    fn ambiguous_or_stored_core_never_becomes_a_clear_or_blocks_gear() {
        for reason in [
            EquipBlocker::AmbiguousMatches,
            EquipBlocker::MissingItems,
            EquipBlocker::IneligibleItems,
            EquipBlocker::ItemsInStorage,
        ] {
            let mut gear = BTreeSet::new();
            let blocker = CoreEquipBlocker::Equipment(reason);
            let mut all = BTreeSet::from([blocker]);
            let mut called = false;
            finish_equip_readiness(&mut gear, &mut all, false, false, || {
                called = true;
                Ok(true)
            });
            assert!(!called);
            assert!(gear.is_empty());
            assert_eq!(all, BTreeSet::from([blocker]));
        }
        for reason in [
            CoreEquipBlocker::UnknownPassiveState,
            CoreEquipBlocker::ContestedCap,
            CoreEquipBlocker::SeenCapacityFull,
        ] {
            let mut gear = BTreeSet::new();
            let mut all = BTreeSet::new();
            finish_equip_readiness(&mut gear, &mut all, false, false, || Err(reason));
            assert!(gear.is_empty());
            assert_eq!(all, BTreeSet::from([reason]));
        }
    }

    #[test]
    fn equip_scope_is_closed_and_both_preview_variants_validate() -> std::result::Result<(), String>
    {
        let mut contract = crate::Contract::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"),
        )?;
        contract.enable_pc30001()?;
        assert_eq!(
            contract.digest(),
            "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
        );
        let mut request = json!({"protocol":1,"id":"q","method":"save.prepare_loadout_equip",
            "params":{"save_id":"save","review_ref":"b".repeat(64),"source_sha256":"a".repeat(64)}});
        assert!(contract.request_valid(&request));
        for scope in [
            json!("equipment_and_scrolls"),
            json!("equipment_scrolls_and_cores"),
            json!("cores"),
            Value::Null,
            json!(false),
        ] {
            request["params"]["equip_scope"] = scope.clone();
            let valid = matches!(
                scope.as_str(),
                Some("equipment_and_scrolls" | "equipment_scrolls_and_cores")
            );
            assert_eq!(contract.request_valid(&request), valid);
            assert_eq!(equip_scope(&request["params"]).is_ok(), valid);
        }
        let mut preview = EquipWritePreview {
            positions_written: 22,
            equipment_changed: 1,
            scrolls_changed: 0,
            hell_bindings_updated: 0,
            active_melee_clamped: false,
            soul_cores_untouched: true,
            soul_cores_changed: 0,
            prepared_onmyo_written: 0,
            serials_consumed: 0,
            seen_items_updated: 0,
        };
        let mut response = json!({"protocol":1,"id":"q","ok":true,"result":{"plan_id":"opaque","save_id":"save",
            "kind":"edit","source_sha256":"a".repeat(64),"expires_in_seconds":60,"preview":equip_preview_json(&preview)}});
        assert!(contract.response_valid(&response));
        response["result"]["preview"]["loadout_equip"]["soul_cores_changed"] = json!(1);
        assert!(!contract.response_valid(&response));
        preview.soul_cores_untouched = false;
        preview.soul_cores_changed = 8;
        preview.positions_written = 30;
        response["result"]["preview"] = equip_preview_json(&preview);
        assert!(contract.response_valid(&response));
        for (key, value) in [
            ("positions_written", 0),
            ("positions_written", 31),
            ("soul_cores_changed", 0),
            ("soul_cores_changed", 9),
            ("prepared_onmyo_written", 9),
            ("serials_consumed", 9),
            ("seen_items_updated", 9),
            ("identity64", 1),
        ] {
            let mut invalid = response.clone();
            invalid["result"]["preview"]["loadout_equip"][key] = json!(value);
            assert!(!contract.response_valid(&invalid), "{key}={value}");
        }
        let mut runtime =
            json!({"loadout_index":{"source_kind":"runtime","capabilities":["inspect","export"]}});
        assert!(advertise_core_equip(&mut runtime).is_err());
        let mut save =
            json!({"loadout_index":{"source_kind":"save","capabilities":["prepare_equip"]}});
        assert!(advertise_core_equip(&mut save).is_ok());
        assert_eq!(
            save["loadout_index"]["capabilities"],
            json!(["prepare_equip", "prepare_equip_with_cores"])
        );
        Ok(())
    }
}
