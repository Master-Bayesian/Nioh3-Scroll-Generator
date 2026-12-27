//! The shipped structural preflight, ported once for every route.
//!
//! Port of `effect_seed_solver.validate_effect_request_feasibility`, which the
//! shipped worker runs while it builds a `search.start` request
//! (`worker_contracts`). It rejects combinations that cannot fit the native
//! PC v2.00.02 layout before a Seed family is opened: ordinary-slot count,
//! missing or ungeneratable table rows, effect conflicts, the rarity-5 deep
//! slot, and category capacity.
//!
//! This is deliberately one guard in the query layer rather than a rule inside a
//! route: a structural refusal must not depend on which route a request would
//! have taken, and a route must never answer a request the product refuses.

use std::collections::BTreeSet;

use nioh3_domain::effect::{EffectTableIndex, NativeWeightContext};
use nioh3_pc30001::{
    scroll_engine::{
        playthrough, CandidateFilter, CandidateSlot, ScrollContext, SlotRequest, CALAMITY,
    },
    Resources, Revision,
};

use crate::grace_map::CATEGORY_TO_TYPE;
use crate::query::{OccurrenceScope, SearchQuery};

pub(crate) const STAR_EFFECT_UNAVAILABLE: &str = "STAR_EFFECT_UNAVAILABLE";
pub(crate) const QUERY_INFEASIBLE: &str = "QUERY_INFEASIBLE";

fn star_sources(
    ctx: ScrollContext,
    promotion: (u32, u32),
    include_revision_prediction: bool,
    mut contains_star: impl FnMut(ScrollContext, u16, Option<SlotRequest>) -> Result<bool, String>,
) -> Result<bool, String> {
    let (trials, threshold) = promotion;
    if playthrough(ctx.item)? >= 3 && trials > 0 && threshold > 0 {
        for special in [false, true]
            .into_iter()
            .take(if ctx.item == CALAMITY { 2 } else { 1 })
        {
            if contains_star(
                ctx,
                59,
                Some(SlotRequest {
                    bonus: true,
                    special,
                }),
            )? {
                return Ok(true);
            }
        }
    }
    if ctx.grade.get() != 4 {
        for column in [60, 62] {
            if contains_star(ctx, column, None)? {
                return Ok(true);
            }
        }
    } else {
        for grade in [4, 5] {
            let replacement = ScrollContext::new(ctx.item, grade)?;
            for column in 59..=62 {
                if contains_star(replacement, column, None)? {
                    return Ok(true);
                }
            }
        }
    }
    if include_revision_prediction && ctx.grade.get() == 5 {
        for column in 59..=62 {
            if contains_star(ctx, column, None)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// An upper bound across stage, first clear, R4 fill and R5 Revision.
/// Fresh caps and empty prior groups admit every seed-specific subset.
pub(crate) fn installed_star_supply_with_revision(
    resources: &Resources,
    ctx: ScrollContext,
    promotion: (u32, u32),
    include_revision_prediction: bool,
) -> Result<bool, String> {
    star_sources(
        ctx,
        promotion,
        include_revision_prediction,
        |context, column, stage| {
            let pool = resources.candidates(
                context,
                CandidateFilter {
                    column,
                    old: None,
                    prior_groups: &[],
                    caps: &resources.capacities(context.grade),
                    slot: stage.map_or(CandidateSlot::replacement(0), CandidateSlot::Stage),
                },
            )?;
            for (id, _) in pool {
                if !matches!(id, 1 | u16::MAX) && resources.effect(id)?[32] & 8 != 0 {
                    return Ok(true);
                }
            }
            Ok(false)
        },
    )
}

#[cfg(test)]
mod star_tests {
    use super::*;

    #[test]
    fn star_supply_uses_stage_and_replacement_supersets() {
        for item in [0x1e82, 0x516d] {
            for grade in [3, 5] {
                let ctx = ScrollContext::new(item, grade).unwrap();
                assert!(!star_sources(ctx, (1, 100), false, |_, column, slot| {
                    assert!(slot.is_none() && matches!(column, 60 | 62));
                    Ok(false)
                })
                .unwrap());
            }
        }
        let ordinary = ScrollContext::new(0xdd82, 5).unwrap();
        for promotion in [(0, 100), (1, 0)] {
            assert!(star_sources(ordinary, promotion, false, |_, column, slot| {
                assert!(slot.is_none());
                Ok(column == 62)
            })
            .unwrap());
        }
        let calamity = ScrollContext::new(CALAMITY, 5).unwrap();
        let only_special = |_: ScrollContext, column, stage: Option<SlotRequest>| {
            let Some(stage) = stage else {
                return Ok(false);
            };
            assert_eq!(column, 59);
            assert!(stage.bonus);
            Ok(stage.special)
        };
        assert!(!star_sources(ordinary, (1, 100), false, only_special).unwrap());
        assert!(star_sources(calamity, (1, 100), false, only_special).unwrap());
        assert!(star_sources(ordinary, (0, 0), true, |_, _, stage| Ok(stage.is_none())).unwrap());
        let early_r4 = ScrollContext::new(0x1e82, 4).unwrap();
        assert!(star_sources(early_r4, (0, 0), false, |ctx, column, stage| {
            assert!(stage.is_none());
            Ok(ctx.grade.get() == 5 && column == 62)
        })
        .unwrap());
        assert!(!star_sources(calamity, (1, 100), false, |_, _, _| Ok(false)).unwrap());
        assert_eq!(
            star_sources(
                calamity,
                (1, 100),
                false,
                |_, _, _| Err("table read".into())
            ),
            Err("table read".into())
        );
    }
}

/// The promoted/deep slot flag (`normalization_flags & 0x08`).
const PROMOTED_SLOT_FLAG: u32 = 0x08;

/// `validate_effect_request_feasibility`: reject a structurally impossible
/// request with the shipped reason, or return the first reason it fails.
pub fn validate_query_feasibility(
    query: &SearchQuery,
    tables: &EffectTableIndex,
) -> Result<(), String> {
    let Some(max_secondaries) = max_secondaries(query) else {
        return Ok(());
    };
    let record_type = match CATEGORY_TO_TYPE.get(usize::from(query.playthrough)) {
        Some(record_type) => *record_type,
        None => return Ok(()),
    };
    let capacities = tables
        .category_capacities(record_type, query.rarity)
        .map_err(|error| format!("category capacities: {error:?}"))?;
    let primary_options: Vec<Option<u32>> = if query.primary_effect_ids.is_empty() {
        vec![None]
    } else {
        sorted_unique(&query.primary_effect_ids)
            .into_iter()
            .map(Some)
            .collect()
    };
    let grouped_sets = grouped_choice_sets(query);
    let mut errors: Vec<Option<String>> = Vec::new();
    for grouped in &grouped_sets {
        let options: Vec<Option<u32>> = if query.primary_effect_ids.is_empty() {
            let mut anywhere: Vec<u32> = sorted_unique(&query.required_secondary_ids);
            anywhere.extend(grouped.iter().copied());
            anywhere.sort_unstable();
            anywhere.dedup();
            let mut options = vec![None];
            options.extend(anywhere.into_iter().map(Some));
            options
        } else {
            primary_options.clone()
        };
        for primary in options {
            errors.push(validate_option(
                query,
                tables,
                record_type,
                &capacities,
                max_secondaries,
                primary,
                grouped,
            ));
        }
    }
    if !errors.is_empty() && errors.iter().all(Option::is_some) {
        let detail = errors
            .into_iter()
            .flatten()
            .next()
            .unwrap_or_else(|| "unspecified structural conflict".to_string());
        return Err(format!(
            "the selected effect combination has no solution in the native generation \
             structure: {detail}"
        ));
    }
    Ok(())
}

/// `{3: 3, 4: 3 if grace else 4, 5: 4}`.
fn max_secondaries(query: &SearchQuery) -> Option<usize> {
    match query.rarity {
        3 => Some(3),
        4 => Some(if query.grace_effect_id.is_some() {
            3
        } else {
            4
        }),
        // NG1/NG2 rarity 5 carries six ordinary effects and no Grace.
        5 if query.playthrough < 3 => Some(5),
        5 => Some(4),
        _ => None,
    }
}

/// `product(*(sorted(group) for group in groups))`, or one empty combination.
fn grouped_choice_sets(query: &SearchQuery) -> Vec<Vec<u32>> {
    if query.required_secondary_id_groups.is_empty() {
        return vec![Vec::new()];
    }
    let mut sets: Vec<Vec<u32>> = vec![Vec::new()];
    for group in &query.required_secondary_id_groups {
        let mut next: Vec<Vec<u32>> = Vec::new();
        for prefix in &sets {
            for effect_id in sorted_unique(group) {
                let mut combination = prefix.clone();
                combination.push(effect_id);
                next.push(combination);
            }
        }
        sets = next;
    }
    sets
}

/// True when a coarse `required_secondary_ids` entry may be satisfied by the
/// winning primary effect (when explicit occurrences are present, or when
/// multiple distinct primary alternatives compete).
///
/// Pinned coarse-only `A + A` queries (no occurrences, single distinct primary)
/// deliberately return `false` to preserve the legacy distinct-slot rejection.
pub(crate) fn is_conditional_secondary(query: &SearchQuery, id: u32) -> bool {
    if !query.primary_effect_ids.contains(&id) {
        return false;
    }
    if !query.effect_occurrences.is_empty() {
        return true;
    }
    query.primary_effect_ids.iter().any(|&other| other != id)
}

/// `effective_required_secondary_ids`: the primary satisfies one duplicated
/// requirement when it was also selected as an ordinary effect.
fn effective_required_secondary_ids(query: &SearchQuery, primary_id: u32) -> Vec<u32> {
    let mut secondaries = query.required_secondary_ids.clone();
    if secondaries.contains(&primary_id)
        && (query.primary_effect_ids.is_empty() || is_conditional_secondary(query, primary_id))
    {
        secondaries.retain(|effect_id| *effect_id != primary_id);
    }
    secondaries
}

/// One `validate_option` branch; `Some(reason)` means this option is impossible.
#[allow(clippy::too_many_arguments)]
fn validate_option(
    query: &SearchQuery,
    tables: &EffectTableIndex,
    record_type: u16,
    capacities: &[u16; 32],
    max_secondaries: usize,
    primary_id: Option<u32>,
    grouped: &[u32],
) -> Option<String> {
    let mut effective: Vec<u32> = match primary_id {
        Some(primary) => effective_required_secondary_ids(query, primary),
        None => query.required_secondary_ids.clone(),
    };
    effective.extend(grouped.iter().copied());
    effective.sort_unstable();
    effective.dedup();
    if let Some(primary) = primary_id {
        if query.primary_effect_ids.is_empty() {
            effective.retain(|effect_id| *effect_id != primary);
        }
    }
    if effective.len() > max_secondaries {
        return Some(format!(
            "it needs {} ordinary secondary slots but this structure has only {}",
            effective.len(),
            max_secondaries
        ));
    }
    let mut ordinary: Vec<u32> = effective.clone();
    if let Some(primary) = primary_id {
        ordinary.push(primary);
    }
    let mut all: Vec<u32> = ordinary.clone();
    if let Some(grace) = query.grace_effect_id {
        all.push(grace);
    }
    all.sort_unstable();
    all.dedup();
    for effect_id in &all {
        if !tables.effects_by_id.contains_key(&(*effect_id as u16)) {
            return Some(format!(
                "effect 0x{effect_id:04X} is not in the native parameter table"
            ));
        }
        if ordinary.contains(effect_id) {
            let allowed =
                match tables.candidate_context_allowed(*effect_id as u16, record_type, false) {
                    Ok(allowed) => allowed,
                    Err(error) => {
                        return Some(format!(
                        "effect 0x{effect_id:04X} cannot be checked against the native context: \
                         {error:?}"
                    ))
                    }
                };
            if !allowed {
                return Some(format!(
                    "effect 0x{effect_id:04X} cannot be generated for this scroll type"
                ));
            }
            let weight = match tables.native_effect_weight(
                *effect_id as u16,
                NativeWeightContext {
                    record_type,
                    rarity: query.rarity,
                    playthrough: query.playthrough,
                    restricted_destination_slot: false,
                    extra_selector: 0,
                    rarity5_type_floor: 0,
                },
            ) {
                Ok(weight) => weight,
                Err(error) => {
                    return Some(format!(
                        "effect 0x{effect_id:04X} has no native weight for this context: {error:?}"
                    ))
                }
            };
            if weight == 0 {
                return Some(format!(
                    "effect 0x{effect_id:04X} has weight 0 for this playthrough and rarity"
                ));
            }
        }
    }
    // NG1/NG2 rarity 5 never draws a promoted (star) effect in any slot: none of
    // 20000 live native records carries one, and the generic composition that
    // matches them byte for byte agrees.
    if query.rarity == 5 && query.playthrough < 3 {
        let promoted: Vec<String> = all
            .iter()
            .filter(|effect_id| {
                tables
                    .effects_by_id
                    .get(&(**effect_id as u16))
                    .is_some_and(|definition| {
                        definition.normalization_flags & PROMOTED_SLOT_FLAG != 0
                    })
            })
            .map(|effect_id| format!("0x{effect_id:04X}"))
            .collect();
        if !promoted.is_empty() {
            return Some(format!(
                "playthrough-{} rarity-5 scrolls never carry the promoted effect {}",
                query.playthrough,
                promoted.join("、")
            ));
        }
    } else if query.rarity == 5 {
        // Rarity 5 has a single deep slot, and the promoted effect it draws can
        // land in any ordinary position: 491 of 1000 live native NG3 records
        // carry exactly one, spread over all five ordinary slots, and none
        // carries two.
        let mut promoted: Vec<u32> = ordinary
            .iter()
            .copied()
            .filter(|effect_id| {
                tables
                    .effects_by_id
                    .get(&(*effect_id as u16))
                    .is_some_and(|definition| {
                        definition.normalization_flags & PROMOTED_SLOT_FLAG != 0
                    })
            })
            .collect();
        promoted.sort_unstable();
        promoted.dedup();
        if promoted.len() > 1 {
            let formatted = promoted
                .iter()
                .map(|effect_id| format!("0x{effect_id:04X}"))
                .collect::<Vec<String>>()
                .join("、");
            return Some(format!(
                "rarity 5 has a single deep slot, so only one of the promoted effects \
                 {formatted} can appear"
            ));
        }
    }
    for (index, left) in all.iter().enumerate() {
        for right in all.iter().skip(index + 1) {
            let compatible = match tables.is_compatible(*left as u16, &[*right], None) {
                Ok(compatible) => compatible,
                Err(error) => {
                    return Some(format!(
                        "effects 0x{left:04X} and 0x{right:04X} could not be checked for native \
                         conflicts: {error:?}"
                    ))
                }
            };
            if !compatible {
                return Some(format!(
                    "0x{left:04X} and 0x{right:04X} belong to native conflict groups and cannot \
                     appear together"
                ));
            }
        }
    }
    let mut counts = [0u32; 32];
    let mut members: [Vec<u32>; 32] = std::array::from_fn(|_| Vec::new());
    for effect_id in &ordinary {
        let group = match tables.group_for_effect_u32(*effect_id) {
            Ok(group) => group,
            Err(error) => {
                return Some(format!(
                    "effect 0x{effect_id:04X} has no native category: {error:?}"
                ))
            }
        };
        let category = usize::from(group.category_key);
        if category >= capacities.len() {
            return Some(format!(
                "effect 0x{effect_id:04X} has an unknown native category"
            ));
        }
        counts[category] += 1;
        members[category].push(*effect_id);
    }
    for (category, count) in counts.iter().enumerate() {
        if *count > u32::from(capacities[category]) {
            // Name the members so the interface can say which effects clash.
            let effects = members[category]
                .iter()
                .map(|effect_id| format!("0x{effect_id:04X}"))
                .collect::<Vec<String>>()
                .join("、");
            return Some(format!(
                "the selected effects {effects} share native category 0x{category:02X}, which \
                 holds at most {}, but {count} were selected",
                capacities[category]
            ));
        }
    }
    None
}

fn sorted_unique(values: &[u32]) -> Vec<u32> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
}

fn le_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn le_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

/// Exact PC 3.0.x conflict predicate from `Resources::candidates`:
/// two effects conflict when they share the same group key or overlap on
/// either conflict bitmask word at group offsets 84 or 88.
fn pc30001_effects_conflict(resources: &Resources, left: u16, right: u16) -> Result<bool, String> {
    let gl = le_u16(resources.effect(left)?, 2);
    let gr = le_u16(resources.effect(right)?, 2);
    if gl == gr {
        return Ok(true);
    }
    let pl = resources.group(gl)?;
    let pr = resources.group(gr)?;
    Ok([84, 88].iter().any(|&k| le_u32(pl, k) & le_u32(pr, k) != 0))
}

fn pc30001_effect_is_star(resources: &Resources, id: u16) -> Result<bool, String> {
    Ok(!matches!(id, 1 | u16::MAX) && resources.effect(id)?[32] & 8 != 0)
}

fn collect_pool_ids(
    resources: &Resources,
    ctx: ScrollContext,
    column: u16,
    slot: CandidateSlot,
    caps: &[u8; 32],
    out: &mut BTreeSet<u16>,
) -> Result<(), String> {
    if !(59..=62).contains(&column) {
        return Ok(());
    }
    let pool = resources.candidates(
        ctx,
        CandidateFilter {
            column,
            old: None,
            prior_groups: &[],
            caps,
            slot,
        },
    )?;
    out.extend(pool.into_iter().map(|(id, _)| id));
    Ok(())
}

struct Pc30001Pools {
    primary: BTreeSet<u16>,
    secondary_non_special: BTreeSet<u16>,
    secondary_special: BTreeSet<u16>,
    r4_fill_only: BTreeSet<u16>,
    r4_fill_possible: bool,
    caps_base: [u8; 32],
    caps_fill: Option<[u8; 32]>,
    max_ordinary: usize,
    max_non_special: usize,
    max_secondaries: usize,
    max_non_r4_stars: Option<usize>,
}

impl Pc30001Pools {
    fn build(
        resources: &Resources,
        ctx: ScrollContext,
        revision: Revision,
        has_grace_map: bool,
        promotion: (u32, u32),
        query: &SearchQuery,
    ) -> Result<Self, String> {
        let ng = playthrough(ctx.item)?;
        let can_promote = ng >= 3 && promotion.0 > 0 && promotion.1 > 0;
        let is_calamity = ctx.item == CALAMITY;
        let is_r4 = ctx.grade.get() == 4;
        // R4 rev 2 can roll Unfinished Masterpiece (ID 1) instead of a Grace and
        // temporarily fill slot 6 from the R5 replacement pool unless the query
        // requires a real Grace (with no masterpiece alternatives).
        let grace_forbids_masterpiece = (!query.grace_effect_ids.is_empty()
            || query.grace_effect_id.is_some())
            && query.masterpiece_grace_ids.is_empty();
        let r4_fill_possible =
            is_r4 && revision == Revision::Expanded && has_grace_map && !grace_forbids_masterpiece;
        let r5_revision_possible = query.include_revision_prediction && ctx.grade.get() == 5;

        let caps_base = resources.capacities(ctx.grade);
        let mut primary = BTreeSet::new();
        collect_pool_ids(
            resources,
            ctx,
            59,
            CandidateSlot::Stage(SlotRequest {
                bonus: false,
                special: false,
            }),
            &caps_base,
            &mut primary,
        )?;
        if can_promote {
            collect_pool_ids(
                resources,
                ctx,
                59,
                CandidateSlot::Stage(SlotRequest {
                    bonus: true,
                    special: false,
                }),
                &caps_base,
                &mut primary,
            )?;
        }
        if is_r4 {
            for col in [60, 62] {
                collect_pool_ids(
                    resources,
                    ctx,
                    col,
                    CandidateSlot::Replacement { special: false },
                    &caps_base,
                    &mut primary,
                )?;
            }
        }

        let mut secondary_non_special = primary.clone();
        // The locked primary never changes. Only a starred result is accepted
        // during the reveal, so non-star replacement-only IDs remain excluded.
        let reveal_stars = |special: bool, pool: &mut BTreeSet<u16>| -> Result<(), String> {
            let mut replacements = BTreeSet::new();
            for column in [60, 62] {
                collect_pool_ids(
                    resources,
                    ctx,
                    column,
                    CandidateSlot::Replacement { special },
                    &caps_base,
                    &mut replacements,
                )?;
            }
            for id in replacements {
                if pc30001_effect_is_star(resources, id)? {
                    pool.insert(id);
                }
            }
            Ok(())
        };
        if !is_r4 {
            reveal_stars(false, &mut secondary_non_special)?;
        }
        let mut r4_fill_only = BTreeSet::new();
        let caps_fill = if r4_fill_possible {
            let ctx5 = ScrollContext::new(ctx.item, 5)?;
            let caps5 = resources.capacities(ctx5.grade);
            let default_col = le_u16(resources.item(ctx.item)?, 348);
            let mut fill_ids = BTreeSet::new();
            for col in [default_col, 61] {
                collect_pool_ids(
                    resources,
                    ctx5,
                    col,
                    CandidateSlot::Replacement { special: false },
                    &caps5,
                    &mut fill_ids,
                )?;
            }
            for &id in &fill_ids {
                if !secondary_non_special.contains(&id) {
                    r4_fill_only.insert(id);
                }
            }
            secondary_non_special.extend(fill_ids);
            Some(caps5)
        } else {
            if r5_revision_possible {
                let default_col = le_u16(resources.item(ctx.item)?, 348);
                let mut painted_ids = BTreeSet::new();
                for col in [default_col, 61] {
                    collect_pool_ids(
                        resources,
                        ctx,
                        col,
                        CandidateSlot::Replacement { special: false },
                        &caps_base,
                        &mut painted_ids,
                    )?;
                }
                for &id in &painted_ids {
                    if !secondary_non_special.contains(&id) {
                        r4_fill_only.insert(id);
                    }
                }
                secondary_non_special.extend(painted_ids);
            }
            None
        };

        let mut secondary_special = BTreeSet::new();
        if is_calamity {
            collect_pool_ids(
                resources,
                ctx,
                59,
                CandidateSlot::Stage(SlotRequest {
                    bonus: false,
                    special: true,
                }),
                &caps_base,
                &mut secondary_special,
            )?;
            if can_promote {
                collect_pool_ids(
                    resources,
                    ctx,
                    59,
                    CandidateSlot::Stage(SlotRequest {
                        bonus: true,
                        special: true,
                    }),
                    &caps_base,
                    &mut secondary_special,
                )?;
            }
            if is_r4 {
                for col in [60, 62] {
                    collect_pool_ids(
                        resources,
                        ctx,
                        col,
                        CandidateSlot::Replacement { special: true },
                        &caps_base,
                        &mut secondary_special,
                    )?;
                }
            } else {
                reveal_stars(true, &mut secondary_special)?;
            }
        }

        let stage_count = resources.stage_count(ctx.grade)?;
        let base_ordinary = stage_count.saturating_sub(usize::from(has_grace_map));
        let max_ordinary =
            base_ordinary + usize::from(r4_fill_possible) + usize::from(r5_revision_possible);
        // On Calamity, slot 2 (`req[1]`) is always special and can only hold a
        // special-pool Path effect, leaving one fewer slot for non-special effects.
        let max_non_special = max_ordinary.saturating_sub(usize::from(is_calamity));
        let max_secondaries = if query.primary_effect_ids.is_empty() {
            max_ordinary
        } else {
            max_ordinary.saturating_sub(1)
        };
        // One automatic star can coexist with every promoted slot and
        // the optional painted star. The R4 fill remains independently bounded.
        let max_non_r4_stars = (!is_r4).then_some(
            usize::from(can_promote) * (promotion.0 as usize)
                + 1
                + usize::from(r5_revision_possible),
        );

        Ok(Self {
            primary,
            secondary_non_special,
            secondary_special,
            r4_fill_only,
            r4_fill_possible: r4_fill_possible || r5_revision_possible,
            caps_base,
            caps_fill,
            max_ordinary,
            max_non_special,
            max_secondaries,
            max_non_r4_stars,
        })
    }

    fn reachable_secondary(&self, id: u16) -> bool {
        self.secondary_non_special.contains(&id) || self.secondary_special.contains(&id)
    }

    fn is_special_only(&self, id: u16) -> bool {
        self.secondary_special.contains(&id) && !self.secondary_non_special.contains(&id)
    }
}

fn format_hex_list(ids: &[u32]) -> String {
    ids.iter()
        .map(|id| format!("0x{id:04X}"))
        .collect::<Vec<_>>()
        .join("、")
}

fn validate_pc30001_effect_set(
    resources: &Resources,
    pools: &Pc30001Pools,
    primary_id: Option<u32>,
    secondaries: &[u32],
    grade: u8,
) -> Option<String> {
    if secondaries.len() > pools.max_secondaries {
        return Some(format!(
            "it needs {} ordinary secondary slots but this structure has only {}",
            secondaries.len(),
            pools.max_secondaries
        ));
    }
    let mut ordinary: Vec<u32> =
        Vec::with_capacity(secondaries.len() + usize::from(primary_id.is_some()));
    if let Some(primary) = primary_id {
        ordinary.push(primary);
    }
    ordinary.extend_from_slice(secondaries);
    if ordinary.len() > pools.max_ordinary {
        return Some(format!(
            "it needs {} ordinary slots but this structure has only {}",
            ordinary.len(),
            pools.max_ordinary
        ));
    }

    let mut special_only = Vec::new();
    let mut non_special_only = 0usize;
    let mut fill_only = Vec::new();
    let mut promoted = Vec::new();
    let mut counts = [0u32; 32];
    let mut members: [Vec<u32>; 32] = std::array::from_fn(|_| Vec::new());

    if let Some(primary) = primary_id {
        let Ok(pid) = u16::try_from(primary) else {
            return Some(format!(
                "effect 0x{primary:04X} is not in the native parameter table"
            ));
        };
        if resources.effect(pid).is_err() {
            return Some(format!(
                "effect 0x{primary:04X} is not in the native parameter table"
            ));
        }
        if !pools.primary.contains(&pid) {
            return Some(format!(
                "effect 0x{primary:04X} cannot be generated for this scroll type"
            ));
        }
        // Slot 0 is never Calamity's special slot 2, so the primary always uses a non-special slot.
        non_special_only += 1;
    }

    // Distinct slot requirements may never share the same effect ID.
    for (index, &left) in ordinary.iter().enumerate() {
        for &right in ordinary.iter().skip(index + 1) {
            if left == right {
                return Some(format!(
                    "0x{left:04X} and 0x{right:04X} belong to native conflict groups and cannot coexist"
                ));
            }
        }
    }

    for &effect_id in secondaries {
        let Ok(id) = u16::try_from(effect_id) else {
            return Some(format!(
                "effect 0x{effect_id:04X} is not in the native parameter table"
            ));
        };
        if resources.effect(id).is_err() {
            return Some(format!(
                "effect 0x{effect_id:04X} is not in the native parameter table"
            ));
        }
        if !pools.reachable_secondary(id) {
            return Some(format!(
                "effect 0x{effect_id:04X} cannot be generated for this scroll type"
            ));
        }
        if !pools.secondary_special.contains(&id) {
            non_special_only += 1;
        }
        if pools.is_special_only(id) {
            special_only.push(effect_id);
        }
    }

    for &effect_id in &ordinary {
        let id = effect_id as u16;
        let row = resources.effect(id).expect("validated above");
        if pools.r4_fill_only.contains(&id) {
            fill_only.push(effect_id);
        }
        if pc30001_effect_is_star(resources, id).unwrap_or(false) {
            promoted.push(effect_id);
        }
        let group_key = le_u16(row, 2);
        let group = match resources.group(group_key) {
            Ok(group) => group,
            Err(error) => {
                return Some(format!(
                    "effect 0x{effect_id:04X} has no native category: {error}"
                ))
            }
        };
        let category = usize::from(le_u16(group, 36));
        if category >= counts.len() {
            return Some(format!(
                "effect 0x{effect_id:04X} has an unknown native category"
            ));
        }
        counts[category] += 1;
        members[category].push(effect_id);
    }

    if special_only.len() > 1 {
        return Some(format!(
            "the selected effects {} can only appear in Calamity slot 2, which holds at most 1, but {} were selected",
            format_hex_list(&special_only),
            special_only.len()
        ));
    }
    if non_special_only > pools.max_non_special {
        return Some(format!(
            "it needs {non_special_only} non-special ordinary slots but Calamity reserves slot 2 for a Path effect, leaving only {}",
            pools.max_non_special
        ));
    }
    if fill_only.len() > usize::from(pools.r4_fill_possible) {
        return Some(format!(
            "the selected effects {} can only appear in the R5 fill slot, which holds at most {}, but {} were selected",
            format_hex_list(&fill_only),
            usize::from(pools.r4_fill_possible),
            fill_only.len()
        ));
    }
    if let Some(max_stars) = pools.max_non_r4_stars {
        if promoted.len() > max_stars {
            return Some(format!(
                "rarity {grade} supports at most {max_stars} starred effects on this route, but more were selected in {}",
                format_hex_list(&promoted)
            ));
        }
    }

    for (index, &left) in ordinary.iter().enumerate() {
        for &right in ordinary.iter().skip(index + 1) {
            let conflict = match pc30001_effects_conflict(resources, left as u16, right as u16) {
                Ok(conflict) => conflict,
                Err(error) => {
                    return Some(format!(
                        "effects 0x{left:04X} and 0x{right:04X} could not be checked for native conflicts: {error}"
                    ))
                }
            };
            if conflict {
                return Some(format!(
                    "0x{left:04X} and 0x{right:04X} belong to native conflict groups and cannot coexist"
                ));
            }
        }
    }

    let mut fill_overflow_categories = 0usize;
    for (category, &count) in counts.iter().enumerate() {
        let base_cap = u32::from(pools.caps_base[category]);
        if count <= base_cap {
            continue;
        }
        if let Some(caps_fill) = &pools.caps_fill {
            let fill_cap = u32::from(caps_fill[category]);
            if count == base_cap + 1 && count <= fill_cap && fill_overflow_categories == 0 {
                fill_overflow_categories += 1;
                continue;
            }
        }
        return Some(format!(
            "the selected effects {} share native category 0x{category:02X}, which holds at most {base_cap}, but {count} were selected",
            format_hex_list(&members[category])
        ));
    }
    None
}

const MAX_BACKTRACK_NODES: usize = 16_384;

enum SlotRequirement {
    Secondary(Vec<u32>),
    Any(Vec<u32>),
}

impl SlotRequirement {
    fn alternatives(&self) -> &[u32] {
        match self {
            Self::Secondary(ids) | Self::Any(ids) => ids,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn backtrack_pc30001_occurrences(
    resources: &Resources,
    pools: &Pc30001Pools,
    query: &SearchQuery,
    grade: u8,
    primary_id: Option<u32>,
    primary_slot_consumed: bool,
    chosen: &mut Vec<u32>,
    requirements: &[SlotRequirement],
    coarse_groups: &[Vec<u32>],
    depth: usize,
    nodes: &mut usize,
    first_error: &mut Option<String>,
) -> bool {
    if *nodes >= MAX_BACKTRACK_NODES {
        return true;
    }
    *nodes += 1;
    if depth == requirements.len() {
        // Apply conditional coarse secondary requirements per winning primary.
        // Already-assigned explicit occurrences satisfy their matching coarse ID
        // without allocating a second slot.
        let mut combined = chosen.clone();
        let effective_coarse = match primary_id {
            Some(pid) => sorted_unique(&effective_required_secondary_ids(query, pid)),
            None => sorted_unique(&query.required_secondary_ids),
        };
        for id in effective_coarse {
            if !combined.contains(&id) {
                combined.push(id);
            }
        }
        // `pc30001.rs` skips slot 0 when `primary_effect_ids` is non-empty.
        let offset_skips_primary = !query.primary_effect_ids.is_empty();
        let remaining_groups: Vec<Vec<u32>> = coarse_groups
            .iter()
            .filter(|group| {
                !group.iter().any(|id| {
                    combined.contains(id) || (!offset_skips_primary && primary_id == Some(*id))
                })
            })
            .cloned()
            .collect();
        if remaining_groups.is_empty() {
            match validate_pc30001_effect_set(resources, pools, primary_id, &combined, grade) {
                None => return true,
                Some(reason) => {
                    if first_error.is_none() {
                        *first_error = Some(reason);
                    }
                    return false;
                }
            }
        }
        return backtrack_pc30001_effects(
            resources,
            pools,
            grade,
            primary_id,
            &mut combined,
            &remaining_groups,
            0,
            nodes,
            first_error,
        );
    }
    match &requirements[depth] {
        SlotRequirement::Secondary(candidates) => {
            for &candidate in candidates {
                if primary_id == Some(candidate) || chosen.contains(&candidate) {
                    if first_error.is_none() {
                        *first_error = Some(format!(
                            "0x{candidate:04X} and 0x{candidate:04X} belong to native conflict groups and cannot coexist"
                        ));
                    }
                    continue;
                }
                chosen.push(candidate);
                if backtrack_pc30001_occurrences(
                    resources,
                    pools,
                    query,
                    grade,
                    primary_id,
                    primary_slot_consumed,
                    chosen,
                    requirements,
                    coarse_groups,
                    depth + 1,
                    nodes,
                    first_error,
                ) {
                    return true;
                }
                chosen.pop();
            }
        }
        SlotRequirement::Any(candidates) => {
            for &candidate in candidates {
                if !primary_slot_consumed && primary_id == Some(candidate) {
                    if backtrack_pc30001_occurrences(
                        resources,
                        pools,
                        query,
                        grade,
                        primary_id,
                        true,
                        chosen,
                        requirements,
                        coarse_groups,
                        depth + 1,
                        nodes,
                        first_error,
                    ) {
                        return true;
                    }
                    continue;
                }
                if !primary_slot_consumed
                    && primary_id.is_none()
                    && !chosen.contains(&candidate)
                    && backtrack_pc30001_occurrences(
                        resources,
                        pools,
                        query,
                        grade,
                        Some(candidate),
                        true,
                        chosen,
                        requirements,
                        coarse_groups,
                        depth + 1,
                        nodes,
                        first_error,
                    )
                {
                    return true;
                }
                if primary_id == Some(candidate) || chosen.contains(&candidate) {
                    if first_error.is_none() {
                        *first_error = Some(format!(
                            "0x{candidate:04X} and 0x{candidate:04X} belong to native conflict groups and cannot coexist"
                        ));
                    }
                    continue;
                }
                chosen.push(candidate);
                if backtrack_pc30001_occurrences(
                    resources,
                    pools,
                    query,
                    grade,
                    primary_id,
                    primary_slot_consumed,
                    chosen,
                    requirements,
                    coarse_groups,
                    depth + 1,
                    nodes,
                    first_error,
                ) {
                    return true;
                }
                chosen.pop();
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn backtrack_pc30001_effects(
    resources: &Resources,
    pools: &Pc30001Pools,
    grade: u8,
    primary_id: Option<u32>,
    chosen: &mut Vec<u32>,
    groups: &[Vec<u32>],
    depth: usize,
    nodes: &mut usize,
    first_error: &mut Option<String>,
) -> bool {
    if *nodes >= MAX_BACKTRACK_NODES {
        // Never hang or false-reject if a caller supplies an extreme OR-product.
        return true;
    }
    *nodes += 1;
    if depth == groups.len() {
        let unique = sorted_unique(chosen);
        match validate_pc30001_effect_set(resources, pools, primary_id, &unique, grade) {
            None => return true,
            Some(reason) => {
                if first_error.is_none() {
                    *first_error = Some(reason);
                }
                return false;
            }
        }
    }
    for &candidate in &groups[depth] {
        // Never let a pinned primary satisfy a separate secondary requirement.
        let already = chosen.contains(&candidate);
        if !already {
            chosen.push(candidate);
        }
        if backtrack_pc30001_effects(
            resources,
            pools,
            grade,
            primary_id,
            chosen,
            groups,
            depth + 1,
            nodes,
            first_error,
        ) {
            return true;
        }
        if !already {
            chosen.pop();
        }
    }
    false
}

fn validate_pc30001_special_rules(
    resources: &Resources,
    ctx: ScrollContext,
    revision: Revision,
    mode_mask: u8,
    query: &SearchQuery,
) -> Result<(), String> {
    let ng = playthrough(ctx.item)? as usize;
    let bit = if ng == 4 { mode_mask << 1 } else { 0 };
    let rows = match revision {
        Revision::Original => resources.rules_original.rows(),
        Revision::Expanded => resources.rules_expanded.rows(),
    };
    let rule_info = |key: u16| -> Option<([u16; 2], bool)> {
        rows.iter().find(|r| le_u16(*r, 8) == key).map(|r| {
            let weight = le_u16(r, 10 + 2 * (ng - 1));
            let flags = r[24];
            let available = weight > 0 && flags & 1 != 0 && (flags & 14 == 0 || flags & bit != 0);
            ([le_u16(r, 20), le_u16(r, 22)], available)
        })
    };
    let rules_conflict = |left: u16, right: u16| -> bool {
        if left == 0 || right == 0 || left == right {
            return false;
        }
        let Some((gl, _)) = rule_info(left) else {
            return false;
        };
        let Some((gr, _)) = rule_info(right) else {
            return false;
        };
        gl.iter().any(|&g| {
            g != 0 && gr.contains(&g) && resources.scroll_math.rule_conflict_active(revision, g)
        })
    };

    let mut mandatory: Vec<u16> = query
        .auxiliary
        .required_special_rule_keys
        .iter()
        .filter_map(|&k| u16::try_from(k).ok())
        .filter(|&k| k != 0)
        .collect();
    let mut groups: Vec<Vec<u16>> = Vec::new();
    for group in &query.auxiliary.required_special_rule_key_groups {
        let mut parsed: Vec<u16> = group
            .iter()
            .filter_map(|&k| u16::try_from(k).ok())
            .filter(|&k| k != 0)
            .collect();
        parsed.sort_unstable();
        parsed.dedup();
        if parsed.len() == 1 {
            mandatory.push(parsed[0]);
        } else if !parsed.is_empty() {
            groups.push(parsed);
        }
    }
    mandatory.sort_unstable();
    mandatory.dedup();

    if mandatory.is_empty() && groups.is_empty() {
        return Ok(());
    }
    for &key in &mandatory {
        if let Some((_, false)) | None = rule_info(key) {
            return Err(format!(
                "special rule {key} cannot appear for this scroll type and revision"
            ));
        }
    }
    if mandatory.len() > 3 {
        return Err(format!(
            "it needs {} special rules but a scroll can hold at most 3",
            mandatory.len()
        ));
    }
    for (i, &left) in mandatory.iter().enumerate() {
        for &right in mandatory.iter().skip(i + 1) {
            if rules_conflict(left, right) {
                return Err(format!(
                    "special rules {left} and {right} belong to native rule conflict groups and cannot coexist"
                ));
            }
        }
    }

    if groups.is_empty() {
        return Ok(());
    }

    fn backtrack_rules(
        chosen: &mut Vec<u16>,
        groups: &[Vec<u16>],
        depth: usize,
        nodes: &mut usize,
        first_error: &mut Option<String>,
        rule_info: &dyn Fn(u16) -> Option<([u16; 2], bool)>,
        rules_conflict: &dyn Fn(u16, u16) -> bool,
    ) -> bool {
        if *nodes >= MAX_BACKTRACK_NODES {
            return true;
        }
        *nodes += 1;
        if depth == groups.len() {
            return true;
        }
        for &candidate in &groups[depth] {
            if !matches!(rule_info(candidate), Some((_, true))) {
                if first_error.is_none() {
                    *first_error = Some(format!(
                        "special rule {candidate} cannot appear for this scroll type and revision"
                    ));
                }
                continue;
            }
            if chosen.contains(&candidate) {
                if backtrack_rules(
                    chosen,
                    groups,
                    depth + 1,
                    nodes,
                    first_error,
                    rule_info,
                    rules_conflict,
                ) {
                    return true;
                }
                continue;
            }
            if chosen.len() >= 3 {
                if first_error.is_none() {
                    *first_error = Some(format!(
                        "it needs {} special rules but a scroll can hold at most 3",
                        chosen.len() + 1
                    ));
                }
                continue;
            }
            if let Some(&clash) = chosen
                .iter()
                .find(|&&existing| rules_conflict(existing, candidate))
            {
                if first_error.is_none() {
                    *first_error = Some(format!(
                        "special rules {clash} and {candidate} belong to native rule conflict groups and cannot coexist"
                    ));
                }
                continue;
            }
            chosen.push(candidate);
            if backtrack_rules(
                chosen,
                groups,
                depth + 1,
                nodes,
                first_error,
                rule_info,
                rules_conflict,
            ) {
                return true;
            }
            chosen.pop();
        }
        false
    }

    let mut chosen = mandatory;
    let mut nodes = 0usize;
    let mut first_error = None;
    if backtrack_rules(
        &mut chosen,
        &groups,
        0,
        &mut nodes,
        &mut first_error,
        &rule_info,
        &rules_conflict,
    ) {
        Ok(())
    } else {
        Err(first_error.unwrap_or_else(|| "unspecified special rule conflict".into()))
    }
}

/// Structural preflight for installed PC 3.0.x scrolls.
///
/// Mirrors the exact native pool membership, conflict masks (`archive_03[329]`
/// offsets 84/88 and equal group IDs), category capacities (accounting for the
/// R4 rev 2 temporary R5 fill slot), Calamity slot-2 special pool reservation,
/// ordinary slot budget, distinct occurrence assignment, and active special
/// rule conflict groups.
pub fn validate_pc30001_query_feasibility(
    resources: &Resources,
    ctx: ScrollContext,
    revision: Revision,
    has_grace_map: bool,
    mode_mask: u8,
    promotion: (u32, u32),
    query: &SearchQuery,
) -> Result<(), String> {
    if query.require_star_effect
        && !installed_star_supply_with_revision(
            resources,
            ctx,
            promotion,
            query.include_revision_prediction,
        )?
    {
        return Err(STAR_EFFECT_UNAVAILABLE.into());
    }
    let pools = Pc30001Pools::build(resources, ctx, revision, has_grace_map, promotion, query)?;

    let mut nodes = 0usize;
    let mut first_error = None;
    let mut feasible = false;

    if !query.effect_occurrences.is_empty() {
        let mut primary_intersection: Option<Vec<u32>> = if query.primary_effect_ids.is_empty() {
            None
        } else {
            Some(sorted_unique(&query.primary_effect_ids))
        };
        let mut primary_occurrence_count = 0usize;
        let mut requirements = Vec::new();
        for occ in &query.effect_occurrences {
            let ids = sorted_unique(
                &occ.alternatives
                    .iter()
                    .map(|alt| alt.effect_id)
                    .collect::<Vec<_>>(),
            );
            if ids.is_empty() {
                return Err(
                    "the selected effect combination has no solution in the native generation structure: an occurrence requirement has no eligible effects".into(),
                );
            }
            match occ.scope {
                OccurrenceScope::Primary => {
                    primary_occurrence_count += 1;
                    if primary_occurrence_count > 1 {
                        return Err(
                            "the selected effect combination has no solution in the native generation structure: it needs multiple primary slots, but a scroll has only 1 primary slot".into(),
                        );
                    }
                    primary_intersection = Some(match primary_intersection {
                        Some(existing) => {
                            existing.into_iter().filter(|id| ids.contains(id)).collect()
                        }
                        None => ids,
                    });
                }
                OccurrenceScope::Secondary => requirements.push(SlotRequirement::Secondary(ids)),
                OccurrenceScope::Any => requirements.push(SlotRequirement::Any(ids)),
            }
        }
        let primary_slot_consumed = primary_occurrence_count == 1;
        let primary_options: Vec<Option<u32>> = match primary_intersection {
            Some(ids) if ids.is_empty() => {
                return Err(
                    "the selected effect combination has no solution in the native generation structure: conflicting primary slot requirements".into(),
                );
            }
            Some(ids) => ids.into_iter().map(Some).collect(),
            None => vec![None],
        };
        requirements.sort_by_key(|req| {
            (
                usize::from(matches!(req, SlotRequirement::Any(_))),
                req.alternatives().len(),
            )
        });
        let mut coarse_groups: Vec<Vec<u32>> = query
            .required_secondary_id_groups
            .iter()
            .map(|g| sorted_unique(g))
            .filter(|g| !g.is_empty())
            .collect();
        coarse_groups.sort_by_key(Vec::len);

        // Fail fast on a pinned primary + singleton secondary requirements +
        // conditional coarse secondary requirements. Keep explicit singleton
        // duplicates so two separate Secondary([C]) occurrences still fail,
        // while letting an already-present explicit ID satisfy its coarse copy.
        if primary_options.len() == 1 {
            let mut mandatory_secondaries: Vec<u32> = requirements
                .iter()
                .filter_map(|req| match req {
                    SlotRequirement::Secondary(ids) if ids.len() == 1 => Some(ids[0]),
                    _ => None,
                })
                .collect();
            let effective_coarse = match primary_options[0] {
                Some(pid) => sorted_unique(&effective_required_secondary_ids(query, pid)),
                None => sorted_unique(&query.required_secondary_ids),
            };
            for id in effective_coarse {
                if !mandatory_secondaries.contains(&id) {
                    mandatory_secondaries.push(id);
                }
            }
            if let Some(detail) = validate_pc30001_effect_set(
                resources,
                &pools,
                primary_options[0],
                &mandatory_secondaries,
                ctx.grade.get(),
            ) {
                return Err(format!(
                    "the selected effect combination has no solution in the native generation structure: {detail}"
                ));
            }
        }

        for primary in primary_options {
            let mut chosen = Vec::new();
            if backtrack_pc30001_occurrences(
                resources,
                &pools,
                query,
                ctx.grade.get(),
                primary,
                primary_slot_consumed,
                &mut chosen,
                &requirements,
                &coarse_groups,
                0,
                &mut nodes,
                &mut first_error,
            ) {
                feasible = true;
                break;
            }
        }
    } else {
        let mut groups: Vec<Vec<u32>> = query
            .required_secondary_id_groups
            .iter()
            .map(|g| sorted_unique(g))
            .filter(|g| !g.is_empty())
            .collect();
        groups.sort_by_key(Vec::len);

        // Fail fast on mandatory effects so a clashing mandatory pair is always
        // named explicitly instead of being obscured by OR-group alternatives.
        // For multi-primary queries, precheck only unconditional IDs so a
        // viable cross-primary branch is not rejected early; pinned coarse-only
        // A+A keeps A mandatory and remains rejected.
        let single_primary =
            (query.primary_effect_ids.len() == 1).then(|| query.primary_effect_ids[0]);
        let unconditional_secondaries: Vec<u32> = sorted_unique(&query.required_secondary_ids)
            .into_iter()
            .filter(|&id| !is_conditional_secondary(query, id))
            .collect();
        if let Some(detail) = validate_pc30001_effect_set(
            resources,
            &pools,
            single_primary,
            &unconditional_secondaries,
            ctx.grade.get(),
        ) {
            return Err(format!(
                "the selected effect combination has no solution in the native generation structure: {detail}"
            ));
        }

        let primary_options: Vec<Option<u32>> = if query.primary_effect_ids.is_empty() {
            vec![None]
        } else {
            sorted_unique(&query.primary_effect_ids)
                .into_iter()
                .map(Some)
                .collect()
        };

        for primary in primary_options {
            let mut base: Vec<u32> = sorted_unique(&query.required_secondary_ids)
                .into_iter()
                .filter(|&id| !(primary == Some(id) && is_conditional_secondary(query, id)))
                .collect();
            if backtrack_pc30001_effects(
                resources,
                &pools,
                ctx.grade.get(),
                primary,
                &mut base,
                &groups,
                0,
                &mut nodes,
                &mut first_error,
            ) {
                feasible = true;
                break;
            }
        }
    }

    if !feasible {
        let detail = first_error.unwrap_or_else(|| "unspecified structural conflict".into());
        return Err(format!(
            "the selected effect combination has no solution in the native generation structure: {detail}"
        ));
    }

    if let Err(detail) = validate_pc30001_special_rules(resources, ctx, revision, mode_mask, query)
    {
        return Err(format!(
            "the selected effect combination has no solution in the native generation structure: {detail}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn tables() -> EffectTableIndex {
        let bytes = nioh3_data::load_effect_resource(&repo_root().join("data"))
            .expect("effect resource loads");
        EffectTableIndex::from_resource(&bytes).expect("effect tables decode")
    }

    fn query(overrides: serde_json::Value) -> SearchQuery {
        let mut payload = json!({
            "playthrough": 3,
            "rarity": 3,
            "level": 180,
            "primary_effect_ids": [],
            "required_secondary_ids": [],
            "required_secondary_id_groups": [],
            "grace_effect_id": null,
            "minimum_roll_percent_by_effect_id": [],
            "auxiliary": {
                "required_terrain_effect_keys": [],
                "required_terrain_effect_key_groups": [],
                "required_special_rule_keys": [],
                "required_special_rule_key_groups": [],
                "required_enemy_lookup_keys": [],
                "required_enemy_lookup_key_groups": [],
            },
        });
        for (key, value) in overrides.as_object().unwrap() {
            payload[key] = value.clone();
        }
        SearchQuery::from_payload(&payload).expect("the query shape is valid")
    }

    /// Rarity 5 has one deep slot at any ordinary position: Seed 1 composes
    /// 0xAE5A promoted into slot 5 (offline and live native), so that set is
    /// searched, while two promoted effects can never appear together.
    #[test]
    fn rarity5_deep_slot_combinations_are_refused_structurally() {
        let tables = tables();
        let feasible = query(json!({
            "rarity": 5,
            "primary_effect_ids": [20781],
            "required_secondary_ids": [6410, 12028, 28203, 41127],
            "grace_effect_id": 0x6553,
        }));
        assert_eq!(validate_query_feasibility(&feasible, &tables), Ok(()));
        let promoted_secondary = query(json!({
            "rarity": 5,
            "primary_effect_ids": [41041],
            "required_secondary_ids": [13555, 15994, 44634, 54282],
            "grace_effect_id": 0x6553,
        }));
        assert_eq!(
            validate_query_feasibility(&promoted_secondary, &tables),
            Ok(())
        );
        let two_promoted = query(json!({
            "rarity": 5,
            "primary_effect_ids": [0xB613],
            "required_secondary_ids": [0x23E8],
            "grace_effect_id": 0x71F6,
        }));
        let error = validate_query_feasibility(&two_promoted, &tables)
            .expect_err("two promoted effects must be refused");
        assert!(error.contains("deep slot"), "{error}");
        assert!(error.contains("no solution"), "{error}");
    }

    /// Too many ordinary selections for the structure is refused before any
    /// route is chosen.
    #[test]
    fn too_many_secondaries_are_refused() {
        let tables = tables();
        let overflow = query(json!({
            "rarity": 3,
            "primary_effect_ids": [60020],
            "required_secondary_ids": [12028, 16437, 39485, 17991],
        }));
        let error = validate_query_feasibility(&overflow, &tables)
            .expect_err("four secondaries cannot fit a rarity-3 layout");
        assert!(error.contains("ordinary secondary slots"), "{error}");
    }

    /// An effect id outside the native table is refused by name.
    #[test]
    fn unknown_effect_ids_are_refused() {
        let tables = tables();
        let unknown = query(json!({
            "rarity": 3,
            "primary_effect_ids": [65000],
            "required_secondary_ids": [],
        }));
        let error = validate_query_feasibility(&unknown, &tables)
            .expect_err("an id outside the table must be refused");
        assert!(
            error.contains("not in the native parameter table"),
            "{error}"
        );
    }

    fn tables_v202() -> EffectTableIndex {
        let bytes = nioh3_data::load_effect_resource_for_file_version(
            &repo_root().join("data"),
            (2, 0, 2, 0),
        )
        .expect("v2.02 effect resource loads");
        EffectTableIndex::from_resource(&bytes).expect("effect tables decode")
    }

    /// No live native NG1/NG2 record may be refused: a query naming exactly a
    /// record's own primary and ordinary secondaries must pass the preflight.
    #[test]
    fn every_live_ng12_record_passes_its_own_preflight() {
        let tables = tables_v202();
        let fixture: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("crates/nioh3-data/tests/fixtures/ng12_native_records_v202.json"),
            )
            .expect("fixture"),
        )
        .expect("fixture json");
        let mut checked = 0;
        for context in fixture["contexts"].as_array().expect("contexts") {
            let playthrough = context["playthrough"].as_u64().expect("playthrough");
            let rarity = context["rarity"].as_u64().expect("rarity");
            for entry in context["records"].as_object().expect("records").values() {
                let hex = entry
                    .as_str()
                    .or_else(|| entry["final"].as_str())
                    .expect("record");
                let record: Vec<u8> = (0..hex.len())
                    .step_by(2)
                    .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex"))
                    .collect();
                // Ordinary effects: skip empty slots, the rarity-3 token and Graces.
                let ordinary: Vec<u32> = (0..7)
                    .map(|slot| &record[0x34 + slot * 0x18..0x34 + (slot + 1) * 0x18])
                    .filter(|entry| entry[0xE] & 0x02 == 0)
                    .map(|entry| u32::from_le_bytes(entry[4..8].try_into().expect("id")))
                    .filter(|effect_id| *effect_id != u32::MAX && *effect_id != 1)
                    .collect();
                let query = query(json!({
                    "playthrough": playthrough,
                    "rarity": rarity,
                    "primary_effect_ids": [ordinary[0]],
                    "required_secondary_ids": ordinary[1..],
                }));
                assert_eq!(
                    validate_query_feasibility(&query, &tables),
                    Ok(()),
                    "NG{playthrough} R{rarity} {ordinary:04X?} occurs natively"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 24);
    }

    /// Impossible NG1/NG2 requests are refused by name: two effects of one
    /// capacity-1 category (never together in 10000 native NG2 R4 records) and a
    /// promoted effect in rarity 5, which NG1/NG2 never draws.
    #[test]
    fn impossible_ng12_requests_are_refused() {
        let tables = tables_v202();
        let category = validate_query_feasibility(
            &query(json!({
                "playthrough": 2,
                "rarity": 4,
                "primary_effect_ids": [0x6E2B],
                "required_secondary_ids": [0x6CE3],
            })),
            &tables,
        )
        .expect_err("the pair never occurs");
        assert!(category.contains("share native category"), "{category}");
        let star = tables
            .effects_in_row_order
            .iter()
            // A promoted effect the NG1 rarity-5 context weighs, so only the
            // promotion rule can refuse it.
            .find(|effect| {
                effect.normalization_flags & PROMOTED_SLOT_FLAG != 0
                    && effect.effect_id != 0
                    && tables
                        .candidate_context_allowed(effect.effect_id, 0x1E82, false)
                        .unwrap_or(false)
                    && tables
                        .native_effect_weight(
                            effect.effect_id,
                            NativeWeightContext {
                                record_type: 0x1E82,
                                rarity: 5,
                                playthrough: 1,
                                restricted_destination_slot: false,
                                extra_selector: 0,
                                rarity5_type_floor: 0,
                            },
                        )
                        .unwrap_or(0)
                        > 0
            })
            .expect("a promoted effect exists")
            .effect_id;
        let promoted = validate_query_feasibility(
            &query(json!({
                "playthrough": 1,
                "rarity": 5,
                "required_secondary_ids": [star],
            })),
            &tables,
        )
        .expect_err("NG1 rarity 5 never draws a promoted effect");
        assert!(
            promoted.contains("never carry the promoted effect"),
            "{promoted}"
        );
    }
}
