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
        check_reason(
            &audit_case(equipment, &dual, "unverified"),
            "unverified",
            "multiple_stars",
        )?;
    }
    let mut forged_third_star = case(5).to_vec();
    forged_third_star[0x34 + 14] |= 4;
    let audit = audit_case(equipment, &forged_third_star, "unnatural");
    check_reason(&audit, "findings", "multiple_stars")?;
    check_reason(&audit, "findings", "star_flag_mismatch")?;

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
    check_reason(
        &audit_case(equipment, &triple, "unnatural"),
        "findings",
        "multiple_stars",
    )?;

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
