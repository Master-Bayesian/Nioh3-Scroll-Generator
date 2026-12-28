//! The supplied masked Appendix C records stay outside the repository.
use super::{long, word, Equipment};
use serde_json::Value;

pub(super) fn load_cases() -> Result<Option<Vec<Vec<u8>>>, String> {
    let Some(path) = std::env::var_os("NIOH3_PC3_MASKED_APPENDIX") else {
        return Ok(None);
    };
    let input = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let (_, appendix) = input
        .split_once("### Masked record bytes")
        .ok_or("missing appendix")?;
    let cases: Vec<_> = appendix
        .split("```")
        .nth(1)
        .ok_or("missing fixture block")?
        .lines()
        .filter_map(|line| line.split_once("  "))
        .map(|(index, bytes)| {
            let index = index.parse::<usize>().map_err(|error| error.to_string())?;
            let bytes = bytes.as_bytes().as_chunks::<2>();
            if !bytes.1.is_empty() {
                return Err("odd hex length".into());
            }
            let bytes = bytes
                .0
                .iter()
                .map(|pair| {
                    let hex = std::str::from_utf8(pair).map_err(|error| error.to_string())?;
                    u8::from_str_radix(hex, 16).map_err(|error| error.to_string())
                })
                .collect::<Result<Vec<_>, String>>()?;
            assert!(matches!(bytes.len(), 232 | 240));
            assert_eq!(bytes[0x1C..0x28], [0; 12]);
            Ok((index, bytes))
        })
        .collect::<Result<_, String>>()?;
    assert_eq!(cases.len(), 90);
    Ok(Some(
        cases
            .into_iter()
            .enumerate()
            .map(|(position, (index, bytes))| {
                assert_eq!(position + 1, index);
                bytes
            })
            .collect(),
    ))
}

fn audit_case(equipment: &'static Equipment, record: &[u8], expected: &str) -> Value {
    let audit = equipment.audit(record, false);
    assert_eq!(
        audit["verdict"],
        expected,
        "item {:04x}: {audit}",
        word(record, 0)
    );
    audit
}

#[test]
fn installed_appendix_c_lifecycle() -> Result<(), String> {
    let Some(cases) = load_cases()? else {
        return Ok(());
    };
    let exe = crate::pc30001_test_input::game().ok_or("installed PC3 game required")?;
    let equipment = Box::leak(Box::new(Equipment::load(&exe)?));
    let case = |index: usize| cases[index - 1].as_slice();

    let authored = [
        (3, 0xA192),
        (4, 0xDE35),
        (15, 0xE48F),
        (17, 0xE66B),
        (21, 0xFA87),
        (22, 0x9AB8),
        (23, 0xF40C),
        (24, 0x0A71),
        (25, 0x1793),
        (26, 0xC31A),
        (27, 0x27A4),
        (28, 0xE654),
        (29, 0x1701),
        (30, 0x6D17),
        (31, 0xB790),
        (32, 0xE44C),
        (33, 0xF377),
        (34, 0xE865),
        (35, 0x8116),
        (36, 0xF273),
        (37, 0x9053),
        (38, 0xC1E8),
    ];
    for (index, key) in authored {
        let record = case(index);
        audit_case(equipment, record, "natural");
        let row = equipment
            .r
            .authored_rewards
            .iter()
            .find(|row| row.key == key)
            .ok_or("missing authored row")?;
        let template = equipment.r.item(word(record, 0))?;
        let grade = nioh3_pc30001::equipment_rules::Grade::new(record[0x30])?;
        assert_eq!(row.declared().count(), 4);
        assert_eq!((row.seed, row.branch, row.hell_choice), (0, 1, 0));
        for declared in row.declared() {
            let at = record[0x34..0xDC]
                .as_chunks::<24>()
                .0
                .iter()
                .position(|slot| long(slot, 4) == declared.id && slot[12] == declared.roll)
                .ok_or("missing authored tuple")?
                * 24
                + 0x34;
            let mut changed = record.to_vec();
            let roll = if declared.roll == 100 {
                99
            } else {
                declared.roll + 1
            };
            changed[at + 12] = roll;
            let normalized = equipment.r.normalize_slot(
                word(&changed, at + 4),
                roll,
                grade.value_level(word(record, 6)),
                false,
                nioh3_pc30001::equipment_rules::secondary(template),
            )?;
            changed[at + 8..at + 12].copy_from_slice(&normalized.value.to_le_bytes());
            assert_ne!(
                equipment.audit(&changed, false)["verdict"],
                "natural",
                "case {index}, tuple {at}"
            );

            let mut changed = record.to_vec();
            changed[at] ^= 1;
            check_reason(
                &audit_case(equipment, &changed, "unnatural"),
                "findings",
                "replaced_effect",
            )?;
            let mut changed = record.to_vec();
            changed[at + 8] ^= 1;
            check_reason(
                &audit_case(equipment, &changed, "unnatural"),
                "findings",
                "value_not_natural",
            )?;
        }

        // The materializer sets the marker on both declared and template-added slots.
        for (slot, entry) in record[0x34..0xDC].as_chunks::<24>().0.iter().enumerate() {
            if long(entry, 4) == u32::MAX {
                continue;
            }
            let at = 0x34 + slot * 24;
            let mut changed = record.to_vec();
            changed[at + 14] ^= 0x04;
            let audit = audit_case(equipment, &changed, "unnatural");
            let finding = serde_json::json!({ "code": "star_flag_mismatch", "slot": slot });
            assert!(
                audit["findings"]
                    .as_array()
                    .is_some_and(|findings| findings.contains(&finding)),
                "case {index}, slot {slot}: {audit}"
            );
        }
    }

    for i in [5, 6, 7, 8, 9, 10, 20, 68, 69] {
        audit_case(equipment, case(i), "natural");
    }
    for (index, expected) in [(6, 20), (7, 20), (8, 21), (9, 20)] {
        let record = case(index);
        assert_eq!(long(record, 0x34 + 8), expected);
        for value in [19u32, 22] {
            let mut changed = record.to_vec();
            changed[0x3C..0x40].copy_from_slice(&value.to_le_bytes());
            check_reason(
                &audit_case(equipment, &changed, "unnatural"),
                "findings",
                "value_not_natural",
            )?;
        }
    }

    assert_mixed_lane_rejected(equipment, case(8))?;

    let mut core = case(10).to_vec();
    core[0x19] &= !4;
    audit_case(equipment, &core, "natural");
    core[0x19] |= 4;
    core[0x0E] = 1;
    check_reason(
        &audit_case(equipment, &core, "unnatural"),
        "findings",
        "invalid_defiled_state",
    )?;
    let mut accessory = case(31).to_vec();
    accessory[0x19] |= 4;
    check_reason(
        &audit_case(equipment, &accessory, "unnatural"),
        "findings",
        "invalid_defiled_state",
    )?;
    let mut gear = case(12).to_vec();
    gear[0x19] |= 4;
    check_reason(
        &audit_case(equipment, &gear, "unverified"),
        "unverified",
        "defiled_state_unverified",
    )?;

    for index in [5, 8, 20, 68, 69] {
        let mut dual = case(index).to_vec();
        dual[0x0C..0x0E].fill(0);
        let audit = audit_case(equipment, &dual, "unnatural");
        assert_eq!(audit["natural"], false);
        assert_eq!(
            audit["findings"],
            serde_json::json!([{ "code": "soul_core_two_stars_without_reroll" }])
        );
        assert_eq!(audit["unverified"], serde_json::json!([]));
    }
    let mut forged_third_star = case(5).to_vec();
    forged_third_star[0x34 + 14] |= 4;
    let audit = audit_case(equipment, &forged_third_star, "unnatural");
    check_reason(&audit, "findings", "soul_core_stars_exceed_limit")?;
    check_reason(&audit, "findings", "star_flag_mismatch")?;
    assert!(
        !audit["findings"]
            .as_array()
            .is_some_and(|list| list.iter().any(|f| f["code"] == "multiple_stars")),
        "Soul Core cap violation must not emit equipment multiple_stars: {audit}"
    );

    let mut triple = case(5).to_vec();
    let item = equipment
        .rules()
        .item(word(&triple, 0))
        .ok_or("missing Core template")?;
    let existing = triple[0x34..0xDC].as_chunks::<24>().0;
    let third = equipment
        .rules()
        .random_pool(item, 5)
        .into_iter()
        .find(|candidate| {
            equipment.r.effect(candidate.effect_id).is_ok_and(|row| {
                row[0x20] & 8 != 0
                    && existing.iter().all(|slot| {
                        long(slot, 4) != u32::from(candidate.effect_id)
                            && word(slot, 0) != word(row, 2)
                    })
            })
        })
        .ok_or("missing a distinct table star for the third-star control")?;
    let level = word(&triple, 6);
    let random = &mut triple[0x34 + 2 * 24..0x34 + 5 * 24];
    let third_slot = random
        .as_chunks_mut::<24>()
        .0
        .iter_mut()
        .find(|slot| slot[14] & 4 == 0)
        .ok_or("missing unstarred Core random slot")?;
    third_slot[4..8].copy_from_slice(&u32::from(third.effect_id).to_le_bytes());
    third_slot[14] |= 4;
    equipment
        .r
        .normalize_slot(third.effect_id, 100, level, false, false)?
        .apply(third_slot);
    let triple_audit = audit_case(equipment, &triple, "unnatural");
    check_reason(&triple_audit, "findings", "soul_core_stars_exceed_limit")?;
    assert!(
        !triple_audit["findings"]
            .as_array()
            .is_some_and(|list| list.iter().any(|f| f["code"] == "multiple_stars")),
        "Soul Core 3-star violation must not emit equipment multiple_stars: {triple_audit}"
    );

    let mut wrong_forged_value = case(1).to_vec();
    wrong_forged_value[0x3C] ^= 1;
    check_reason(
        &audit_case(equipment, &wrong_forged_value, "unnatural"),
        "findings",
        "value_not_natural",
    )?;

    let mut without_extra_lock = case(12).to_vec();
    without_extra_lock[0x34 + 24 + 13] &= !0x40;
    check_reason(
        &audit_case(equipment, &without_extra_lock, "unnatural"),
        "findings",
        "effect_count",
    )?;
    let mut without_set = case(1).to_vec();
    without_set[0x34 + 4 * 24 + 4..0x34 + 4 * 24 + 8].fill(0xFF);
    check_reason(
        &audit_case(equipment, &without_set, "unnatural"),
        "findings",
        "missing_set",
    )?;

    let contradictions = [
        18, 39, 40, 41, 43, 51, 56, 57, 60, 61, 62, 64, 66, 67, 70, 71, 72, 74, 75, 77, 78, 79, 81,
        82, 83, 84, 85,
    ];
    let mut counts = [0; 3];
    for (index, record) in cases.iter().enumerate() {
        let index = index + 1;
        if contradictions.contains(&index) {
            let audit = audit_case(equipment, record, "unnatural");
            check_reason(&audit, "findings", "replaced_effect")?;
            counts[2] += 1;
        } else if authored.iter().any(|(case, _)| *case == index)
            || [5, 6, 7, 8, 9, 10, 20, 68, 69].contains(&index)
        {
            audit_case(equipment, record, "natural");
            counts[0] += 1;
        } else {
            let actual = equipment.audit(record, false);
            assert_eq!(actual["verdict"], "unverified", "case {index}: {actual}");
            counts[1] += 1;
        }
    }
    assert_eq!(counts, [31, 32, 27]);
    Ok(())
}

fn check_reason(audit: &Value, list: &str, code: &str) -> Result<(), String> {
    assert!(
        audit[list]
            .as_array()
            .ok_or("missing findings")?
            .iter()
            .any(|finding| finding["code"] == code),
        "missing {code}: {audit}"
    );
    Ok(())
}

fn assert_mixed_lane_rejected(
    equipment: &'static Equipment,
    original: &[u8],
) -> Result<(), String> {
    let item = equipment
        .rules()
        .item(word(original, 0))
        .ok_or("missing Core template")?;
    let stored = word(original, 6);
    let grade = nioh3_pc30001::equipment_rules::Grade::new(original[0x30])?;
    for candidate in equipment.rules().random_pool(item, grade.get()) {
        let id = candidate.effect_id;
        let row = equipment.r.effect(id)?;
        for roll in [80, 90, 100] {
            let birth = equipment.r.normalize_slot(id, roll, stored, false, false)?;
            let improved =
                equipment
                    .r
                    .normalize_slot(id, roll, grade.value_level(stored), false, false)?;
            if birth.value == improved.value {
                continue;
            }
            for index in 2..5 {
                let at = 0x34 + 24 * index;
                let mut changed = original.to_vec();
                let entry = &mut changed[at..at + 24];
                entry[4..8].copy_from_slice(&u32::from(id).to_le_bytes());
                entry[14] = u8::from(row[0x20] & 8 != 0) * 4;
                let slot = <&mut [u8; 24]>::try_from(entry).map_err(|_| "invalid fixture slot")?;
                improved.apply(slot);
                if equipment.audit(&changed, false)["verdict"] != "natural" {
                    continue;
                }
                changed[at + 8..at + 12].copy_from_slice(&birth.value.to_le_bytes());
                check_reason(
                    &audit_case(equipment, &changed, "unnatural"),
                    "findings",
                    "value_not_natural",
                )?;
                return Ok(());
            }
        }
    }
    Err("no eligible mixed-lane control with a second level-sensitive affix".into())
}

#[test]
fn installed_fresh_r5_armor_and_core() -> Result<(), String> {
    use nioh3_domain::equipment_generation::PlayerState;
    use serde_json::json;

    let Some(exe) = crate::pc30001_test_input::game() else {
        return Ok(());
    };
    let equipment = Box::leak(Box::new(Equipment::load(&exe)?));
    let player = PlayerState {
        type_class: 4,
        progress: [9999; 4],
    };
    for (id, count) in [(0xDA62, 7), (0xD7A6, 5)] {
        let data = equipment
            .projected(&json!({"item_id": id, "rarity": 5}), player)
            .map_err(|error| format!("{error:?}"))?;
        let generator = equipment.generator(&data);
        let prepared = generator
            .prepare(id, 5, player)
            .map_err(|error| format!("{error:?}"))?;
        let mut record = prepared
            .build_record(&prepared.generate(42), 42, 189, 0)
            .map_err(|error| format!("{error:?}"))?;
        equipment.normalize(&mut record, 189, 5)?;
        assert_eq!(
            record[0x34..0xDC]
                .as_chunks::<24>()
                .0
                .iter()
                .filter(|slot| long(*slot, 4) != u32::MAX)
                .count(),
            count
        );
        if id == 0xD7A6 {
            assert_eq!(word(&record, 0x38), 0x89CB);
            assert_eq!(long(&record, 0x3C), 20);
        }
        audit_case(equipment, &record, "natural");
    }
    Ok(())
}

#[test]
fn installed_goki_core_r3_endpoints_diagnostics_and_role_guards() -> Result<(), String> {
    let Some(exe) = crate::pc30001_test_input::game() else {
        return Ok(());
    };
    let equipment = Box::leak(Box::new(Equipment::load(&exe)?));
    let goki = 55206u16; // 0xD7A6
    let template = equipment.r.item(goki)?;
    assert_eq!(template[0x182], 9);

    // Verify exact table values for 11841 (0x2E41) and 19171 (0x4AE3) at rolls 80/99/100.
    for (effect_id, expected_group, expected_cat, expected_vals) in [
        (
            11841u16,
            0xCFECu16,
            3u8,
            [(80u8, 113i32), (99, 123), (100, 124)],
        ),
        (
            19171u16,
            0x4DCBu16,
            31u8,
            [(80u8, 160i32), (99, 179), (100, 180)],
        ),
    ] {
        let row = equipment.r.effect(effect_id)?;
        assert_eq!(word(row, 2), expected_group);
        for (roll, expected_value) in expected_vals {
            let norm = equipment
                .r
                .normalize_slot(effect_id, roll, 180, false, false)?;
            assert_eq!(norm.category, expected_cat);
            assert_eq!(norm.value, expected_value);
            // +0/+15 and familiarity invariance on soul core R3
            let fam = equipment
                .r
                .normalize_slot(effect_id, roll, 180, true, false)?;
            assert_eq!(fam.value, expected_value);
        }
        let values = equipment.values(effect_id, Some(goki), 3, 180, false)?;
        assert!(!values.is_empty());
        let (Some(first), Some(last)) = (values.first(), values.last()) else {
            return Err(format!("expected non-empty values for effect {effect_id}"));
        };
        assert_eq!(first.value, expected_vals[0].1);
        assert_eq!(last.value, expected_vals[2].1);
        assert_eq!(last.roll_max, 100);
    }

    // Build a clean R3 Goki core record carrying 11841 (slot 2) and 19171 (slot 3) at roll 100.
    let mut core = [0u8; 240];
    core[..2].copy_from_slice(&goki.to_le_bytes());
    core[6..8].copy_from_slice(&180u16.to_le_bytes());
    core[8..10].copy_from_slice(&180u16.to_le_bytes());
    core[48] = 3;
    for slot in core[52..220].as_chunks_mut::<24>().0 {
        slot[4..8].fill(0xFF);
    }
    let place =
        |rec: &mut [u8; 240], idx: usize, id: u16, roll: u8, level: u16| -> Result<(), String> {
            let at = 52 + idx * 24;
            let row = equipment.r.effect(id)?;
            let norm = equipment.r.normalize_slot(id, roll, level, false, false)?;
            rec[at + 4..at + 8].copy_from_slice(&u32::from(id).to_le_bytes());
            rec[at + 14] = u8::from(row[0x20] & 8 != 0) * 4;
            let entry =
                <&mut [u8; 24]>::try_from(&mut rec[at..at + 24]).map_err(|err| err.to_string())?;
            norm.apply(entry);
            Ok(())
        };
    place(&mut core, 0, word(template, 0x158), 100, 180)?;
    place(&mut core, 1, word(template, 0x15A), 100, 180)?;
    place(&mut core, 2, 11841, 100, 180)?;
    place(&mut core, 3, 19171, 100, 180)?;

    // Mutate roll 100 -> 99 alone (keep cached max value 180) on slot 3: must emit
    // value_not_natural with diagnostic lane, roll=99, expected_value=179.
    let mut bad_roll = core;
    bad_roll[52 + 3 * 24 + 12] = 99;
    let audit = equipment.audit(&bad_roll, false);
    let find_slot = |list: &str, code: &str, slot: u64| -> Option<Value> {
        audit[list]
            .as_array()?
            .iter()
            .find(|f| f["code"] == code && f["slot"] == slot)
            .cloned()
    };
    let diag = find_slot("findings", "value_not_natural", 3)
        .or_else(|| find_slot("unverified", "value_not_natural", 3))
        .ok_or_else(|| format!("missing value_not_natural on slot 3: {audit}"))?;
    assert_eq!(diag["roll"], 99);
    assert_eq!(diag["expected_value"], 179);
    assert_eq!(diag["familiarity_mismatch"], false);
    assert_eq!(diag["out_of_range"], false);
    assert!(diag["lane"].as_str().is_some());

    // Mutate bit 0x10 alone on slot 3: must flag value_not_natural.
    let mut bad_fam = core;
    bad_fam[52 + 3 * 24 + 14] |= 0x10;
    let mut repair: nioh3_save::character::EquipmentPatch = serde_json::from_value(
        serde_json::json!({"effects":[{"index":3,"effect_id":19171,"value":180,"roll":100}]}),
    )
    .map_err(|e| e.to_string())?;
    equipment
        .patch(&bad_fam, &mut repair)
        .map_err(|e| e.to_string())?;
    let fixed =
        nioh3_save::character::patch_equipment(&bad_fam, &repair).map_err(|e| e.to_string())?;
    assert_eq!(fixed[52 + 3 * 24 + 14] & 0x10, 0);
    assert_eq!(fixed[52 + 3 * 24 + 12], 100);
    let fam_audit = equipment.audit(&bad_fam, false);
    assert!(
        fam_audit["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .chain(fam_audit["unverified"].as_array().into_iter().flatten())
            .any(|f| f["code"] == "value_not_natural" && f["slot"] == 3),
        "{fam_audit}"
    );

    // Mutate category alone on slot 3: must emit replaced_effect.
    let mut bad_cat = core;
    bad_cat[52 + 3 * 24 + 13] ^= 1;
    let cat_audit = equipment.audit(&bad_cat, false);
    check_reason(&cat_audit, "findings", "replaced_effect")?;

    // Unrelated 0x59D0C0 lock anomaly (+0x0E |= 0x08), PC 2.02 residue (+2/+3/+15/upper +16),
    // and Shura bit 30 (0x4000_0000) must produce NO role_marker_mismatch or multiple_graces.
    let mut noisy = core;
    noisy[52 + 14] |= 0x08;
    noisy[52 + 2] = 0x8C;
    noisy[52 + 3] = 0x3F;
    noisy[52 + 15] = 0xAA;
    noisy[52 + 18] = 0x80;
    noisy[52 + 19] = 0x3F;
    noisy[0x18..0x1C].copy_from_slice(&0x4000_0000u32.to_le_bytes());
    let noisy_audit = equipment.audit(&noisy, false);
    for list in ["findings", "unverified"] {
        for entry in noisy_audit[list].as_array().into_iter().flatten() {
            assert_ne!(entry["code"], "role_marker_mismatch", "{noisy_audit}");
            assert_ne!(entry["code"], "multiple_graces", "{noisy_audit}");
        }
    }

    // Storehouse unresolved tail 0xFFFF_0000 must NOT emit role_marker_mismatch.
    let mut storehouse = [0u8; 0xE8];
    storehouse.copy_from_slice(&core[..0xE8]);
    let tail_at = 52 + 6 * 24;
    storehouse[tail_at..tail_at + 24].fill(0);
    storehouse[tail_at + 4..tail_at + 8].copy_from_slice(&0xFFFF_0000u32.to_le_bytes());
    let sh_audit = equipment.audit(&storehouse, false);
    for list in ["findings", "unverified"] {
        for entry in sh_audit[list].as_array().into_iter().flatten() {
            if entry["slot"] == 6 {
                assert_ne!(entry["code"], "role_marker_mismatch", "{sh_audit}");
            }
        }
    }

    // Stale empty slot role marker emits role_marker_mismatch.
    let mut stale_empty = core;
    stale_empty[52 + 6 * 24 + 14] = 0x02;
    let stale_audit = equipment.audit(&stale_empty, false);
    assert!(
        stale_audit["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|f| f["code"] == "role_marker_mismatch"
                && f["slot"] == 6
                && f["expected"] == 0
                && f["actual"] == 2),
        "{stale_audit}"
    );

    // Two actual Grace IDs (even unmarked!) emit multiple_graces.
    let mut armor = [0u8; 240];
    let armor_id = 0x8d5bu16;
    let armor_tpl = equipment.r.item(armor_id)?;
    armor[..2].copy_from_slice(&armor_id.to_le_bytes());
    armor[6..8].copy_from_slice(&200u16.to_le_bytes());
    armor[8..10].copy_from_slice(&200u16.to_le_bytes());
    armor[48] = 5;
    for slot in armor[52..220].as_chunks_mut::<24>().0 {
        slot[4..8].fill(0xFF);
    }
    let place_armor =
        |rec: &mut [u8; 240], idx: usize, id: u16, role_byte: u8| -> Result<(), String> {
            let at = 52 + idx * 24;
            let norm = equipment.r.normalize_slot(
                id,
                100,
                210,
                false,
                nioh3_pc30001::equipment_rules::secondary(armor_tpl),
            )?;
            rec[at + 4..at + 8].copy_from_slice(&u32::from(id).to_le_bytes());
            rec[at + 14] = role_byte;
            let entry =
                <&mut [u8; 24]>::try_from(&mut rec[at..at + 24]).map_err(|err| err.to_string())?;
            norm.apply(entry);
            Ok(())
        };
    place_armor(&mut armor, 0, 0xEDDE, 0x00)?; // unmarked Grace!
    place_armor(&mut armor, 1, 0x29AF, 0x00)?; // second unmarked Grace!
    let mg_audit = equipment.audit(&armor, false);
    check_reason(&mg_audit, "findings", "multiple_graces")?;
    check_reason(&mg_audit, "findings", "role_marker_mismatch")?;
    let mg = mg_audit["findings"]
        .as_array()
        .and_then(|findings| findings.iter().find(|f| f["code"] == "multiple_graces"))
        .ok_or_else(|| format!("missing multiple_graces finding: {mg_audit}"))?;
    assert_eq!(mg["slots"], serde_json::json!([0, 1]));

    // Fixed-level (bit 21 = 0x0020_0000) equipment uses value level 0.
    let mut fixed = [0u8; 240];
    fixed[..2].copy_from_slice(&armor_id.to_le_bytes());
    fixed[6..8].copy_from_slice(&200u16.to_le_bytes());
    fixed[48] = 5;
    fixed[0x18..0x1C].copy_from_slice(&0x0020_0000u32.to_le_bytes());
    let lv0 = super::lifecycle::birth_value_level(
        armor_tpl[0x182],
        200,
        0x0020_0000,
        nioh3_pc30001::equipment_rules::Grade::new(5)?,
    );
    assert_eq!(lv0, 0);
    Ok(())
}

const FIVE: &str = "crucible_r5_purification_five_affixes";

#[test]
fn purification_finalizer_never_waives_another_finding() {
    use super::lifecycle::Purification;
    use nioh3_domain::equipment::{Finding, RecordAudit};
    for candidate in [Purification::Ineligible, Purification::FiveAffixCandidate] {
        for replayed in [false, true] {
            for extra in [false, true] {
                for hard in [false, true] {
                    let mut audit = RecordAudit::default();
                    audit.unverified.push(Finding::CrucibleR5FiveEffectWindow);
                    if extra {
                        audit.unverified.push(Finding::UnverifiedRoute);
                    }
                    if hard {
                        audit.findings.push(Finding::MissingGrace);
                    }
                    let expected = candidate == Purification::FiveAffixCandidate
                        && !replayed
                        && !extra
                        && !hard;
                    assert_eq!(
                        candidate.finalize(&mut audit, replayed) == Purification::Compatible,
                        expected
                    );
                    assert_eq!(audit.natural(), expected);
                    assert_eq!(
                        audit
                            .unverified
                            .contains(&Finding::CrucibleR5FiveEffectWindow),
                        !expected
                    );
                }
            }
        }
    }
}

#[test]
fn purification_appendix_delta_is_only_case_eleven() -> Result<(), String> {
    let Some(cases) = load_cases()? else {
        return Ok(());
    };
    let exe = crate::pc30001_test_input::game().ok_or("installed PC3 game required")?;
    let e = Box::leak(Box::new(Equipment::load(&exe)?));
    let mut changed = Vec::new();
    for (i, row) in cases.iter().enumerate() {
        let prior = super::lifecycle::adjudicate_detailed(e, row).0;
        let final_audit = super::lifecycle::adjudicate(e, row);
        assert_eq!(prior.roles, final_audit.roles);
        let result = e.audit(row, false);
        assert_eq!(result["verdict"], final_audit.verdict());
        if final_audit.verdict() != prior.verdict() {
            changed.push(i + 1);
            assert_eq!(prior.verdict(), "unverified");
            assert!(final_audit.natural());
            assert_eq!(result["info"], serde_json::json!([{"code":FIVE}]));
            assert_eq!(result["affixes_replayed"], false);
        }
    }
    assert_eq!(changed, [11]);
    Ok(())
}

#[test]
fn purification_requires_clean_shape_and_known_acquisition() -> Result<(), String> {
    use serde_json::json;
    let Some(exe) = crate::pc30001_test_input::game() else {
        return Ok(());
    };
    let e = Box::leak(Box::new(Equipment::load(&exe)?));
    let mut record = [0u8; 240];
    for (offset, value) in [(0, 0x98d8u16), (6, 188), (8, 149), (10, 38), (16, 0x99af)] {
        record[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    record[0x18..0x1c].copy_from_slice(&0x0012_0081u32.to_le_bytes());
    record[0x30] = 5;
    for entry in record[0x34..0xdc].as_chunks_mut::<24>().0 {
        entry[4..8].fill(0xff);
    }
    for (i, (id, group, value, roll, d, flags)) in [
        (0xe9b1u32, 0xaf2cu16, 80u32, 93, 3, 0),
        (0x6503, 0x4843, 132, 94, 0x85, 4),
        (0x5737, 0x2d91, 6, 99, 0x94, 0),
        (0xff4d, 0xbf9, 18, 99, 5, 0),
        (0x71f6, 0x186c, 0, 0, 12, 2),
    ]
    .into_iter()
    .enumerate()
    {
        let slot = &mut record[0x34 + 24 * i..][..24];
        slot[..2].copy_from_slice(&group.to_le_bytes());
        slot[4..8].copy_from_slice(&id.to_le_bytes());
        slot[8..12].copy_from_slice(&value.to_le_bytes());
        slot[12..15].copy_from_slice(&[roll, d, flags]);
    }
    let clean = audit_case(e, &record, "natural");
    assert_eq!(clean["info"], json!([{"code":FIVE}]));
    assert_eq!(clean["findings"], json!([]));
    assert_eq!(clean["unverified"], json!([]));
    let no_note = |v: Value| {
        assert!(
            !v["info"]
                .as_array()
                .is_some_and(|a| a.iter().any(|n| n["code"] == FIVE)),
            "{v}"
        )
    };
    let replay = e.audit(&record, true);
    assert_eq!(replay["verdict"], "unverified");
    no_note(replay);
    for offset in [0x3c, 0x34, 0x10, 0x5a, 0xa2] {
        let mut bad = record;
        bad[offset] ^= if offset == 0x5a { 4 } else { 1 };
        no_note(audit_case(e, &bad, "unnatural"));
    }
    for src in [0x94, 0x64] {
        let mut bad = record;
        bad.copy_within(src..src + 24, 0x4c);
        no_note(audit_case(e, &bad, "unnatural"));
    }
    let mut pending = record;
    pending[0x18..0x1c].copy_from_slice(
        &(long(&record, 0x18) | nioh3_domain::equipment::DEFILED_RECORD_FLAG).to_le_bytes(),
    );
    no_note(audit_case(e, &pending, "unverified"));
    for (offset, mask) in [
        (0x1a, 0x10),
        (0x30, 1),
        (0x19, 1),
        (0x41, 64),
        (0xb9, 64),
        (0xac, 1),
        (0xba, 2),
        (0x12, 1),
    ] {
        let mut bad = record;
        bad[offset] ^= mask;
        no_note(e.audit(&bad, false));
    }
    for template in [64913u16, 0x8d5b] {
        let mut control = record;
        control[..2].copy_from_slice(&template.to_le_bytes());
        no_note(e.audit(&control, false));
    }
    let mut six = record;
    six.copy_within(0x64..0x7c, 0xac);
    no_note(e.audit(&six, false));
    let mut reordered = record;
    reordered[0x34..0x4c].copy_from_slice(&record[0x94..0xac]);
    reordered[0x94..0xac].copy_from_slice(&record[0x34..0x4c]);
    assert_eq!(audit_case(e, &reordered, "natural")["info"], clean["info"]);
    let mut hole = record;
    hole.copy_within(0x64..0x7c, 0xac);
    hole[0x64..0x7c].copy_from_slice(&record[0xac..0xc4]);
    no_note(e.audit(&hole, false));
    let mut tail = record;
    tail[0xb0..0xb4].copy_from_slice(&0xffff0000u32.to_le_bytes());
    no_note(e.audit(&tail[..232], false));
    let mut patch: nioh3_save::character::EquipmentPatch =
        serde_json::from_value(json!({"favorite":false})).map_err(|e| e.to_string())?;
    e.patch(&record, &mut patch).map_err(|e| e.to_string())?;
    let edited =
        nioh3_save::character::patch_equipment(&record, &patch).map_err(|e| e.to_string())?;
    assert_eq!(audit_case(e, &edited, "natural")["info"], clean["info"]);
    Ok(())
}

#[test]
fn purified_crucible_r5_weapons_preserve_r4_only_grace_at_roll_zero() -> Result<(), String> {
    use serde_json::json;
    let Some(exe) = crate::pc30001_test_input::game() else {
        return Ok(());
    };
    let e = Box::leak(Box::new(Equipment::load(&exe)?));

    // Verify template innates on both reported weapons:
    // 0xED80 (Yamatai Sword / 邪马台国之剑) and 0x98D8 (Grudge Sword & Shield / 怨嗟剑盾)
    // both carry one innate effect (0xFDAA / 0xFB3A) that Hell conversion overwrites.
    let yamatai = e.r.item(0xED80)?;
    let grudge = e.r.item(0x98D8)?;
    assert_eq!(nioh3_pc30001::equipment_rules::innate(yamatai), [0xFDAA, 0]);
    assert_eq!(nioh3_pc30001::equipment_rules::innate(grudge), [0xFB3A, 0]);

    let build_purified_weapon = |item_id: u16, grace_id: u16| -> Result<[u8; 240], String> {
        let mut record = [0u8; 240];
        let level = 182u16;
        let plus = 31u16;
        let hell_skill = *e
            .hell_skills(item_id, level)
            .first()
            .ok_or_else(|| format!("missing hell skill for {item_id:#06x}"))?;
        for (offset, value) in [
            (0usize, item_id),
            (6, level),
            (8, level),
            (10, plus),
            (16, hell_skill),
        ] {
            record[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
        // Crucible flag (bit 20 = 0x10_0000), not forged, not defiled.
        record[0x18..0x1C].copy_from_slice(&0x0010_0000u32.to_le_bytes());
        record[0x30] = 5;
        for entry in record[0x34..0xDC].as_chunks_mut::<24>().0 {
            entry[4..8].fill(0xFF);
        }
        let item = e
            .rules()
            .item(item_id)
            .ok_or_else(|| format!("missing rules item {item_id:#06x}"))?;
        let hell_id = *e
            .rules()
            .hell_pool(item)
            .first()
            .ok_or_else(|| format!("missing hell pool for {item_id:#06x}"))?;
        let mut chosen_groups = vec![word(e.r.effect(hell_id)?, 2)];
        let mut random_ids = Vec::new();
        for cand in e.rules().random_pool(item, 5) {
            if cand.star {
                continue;
            }
            let row = e.r.effect(cand.effect_id)?;
            if row[0x20] & 8 != 0 {
                continue;
            }
            let group = word(row, 2);
            if chosen_groups.contains(&group) {
                continue;
            }
            // Keep category distinct as well so no category limit can collide.
            let cat = word(e.r.group(group)?, 36) & 63;
            let same_cat = chosen_groups
                .iter()
                .any(|&g| e.r.group(g).is_ok_and(|gr| (word(gr, 36) & 63) == cat));
            if same_cat {
                continue;
            }
            chosen_groups.push(group);
            random_ids.push(cand.effect_id);
            if random_ids.len() == 3 {
                break;
            }
        }
        assert_eq!(random_ids.len(), 3);
        let value_level = nioh3_pc30001::equipment_rules::Grade::new(5)?.value_level(level);
        let place =
            |rec: &mut [u8; 240], idx: usize, id: u16, roll: u8, flags: u8| -> Result<(), String> {
                let at = 0x34 + idx * 24;
                let norm = e.r.normalize_slot(id, roll, value_level, false, false)?;
                rec[at + 4..at + 8].copy_from_slice(&u32::from(id).to_le_bytes());
                rec[at + 14] = flags;
                let entry = <&mut [u8; 24]>::try_from(&mut rec[at..at + 24])
                    .map_err(|err| err.to_string())?;
                norm.apply(entry);
                Ok(())
            };
        place(&mut record, 0, hell_id, 95, 0)?;
        for (i, id) in random_ids.into_iter().enumerate() {
            place(&mut record, i + 1, id, 95, 0)?;
        }
        place(&mut record, 4, grace_id, 0, 2)?;
        Ok(record)
    };

    // 0xB24F (Grace of Jurojin / 寿老人的恩宠) is R4-only (r5_weight == 0.0) and preserved
    // across ManualDefile (bit 30) -> ShuraPurify at roll 0.
    for item_id in [0xED80u16, 0x98D8] {
        let record = build_purified_weapon(item_id, 0xB24F)?;
        let audit = audit_case(e, &record, "natural");
        assert_eq!(audit["findings"], json!([]));
        assert_eq!(audit["unverified"], json!([]));
        assert_eq!(audit["info"], json!([{"code": FIVE}]));
        assert_eq!(
            super::lifecycle::adjudicate(e, &record).roles.get(4),
            Some(&Some(nioh3_domain::equipment::SlotRole::Grace))
        );
    }

    // Negative controls on 0xED80 + 0xB24F:
    let base = build_purified_weapon(0xED80, 0xB24F)?;

    // 1. Non-zero non-temper roll on R4-only Grace must fail NotInPool.
    let mut bad_roll = base;
    bad_roll[0x34 + 4 * 24 + 12] = 50;
    check_reason(
        &audit_case(e, &bad_roll, "unnatural"),
        "findings",
        "not_in_pool",
    )?;

    // 2. Forged flag disables Shura-purified R4 Grace path.
    let mut forged = base;
    forged[0x19] |= 0x01;
    check_reason(
        &audit_case(e, &forged, "unnatural"),
        "findings",
        "not_in_pool",
    )?;

    // 3. Active defilement flag disables Shura-purified R4 Grace path.
    let mut defiled = base;
    defiled[0x19] |= 0x04;
    check_reason(
        &audit_case(e, &defiled, "unnatural"),
        "findings",
        "not_in_pool",
    )?;

    // 4. Unmarked Grace role byte fails role_marker_mismatch and not_in_pool.
    let mut unmarked = base;
    unmarked[0x34 + 4 * 24 + 14] = 0;
    let unmarked_audit = audit_case(e, &unmarked, "unnatural");
    check_reason(&unmarked_audit, "findings", "role_marker_mismatch")?;
    check_reason(&unmarked_audit, "findings", "not_in_pool")?;

    // 5. Star-marked Grace fails star_flag_mismatch and not_in_pool.
    let mut starred = base;
    starred[0x34 + 4 * 24 + 14] |= 4;
    let starred_audit = audit_case(e, &starred, "unnatural");
    check_reason(&starred_audit, "findings", "star_flag_mismatch")?;
    check_reason(&starred_audit, "findings", "not_in_pool")?;

    // 6. Hell-excluded Grace (0x4EEF Jizo Bosatsu) stays rejected on Crucible weapons.
    let excluded = build_purified_weapon(0xED80, 0x4EEF)?;
    check_reason(
        &audit_case(e, &excluded, "unnatural"),
        "findings",
        "not_in_pool",
    )?;

    // 7. Non-Grace in slot 5 (0 Graces) fails missing_grace and gets no FIVE advisory.
    let mut no_grace = base;
    no_grace[0x34 + 4 * 24 + 4..0x34 + 4 * 24 + 8].fill(0xFF);
    no_grace[0x34 + 4 * 24 + 14] = 0;
    let no_grace_audit = audit_case(e, &no_grace, "unnatural");
    check_reason(&no_grace_audit, "findings", "missing_grace")?;

    // 8. Replayed acquisition stays unverified (no FIVE advisory).
    let replay = e.audit(&base, true);
    assert_eq!(replay["verdict"], "unverified");
    assert!(!replay["info"]
        .as_array()
        .is_some_and(|a| a.iter().any(|n| n["code"] == FIVE)));

    // 9. Non-Crucible 5-affix weapon and set weapon controls must fail and never receive FIVE.
    let mut non_crucible = base;
    non_crucible[0x1A] &= !0x10;
    non_crucible[0x10..0x12].fill(0);
    let non_crucible_audit = audit_case(e, &non_crucible, "unnatural");
    check_reason(&non_crucible_audit, "findings", "effect_count")?;
    assert!(!non_crucible_audit["info"]
        .as_array()
        .is_some_and(|a| a.iter().any(|n| n["code"] == FIVE)));

    let mut set_weapon = base;
    set_weapon[..2].copy_from_slice(&64913u16.to_le_bytes());
    let set_audit = audit_case(e, &set_weapon, "unnatural");
    assert!(!set_audit["info"]
        .as_array()
        .is_some_and(|a| a.iter().any(|n| n["code"] == FIVE)));

    Ok(())
}

#[test]
fn soul_core_r0_r1_r2_star_legality_parity() -> Result<(), String> {
    let Some(exe) = crate::pc30001_test_input::game() else {
        return Ok(());
    };
    let e = Box::leak(Box::new(Equipment::load(&exe)?));
    const CORE_ID: u16 = 0xD7A6;
    const LEVEL: u16 = 100;
    let tpl = e.r.item(CORE_ID)?;
    let innates = nioh3_pc30001::equipment_rules::innate(tpl);
    let item = e.rules().item(CORE_ID).ok_or("core rules item")?;
    let mut used_groups = vec![
        word(e.r.effect(innates[0])?, 2),
        word(e.r.effect(innates[1])?, 2),
    ];
    let mut used_cats: Vec<u16> = used_groups
        .iter()
        .map(|&g| e.r.group(g).map(|r| word(r, 36) & 63))
        .collect::<Result<_, _>>()?;
    let mut pick_r2_star = || -> Result<u16, String> {
        for cand in e.rules().random_pool(item, 2) {
            let row = e.r.effect(cand.effect_id)?;
            if row[0x20] & 8 == 0 || long(row, 0x1C) & 0x200 != 0 {
                continue;
            }
            let g = word(row, 2);
            let c = word(e.r.group(g)?, 36) & 63;
            if used_groups.contains(&g) || used_cats.contains(&c) {
                continue;
            }
            used_groups.push(g);
            used_cats.push(c);
            return Ok(cand.effect_id);
        }
        Err("missing R2 star effect".into())
    };
    let r2_star_a = pick_r2_star()?;
    let r2_star_b = pick_r2_star()?;

    let build_core = |rarity: u8,
                      reroll_count: u16,
                      slots: &[(u16, u8, bool, bool)]|
     -> Result<[u8; 240], String> {
        let mut rec = [0u8; 240];
        rec[..2].copy_from_slice(&CORE_ID.to_le_bytes());
        rec[6..8].copy_from_slice(&LEVEL.to_le_bytes());
        rec[8..10].copy_from_slice(&LEVEL.to_le_bytes());
        rec[0x0C..0x0E].copy_from_slice(&reroll_count.to_le_bytes());
        rec[0x18..0x1C].copy_from_slice(&0x0000_0080u32.to_le_bytes());
        rec[0x30] = rarity;
        for entry in rec[0x34..0xDC].as_chunks_mut::<24>().0 {
            entry[4..8].fill(0xFF);
        }
        let grade = nioh3_pc30001::equipment_rules::Grade::new(rarity)?;
        for (idx, &(eff_id, roll, fixed, star)) in slots.iter().enumerate() {
            let slot = &mut rec[0x34 + 24 * idx..][..24];
            let norm =
                e.r.normalize_slot(eff_id, roll, grade.value_level(LEVEL), false, false)?;
            slot[..2].copy_from_slice(&norm.group.to_le_bytes());
            slot[4..8].copy_from_slice(&u32::from(eff_id).to_le_bytes());
            slot[8..12].copy_from_slice(&(norm.value as u32).to_le_bytes());
            slot[12] = roll;
            slot[13] = (norm.category & 0x3F) | if fixed { 0x40 } else { 0 };
            slot[14] = if star { 4 } else { 0 };
        }
        Ok(rec)
    };

    use nioh3_domain::equipment_generation::{EffectEnvironment, PlayerState, SoulCoreReplacement};
    let generator = e.soul_generator();
    let player = PlayerState {
        type_class: 4,
        progress: [9999; 4],
    };
    let corrupt = build_core(
        2,
        1,
        &[
            (r2_star_b, 65, false, false),
            (innates[1], 65, true, false),
            (r2_star_a, 65, false, true),
        ],
    )?;
    let menu = generator
        .shrine_menu(&corrupt, player, &[])
        .ok_or("shrine")?;
    assert_eq!(
        menu.editable,
        1 << 2,
        "innate positions cannot be replaced even if their markers were edited"
    );

    // 1. R0 and R1 reject any star even with reroll_count > 0.
    let r0_star = build_core(0, 1, &[(innates[0], 15, true, true)])?;
    check_reason(
        &audit_case(e, &r0_star, "unnatural"),
        "findings",
        "star_below_rarity",
    )?;
    let r1_star = build_core(
        1,
        1,
        &[(innates[0], 40, true, false), (innates[1], 40, true, true)],
    )?;
    check_reason(
        &audit_case(e, &r1_star, "unnatural"),
        "findings",
        "star_below_rarity",
    )?;

    // 2. R2 1-star with word(record, 0x0C) == 0 is rejected (StarBelowRarity).
    let r2_fresh_star = build_core(
        2,
        0,
        &[
            (innates[0], 65, true, false),
            (innates[1], 65, true, false),
            (r2_star_a, 65, false, true),
        ],
    )?;
    check_reason(
        &audit_case(e, &r2_fresh_star, "unnatural"),
        "findings",
        "star_below_rarity",
    )?;

    // 3. R2 1-star with word(record, 0x0C) > 0 + valid shrine_offer(2) is accepted (ShrineCoreReroll -> natural).
    let r2_tempered_star = build_core(
        2,
        1,
        &[
            (innates[0], 65, true, false),
            (innates[1], 65, true, false),
            (r2_star_a, 65, false, true),
        ],
    )?;
    let request = SoulCoreReplacement {
        record: &r2_tempered_star,
        player,
        slot: 2,
        environment: EffectEnvironment::Standard,
        unlocked_groups: &[],
    };
    let expected = generator
        .soul_core_replacement_offers(request)
        .ok_or("R2 offers")?;
    assert!(!expected.is_empty());
    let menu = generator
        .shrine_menu(&r2_tempered_star, player, &[])
        .ok_or("R2 menu")?;
    let ids = std::array::from_fn(|i| long(&r2_tempered_star, 56 + 24 * i) as u16);
    assert_eq!(menu.star_limit, 1);
    assert_eq!(menu.held_stars, 4);
    assert_eq!(menu.offers(&ids, 4, 2, 1), expected);
    assert!(menu.offers(&ids, 4, 0, 1).is_empty());
    assert!(menu.offers(&ids, 4, 1, 1).is_empty());
    let ordinary = e
        .rules()
        .random_pool(item, 2)
        .into_iter()
        .map(|cand| cand.effect_id)
        .find(|id| !innates.contains(id) && e.r.effect(*id).is_ok_and(|r| long(r, 0x20) & 8 == 0))
        .ok_or("ordinary offer")?;
    let edited = build_core(
        2,
        1,
        &[
            (innates[0], 65, true, false),
            (innates[1], 65, true, false),
            (ordinary, 65, false, true),
        ],
    )?;
    let menu = generator
        .shrine_menu(&edited, player, &[])
        .ok_or("edited menu")?;
    assert_eq!(menu.editable, 4);
    assert_eq!(
        menu.held_stars, 0,
        "a stray star flag is not an achieved target"
    );
    for (grade, limit) in [(0, 0), (1, 0), (2, 1), (3, 2), (4, 2), (5, 2)] {
        let core = build_core(grade, 0, &[(innates[0], 65, true, false)])?;
        let menu = generator
            .shrine_menu(&core, player, &[])
            .ok_or("grade menu")?;
        assert_eq!(menu.star_limit, limit);
        if limit == 0 {
            assert!(menu.stars.is_empty());
        }
    }
    let r2_ok = audit_case(e, &r2_tempered_star, "natural");
    assert_eq!(r2_ok["findings"], serde_json::json!([]));
    assert_eq!(r2_ok["unverified"], serde_json::json!([]));

    // 4. R2 2-star with word(record, 0x0C) > 0 is rejected (SoulCoreStarsExceedLimit; only slot[2] is temperable).
    let r2_two_stars = build_core(
        2,
        5,
        &[
            (innates[0], 65, true, false),
            (innates[1], 65, true, false),
            (r2_star_a, 65, false, true),
            (r2_star_b, 65, false, true),
        ],
    )?;
    let r2_two_audit = audit_case(e, &r2_two_stars, "unnatural");
    check_reason(&r2_two_audit, "findings", "soul_core_stars_exceed_limit")?;
    assert!(
        !r2_two_audit["findings"]
            .as_array()
            .is_some_and(|list| list.iter().any(|f| f["code"] == "multiple_stars")),
        "R2 2-star Soul Core must not emit equipment multiple_stars: {r2_two_audit}"
    );

    // 5. R3 2-star with word(record, 0x0C) == 0 is strictly rejected as unnatural
    //    with the singular root-cause finding `soul_core_two_stars_without_reroll`.
    let r3_two_stars_zero_rc = build_core(
        3,
        0,
        &[
            (innates[0], 80, true, false),
            (innates[1], 80, true, false),
            (r2_star_a, 80, false, true),
            (r2_star_b, 80, false, true),
        ],
    )?;
    let r3_zero_audit = audit_case(e, &r3_two_stars_zero_rc, "unnatural");
    assert_eq!(r3_zero_audit["natural"], false);
    assert_eq!(
        r3_zero_audit["findings"],
        serde_json::json!([{ "code": "soul_core_two_stars_without_reroll" }])
    );
    assert_eq!(r3_zero_audit["unverified"], serde_json::json!([]));
    Ok(())
}

#[test]
fn soul_core_two_star_strict_policy_contract_and_crafting_parity() -> Result<(), String> {
    use serde_json::json;

    let Some(exe) = crate::pc30001_test_input::game() else {
        return Ok(());
    };
    let e = Box::leak(Box::new(Equipment::load(&exe)?));
    let contracts_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts");
    let base_contract = crate::Contract::load(&contracts_dir)?;
    let mut pc3_contract = crate::Contract::load(&contracts_dir)?;
    pc3_contract.enable_pc30001()?;
    assert_eq!(
        pc3_contract.digest(),
        "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    );

    let validate_audit_contract = |audit: &Value| {
        let wrap = |audit_payload: Value| {
            json!({
                "protocol": 1,
                "id": "sc-audit",
                "ok": true,
                "result": {
                    "equipment_add": {
                        "operation_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
                        "plan_digest": "a".repeat(64),
                        "state": "dispatched_unverified",
                        "process_id": 42,
                        "slot_index": 7,
                        "error": null,
                        "preview": {
                            "slot_index": 7, "item_id": 0xD7A6, "appearance_id": 0xD7A6,
                            "quantity": 1, "level": 189, "level_before_forge": 189, "plus": 0,
                            "familiarity": 0, "inventory_key": 1, "seed": 7, "rarity": 5,
                            "effects": [], "audit": audit_payload
                        }
                    }
                }
            })
        };
        assert!(
            pc3_contract.response_valid(&wrap(audit.clone())),
            "PC3 contract rejected audit response: {audit}"
        );
        // Also validate the frozen base schema (strict additionalProperties: false on findings/unverified).
        let base_audit = json!({
            "natural": audit["natural"],
            "verdict": audit["verdict"],
            "findings": audit["findings"],
            "unverified": audit["unverified"],
        });
        assert!(
            base_contract.response_valid(&wrap(base_audit)),
            "Frozen base protected-response.schema.json rejected audit findings: {audit}"
        );
    };

    const CORE_ID: u16 = 0xD7A6;
    const LEVEL_R5: u16 = 189;
    const LEVEL_R2: u16 = 100;
    let tpl = e.r.item(CORE_ID)?;
    let innates = nioh3_pc30001::equipment_rules::innate(tpl);
    let item = e.rules().item(CORE_ID).ok_or("core rules item")?;

    let pick_distinct = |rarity: u8, want_star: bool, count: usize| -> Result<Vec<u16>, String> {
        let mut used_groups = vec![
            word(e.r.effect(innates[0])?, 2),
            word(e.r.effect(innates[1])?, 2),
        ];
        let mut used_cats: Vec<u16> = used_groups
            .iter()
            .map(|&g| e.r.group(g).map(|r| word(r, 36) & 63))
            .collect::<Result<_, _>>()?;
        let mut picked = Vec::new();
        for cand in e.rules().random_pool(item, rarity) {
            let row = e.r.effect(cand.effect_id)?;
            let is_star = row[0x20] & 8 != 0;
            if is_star != want_star || long(row, 0x1C) & 0x200 != 0 {
                continue;
            }
            let g = word(row, 2);
            let c = word(e.r.group(g)?, 36) & 63;
            if used_groups.contains(&g) || used_cats.contains(&c) {
                continue;
            }
            used_groups.push(g);
            used_cats.push(c);
            picked.push(cand.effect_id);
            if picked.len() == count {
                return Ok(picked);
            }
        }
        Err(format!(
            "missing {count} soul core effects (rarity={rarity}, star={want_star})"
        ))
    };

    let r5_stars = pick_distinct(5, true, 3)?;
    let r5_plains = {
        // Ensure plain effects don't collide with any picked r5_stars either.
        let mut used_groups: Vec<u16> = [innates[0], innates[1]]
            .into_iter()
            .chain(r5_stars.iter().copied())
            .map(|id| e.r.effect(id).map(|r| word(r, 2)))
            .collect::<Result<_, _>>()?;
        let mut used_cats: Vec<u16> = used_groups
            .iter()
            .map(|&g| e.r.group(g).map(|r| word(r, 36) & 63))
            .collect::<Result<_, _>>()?;
        let mut picked = Vec::new();
        for cand in e.rules().random_pool(item, 5) {
            let row = e.r.effect(cand.effect_id)?;
            if row[0x20] & 8 != 0 || long(row, 0x1C) & 0x200 != 0 {
                continue;
            }
            let g = word(row, 2);
            let c = word(e.r.group(g)?, 36) & 63;
            if used_groups.contains(&g) || used_cats.contains(&c) {
                continue;
            }
            used_groups.push(g);
            used_cats.push(c);
            picked.push(cand.effect_id);
            if picked.len() == 2 {
                break;
            }
        }
        assert_eq!(picked.len(), 2);
        picked
    };
    let r2_stars = pick_distinct(2, true, 2)?;

    let max_val = |effect_id: u16, rarity: u8, level: u16| -> Result<u32, String> {
        let vals = e.values(effect_id, Some(CORE_ID), rarity, level, false)?;
        let top = vals.last().ok_or("missing legal value")?;
        Ok(top.value as u32)
    };

    let craft = |rarity: u8, level: u16, slots: &[(u16, bool)]| -> Result<Vec<u8>, String> {
        let mut effects = Vec::new();
        for (index, &(effect_id, star)) in slots.iter().enumerate() {
            effects.push(json!({
                "index": index,
                "effect_id": effect_id,
                "value": max_val(effect_id, rarity, level)?,
                "star": star,
            }));
        }
        let params = json!({
            "item_id": CORE_ID,
            "rarity": rarity,
            "level": level,
            "plus": 0,
            "hell": false,
            "effects": effects,
        });
        let new =
            crate::equipment_rules::new_equipment_for(std::path::Path::new("."), &params, Some(e))
                .map_err(|err| err.to_string())?;
        nioh3_save::character::build_equipment_record(&[0u8; 240], &new, 0x101, 0x202)
            .map_err(|err| err.to_string())
    };

    // 1. Crafted R5 2-star Soul Core -> +0x0C == 1 and audits natural (0 findings, 0 unverified).
    let r5_two_star = craft(
        5,
        LEVEL_R5,
        &[
            (innates[0], false),
            (innates[1], false),
            (r5_stars[0], true),
            (r5_stars[1], true),
            (r5_plains[0], false),
        ],
    )?;
    assert_eq!(word(&r5_two_star, 0x0C), 1);
    let r5_two_audit = audit_case(e, &r5_two_star, "natural");
    assert_eq!(r5_two_audit["natural"], true);
    assert_eq!(r5_two_audit["findings"], json!([]));
    assert_eq!(r5_two_audit["unverified"], json!([]));
    validate_audit_contract(&r5_two_audit);

    // 2. External R5 2-star Soul Core with word(record, 0x0C) == 0 -> unnatural,
    //    singular finding `soul_core_two_stars_without_reroll`, unverified == [], valid under frozen schema.
    let mut external_zero_rc = r5_two_star.clone();
    external_zero_rc[0x0C..0x0E].fill(0);
    let zero_rc_audit = audit_case(e, &external_zero_rc, "unnatural");
    assert_eq!(zero_rc_audit["natural"], false);
    assert_eq!(
        zero_rc_audit["findings"],
        json!([{ "code": "soul_core_two_stars_without_reroll" }])
    );
    assert_eq!(zero_rc_audit["unverified"], json!([]));
    validate_audit_contract(&zero_rc_audit);

    // 3. R5 3-star Soul Core -> +0x0C == 0 (not a Shrine-legal state), unnatural with
    //    `soul_core_stars_exceed_limit` (NOT `multiple_stars`), valid under frozen schema.
    let r5_three_star = craft(
        5,
        LEVEL_R5,
        &[
            (innates[0], false),
            (innates[1], false),
            (r5_stars[0], true),
            (r5_stars[1], true),
            (r5_stars[2], true),
        ],
    )?;
    assert_eq!(word(&r5_three_star, 0x0C), 0);
    let r5_three_audit = audit_case(e, &r5_three_star, "unnatural");
    check_reason(&r5_three_audit, "findings", "soul_core_stars_exceed_limit")?;
    assert!(!r5_three_audit["findings"]
        .as_array()
        .is_some_and(|list| list.iter().any(|f| f["code"] == "multiple_stars")));
    validate_audit_contract(&r5_three_audit);

    // 4. R2 2-star Soul Core -> unnatural with `soul_core_stars_exceed_limit` (NOT `multiple_stars`).
    let mut r2_two_star = craft(
        2,
        LEVEL_R2,
        &[
            (innates[0], false),
            (innates[1], false),
            (r2_stars[0], true),
            (r2_stars[1], true),
        ],
    )?;
    r2_two_star[0x0C..0x0E].copy_from_slice(&1u16.to_le_bytes());
    let r2_two_audit = audit_case(e, &r2_two_star, "unnatural");
    check_reason(&r2_two_audit, "findings", "soul_core_stars_exceed_limit")?;
    assert!(!r2_two_audit["findings"]
        .as_array()
        .is_some_and(|list| list.iter().any(|f| f["code"] == "multiple_stars")));
    validate_audit_contract(&r2_two_audit);

    // 5. Crafted R2 1-star Soul Core -> +0x0C == 1 and audits natural.
    let r2_one_star = craft(
        2,
        LEVEL_R2,
        &[
            (innates[0], false),
            (innates[1], false),
            (r2_stars[0], true),
        ],
    )?;
    assert_eq!(word(&r2_one_star, 0x0C), 1);
    let r2_one_audit = audit_case(e, &r2_one_star, "natural");
    assert_eq!(r2_one_audit["natural"], true);
    assert_eq!(r2_one_audit["findings"], json!([]));
    assert_eq!(r2_one_audit["unverified"], json!([]));
    validate_audit_contract(&r2_one_audit);

    // 6. Crafted R5 1-star Soul Core -> +0x0C == 0 and audits natural.
    let r5_one_star = craft(
        5,
        LEVEL_R5,
        &[
            (innates[0], false),
            (innates[1], false),
            (r5_stars[0], true),
            (r5_plains[0], false),
            (r5_plains[1], false),
        ],
    )?;
    assert_eq!(word(&r5_one_star, 0x0C), 0);
    let r5_one_audit = audit_case(e, &r5_one_star, "natural");
    assert_eq!(r5_one_audit["natural"], true);
    assert_eq!(r5_one_audit["findings"], json!([]));
    assert_eq!(r5_one_audit["unverified"], json!([]));
    validate_audit_contract(&r5_one_audit);
    Ok(())
}
