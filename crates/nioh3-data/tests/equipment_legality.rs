//! Equipment natural-generation rules against captured PC v2.02 records.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

use nioh3_domain::effect::{EffectResourceBytes, EffectTableIndex};
use nioh3_domain::equipment::{
    EquipmentRules, Finding, SlotRole, EFFECT_ENTRY_BYTES, EFFECT_ENTRY_OFFSET,
};

fn data_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn resource() -> EffectResourceBytes {
    nioh3_data::load_effect_resource_for_file_version(&data_root(), (2, 0, 2, 0))
        .expect("v2.02 resource")
}

fn graces(resource: &EffectResourceBytes) -> Vec<u32> {
    resource
        .grace_maps
        .iter()
        .flat_map(|map| map.ranges.iter().map(|range| range.effect_id))
        .collect()
}

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect()
}

fn records() -> Vec<(String, Vec<u8>)> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/equipment_natural_v202.json");
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    doc["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| {
            let bytes = unhex(record["record"].as_str().unwrap());
            (
                record["name"].as_str().unwrap_or_default().to_string(),
                bytes,
            )
        })
        .collect()
}

fn entry_mut(record: &mut [u8], slot: usize) -> &mut [u8] {
    &mut record[EFFECT_ENTRY_OFFSET + slot * EFFECT_ENTRY_BYTES..][..EFFECT_ENTRY_BYTES]
}

fn set_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn every_captured_natural_record_audits_natural() {
    let resource = resource();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let rules = EquipmentRules::new(&index, &resource.item, graces(&resource));
    let records = records();
    assert!(records.len() >= 100, "fixture shrank to {}", records.len());
    let failures: Vec<String> = records
        .iter()
        .filter_map(|(name, record)| {
            let audit = rules.audit(record);
            (!audit.natural())
                .then(|| format!("{name} {:02x?}: {:?}", &record[..2], audit.findings))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} unnatural:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn equipment_capacity_matches_the_native_table_and_generated_records() {
    use std::collections::{BTreeMap, BTreeSet};

    use nioh3_domain::equipment::EFFECT_ENTRY_COUNT;
    use nioh3_domain::equipment_generation::{EquipmentGenerator, PlayerState, EMPTY_ENTRY};

    const LEVEL: u16 = 170;
    const DIFFICULTIES: [u8; 2] = [3, 5];

    let resource = resource();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let rules = EquipmentRules::new(&index, &resource.item, graces(&resource));
    let generator = EquipmentGenerator::new(&resource, &index);

    // Read the native rows independently of EquipmentRules. Category 0x1A
    // keeps the rarity-only budget.
    let word = |bytes: &[u8], at| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let items: BTreeMap<_, _> = resource
        .item
        .rows
        .chunks_exact(resource.item.row_size)
        .filter_map(|row| {
            let column = match row[0x182] {
                1 => 0,
                2 => 1,
                3 => match word(row, 0x60) {
                    0xDF9 => 2,
                    0x2B2F => 3,
                    0x7B7 => 4,
                    0x403B => 5,
                    0x9A9 => 6,
                    0x2D32 => 7,
                    _ => return None,
                },
                9 => 8,
                _ => return None,
            };
            Some((word(row, 0x152), column))
        })
        .collect();
    let native_categories: Vec<_> = resource
        .category
        .rows
        .chunks_exact(resource.category.row_size)
        .filter(|row| word(row, 8) < 32)
        .collect();

    let mut generated = 0;
    let mut empty = 0;
    let mut at_limit = 0;
    let mut over_limit = 0;
    let mut categories_tested = BTreeSet::new();
    let mut boundary_cases = BTreeSet::new();
    let mut position_cases = BTreeSet::new();
    let grace_ids: BTreeSet<_> = rules.graces().collect();
    let mut discrepancy_examples = BTreeMap::new();
    let mut other_verdicts = BTreeMap::new();
    let mut other_findings = BTreeMap::new();
    for (&item_id, &column) in &items {
        let item = rules.item(item_id).unwrap();
        for rarity in 0..=5 {
            let native: BTreeMap<_, _> = native_categories
                .iter()
                .map(|row| {
                    let category = word(row, 8);
                    let rarity_limit = word(row, 0x18 + 2 * usize::from(rarity));
                    let item_limit = word(row, 0x26 + 6 * column);
                    (
                        category,
                        if category == 0x1A {
                            rarity_limit
                        } else {
                            rarity_limit.min(item_limit)
                        },
                    )
                })
                .collect();
            assert_eq!(
                rules.category_limits(item, rarity).as_ref(),
                Some(&native),
                "item {item_id:#06x}, rarity {rarity}"
            );

            for difficulty in DIFFICULTIES {
                let prepared = generator.prepare(
                    item_id,
                    rarity,
                    PlayerState {
                        type_class: difficulty,
                        progress: index.playthrough_progress(difficulty).unwrap(),
                    },
                );
                if matches!(
                    prepared,
                    Err(
                        nioh3_domain::equipment_generation::GenerationError::RestrictedSkillPool(_)
                    )
                ) {
                    continue;
                }
                let prepared = prepared.unwrap();
                for seed in [item_id ^ (u16::from(rarity) << 12) ^ (u16::from(difficulty) << 8)] {
                    let entries = prepared.generate(seed);
                    if entries.iter().all(|entry| entry.effect_id == EMPTY_ENTRY) {
                        empty += 1;
                        continue;
                    }
                    generated += 1;
                    let record = prepared.build_record(&entries, seed, LEVEL, 0).unwrap();
                    let audit = rules.audit(&record);
                    for finding in audit.findings.iter().chain(&audit.unverified) {
                        assert!(!matches!(finding, Finding::CategoryCapacity { .. } | Finding::GroupConflict { .. }),
                            "generated item {item_id:#06x}, rarity {rarity}, difficulty {difficulty}, seed {seed:#06x}: {finding:?}\n{entries:?}\n{audit:?}");
                        // Summarize gaps in the other audit rules without
                        // treating the generator's bounded route as drop proof.
                        let label = format!("{finding:?}");
                        let key = label.split(" {").next().unwrap();
                        *other_findings.entry(key.to_owned()).or_insert(0) += 1;
                        discrepancy_examples.entry(key.to_owned()).or_insert_with(|| serde_json::json!({
                            "item_id": item_id, "rarity": rarity, "difficulty": difficulty, "seed": seed,
                            "finding": label,
                        }));
                    }
                    *other_verdicts.entry(audit.verdict()).or_insert(0) += 1;
                    if difficulty == DIFFICULTIES[0] && !position_cases.contains(&(column, rarity))
                    {
                        let pool = rules.random_pool(item, rarity);
                        let foreign = index.effects_in_row_order.iter().find(|effect| {
                            effect.effect_id != 0
                                && effect.flags & 0x40 != 0
                                && effect.flags & 0x12 == 0
                                && effect.slot_weight(usize::from(item.weight_slot)) == 0
                                && (0..39).any(|column| effect.slot_weight(column) > 0)
                                && !item.innate_effects.contains(&Some(effect.effect_id))
                                && item.set_effect != Some(effect.effect_id)
                                && !grace_ids.contains(&effect.effect_id)
                                && !pool.iter().any(|entry| entry.effect_id == effect.effect_id)
                        });
                        if let (Some(foreign), Some(slot)) = (
                            foreign,
                            audit
                                .roles
                                .iter()
                                .position(|role| *role == Some(SlotRole::Random)),
                        ) {
                            let mut wrong_slot = record;
                            set_u32(
                                entry_mut(&mut wrong_slot, slot),
                                4,
                                u32::from(foreign.effect_id),
                            );
                            assert!(rules.audit(&wrong_slot).findings.contains(&Finding::NotInPool { slot }),
                                "foreign effect {:#06x} in item {item_id:#06x}, rarity {rarity}, slot {slot}", foreign.effect_id);
                            position_cases.insert((column, rarity));
                        }
                    }
                }
            }

            let roles = rules.slot_roles(item, rarity, false).unwrap();
            let random_slots = roles
                .iter()
                .filter(|role| **role == SlotRole::Random)
                .count();
            let innate: Vec<_> = item
                .innate_effects
                .iter()
                .flatten()
                .take(
                    roles
                        .iter()
                        .filter(|role| **role == SlotRole::Innate)
                        .count(),
                )
                .copied()
                .collect();
            let mut by_category = BTreeMap::new();
            for effect in rules.random_pool(item, rarity) {
                if !innate.contains(&effect.effect_id) {
                    let category = rules.effect_category(effect.effect_id).unwrap();
                    by_category.entry(category).or_insert(effect.effect_id);
                }
            }
            for (&category, &effect_id) in &by_category {
                let Some(&limit) = native.get(&category) else {
                    continue;
                };
                let used = innate
                    .iter()
                    .filter(|id| rules.effect_category(**id) == Some(category))
                    .count();
                let available = usize::from(limit).saturating_sub(used);
                if available >= random_slots
                    || !boundary_cases.insert((column, rarity, category, used))
                {
                    continue;
                }
                // Isolate this predicate. Repeated draws can also trigger a
                // group conflict, but they must still trigger the capacity rule.
                let mut record = [0u8; 0xF0];
                record[0..2].copy_from_slice(&item_id.to_le_bytes());
                record[6..8].copy_from_slice(&LEVEL.to_le_bytes());
                record[0x30] = rarity;
                for slot in 0..EFFECT_ENTRY_COUNT {
                    set_u32(entry_mut(&mut record, slot), 4, EMPTY_ENTRY);
                }
                for (slot, id) in innate
                    .iter()
                    .copied()
                    .chain(std::iter::repeat_n(effect_id, available))
                    .enumerate()
                {
                    set_u32(entry_mut(&mut record, slot), 4, u32::from(id));
                }
                let count = innate.len() + available;
                assert!(!rules.audit(&record).findings.iter().any(|finding| matches!(finding, Finding::CategoryCapacity { .. })),
                    "at capacity for item {item_id:#06x}, rarity {rarity}, category {category:#04x}");
                at_limit += 1;
                set_u32(entry_mut(&mut record, count), 4, u32::from(effect_id));
                assert!(rules.audit(&record).findings.iter().any(|finding|
                    matches!(finding, Finding::CategoryCapacity { slot, limit: actual, .. } if *slot == count && *actual == limit)),
                    "one over capacity for item {item_id:#06x}, rarity {rarity}, category {category:#04x}");
                over_limit += 1;
                categories_tested.insert(category);
            }
        }
    }

    assert!(items.len() >= 1_600 && generated >= 15_000);
    assert!(categories_tested.len() >= 10 && over_limit >= 450);
    assert_eq!(position_cases.len(), 9 * 6);
    let evidence = std::env::var_os("NIOH3_BUILD_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/Nioh3_v080_deliverables"))
        .join("deliverables/accessory-legality-57");
    std::fs::create_dir_all(&evidence).unwrap();
    let receipt = serde_json::json!({
        "game_file_version": "2.0.2.0",
        "item_count": items.len(),
        "rarities": [0, 1, 2, 3, 4, 5],
        "native_categories": native_categories.len(),
        "table_cells_compared": items.len() * 6 * native_categories.len(),
        "difficulties": DIFFICULTIES,
        "seed_formula": "item_id XOR (rarity << 12) XOR (difficulty << 8)",
        "position_rejection_cases": position_cases.len(),
        "nonempty_generated_controls": generated,
        "empty_generations": empty,
        "synthetic_cases_at_limit": at_limit,
        "synthetic_cases_over_limit": over_limit,
        "synthetic_categories": categories_tested,
        "other_rule_verdicts_on_generated_controls": other_verdicts,
        "other_rule_findings_on_generated_controls": other_findings,
        "other_rule_discrepancy_examples": discrepancy_examples,
        "repeat": "cargo test --locked --offline --manifest-path crates/nioh3-data/Cargo.toml --test equipment_legality equipment_capacity_matches_the_native_table_and_generated_records",
    });
    std::fs::write(
        evidence.join("equipment-rule-matrix.json"),
        serde_json::to_vec_pretty(&receipt).unwrap(),
    )
    .unwrap();
    println!("{receipt}");
    assert!(
        other_findings.is_empty(),
        "generated records and audit disagree: {discrepancy_examples:?}"
    );
}

#[test]
fn favorite_flag_preserves_legality_and_authored_keeps_hard_invariants() {
    let resource = resource();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let rules = EquipmentRules::new(&index, &resource.item, graces(&resource));
    let (_, mut record) = records()
        .into_iter()
        .find(|(_, record)| rules.audit(record).natural())
        .unwrap();
    // 0x0002_0000 (byte +0x1A bit 0x02) is the inventory Favourite bit, never an affix route.
    record[0x1A] |= 0x02;
    let audit = rules.audit(&record);
    assert_eq!(audit.verdict(), "natural");
    assert!(audit.findings.is_empty());
    assert!(audit.unverified.is_empty());

    // 0x0040_0000 (authored reward) stays natural when obeying standard constraints,
    // marks authored-only structural variance as unverified, and still catches hard value faults.
    let mut authored = record.clone();
    authored[0x1A] |= 0x40;
    assert_eq!(rules.audit(&authored).verdict(), "natural");
    set_u32(entry_mut(&mut authored, 0), 8, 9999);
    assert_eq!(rules.audit(&authored).verdict(), "unnatural");

    // Rarity above 5 is always unnatural in PC v2.02.
    record[0x30] = 255;
    let audit = rules.audit(&record);
    assert_eq!(audit.verdict(), "unnatural");
    assert_eq!(audit.findings, vec![Finding::UnsupportedRarity]);
}

#[test]
fn five_column_level_curve_and_familiarity_bonus_match_native_5518a8() {
    let resource = resource();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let rules = EquipmentRules::new(&index, &resource.item, graces(&resource));

    // Task B native witness: effect 0x5222 uses level-curve selector 3 (level 180, roll 100 => 23).
    assert_eq!(index.resolved_effect_value(0x5222, 100, 180).unwrap(), 23);

    // Task B native witness: melee weapon 0x67AB innate 0x6EFD at level 180, R5, roll 100:
    // base = 40 without familiarity flag, 44 with familiarity flag (bit 0x10) and familiarity 99900.
    let melee = rules.item(0x67AB).copied().expect("melee item 0x67AB");
    assert_eq!(
        rules
            .normalized_value_for_item(Some(&melee), 0x6EFD, 100, 5, 180, false)
            .unwrap(),
        (40, false)
    );
    assert_eq!(
        rules
            .normalized_value_for_item(Some(&melee), 0x6EFD, 100, 5, 180, true)
            .unwrap(),
        (44, true)
    );

    // Audit positive & negative controls on a real familiarity-boosted weapon record.
    let generator = nioh3_domain::equipment_generation::EquipmentGenerator::new(&resource, &index);
    let state = nioh3_domain::equipment_generation::PlayerState {
        type_class: 5,
        progress: [6510, 7710, 8810, 9910],
    };
    let prepared = generator.prepare(0x67AB, 5, state).unwrap();
    let entries = prepared.generate(1);
    let mut record = prepared.build_record(&entries, 1, 180, 30).unwrap();
    let innate_slot = (0..7)
        .find(|&slot| {
            let off = EFFECT_ENTRY_OFFSET + slot * EFFECT_ENTRY_BYTES;
            u32::from_le_bytes(record[off + 4..off + 8].try_into().unwrap()) == 0x6EFD
        })
        .expect("innate 0x6EFD present");
    let off = EFFECT_ENTRY_OFFSET + innate_slot * EFFECT_ENTRY_BYTES;
    record[off + 0x0C] = 100;
    record[off + 8..off + 12].copy_from_slice(&40u32.to_le_bytes());
    assert_eq!(rules.audit(&record).verdict(), "natural");

    // Applying full familiarity (99900) + bit 0x10 + value 44 must audit natural.
    record[0x14..0x18].copy_from_slice(&99_900u32.to_le_bytes());
    record[off + 0x0E] |= 0x10;
    record[off + 8..off + 12].copy_from_slice(&44u32.to_le_bytes());
    assert_eq!(rules.audit(&record).verdict(), "natural");

    // Negative control 1: value 44 without bit 0x10 is unnatural.
    let mut missing_flag = record;
    missing_flag[off + 0x0E] &= !0x10;
    assert_eq!(rules.audit(&missing_flag).verdict(), "unnatural");

    // Negative control 2: bit 0x10 with zero familiarity and full bit clear is unnatural.
    let mut zero_fam = record;
    zero_fam[0x14..0x18].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(rules.audit(&zero_fam).verdict(), "unnatural");

    // Negative control 3: value 45 (1 above familiarity formula) is unnatural, NOT unverified.
    let mut over_max = record;
    over_max[off + 8..off + 12].copy_from_slice(&45u32.to_le_bytes());
    assert_eq!(rules.audit(&over_max).verdict(), "unnatural");
}

#[test]
fn accessory_skill_admission_matches_task_a_native_states() {
    use nioh3_domain::equipment_generation::admitted_accessory_skills;
    use std::collections::BTreeSet;

    let empty = admitted_accessory_skills(&BTreeSet::new(), &BTreeSet::new(), false);
    assert_eq!(
        empty,
        [0x1A53, 0x805C, 0xB84C, 0xFA50].into_iter().collect()
    );

    let root_learned = admitted_accessory_skills(
        &[0x346D].into_iter().collect(),
        &BTreeSet::new(),
        false,
    );
    assert_eq!(root_learned.len(), 7);
    assert!(root_learned.contains(&0x0E60));
    assert!(root_learned.contains(&0x5D92));

    // DLC8 gate flips 0x1F00 (parent 0x005F) and 0x86D2 (parent 0xEAFE).
    let dlc_parents: BTreeSet<u16> = [0x005F, 0xEAFE].into_iter().collect();
    let without_dlc8 = admitted_accessory_skills(&dlc_parents, &BTreeSet::new(), false);
    let with_dlc8 = admitted_accessory_skills(&dlc_parents, &BTreeSet::new(), true);
    assert!(!without_dlc8.contains(&0x1F00) && !without_dlc8.contains(&0x86D2));
    assert!(with_dlc8.contains(&0x1F00) && with_dlc8.contains(&0x86D2));

    // Mission gate 0x9BE4 flips 0x2B3E when DLC8 is present.
    let without_mission = admitted_accessory_skills(&BTreeSet::new(), &BTreeSet::new(), true);
    let with_mission =
        admitted_accessory_skills(&BTreeSet::new(), &[0x9BE4].into_iter().collect(), true);
    assert!(!without_mission.contains(&0x2B3E));
    assert!(with_mission.contains(&0x2B3E));
}

#[test]
fn legal_values_cover_the_roll_range_and_sum_to_one() {
    let resource = resource();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let rules = EquipmentRules::new(&index, &resource.item, graces(&resource));
    // 体力恢复量（地狱）: 48..=60 at level 170 across rarities 3..=4 in the export.
    let values = rules.legal_values(0x00E1, 4, 170).unwrap();
    let total: f64 = values.iter().map(|value| value.probability).sum();
    assert!((total - 1.0).abs() < 1e-9, "probabilities sum to {total}");
    assert!((values[0].top_fraction - 1.0).abs() < 1e-9);
    assert_eq!(values.last().unwrap().roll_max, 100);
    assert!(values
        .windows(2)
        .all(|pair| pair[0].roll_max < pair[1].roll_min));
}

#[test]
fn edits_that_natural_generation_cannot_produce_are_reported() {
    let resource = resource();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let rules = EquipmentRules::new(&index, &resource.item, graces(&resource));
    let records = records();
    let (_, natural) = records
        .iter()
        .find(|(_, record)| {
            let audit = rules.audit(record);
            audit.natural()
                && audit.roles.len() == 5
                && audit.roles[1] == Some(SlotRole::Random)
                && audit.roles[2] == Some(SlotRole::Random)
                && record[EFFECT_ENTRY_OFFSET + EFFECT_ENTRY_BYTES + 0xE] & 0x04 == 0
        })
        .expect("a natural rarity-4 record");

    let mut inflated = natural.clone();
    set_u32(entry_mut(&mut inflated, 1), 8, 9999);
    assert!(rules
        .audit(&inflated)
        .findings
        .contains(&Finding::ValueNotNatural {
            slot: 1,
            value: 9999
        }));

    let mut duplicated = natural.clone();
    let first_random = u32::from_le_bytes(entry_mut(&mut duplicated, 1)[4..8].try_into().unwrap());
    set_u32(entry_mut(&mut duplicated, 2), 4, first_random);
    assert!(rules
        .audit(&duplicated)
        .findings
        .iter()
        .any(|finding| matches!(finding, Finding::GroupConflict { slot: 2, other: 1 })));

    let mut unknown = natural.clone();
    set_u32(entry_mut(&mut unknown, 1), 4, 0xFFFE);
    assert!(!rules.audit(&unknown).natural());

    let mut fake_hell = natural.clone();
    fake_hell[0x1A] = 0x10;
    assert!(!rules.audit(&fake_hell).natural());

    // A slot whose id was swapped keeps the old effect's group marker.
    let mut replaced = natural.clone();
    let other_group: [u8; 2] = entry_mut(&mut replaced, 2)[0..2].try_into().unwrap();
    entry_mut(&mut replaced, 1)[0..2].copy_from_slice(&other_group);
    let recorded_group = u16::from_le_bytes(other_group);
    assert!(rules
        .audit(&replaced)
        .findings
        .iter()
        .any(|finding| matches!(
            finding,
            Finding::ReplacedEffect { slot: 1, recorded_group: group, original: Some(_) }
                if *group == recorded_group
        )));
}

#[test]
fn live_soul_core_offers_replay_in_original_draw_order() {
    use nioh3_domain::equipment_generation::{
        EffectEnvironment, EquipmentGenerator, PlayerState, SoulCoreOffer, SoulCoreReplacement,
    };

    let capture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/soul_core_offers_v202.json")).unwrap();
    assert_eq!(capture["game_version"], "2.0.2.0");
    let number = |value: &serde_json::Value| value.as_u64().unwrap();
    let before = unhex(capture["before"].as_str().unwrap());
    let slot = number(&capture["slot"]) as usize;
    let expected: Vec<_> = capture["ordered_offers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| SoulCoreOffer {
            effect_id: number(&row["effect_id"]) as u16,
            roll: number(&row["roll"]) as u8,
        })
        .collect();
    let versioned_resource = resource();
    let index = EffectTableIndex::from_resource(&versioned_resource).unwrap();
    let generator = EquipmentGenerator::new(&versioned_resource, &index);
    let unlocked_groups: Vec<_> = capture["unlocked_groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| number(value) as u16)
        .collect();
    let environment = match capture["runtime_lanes"].as_str().unwrap() {
        "000000" => EffectEnvironment::Standard,
        _ => EffectEnvironment::Alternate,
    };
    let request = || SoulCoreReplacement {
        record: &before,
        slot,
        player: PlayerState {
            type_class: number(&capture["player_difficulty"]) as u8,
            progress: std::array::from_fn(|i| number(&capture["progress"][i]) as u32),
        },
        environment,
        unlocked_groups: &unlocked_groups,
    };
    let actual = generator.soul_core_replacement_offers(request()).unwrap();
    assert_eq!(expected.len(), 5);
    assert_eq!(actual, expected);
    let oracle: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/equipment_post_writers_v202.json")).unwrap();
    for (choice, row) in actual.into_iter().zip(oracle["soul"].as_array().unwrap()) {
        assert_eq!(
            generator
                .soul_core_commit(request(), choice)
                .unwrap()
                .as_slice(),
            unhex(row["record"].as_str().unwrap()),
            "native commit {choice:?}"
        );
        let wrong = SoulCoreOffer {
            roll: choice.roll.wrapping_add(1),
            ..choice
        };
        assert!(generator.soul_core_commit(request(), wrong).is_none());
    }
}

#[test]
fn stone_appends_match_the_original_deposit_descriptors() {
    use nioh3_domain::equipment_generation::{
        EquipmentGenerator, PlayerState, GENERATED_RECORD_BYTES,
    };
    let resources = resource();
    let index = EffectTableIndex::from_resource(&resources).unwrap();
    let generator = EquipmentGenerator::new(&resources, &index);
    let corpus: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/equipment_penance_v202.json")).unwrap();
    for case in corpus["cases"].as_array().unwrap() {
        let before: [u8; GENERATED_RECORD_BYTES] =
            unhex(case["before"].as_str().unwrap()).try_into().unwrap();
        let expected = unhex(case["after"].as_str().unwrap());
        let word = |raw: &[u8], at: usize| u16::from_le_bytes([raw[at], raw[at + 1]]);
        let player = PlayerState {
            type_class: 3,
            progress: [6510, 7710, 0, 7710],
        };
        let deposit = nioh3_domain::equipment_generation::PenanceDeposit {
            cycle: case["class"].as_u64().unwrap() as u8,
            stage: case["stage"].as_u64().unwrap() as u8,
            ambient_seed: case["ambient"].as_u64().unwrap() as u32,
        };
        assert_eq!(
            deposit.return_header(&before, 3),
            Some((expected[48], word(&expected, 8), word(&expected, 10)))
        );
        let after = deposit
            .append_return(&generator, player, 3, &before)
            .unwrap();
        assert!(deposit
            .append_return(&generator, player, 2, &before)
            .is_none());
        assert_eq!(
            &after[0x34..0xDC],
            &expected[0x34..0xDC],
            "{}",
            case["item"]
        );
        assert_eq!(&after[6..12], &expected[6..12]);
        assert_eq!(&after[32..36], &expected[32..36]);
    }
    for chain in corpus["repeat_chains"].as_array().unwrap() {
        let mut before: [u8; GENERATED_RECORD_BYTES] =
            unhex(chain["before"].as_str().unwrap()).try_into().unwrap();
        let player = PlayerState {
            type_class: 4,
            progress: [0; 4],
        };
        let steps = chain["stored"].as_array().unwrap();
        assert_eq!(steps.len(), 9);
        for (i, row) in steps.iter().enumerate() {
            let deposit = nioh3_domain::equipment_generation::PenanceDeposit {
                cycle: 4,
                stage: 0,
                ambient_seed: chain["ambient"][i].as_u64().unwrap() as u32,
            };
            let actual = deposit
                .append_return(&generator, player, 4, &before)
                .unwrap();
            let expected = unhex(row.as_str().unwrap());
            assert_eq!(
                &actual[0x34..0xdc],
                &expected[0x34..0xdc],
                "{} return {}",
                chain["origin"],
                i + 1
            );
            assert_eq!(&actual[6..12], &expected[6..12]);
            before = expected.try_into().unwrap();
        }
    }
    let shrine = &corpus["shrine_level"];
    let old = unhex(shrine["before"].as_str().unwrap());
    let expected = unhex(shrine["after"].as_str().unwrap());
    let word = |raw: &[u8], at: usize| u16::from_le_bytes([raw[at], raw[at + 1]]);
    let source = generator
        .prepare(
            word(&old, 0),
            old[48],
            PlayerState {
                type_class: 3,
                progress: [6510, 7710, 0, 7710],
            },
        )
        .unwrap();
    let entries = source.generate(word(&old, 34));
    let initial = source
        .build_record(&entries, word(&old, 34), word(&old, 8), word(&old, 10))
        .unwrap();
    let raised = source.shrine_level_after(&entries, &initial, 170).unwrap();
    assert_eq!(&raised[6..12], &expected[6..12]);
    assert!(source.shrine_level_after(&entries, &initial, 171).is_none());
}

#[test]
fn blacksmith_commits_replay_the_original_menus_and_writers() {
    use nioh3_domain::equipment_generation::{
        EquipmentGenerator, PlayerState, GENERATED_RECORD_BYTES,
    };
    let corpus: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/equipment_post_writers_v202.json")).unwrap();
    let resources = resource();
    let table = EffectTableIndex::from_resource(&resources).unwrap();
    let generator = EquipmentGenerator::new(&resources, &table);
    let player = PlayerState {
        type_class: 3,
        progress: [6510, 7710, 0, 7710],
    };
    let decode = |v: &serde_json::Value| -> [u8; GENERATED_RECORD_BYTES] {
        unhex(v.as_str().unwrap()).try_into().unwrap()
    };
    for route in ["smith", "smith_grace"] {
        let row = &corpus[route];
        let before = decode(&row["before"]);
        let expected = decode(&row["after"]);
        let slot = row["slot"].as_u64().unwrap() as usize;
        let offered = unhex(row["offer"].as_str().unwrap());
        let wanted = u16::from_le_bytes([offered[4], offered[5]]);
        let actual = generator
            .blacksmith_commit(&before, slot, wanted, player, Some(3), &[])
            .unwrap();
        assert_eq!(actual, expected, "{route}");
        let mut locked = before;
        locked[0x34 + 24 * slot + 13] |= 0x40;
        assert!(generator
            .blacksmith_commit(&locked, slot, wanted, player, Some(3), &[])
            .is_none());
        if route == "smith" {
            let expected_ids: std::collections::BTreeMap<_, _> = corpus["ordinary_offers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    let raw = unhex(v.as_str().unwrap());
                    (u16::from_le_bytes([raw[4], raw[5]]), raw[12])
                })
                .collect();
            let actual_ids: std::collections::BTreeMap<_, _> = resources
                .effect
                .rows
                .chunks(resources.effect.row_size)
                .map(|r| u16::from_le_bytes([r[0], r[1]]))
                .filter_map(|id| {
                    generator
                        .blacksmith_option(&before, slot, id, player, None)
                        .map(|c| (id, c.roll))
                })
                .collect();
            assert_eq!(actual_ids, expected_ids);
        } else {
            for run in corpus["grace_runs"].as_array().unwrap() {
                let mut ongoing = before;
                ongoing[12..14]
                    .copy_from_slice(&(run["counter"].as_u64().unwrap() as u16).to_le_bytes());
                let choice = u16::from_str_radix(
                    run["offers"][0].as_str().unwrap().trim_start_matches("0x"),
                    16,
                )
                .unwrap();
                let access = run["progress"].as_u64().unwrap() as u8;
                assert!(
                    generator
                        .blacksmith_option(&ongoing, slot, choice, player, Some(access))
                        .is_some(),
                    "{run}"
                );
            }
        }
    }
}

#[test]
fn a_re_rolled_soul_core_effect_keeps_the_slot_star_marker() {
    let resource = resource();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let rules = EquipmentRules::new(&index, &resource.item, graces(&resource));
    // A player's PC v2.02 姑获鸟魂核 (rarity 3, level 170): the marked star
    // 对伤害的反映（心） 0xE021 and a re-rolled 水属性伤害 0x4AE3 of 16.0%. The
    // re-roll left the star row unmarked, and the game shows it as ordinary.
    let item = *rules.item(31705).expect("姑获鸟魂核");
    assert!(item.soul_core());
    let (rarity, level) = (3u8, 170u16);
    let mut record = vec![0u8; 0xF0];
    record[0..2].copy_from_slice(&31705u16.to_le_bytes());
    record[6..8].copy_from_slice(&level.to_le_bytes());
    record[0x18] = 0x84;
    record[0x30] = rarity;
    for slot in 0..7 {
        set_u32(entry_mut(&mut record, slot), 4, u32::MAX);
    }
    let innate: Vec<u16> = item.innate_effects.iter().flatten().copied().collect();
    // (effect, value, roll, star marker) as the save holds them.
    let effects = [
        (innate[0], 45, 100, false),
        (innate[1], 85, 100, false),
        (0x4AE3, 160, 63, false),
        (0xE021, 6, 71, true),
    ];
    for (slot, (effect_id, value, roll, marked)) in effects.iter().copied().enumerate() {
        let (group, category) = rules.effect_marker(effect_id).unwrap();
        let entry = entry_mut(&mut record, slot);
        entry[0..2].copy_from_slice(&group.to_le_bytes());
        set_u32(entry, 4, u32::from(effect_id));
        set_u32(entry, 8, value);
        entry[0xC] = roll;
        entry[0xD] = category;
        entry[0xE] = if marked { 0x04 } else { 0 };
    }
    let audit = rules.audit(&record);
    assert!(
        audit.natural(),
        "{:?} {:?}",
        audit.findings,
        audit.unverified
    );

    // The re-roll keeps the slot's marker, so a star re-rolled into an ordinary
    // effect leaves the ordinary effect marked (another player's 姑获鸟魂核 has
    // the ordinary 0x8ABB at 15 in this slot).
    let mut stale = record.clone();
    let (group, category) = rules.effect_marker(0x8ABB).unwrap();
    let entry = entry_mut(&mut stale, 3);
    entry[0..2].copy_from_slice(&group.to_le_bytes());
    set_u32(entry, 4, 0x8ABB);
    set_u32(entry, 8, 15);
    entry[0xC] = 83;
    entry[0xD] = category;
    assert_eq!(entry[0xE], 0x04);
    let audit = rules.audit(&stale);
    assert!(
        audit.natural(),
        "{:?} {:?}",
        audit.findings,
        audit.unverified
    );

    // An old random row is required by the native menu. The captures contain
    // the result, so the candidate checks reconstruct controlled prior rows.
    use nioh3_domain::equipment_generation::{
        EffectEnvironment, EquipmentGenerator, PlayerState, SoulCoreReplacement,
    };
    let generator = EquipmentGenerator::new(&resource, &index);
    let player = PlayerState {
        type_class: 3,
        progress: index.playthrough_progress(3).unwrap(),
    };
    let candidates = |before: &[u8], slot, unlocked_groups: &[u16]| {
        generator.soul_core_replacement_pool(SoulCoreReplacement {
            record: before,
            slot,
            player,
            environment: EffectEnvironment::Standard,
            unlocked_groups,
        })
    };
    let unlocked_groups = &[0x4DCB, 0x2D55];
    let mut before_water = record.clone();
    set_u32(entry_mut(&mut before_water, 2), 4, 0x8ABB);
    let menu = candidates(&before_water, 2, unlocked_groups).unwrap();
    // Replay the five original offers from the pre-reroll fixture and the
    // pinned v2.02 pool. The native oracle executes the seed, weight, roll,
    // append, and exclusion code against this 24-row candidate pool.
    let offers = generator
        .soul_core_replacement_offers(SoulCoreReplacement {
            record: &before_water,
            slot: 2,
            player,
            environment: EffectEnvironment::Standard,
            unlocked_groups,
        })
        .unwrap();
    let actual: Vec<_> = offers
        .iter()
        .map(|offer| (offer.effect_id, offer.roll))
        .collect();
    assert_eq!(menu.len(), 24);
    assert_eq!(
        actual,
        [
            (48443, 76),
            (34183, 92),
            (39516, 84),
            (15574, 76),
            (44455, 65)
        ]
    );
    assert!(menu.iter().any(|entry| entry.effect_id == 0x4AE3));
    assert!(!menu
        .iter()
        .any(|entry| matches!(entry.effect_id, 0x8ABB | 0xE021)));
    assert!(candidates(&before_water, 0, unlocked_groups).is_none());
    assert!(!candidates(&before_water, 2, &[0x2D55])
        .unwrap()
        .iter()
        .any(|entry| entry.effect_id == 0x4AE3));
    let reverse = candidates(&record, 3, unlocked_groups).unwrap();
    assert!(reverse.iter().any(|entry| entry.effect_id == 0x8ABB));
    assert!(!reverse
        .iter()
        .any(|entry| matches!(entry.effect_id, 0x4AE3 | 0xE021)));

    // Marked as well, it would be a second star, which no core carries.
    let mut two_stars = record.clone();
    entry_mut(&mut two_stars, 2)[0xE] = 0x04;
    assert!(rules
        .audit(&two_stars)
        .findings
        .contains(&Finding::MultipleStars));

    // Other equipment has no re-roll: an unmarked star row stays a mismatch.
    let (_, natural) = records()
        .into_iter()
        .find(|(_, record)| {
            let item = u16::from_le_bytes([record[0], record[1]]);
            let audit = rules.audit(record);
            audit.natural()
                && !rules.item(item).unwrap().soul_core()
                && audit.roles.len() >= 2
                && audit.roles[1] == Some(SlotRole::Random)
                && record[EFFECT_ENTRY_OFFSET + EFFECT_ENTRY_BYTES + 0xE] & 0x04 != 0
        })
        .expect("a natural record with a star in its first random slot");
    let mut unmarked = natural.clone();
    entry_mut(&mut unmarked, 1)[0xE] &= !0x04;
    assert!(rules
        .audit(&unmarked)
        .findings
        .contains(&Finding::StarFlagMismatch { slot: 1 }));
}
