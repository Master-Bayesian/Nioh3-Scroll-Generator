//! Seeded equipment generation against the game's own code (PC v2.02).
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

use nioh3_domain::effect::EffectTableIndex;
use nioh3_domain::equipment_generation::{EquipmentGenerator, PlayerState, EMPTY_ENTRY};

fn data_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

#[test]
fn retained_native_hell_records_match_the_supported_conversion() {
    let resource =
        nioh3_data::load_effect_resource_for_file_version(&data_root(), (2, 0, 2, 0)).unwrap();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let generator = EquipmentGenerator::new(&resource, &index);
    let source_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/equipment_natural_v202.json");
    let document: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&source_path).unwrap()).unwrap();
    let state = PlayerState {
        type_class: 1,
        progress: [6510, 7710, 0, 7710],
    };
    let semantics = |record: &[u8]| -> Vec<(u16, u32, i32, u8, u8, u8)> {
        (0..7)
            .filter_map(|position| {
                let slot = &record[0x34 + position * 0x18..0x4C + position * 0x18];
                let id = u32::from_le_bytes(slot[4..8].try_into().unwrap());
                (id != EMPTY_ENTRY).then(|| {
                    (
                        u16::from_le_bytes(slot[..2].try_into().unwrap()),
                        id,
                        i32::from_le_bytes(slot[8..12].try_into().unwrap()),
                        slot[0x0C],
                        slot[0x0D] & 0x3F,
                        slot[0x0E] & 7,
                    )
                })
            })
            .collect()
    };
    let mut cases = Vec::new();
    let mut kinds = std::collections::BTreeSet::new();
    let mut identities = std::collections::BTreeSet::new();
    let mut traced_kinds = std::collections::BTreeSet::new();
    let mut traced_identities = std::collections::BTreeSet::new();
    for captured in document["records"].as_array().unwrap() {
        let native = unhex(captured["record"].as_str().unwrap());
        if native[0x1A] & 0x10 == 0 {
            continue;
        }
        let word = |at| u16::from_le_bytes([native[at], native[at + 1]]);
        let (item, seed, level, plus, skill) =
            (word(0), word(0x22), word(8), word(0x0A), word(0x10));
        let prepared = generator.prepare_hell(item, native[0x30], state).unwrap();
        let entries = prepared.generate(seed);
        let built = prepared
            .build_hell_record(&entries, seed, level, plus, skill)
            .unwrap();
        let matched = semantics(&built) == semantics(&native);
        // d21ee3ac records zero converter flags for hell3 and the native
        // insertion. Earlier captures omit inputs and remain diagnostic.
        let traced_context = matches!(
            captured["source"].as_str(),
            Some("hell3" | "hell-conversion-trace" | "inserted-hell")
        );
        let item_row = resource
            .item
            .rows
            .chunks(resource.item.row_size)
            .find(|row| u16::from_le_bytes([row[0x152], row[0x153]]) == item)
            .unwrap();
        let kind = u16::from_le_bytes([item_row[0x58], item_row[0x59]]);
        kinds.insert(kind);
        identities.insert((item, seed));
        if traced_context {
            traced_kinds.insert(kind);
            traced_identities.insert((item, seed));
        }
        cases.push(
            serde_json::json!({"source":captured["source"],"item_id":item,"seed":seed,
            "level":level,"plus":plus,"rarity":native[0x30],"skill":skill,"weapon_type":kind,
            "matched":matched,"traced_zero_flag_context":traced_context,
            "native":semantics(&native),"generated":semantics(&built)}),
        );
    }
    let base = std::env::var_os("NIOH3_BUILD_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("D:/Nioh3_v080_deliverables"));
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let output = base
        .join("deliverables/hell-weapon-seed-search-20261116/native-replay")
        .join(format!("run-{}-{nonce}.json", std::process::id()));
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    let all_matched = cases
        .iter()
        .filter(|case| case["traced_zero_flag_context"] == true)
        .all(|case| case["matched"] == true);
    std::fs::write(&output,serde_json::to_vec_pretty(&serde_json::json!({
        "pass":all_matched,"game_version":"2.0.2.0","source":source_path,
        "scope":"retained native effect order, group, value, roll, category and set/grace/star semantics; zero drop flags",
        "provenance":document["provenance"],"difficulty":state.type_class,"progress":state.progress,
        "cases":cases,"unique_items_and_seeds":identities.len(),"weapon_types":kinds.len(),
        "traced_items_and_seeds":traced_identities.len(),"traced_weapon_types":traced_kinds.len(),
        "assertion_scope":"Only samples with zero converter flags recorded in d21ee3ac are strict oracles; untraced inputs remain unknown.",
        "game_or_real_save_accessed":false,
    })).unwrap()).unwrap();
    println!("Retained native hell replay artifact: {}", output.display());
    assert!(cases.len() >= 9 && identities.len() >= 9 && kinds.len() >= 3);
    assert!(traced_identities.len() >= 3 && traced_kinds.len() >= 3);
    assert!(
        all_matched,
        "retained native comparison failed; see {}",
        output.display()
    );
}

#[test]
fn forge_and_drop_share_the_lottery_with_explicit_source_inputs() {
    use nioh3_domain::equipment_generation::{
        DropAffixContext, DropPromotion, EffectEnvironment, GenerationError,
    };

    let resource =
        nioh3_data::load_effect_resource_for_file_version(&data_root(), (2, 0, 2, 0)).unwrap();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let generator = EquipmentGenerator::new(&resource, &index);
    let state = PlayerState {
        type_class: 3,
        progress: index.playthrough_progress(3).unwrap(),
    };
    let forged = generator.prepare_forge(0x8D5B, 3, state).unwrap();
    // Retained PC v2.02 blacksmith record, captured at the forge call shown
    // in V082_LIVE_CHARACTER_EQUIPMENT_RESEARCH_20260926.md.
    let capture = unhex(include_str!("fixtures/equipment_forged_v202.hex").trim());
    let rules =
        nioh3_domain::equipment::EquipmentRules::new(&index, &resource.item, std::iter::empty());
    let audit = rules.audit(&capture);
    assert!(audit.natural(), "{audit:?}");
    let seed = u16::from_le_bytes(capture[0x22..0x24].try_into().unwrap());
    let effects = |record: &[u8]| -> Vec<_> {
        record[0x34..]
            .as_chunks::<0x18>()
            .0
            .iter()
            .filter_map(|entry| {
                let id = u32::from_le_bytes(entry[4..8].try_into().unwrap());
                (id != EMPTY_ENTRY).then_some((
                    id,
                    u32::from_le_bytes(entry[8..12].try_into().unwrap()),
                    entry[0xc],
                ))
            })
            .collect()
    };
    let mut matched_profiles = Vec::new();
    for type_class in 1..=5 {
        let candidate = generator
            .prepare_forge(
                0x8D5B,
                3,
                PlayerState {
                    type_class,
                    progress: index.playthrough_progress(type_class).unwrap(),
                },
            )
            .unwrap();
        let built = candidate
            .build_record(&candidate.generate(seed), seed, 175, 0)
            .unwrap();
        if effects(&built) == effects(&capture) {
            matched_profiles.push(type_class);
        }
    }
    assert_eq!(matched_profiles, vec![1, 2, 3, 4, 5]);
    let reward = generator.prepare(0x8D5B, 3, state).unwrap();
    let drop = |promotion| {
        generator
            .prepare_drop(
                0x8D5B,
                3,
                state,
                DropAffixContext {
                    area_selector: 0,
                    environment: EffectEnvironment::Standard,
                    promotion,
                },
            )
            .unwrap()
    };
    let default_drop = drop(DropPromotion::RarityDefault);
    let no_promotion = drop(DropPromotion::Override(0));
    let guaranteed_promotion = drop(DropPromotion::Override(10_000));
    assert_eq!(
        DropPromotion::from_native_flags(5, 2_000, None),
        Some(DropPromotion::Override(2_000))
    );
    assert_eq!(DropPromotion::from_native_flags(1, 0, None), None);
    assert_eq!(
        DropPromotion::from_native_flags(3, 0, Some(1.5)),
        Some(DropPromotion::Adjusted {
            add_source_bonus: true,
            playthrough_multiplier: 1.5,
        })
    );
    let mut threshold_changes = 0;
    for seed in 0..128 {
        assert_eq!(default_drop.generate(seed), reward.generate(seed));
        assert_eq!(forged.generate(seed), reward.generate(seed));
        let ordinary = no_promotion.generate(seed);
        let promoted = guaranteed_promotion.generate(seed);
        assert!(ordinary.iter().all(|entry| entry.flags & 4 == 0));
        threshold_changes += usize::from(ordinary != promoted);
    }
    assert!(threshold_changes > 0);
    // Original RVA 0x1114750, rarity 3 equipment, flag 3 with multiplier
    // 1.5: (1 + 10) * 1.5 * 100 = 1650 before the RNG draw.
    let adjusted = drop(DropPromotion::from_native_flags(3, 2_000, Some(1.5)).unwrap());
    let native_threshold = drop(DropPromotion::Override(1_650));
    for seed in 0..128 {
        assert_eq!(adjusted.generate(seed), native_threshold.generate(seed));
    }
    assert!(matches!(
        generator.prepare_forge(31705, 3, state),
        Err(GenerationError::NotForgeable(31705))
    ));
    assert!(matches!(
        generator.prepare(1642, 3, state),
        Err(GenerationError::RestrictedSkillPool(1642))
    ));
}

#[test]
fn traced_drop_source_shapes_replay_retained_drop_records() {
    use std::collections::BTreeMap;

    use nioh3_domain::equipment_generation::{DropAffixContext, DropPromotion, EffectEnvironment};

    let resource =
        nioh3_data::load_effect_resource_for_file_version(&data_root(), (2, 0, 2, 0)).unwrap();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let generator = EquipmentGenerator::new(&resource, &index);
    let captures: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/equipment_natural_v202.json")).unwrap();
    let mut by_source = BTreeMap::<&str, (usize, usize, usize)>::new();
    let mut comparisons = Vec::new();
    for row in captures["records"].as_array().unwrap() {
        let source = row["source"].as_str().unwrap();
        let record = unhex(row["record"].as_str().unwrap());
        if record[0x1A] & 0x10 != 0 {
            continue;
        }
        let word = |offset| u16::from_le_bytes(record[offset..offset + 2].try_into().unwrap());
        let item_id = word(0);
        let seed = word(0x22);
        let rarity = record[0x30];
        let mut default_matches = Vec::new();
        let mut override_matches = Vec::new();
        for difficulty in 1..=5 {
            let state = PlayerState {
                type_class: difficulty,
                progress: index.playthrough_progress(difficulty).unwrap(),
            };
            for promotion in [
                DropPromotion::RarityDefault,
                DropPromotion::Override(2_000),
                DropPromotion::Override(10_000),
            ] {
                let prepared = generator
                    .prepare_drop(
                        item_id,
                        rarity,
                        state,
                        DropAffixContext {
                            area_selector: 0,
                            environment: EffectEnvironment::Standard,
                            promotion,
                        },
                    )
                    .unwrap();
                let built = prepared
                    .build_record(&prepared.generate(seed), seed, word(8), word(0xA))
                    .unwrap();
                let matches = (0..7).all(|slot| {
                    let at = 0x34 + slot * 0x18;
                    built[at + 4..at + 0x0D] == record[at + 4..at + 0x0D]
                        && built[at + 0x0D] & 0x3F == record[at + 0x0D] & 0x3F
                        && built[at + 0x0E] & 7 == record[at + 0x0E] & 7
                });
                if matches {
                    match promotion {
                        DropPromotion::RarityDefault => default_matches.push(difficulty),
                        DropPromotion::Override(threshold) => {
                            override_matches.push((difficulty, threshold))
                        }
                        DropPromotion::Adjusted { .. } => unreachable!(),
                    }
                }
            }
        }
        let counts = by_source.entry(source).or_default();
        counts.0 += 1;
        counts.1 += usize::from(!default_matches.is_empty());
        counts.2 += usize::from(default_matches.is_empty() && !override_matches.is_empty());
        comparisons.push(serde_json::json!({
            "source": source, "item_id": item_id, "seed": seed,
            "default_difficulty_matches": default_matches, "override_difficulty_matches": override_matches,
        }));
    }
    if let Some(path) = std::env::var_os("NIOH3_EQUIPMENT_ROUTE_EVIDENCE") {
        let evidence = PathBuf::from(path);
        std::fs::create_dir_all(&evidence).unwrap();
        std::fs::write(evidence.join("DROP_REPLAY.json"), serde_json::to_vec_pretty(&serde_json::json!({
            "game_version": "2.0.2.0",
            "claim": "Matching reconstructed inputs prove a replay. A missing match cannot identify original context or invalidate a record.",
            "counts_by_source_total_default_override_only": by_source,
            "comparisons": comparisons,
        })).unwrap()).unwrap();
    }
    println!("Retained drop profiles (total, default, override only): {by_source:?}");
    assert_eq!(comparisons.len(), 99);
    assert_eq!(by_source["normal1"], (5, 5, 0));
    assert_eq!(by_source["hell3"], (20, 20, 0));
    assert_eq!(by_source["hell1"], (45, 37, 4));
    assert_eq!(by_source["hell2"], (28, 21, 1));
}

#[test]
fn retained_three_playthrough_drop_records_match_the_native_grace_preference_path() {
    use nioh3_domain::equipment_generation::{
        DropAffixContext, DropGracePreference, DropPromotion, EffectEnvironment,
    };

    let resource =
        nioh3_data::load_effect_resource_for_file_version(&data_root(), (2, 0, 2, 0)).unwrap();
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let generator = EquipmentGenerator::new(&resource, &index);
    let captures: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/equipment_natural_v202.json")).unwrap();
    let player = PlayerState {
        type_class: 3,
        progress: index.playthrough_progress(3).unwrap(),
    };
    // This preference and threshold reproduce all ten retained records. The
    // fixture does not retain the historical player preference or exact stat.
    let preference = DropGracePreference {
        effect_id: 18412,
        threshold: 1500,
    };
    for (item, seed, override_promotion) in [
        (19447, 1214, false),
        (39996, 5430, false),
        (26616, 18338, false),
        (62755, 34500, false),
        (20629, 64500, false),
        (6927, 43177, false),
        (39862, 26671, true),
        (58910, 10859, false),
        (58011, 28331, true),
        (424, 55668, false),
    ] {
        let word =
            |record: &[u8], at: usize| u16::from_le_bytes(record[at..at + 2].try_into().unwrap());
        let native = captures["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| unhex(row["record"].as_str().unwrap()))
            .find(|record| word(record, 0) == item && word(record, 0x22) == seed)
            .unwrap();
        let context = DropAffixContext {
            area_selector: 0,
            environment: EffectEnvironment::Standard,
            promotion: if override_promotion {
                DropPromotion::Override(10_000)
            } else {
                DropPromotion::RarityDefault
            },
        };
        let matches = |prepared: nioh3_domain::equipment_generation::PreparedItem<'_, '_>| {
            let entries = prepared.generate(seed);
            let built = prepared
                .build_record(&entries, seed, word(&native, 8), word(&native, 10))
                .unwrap();
            (0..7).all(|slot| {
                let at = 0x34 + slot * 0x18;
                built[at + 4..at + 0x0D] == native[at + 4..at + 0x0D]
                    && built[at + 0x0D] & 0x3F == native[at + 0x0D] & 0x3F
                    && built[at + 0x0E] & 7 == native[at + 0x0E] & 7
            })
        };
        assert!(
            matches(
                generator
                    .prepare_drop_with_grace_preference(
                        item,
                        native[0x30],
                        player,
                        context,
                        preference
                    )
                    .unwrap(),
            ),
            "item {item}, seed {seed}"
        );
        assert!(
            !matches(
                generator
                    .prepare_drop(item, native[0x30], player, context)
                    .unwrap()
            ),
            "ignoring the preference must break replay for item {item}, seed {seed}"
        );
    }
}

#[test]
fn generated_records_match_the_game_byte_for_byte() {
    let resource = nioh3_data::load_effect_resource_for_file_version(&data_root(), (2, 0, 2, 0))
        .expect("v2.02 resource");
    let index = EffectTableIndex::from_resource(&resource).unwrap();
    let generator = EquipmentGenerator::new(&resource, &index);
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/equipment_generation_v202.json");
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let cases = doc["cases"].as_array().unwrap();
    assert!(cases.len() >= 900);
    let mut wiped = 0;
    let mut soul_cores = 0;
    for case in cases {
        let number = |key: &str| case[key].as_u64().unwrap();
        let progress: Vec<u32> = case["progress"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_u64().unwrap() as u32)
            .collect();
        let state = PlayerState {
            type_class: number("type_class") as u8,
            progress: [progress[0], progress[1], progress[2], progress[3]],
        };
        let item = number("item") as u16;
        let rarity = number("rarity") as u8;
        let seed = number("seed") as u16;
        let prepared = generator.prepare(item, rarity, state).unwrap();
        let entries = prepared.generate(seed);
        let record = prepared
            .build_record(
                &entries,
                seed,
                number("level") as u16,
                number("plus") as u16,
            )
            .unwrap();
        let game = unhex(case["record"].as_str().unwrap());
        assert_eq!(
            record.as_slice(),
            game.as_slice(),
            "item {item:#x} rarity {rarity} seed {seed:#x} state {state:?}"
        );
        if entries.iter().all(|entry| entry.effect_id == EMPTY_ENTRY) {
            wiped += 1;
        }
        if resource
            .item
            .rows
            .chunks(resource.item.row_size)
            .any(|row| u16::from_le_bytes([row[0x152], row[0x153]]) == item && row[0x182] == 9)
        {
            soul_cores += 1;
        }
    }
    // The fixture covers items the game empties and soul cores.
    assert!(wiped > 0, "no emptied item in the fixture");
    assert!(soul_cores > 0, "no soul core in the fixture");
}
