#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;
use nioh3_save::{user_layout::PC30001_REVISION, USER_SAVE_BYTES, USER_SAVE_MAGIC};
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

pub(super) fn fixture() -> Vec<u8> {
    let mut buf = vec![0u8; USER_SAVE_BYTES];
    buf[..6].copy_from_slice(USER_SAVE_MAGIC);
    for (offset, n) in [
        (8, PC30001_REVISION),
        (0x15c, PC30001_REVISION),
        (0x14, 0x0110_0001),
        (0x18, 0x158),
        (0x1c, 0x90_0058),
        (0x36e4be, 0xad86_91ab),
        (0x36e4c2, 4),
        (0x36e4c6, 201),
        (0x36e4ca, 0x7bf6_f8b4),
        (0x36e4ce, 8),
        (0x36e4d2, 9999),
    ] {
        put(&mut buf, offset, n);
    }
    for (off, tag, len) in [
        (0x176f6e, 0xd73a_7c7f, 92800),
        (0x18d9fa, 0xfe422a50, 4000 * 232),
        (0x270306, 0x938a_61dd, 600000),
        (0x302ad2, 0xe255_e585, 348000),
        (0x357a3e, 0x7e3d_5d38, 92800),
    ] {
        put(&mut buf, off - 12, tag);
        put(&mut buf, off - 8, len + 4);
        put(&mut buf, off - 4, len);
    }

    // Join the framed arrays with the synthetic progress group. Real PC 3
    // writes consult the active pointers and the physical Prepared bank.
    put(&mut buf, 0x190, 0x1111_0001);
    put(&mut buf, 0x194, 0x176f6e - 12 - 0x198);
    let mut cursor = 0x36e4d2 + 8;
    let mut array = |tag: u32, count: u32, rows: &[u8]| {
        put(&mut buf, cursor, tag);
        put(&mut buf, cursor + 4, rows.len() as u32 + 4);
        put(&mut buf, cursor + 8, count);
        buf[cursor + 12..cursor + 12 + rows.len()].copy_from_slice(rows);
        cursor += 12 + rows.len();
    };
    array(0xbbfb81a6, 200 * 232, &vec![0; 200 * 232]);
    let mut style = [255u8; 80];
    put(&mut style, 0, 0x54b78304);
    put(&mut style, 4, 72);
    put(&mut style, 8, 17);
    array(0x6b52db66, 2, &style.repeat(2));
    let mut core = [255u8; 12];
    put(&mut core, 0, 0x36bfe4b6);
    put(&mut core, 4, 4);
    array(0xab0e9943, 10, &core.repeat(10));
    let mut at = 0x73_d515;
    put(&mut buf, cursor, 0x1111_0002);
    put(&mut buf, cursor + 4, (at - cursor - 8) as u32);
    put(&mut buf, at, 0xa6c2d359);
    put(&mut buf, at + 4, 1);
    buf[at + 8] = 3;
    at += 9;
    for key in [0xd35eeef8, 0xcee5fd21, 0xb687d380] {
        put(&mut buf, at, key);
        put(&mut buf, at + 4, 36);
        put(&mut buf, at + 8, 8);
        put(&mut buf, at + 24, 9999);
        at += 44;
    }
    for (i, kind) in [0xe604, 0x1e82, 0x516d, 0xdd82, 0xd523]
        .into_iter()
        .enumerate()
    {
        let at = 0x176f6e + i * 232;
        put(&mut buf, at, kind);
        put(&mut buf, at + 0x28, i as u32 + 1);
        put(&mut buf, at + 24, 0x0280_0002);
        put(
            &mut buf,
            at + 32,
            if kind == 0xd523 { 0x3000_002a } else { 42 },
        );
        for (j, v) in [
            (15, 2),
            (6, 180),
            (8, 180),
            (16, 170),
            (18, 170),
            (48, 4),
            (49, 4),
        ] {
            buf[at + j] = v
        }
        for j in 0..7 {
            put(&mut buf, at + 56 + j * 24, u32::MAX)
        }
    }
    nioh3_save::patch_user_checksum(&mut buf).unwrap();
    buf
}

#[test]
fn duplicate_scroll_low_words_still_block_append_before_staging() {
    let mut plain = fixture();
    assert_eq!(
        nioh3_save::transform::scroll_destinations(&plain, 1).unwrap(),
        vec![5]
    );
    for index in 0..2 {
        let at = 0x176f6e + index * RECORD_BYTES;
        put(&mut plain, at + 0x28, 0);
        put(&mut plain, at + 0x2c, index as u32);
    }
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    assert!(matches!(
        nioh3_save::transform::scroll_destinations(&plain, 1),
        Err(nioh3_save::SaveReadError::AppendOnlyRepairRequired)
    ));
}

fn check_prediction_install_boundary(pc: &mut Installed, source: &SaveInventory, save: &Path) {
    use nioh3_save::transform::{InstallRequest, SaveTransformHost};
    for (seed, grade) in [
        (981_716_930, 5),
        (897_778_371, 4),
        (897_778_563, 4),
        (897_778_777, 4),
    ] {
        let result = pc
            .preview_result(&json!({"seed":seed,"playthrough":5,"revision":2,
            "rarity":grade,"level":190,"calamity_extra":true}))
            .unwrap();
        let tx = &result["transfer"];
        let data = &result["candidate"];
        let (record, _) = pc.install(source, tx, 450, u32::MAX).unwrap();
        let live = pc.materialize_for_live(source, tx, 450, u32::MAX).unwrap();
        assert_eq!(
            unhex(live["installation_record_hex"].as_str().unwrap()).unwrap(),
            record
        );
        assert_eq!(record[0x30], grade);
        assert_eq!(&record[0xc..0xe], &[0, 0]);
        assert_eq!(record[0x1b] & 9, 0);
        assert_eq!(crate::pc30001::long(&record, 0x20), seed);
        let mut stage = record;
        Installed::write_effects(&mut stage, &tx["stage_one_effects"]).unwrap();
        assert_eq!(stage, record);
        let mut forged = tx.clone();
        if grade == 5 {
            let first = &data["first_clear"]["effects"];
            assert_eq!(crate::pc30001::long(&record, 0x38 + 2 * 24), 4949);
            assert_eq!(first[2]["effect_id"], 44634);
            assert_eq!(
                data["revision_prediction"]["effects"][5]["effect_id"],
                15994
            );
            assert_eq!(crate::pc30001::long(&record, 0x38 + 6 * 24), u32::MAX);
            forged["effects"] = first.clone();
        } else {
            assert_eq!(crate::pc30001::long(&record, 0x38 + 4 * 24), 1);
            assert_eq!(crate::pc30001::long(&record, 0x38 + 5 * 24), u32::MAX);
            let finished = &data["masterpiece_upgrade"]["finishing_effects"];
            assert_eq!(finished[5]["effect_id"], 52840);
            forged["effects"] = finished.clone();
        }
        assert!(pc.install(source, &forged, 450, u32::MAX).is_err());
        assert!(pc
            .materialize_for_live(source, &forged, 450, u32::MAX)
            .is_err());
        let plan = SaveTransformHost::register(save)
            .unwrap()
            .install_many(&[InstallRequest {
                candidate_record: record,
                transfer_count: u32::MAX,
            }])
            .unwrap();
        let mut updated = plan.plaintext;
        let index = plan.slot_indices[0];
        let reload = |plain: &[u8]| {
            let bytes = nioh3_save::encrypt_container(plain).unwrap();
            SaveInventory::load(save, DecryptedSave::from_container(&bytes).unwrap(), false)
                .unwrap()
        };
        let added = reload(&updated);
        let entry = added.entry(index).unwrap();
        assert_eq!(entry.record_bytes()[0x34..0xdc], record[0x34..0xdc]);
        let row = audit_entry(&entry, &mut AuditReplay::Installed(pc)).unwrap();
        assert_eq!(row["status"], "insufficient_data");
        assert_eq!(row["replay_evidence"]["matched"], true, "{row}");
        if grade == 5 {
            let start = 0x176f6e + index * RECORD_BYTES;
            let slot: &mut [u8; RECORD_BYTES] = (&mut updated[start..start + RECORD_BYTES])
                .try_into()
                .unwrap();
            Installed::write_effects(slot, &data["first_clear"]["effects"]).unwrap();
            // Without the completed reveal bit the changed slot is not proof of a first clear.
            nioh3_save::patch_user_checksum(&mut updated).unwrap();
            let fresh = reload(&updated);
            let before = audit_entry(
                &fresh.entry(index).unwrap(),
                &mut AuditReplay::Installed(pc),
            )
            .unwrap();
            assert_eq!(before["replay_evidence"]["matched"], false);
            updated[start + 0x1b] |= 9;
            nioh3_save::patch_user_checksum(&mut updated).unwrap();
            let opened = reload(&updated);
            let after = audit_entry(
                &opened.entry(index).unwrap(),
                &mut AuditReplay::Installed(pc),
            )
            .unwrap();
            assert_eq!(
                after["replay_evidence"]["matched_phase"], "final",
                "{after}"
            );
            assert_eq!(after["status"], "insufficient_data");
        }
    }
}

#[test]
fn installed_fresh_r5_review_materialization_and_stale_guard() {
    use nioh3_save::transform::{InstallRequest, SaveTransformHost};
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return;
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = std::env::temp_dir().join(format!("fresh-r5-{}", new_snapshot_id()));
    let save = root.join("76561198000000123/SAVEDATA00/SAVEDATA.BIN");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    let mut plain = fixture();
    for i in 0..5 {
        put(&mut plain, 0x176f6e + i * RECORD_BYTES + 0x28, i as u32 + 1);
    }
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    let original = nioh3_save::encrypt_container(&plain).unwrap();
    std::fs::write(&save, &original).unwrap();
    let exe = PathBuf::from(exe);
    let (a, b, c, d) = nioh3_runtime::file_version(exe.to_str().unwrap())
        .unwrap()
        .tuple();
    let mut app = SaveApplication::from_pc30001_with_contract(
        root.join("state"),
        &repo.join("data"),
        exe,
        GameFileVersion(a, b, c, d),
        &repo.join("packages/contracts"),
        None,
    )
    .unwrap();
    let registered = app.register(save.to_str().unwrap()).unwrap();
    let id = registered["save_id"].as_str().unwrap();
    let inv = app.inventory(id).unwrap();
    let snap = inv["snapshot_id"].as_str().unwrap();
    let source = app.snapshot(id, snap).unwrap().inventory.clone();
    let SaveSource::Pc30001(pc) = &mut app.source else {
        unreachable!()
    };
    check_prediction_install_boundary(pc, &source, &save);
    let result=pc.preview_result(&json!({"seed":0x1912b0f0,"playthrough":5,"revision":2,"rarity":5,"level":200,"calamity_extra":false})).unwrap();
    let tx = &result["transfer"];
    assert_eq!(tx["effects"], tx["stage_one_effects"]);
    assert_eq!(tx["effects"][4]["value"], 388);
    let (record, _) = pc.install(&source, tx, 585, u32::MAX).unwrap();
    assert_eq!(crate::pc30001::long(&record, 0x9c), 388);
    assert_eq!(record[0xa0], 94);
    assert_eq!(crate::pc30001::long(&record, 0xc8), u32::MAX);
    for field in [
        "effects",
        "stage_one_effects",
        "candidate_id",
        "context_digest",
    ] {
        let mut bad = tx.clone();
        if bad[field].is_array() {
            bad[field][4]["value"] = json!(407);
        } else {
            bad[field] = json!("0".repeat(64));
        }
        assert!(pc.install(&source, &bad, 585, u32::MAX).is_err());
        assert!(pc
            .materialize_for_live(&source, &bad, 585, u32::MAX)
            .is_err());
    }
    let request = json!([tx]);
    let live = app
        .materialize_live_many(id, snap, &request, 585, u32::MAX)
        .unwrap();
    for key in ["record_hex", "installation_record_hex"] {
        assert_eq!(live["candidates"][0][key], hex(&record));
    }
    let plan = SaveTransformHost::register(&save)
        .unwrap()
        .install_many(&[InstallRequest {
            candidate_record: record,
            transfer_count: u32::MAX,
        }])
        .unwrap();
    let changed = nioh3_save::encrypt_container(&plan.plaintext).unwrap();
    std::fs::write(&save, &changed).unwrap();
    let err = app
        .materialize_live_many(id, snap, &request, 585, u32::MAX)
        .unwrap_err();
    assert!(err.message.contains("Save changed"));
    assert!(app.pending_refresh.contains_key(id));
    assert!(app.plans.is_empty());
    assert_eq!(std::fs::read(&save).unwrap(), changed);
    assert!(app
        .materialize_live_many(id, snap, &request, 585, u32::MAX)
        .unwrap_err()
        .message
        .contains("expired"));
    let fresh = app.inventory(id).unwrap();
    let new_id = fresh["snapshot_id"].as_str().unwrap();
    assert_ne!(snap, new_id);
    assert!(app.pending_refresh.is_empty());
    let reopened = app
        .snapshot(id, new_id)
        .unwrap()
        .inventory
        .entry(plan.slot_indices[0])
        .unwrap();
    assert_eq!(&reopened.record_bytes()[0x34..0xdc], &record[0x34..0xdc]);
    assert!(app
        .materialize_live_many(id, new_id, &request, 585, u32::MAX)
        .is_ok());
    std::fs::remove_dir_all(root).unwrap();
}

const CALAMITY_PATHS: [u32; 9] = [
    0x5A80, 0xE2E1, 0xA153, 0xCF2B, 0xBA1C, 0x8BDA, 0xC21E, 0xCB6E, 0x1FCF,
];

fn calamity_path_round_trips(
    pc: &mut Installed,
    source: &SaveInventory,
    save: &Path,
    recommended: u16,
) {
    use nioh3_save::transform::{InstallRequest, SaveTransformHost};

    let host = SaveTransformHost::register(save).unwrap();
    let context = pc.engine.context().clone();
    let context_digest = context.digest();
    let predict = |record: &[u8]| {
        crate::scroll_completion::prediction_json(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../data")
                .as_path(),
            &context,
            &json!({"context_digest":context_digest,"record_hex":hex(record)}),
        )
        .unwrap()["completion_prediction"]
            .take()
    };
    let replacement = |prediction: &Value, target: usize| {
        prediction["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|candidate| candidate["slot"] == target)
            .unwrap()["effect_id"]
            .as_u64()
            .unwrap() as u32
    };
    let branch = |prediction: &Value, target: usize| {
        let choice = prediction["branches"]
            .as_array()
            .unwrap()
            .iter()
            .find(|branch| branch["choice"] == target)
            .unwrap();
        unhex(choice["record_hex"].as_str().unwrap()).unwrap()
    };
    let mut remaining = std::collections::BTreeSet::from(CALAMITY_PATHS);
    let mut requests = Vec::new();
    let mut expected = Vec::new();

    for seed in 0..1024_u32 {
        let preview = pc
            .preview_result(
                &json!({"seed":seed,"playthrough":5,"revision":2,"rarity":5,"level":200}),
            )
            .unwrap();
        let transfer = &preview["transfer"];
        let current = transfer["effects"][1]["effect_id"].as_u64().unwrap() as u32;
        if !remaining.remove(&current) {
            continue;
        }
        assert_eq!(transfer["stage_one_effects"][1]["tail_1"], 1);
        let predicted = &preview["candidate"]["completion"]["rerolls"];
        let alternative = predicted
            .as_array()
            .unwrap()
            .iter()
            .find(|effect| effect["slot"] == 2)
            .unwrap();
        let alternative_id = alternative["effect_id"].as_u64().unwrap() as u32;
        assert!(CALAMITY_PATHS.contains(&alternative_id));
        assert_ne!(alternative_id, current);
        assert_eq!(alternative["tail_1"], 1);

        let (candidate_record, _) = pc.install(source, transfer, recommended, 0).unwrap();
        let live = pc
            .materialize_for_live(source, transfer, recommended, 0)
            .unwrap();
        for key in ["installation_record_hex", "record_hex"] {
            assert_eq!(
                unhex(live[key].as_str().unwrap()).unwrap()[0x34..0xDC],
                candidate_record[0x34..0xDC]
            );
        }
        requests.push(InstallRequest {
            candidate_record,
            transfer_count: 0,
        });
        expected.push((transfer["effects"].clone(), alternative_id));
        if remaining.is_empty() {
            break;
        }
    }
    assert!(
        remaining.is_empty(),
        "Missing generated Paths: {remaining:04X?}"
    );

    let plan = host.install_many(&requests).unwrap();
    let bytes = nioh3_save::encrypt_container(&plan.plaintext).unwrap();
    let reloaded =
        SaveInventory::load(save, DecryptedSave::from_container(&bytes).unwrap(), false).unwrap();
    let mut saw_grace = false;
    let mut saw_star = false;
    assert_eq!(plan.slot_indices.len(), CALAMITY_PATHS.len());
    for ((slot_index, request), (effects, alternative_id)) in
        plan.slot_indices.into_iter().zip(requests).zip(expected)
    {
        let loaded = reloaded.entry(slot_index).unwrap();
        let record = loaded.record_bytes();
        assert_eq!(record[0x34..0xDC], request.candidate_record[0x34..0xDC]);
        for (index, effect) in effects.as_array().unwrap().iter().enumerate() {
            let slot = loaded.record().slot(index).unwrap();
            assert_eq!(slot.raw_id, effect["effect_id"].as_u64().unwrap() as u32);
            assert_eq!(slot.tail_0, 0);
            assert_eq!(slot.tail_1, u32::from(index == 1));
            saw_grace |= slot.effect_flags & 2 != 0;
            saw_star |= slot.effect_flags & 4 != 0;
        }

        let mut marked = *record;
        marked[0x1B] |= 0x20; // Keep painting from adding a slot during these comparisons.
        assert_eq!(marked[0x60], 1);
        marked[0x5C..0x60].copy_from_slice(&0x1234_ABCD_u32.to_le_bytes());
        marked[0x63] = 0xA5;
        let mut unmarked = marked;
        unmarked[0x60] ^= 1;
        let same_pool = predict(&marked);
        assert_eq!(replacement(&same_pool, 1), alternative_id);
        let first = branch(&same_pool, 1);
        assert_eq!(&first[0x34..0x4C], &marked[0x34..0x4C]);
        assert_eq!(&first[0x5C..0xDC], &marked[0x5C..0xDC]);
        let second_pool = predict(&first);
        let next_path = replacement(&second_pool, 1);
        assert!(CALAMITY_PATHS.contains(&next_path));
        assert_ne!(next_path, alternative_id);
        let second = branch(&second_pool, 1);
        assert_eq!(&second[0x5C..0x64], &marked[0x5C..0x64]);

        let ordinary_pool = predict(&unmarked);
        assert!(!CALAMITY_PATHS.contains(&replacement(&ordinary_pool, 1)));
        let ordinary = branch(&ordinary_pool, 1);
        assert_eq!(&ordinary[0x5C..0x64], &unmarked[0x5C..0x64]);

        // Repeat the one-bit comparison with an ordinary current effect.
        assert!(!CALAMITY_PATHS.contains(&replacement(&predict(&ordinary), 1)));
        let mut marked_ordinary = ordinary;
        marked_ordinary[0x60] ^= 1;
        assert!(CALAMITY_PATHS.contains(&replacement(&predict(&marked_ordinary), 1)));
    }
    assert!(saw_grace && saw_star);
}

#[test]
fn installed_calamity_path_round_trips() {
    let Some(game) = crate::pc30001_test_input::game() else {
        return;
    };
    if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
        assert!(std::process::Command::new(std::env::current_exe().unwrap())
            .arg("installed_calamity_path_round_trips")
            .env("NIOH3_PC30001_EXECUTABLE", game)
            .status()
            .unwrap()
            .success());
        return;
    }

    let root = std::env::temp_dir().join(format!("nioh3-calamity-paths-{}", std::process::id()));
    let save = root.join("76561198000000123/SAVEDATA00/SAVEDATA.BIN");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    let mut plain = fixture();
    for index in 0..5 {
        let record = 0x176f6e + index * RECORD_BYTES;
        put(&mut plain, record + 0x28, index as u32 + 1);
    }
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    let bytes = nioh3_save::encrypt_container(&plain).unwrap();
    std::fs::write(&save, &bytes).unwrap();
    let source =
        SaveInventory::load(&save, DecryptedSave::from_container(&bytes).unwrap(), false).unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut pc = Installed::open(
        game,
        GameFileVersion(3, 0, 1, 0),
        &repo.join("data"),
        &repo.join("packages/contracts"),
        None,
    )
    .unwrap();
    let recommended = pc.equipment.r.scroll_math.max_level as u16;
    calamity_path_round_trips(&mut pc, &source, &save, recommended);
    std::fs::remove_file(save).unwrap();
    std::fs::remove_dir(root.join("76561198000000123/SAVEDATA00")).unwrap();
    std::fs::remove_dir(root.join("76561198000000123")).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn installed_protected_workflow() {
    let Some(ref path) = crate::pc30001_test_input::game() else {
        return;
    };
    if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
        assert!(std::process::Command::new(std::env::current_exe().unwrap())
            .arg("installed_protected_workflow")
            .env("NIOH3_PC30001_EXECUTABLE", path)
            .status()
            .unwrap()
            .success());
        return;
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = PathBuf::from(
        std::env::var_os("CARGO_TARGET_DIR")
            .unwrap_or_else(|| "D:/Nioh3_v080_deliverables/build-cache/python-tests".into()),
    )
    .join(format!(
        "protected-pc30001-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let save = root.join("76561198000000123/SAVEDATA00/SAVEDATA.BIN");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    let mut plain = fixture();
    for (offset, count) in [(0x302ad2, 5), (0x357a3e, 9_328)] {
        put(&mut plain, offset, 1434);
        put(&mut plain, offset + 4, count);
        put(
            &mut plain,
            offset + 0x18,
            nioh3_save::character::ITEM_WIDE_COUNT_FLAG,
        );
    }
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    let bytes = nioh3_save::encrypt_container(&plain).unwrap();
    std::fs::write(&save, &bytes).unwrap();
    let mut consent = crate::compatibility::CompatibilitySession::default();
    let identity = crate::compatibility::ExecutableIdentity {
        pid: 1,
        creation_filetime: 3,
        path: "fixture".into(),
        version: "3.0.1.0".into(),
        sha256: nioh3_runtime::pc30001::SHA256.into(),
    };
    let report = consent.prepare(&identity, &root, std::slice::from_ref(&save));
    let plan = report["plan"]["plan_id"].as_str().unwrap();
    assert!(consent
        .require_feature(&identity, "live_equipment_add")
        .is_err());
    assert_eq!(report["backup"]["verified"], true);
    for (risk, backup) in [(false, true), (true, false), (false, false)] {
        assert!(consent.accept(&identity, plan, risk, backup).is_err());
        assert!(consent
            .require_feature(&identity, "live_equipment_add")
            .is_err());
    }
    consent.accept(&identity, plan, true, true).unwrap();
    consent
        .require_feature(&identity, "live_equipment_add")
        .unwrap();
    let backup = Path::new(report["backup"]["paths"][0].as_str().unwrap());
    std::fs::write(backup, b"corrupt disposable backup").unwrap();
    assert!(consent
        .require_feature(&identity, "live_equipment_add")
        .is_err());
    let revoked = consent.report(&identity);
    assert_eq!(revoked["accepted"], false);
    assert_eq!(revoked["backup"]["verified"], false);
    let mut app =
        SaveApplication::from_pc30001(root.join("state"), &repo.join("data"), path.to_owned())
            .unwrap();
    let mut contract = crate::Contract::load(&repo.join("packages/contracts")).unwrap();
    contract.enable_pc30001().unwrap();
    let response = |result: &Value| {
        assert!(
            contract.response_valid(&json!({"id":"t","ok":true,"protocol":1,"result":result})),
            "{:?}",
            result.as_object().unwrap().keys()
        )
    };
    let digest = app.source.handshake()["context_digest"].clone();
    assert_eq!(app.source.handshake()["game_file_version"], "3.0.1.0");
    assert!(app
        .source
        .layout_gate(nioh3_save::UserLayout::Legacy, true)
        .is_err());
    assert!(app.source.derived(&[], 42, 200).is_err());
    assert!(app.source.authorize_operation("unknown").is_err());
    let id = app.register(save.to_str().unwrap()).unwrap()["save_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let character = app.character(&id).unwrap();
    response(&json!({
        "job_id": "a".repeat(32),
        "kind": "save.character",
        "state": "completed",
        "sequence": 1,
        "cancellable": false,
        "progress": null,
        "result": character,
        "error": null,
    }));
    let items = character["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["limit"], 5);
    assert_eq!(items[1]["limit"], u32::MAX);

    let request = |container, quantity| {
        json!({
            "save_id": id,
            "source_sha256": character["source_sha256"],
            "items": [{"container":container, "slot_index":0, "quantity":quantity}],
        })
    };
    assert!(app
        .prepare_character_edit(&request("held", 6))
        .unwrap_err()
        .to_string()
        .contains("limit of 5"));
    for (container, quantity) in [("held", 4), ("storage", 9_329)] {
        assert!(app
            .prepare_character_edit(&request(container, quantity))
            .is_ok());
    }
    let inv = app.inventory(&id).unwrap();
    let snap = inv["snapshot_id"].as_str().unwrap();
    let source = app.snapshot(&id, snap).unwrap().inventory.clone();
    let SaveSource::Pc30001(pc) = &mut app.source else {
        unreachable!()
    };
    let e = pc.equipment;
    let recommended = e.r.scroll_math.max_level as u16;

    let c = pc
        .preview(&json!({"seed":42,"playthrough":3,"revision":2,"rarity":4,"level":200}))
        .unwrap();
    assert_eq!(c["context_digest"], digest);
    assert!(contract.request_valid(&json!({"protocol":1,"id":"t","method":"save.prepare_install","params":{"save_id":id,"snapshot_id":snap,"candidate":c,"transfer_count":1,"recommended_level":recommended}})));
    let (record, _) = pc.install(&source, &c, recommended, 1).unwrap();
    assert_eq!(record[6], 200);
    assert_eq!(record[51], e.r.scroll_math.attempts(Revision::Expanded, 42));
    assert!(!c["stage_one_effects"].as_array().unwrap().is_empty());
    for (i, s) in c["stage_one_effects"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        assert_eq!(
            crate::pc30001::long(&record, 56 + i * 24),
            s["effect_id"].as_u64().unwrap() as u32
        )
    }
    for key in [
        "context_digest",
        "candidate_id",
        "seed",
        "record_type",
        "revision",
        "rarity",
        "level",
        "playthrough",
        "record_stage",
        "record_hex",
        "installation_record_hex",
        "effects",
        "stage_one_effects",
        "mode_mask",
        "installable",
    ] {
        let mut missing = c.clone();
        assert!(
            missing.as_object_mut().unwrap().remove(key).is_some(),
            "{key}"
        );
        assert!(
            pc.install(&source, &missing, recommended, 1).is_err(),
            "{key}"
        );
    }
    let mut bad = c.clone();
    bad["stage_one_effects"][0]["value"] = json!(1234567);
    assert!(pc.install(&source, &bad, recommended, 1).is_err());
    for (ng, g, rev) in [(1, 3, 1), (2, 4, 2), (3, 5, 1), (4, 4, 2), (5, 5, 2)] {
        let transfer = pc
            .preview(&json!({"seed":42,"playthrough":ng,"revision":rev,"rarity":g,"level":200}))
            .unwrap();
        let (b, _) = pc.install(&source, &transfer, recommended, 2).unwrap();
        assert_eq!(b[15], rev);
        let prediction = crate::scroll_completion::prediction_json(
            &repo.join("data"),
            pc.engine.context(),
            &json!({"record_hex":hex(&b),"context_digest":digest}),
        )
        .unwrap();
        response(&prediction);
        let result = &prediction["completion_prediction"];
        assert_eq!(result["seed"], transfer["seed"]);
        assert!(result["branches"].as_array().unwrap().len() > 1);
    }
    let shura = pc
        .preview(&json!({"seed":42,"playthrough":4,"revision":2,"rarity":4,"level":200}))
        .unwrap();
    let calamity = pc.preview(&json!({"seed":42,"playthrough":5,"revision":2,"rarity":5,"level":200,"calamity_extra":true})).unwrap();
    assert_eq!(calamity["seed"], 0x3000_002a_u32);
    let request = |method: &str, params: &Value| {
        assert!(
            contract.request_valid(&json!({"protocol":1,"id":"t","method":method,"params":params})),
            "{method}"
        );
    };
    let mut run = |method: &str, params: Value| {
        request(method, &params);
        let result = app.direct(method, &params).unwrap();
        response(
            &json!({"job_id":"a".repeat(32),"kind":method,"state":"completed","sequence":1,
            "cancellable":false,"progress":null,"result":result,"error":null}),
        );
        result
    };
    assert_eq!(inv["entries"][3]["header"]["playthrough"], 4);
    assert_eq!(inv["entries"][4]["header"]["playthrough"], 5);
    let count = run(
        "save.count_edit_source",
        json!({"save_id":id,"snapshot_id":snap,"slot_index":4}),
    );
    let count = &count["count_source"];
    assert_eq!(Path::new(count["save_path"].as_str().unwrap()), save);
    assert_eq!(count["source_sha256"], inv["source_sha256"]);
    assert_eq!(count["record_hex"], inv["entries"][4]["record_hex"]);
    let batch = json!({"save_id":id,"snapshot_id":snap,"candidates":[shura,calamity],"recommended_level":recommended,"transfer_count":7});
    let live = run("save.materialize_live_many", batch.clone());
    assert_eq!(live["candidates"].as_array().unwrap().len(), 2);
    request("runtime.live_batch_prepare", &live);
    let single = run(
        "save.materialize_live_many",
        json!({"save_id":id,"snapshot_id":snap,"candidates":[shura],"recommended_level":0,"transfer_count":u32::MAX}),
    );
    let single_record = unhex(single["candidates"][0]["record_hex"].as_str().unwrap()).unwrap();
    assert_eq!(crate::pc30001::word(&single_record, 16), 170);
    assert_eq!(crate::pc30001::long(&single_record, 220), u32::MAX);
    for (index, kind) in [0xdd82, 0xd523].into_iter().enumerate() {
        let candidate = &live["candidates"][index];
        request(
            "runtime.live_add_prepare",
            &json!({"candidate":candidate,"save_path":live["save_path"]}),
        );
        assert_eq!(candidate["record_stage"], "final_record");
        assert_eq!(candidate["record_type"], kind);
        assert_eq!(candidate["effects"], batch["candidates"][index]["effects"]);
        assert_ne!(
            candidate["candidate_id"],
            batch["candidates"][index]["candidate_id"]
        );
        for (field, group) in [
            ("record_hex", "effects"),
            (
                "installation_record_hex",
                if index == 0 {
                    "stage_one_effects"
                } else {
                    "effects"
                },
            ),
        ] {
            let bytes = unhex(candidate[field].as_str().unwrap()).unwrap();
            assert_eq!(bytes.len(), RECORD_BYTES);
            assert_eq!(crate::pc30001::word(&bytes, 0), kind);
            assert!(!candidate[group].as_array().unwrap().is_empty());
            for (i, effect) in candidate[group].as_array().unwrap().iter().enumerate() {
                assert_eq!(
                    crate::pc30001::long(&bytes, 56 + i * 24),
                    effect["effect_id"].as_u64().unwrap() as u32
                );
                assert_eq!(
                    crate::pc30001::long(&bytes, 60 + i * 24),
                    effect["value"].as_i64().unwrap() as u32
                );
            }
        }
        let aux = run(
            "save.auxiliary_preview",
            json!({"seed":candidate["seed"],"playthrough":candidate["playthrough"]}),
        );
        let aux: Value = serde_json::from_str(aux["auxiliary_json"].as_str().unwrap()).unwrap();
        assert!(aux["terrain"]["display_effect_keys"].is_array());
        assert!(aux["enemy_groups"].is_array() && aux["special_rules"].is_array());
        assert_eq!(
            aux["initial_challenge_capacity"],
            e.r.scroll_math.attempts(
                Revision::Expanded,
                candidate["seed"].as_u64().unwrap() as u32
            )
        );
    }
    #[cfg(windows)]
    validate_live_candidates(&root, digest.as_str().unwrap(), &live);
    let audit = run(
        "save.audit_scrolls",
        json!({"save_id":id,"snapshot_id":snap}),
    );
    assert_eq!(audit["rows"].as_array().unwrap().len(), 5);
    for row in audit["rows"].as_array().unwrap() {
        assert_eq!(row["status"], "insufficient_data");
        assert_eq!(row["replay_evidence"]["attempted"], true);
        assert_eq!(
            row["replay_evidence"]["phase_results"]
                .as_array()
                .unwrap()
                .len(),
            2,
            "{row}"
        );
        assert_eq!(row["replay_evidence"]["matched"], false);
    }
    let mut effect = calamity["effects"][0].clone();
    let obj = effect.as_object_mut().unwrap();
    obj.remove("roll_percent");
    obj.remove("slot");
    obj.insert("slot_index".into(), json!(0));
    effect["value"] = json!(-1);
    let mut effects = inv["entries"][3]["effects"].clone();
    effects[0] = effect.clone();
    let edit = json!({"save_id":id,"snapshot_id":snap,"edits":[{"slot_index":3,
         "header":{"playthrough":5,"rarity":5,"seed":calamity["seed"],"level":200,"recommended_level":recommended,"transfer_count":2},
         "effects":effects}]});
    let plan = run("save.prepare_edit", edit.clone());
    let change = &plan["preview"]["changes"][0];
    assert_eq!(change["after_header"], edit["edits"][0]["header"]);
    assert_eq!(change["after_effects"][0]["effect_id"], effect["effect_id"]);
    assert_eq!(change["after_effects"][0]["value"], u32::MAX);
    for (pointer, value) in [
        ("/header/playthrough", 4),
        ("/header/level", 201),
        ("/effects/0/prefix", effect["prefix"].as_u64().unwrap() ^ 1),
        ("/effects/0/effect_id", 65535),
        ("/effects/0/effect_id", 65536),
        ("/effects/0/effect_id", 0),
    ] {
        let mut bad = edit.clone();
        *bad["edits"][0].pointer_mut(pointer).unwrap() = json!(value);
        assert!(app.direct("save.prepare_edit", &bad).is_err(), "{pointer}");
    }
    for invalid in [json!([]), json!([shura, shura]), Value::Null] {
        let mut empty = batch.clone();
        empty["candidates"] = invalid;
        assert!(app.direct("save.materialize_live_many", &empty).is_err());
    }
    let mut bad = batch.clone();
    bad["candidates"][0]["effects"][0]["value"] = json!(1234567);
    assert!(app.direct("save.materialize_live_many", &bad).is_err());
    bad["candidates"][0] = calamity.clone();
    assert!(app.direct("save.materialize_live_many", &bad).is_err());
    // Replay generated records as stored bytes, including both R4 phases.
    let mut replay_save = fixture();
    for (slot, index, key) in [
        (0, 0, "installation_record_hex"),
        (3, 0, "record_hex"),
        (4, 1, "record_hex"),
    ] {
        let at = 0x176f6e + slot * RECORD_BYTES;
        let bytes = unhex(live["candidates"][index][key].as_str().unwrap()).unwrap();
        replay_save[at..at + RECORD_BYTES].copy_from_slice(&bytes);
    }
    nioh3_save::patch_user_checksum(&mut replay_save).unwrap();
    let replay_bytes = nioh3_save::encrypt_container(&replay_save).unwrap();
    let replay_inventory = SaveInventory::load(
        &save,
        DecryptedSave::from_container(&replay_bytes).unwrap(),
        true,
    )
    .unwrap();
    let SaveSource::Pc30001(pc) = &mut app.source else {
        unreachable!()
    };
    for (slot, phase) in [(0, "stage_one"), (3, "final"), (4, "final")] {
        let row = audit_entry(
            &replay_inventory.entry(slot).unwrap(),
            &mut AuditReplay::Installed(pc),
        )
        .unwrap();
        assert_eq!(row["status"], "insufficient_data");
        assert_eq!(row["replay_evidence"]["matched_phase"], phase, "{row}");
    }
    let params = json!({"record_hex":hex(&record),"context_digest":digest});
    let prediction = app
        .direct("save.scroll_completion_predict", &params)
        .unwrap();
    response(&prediction);
    assert!(
        prediction["completion_prediction"]["branches"]
            .as_array()
            .unwrap()
            .len()
            > 1
    );
    app.prepare_install(&id, snap, &c, recommended, 1).unwrap();
    app.prepare_install_many(&id, snap, &json!([c]), recommended, 1)
        .unwrap();
    let edit = json!([{"slot_index":0,"header":{"playthrough":3,"rarity":4,"seed":0,"level":200,"recommended_level":recommended,"transfer_count":2}}]);
    app.prepare_edit(&id, snap, &edit).unwrap();
    // Regression: protected scrolls in PC 3.00.01 often carry nonzero +0x0E and
    // untouched slots (e.g. slot 5) with game-stored prefix 0x0000; editing
    // other slots or keeping the original effect with prefix 0 must succeed,
    // switching effect_id with a stale prefix canonicalizes the prefix, and an
    // explicitly tampered prefix still fails closed.
    {
        let mut locked_raw = unhex(inv["entries"][4]["record_hex"].as_str().unwrap()).unwrap();
        let locked_buf: &mut [u8; RECORD_BYTES] = locked_raw.as_mut_slice().try_into().unwrap();
        locked_buf[0x0E] = 0x10;
        locked_buf[0x18] |= 0x04;
        let stored_effect_id = calamity["effects"][0]["effect_id"].as_u64().unwrap() as u32;
        let slot5 = 52 + 24 * 5;
        locked_buf[slot5..slot5 + 2].copy_from_slice(&0u16.to_le_bytes());
        locked_buf[slot5 + 4..slot5 + 8].copy_from_slice(&stored_effect_id.to_le_bytes());
        locked_buf[slot5 + 8..slot5 + 12].copy_from_slice(&100u32.to_le_bytes());
        let header = local_header(locked_buf).unwrap();
        let full_slots = |slot0_val: u32, slot5_val: u32| {
            let mut list: Vec<Value> = (0..7)
                .map(|slot| {
                    let off = 52 + 24 * slot;
                    json!({
                        "slot_index": slot,
                        "prefix": crate::pc30001::word(locked_buf, off),
                        "effect_id": crate::pc30001::long(locked_buf, off + 4),
                        "value": crate::pc30001::long(locked_buf, off + 8),
                        "metadata": crate::pc30001::long(locked_buf, off + 12),
                        "tail_0": crate::pc30001::long(locked_buf, off + 16),
                        "tail_1": crate::pc30001::long(locked_buf, off + 20),
                    })
                })
                .collect();
            list[0]["effect_id"] = json!(stored_effect_id);
            list[0]["prefix"] = calamity["effects"][0]["prefix"].clone();
            list[0]["value"] = json!(slot0_val);
            list[5]["value"] = json!(slot5_val);
            list
        };
        let edited_slot0 = pc30001_edit_scroll(
            e,
            locked_buf,
            &json!({"header": header, "effects": full_slots(222, 100)}),
        )
        .unwrap();
        assert_eq!(edited_slot0[0x0E], 0x10);
        assert_eq!(crate::pc30001::word(&edited_slot0, slot5), 0);
        assert_eq!(crate::pc30001::long(&edited_slot0, 56 + 4), 222);

        let edited_slot5 = pc30001_edit_scroll(
            e,
            locked_buf,
            &json!({"header": header, "effects": full_slots(100, 333)}),
        )
        .unwrap();
        assert_eq!(crate::pc30001::word(&edited_slot5, slot5), 0);
        assert_eq!(crate::pc30001::long(&edited_slot5, slot5 + 8), 333);

        let expected_slot5_prefix =
            crate::pc30001::word(e.r.effect(stored_effect_id as u16).unwrap(), 2);
        let alt_effect_id = shura["effects"][0]["effect_id"].as_u64().unwrap() as u32;
        let expected_alt_prefix =
            crate::pc30001::word(e.r.effect(alt_effect_id as u16).unwrap(), 2);
        if alt_effect_id != stored_effect_id {
            let mut switched = full_slots(100, 100);
            switched[5]["effect_id"] = json!(alt_effect_id);
            let canonicalized = pc30001_edit_scroll(
                e,
                locked_buf,
                &json!({"header": header, "effects": switched}),
            )
            .unwrap();
            assert_eq!(
                crate::pc30001::word(&canonicalized, slot5),
                expected_alt_prefix
            );
        }

        let mut bad_prefix = full_slots(222, 100);
        bad_prefix[0]["prefix"] = json!(expected_slot5_prefix ^ 1);
        assert!(
            pc30001_edit_scroll(
                e,
                locked_buf,
                &json!({"header": header, "effects": bad_prefix}),
            )
            .is_err(),
            "explicitly tampered prefix must fail closed"
        );
    }
    let p = json!({"item_id":0x8d5b,"level":200,"rarity":5,"mode_mask":4});
    let rules = app.direct("save.equipment_rules", &p).unwrap();
    assert_eq!(rules["familiarity_cap"], 99900);
    response(&rules);
    assert!(rules["graces"].as_array().unwrap().contains(&json!(0x09dd)));
    assert!(rules["random_pool"].as_array().unwrap().len() > 10);
    let fx=app.direct("save.effect_values",&json!({"item_id":0x8d5b,"level":200,"rarity":5,"effect_id":0x629d,"familiarity_active":true})).unwrap();
    response(&fx);
    for roll in 0..=100u8 {
        for (key, active) in [("by_roll", false), ("by_roll_familiar", true)] {
            assert_eq!(
                fx[key][roll as usize],
                e.r.normalize_slot(0x629d, roll, 210, active, false)
                    .unwrap()
                    .value
            );
        }
    }
    let search=app.direct("save.equipment_seeds",&json!({"item_id":0x8d5b,"level":200,"rarity":5,"difficulty":3,"progress":[9999,9999,9999,9999],"limit":1})).unwrap();
    response(&search);
    assert_eq!(search["seeds"], 65536);
    assert_eq!(search["level"], 200);
    assert_eq!(rules["installed_rules"]["value_level"], 210);
    for m in [1, 2, 4] {
        let accessory =
            e.r.temper_items()
                .find(|i| {
                    crate::pc30001::long(*i, 96) == 0x2d32
                        && crate::pc30001::long(*i, 176) & 4096 != 0
                        && crate::pc30001::word(*i, 340) == 0
                })
                .unwrap();
        let grace=app.direct("save.equipment_grace_seeds",&json!({"item_id":crate::pc30001::word(accessory,338),"rarity":5,"mode_mask":m,"grace_id":0x9dd,"difficulty":4,"progress":[9999,9999,9999,9999],"limit":2})).unwrap();
        assert_eq!(grace["matches"].as_u64().unwrap() > 0, m == 4);
    }
    let seed = search["outcomes"][0]["seed"].as_u64().unwrap();
    let add = json!({"item_id":0x8d5b,"level":200,"rarity":5,"seed":seed,"difficulty":3,"generation_level":200,"generation_context":search["generation_context"],"generation_progress":search["progress"],"candidate_digest":search["outcomes"][0]["candidate_digest"]});
    let plan=app.prepare_character_edit(&json!({"save_id":id,"source_sha256":inv["source_sha256"],"add":[add,{"item_id":0x8d5b,"level":200,"rarity":4,"effects":[]}]})).unwrap();
    let audit = &plan["preview"]["added"][0]["audit"];
    assert_eq!(audit["affixes_replayed"], true, "{audit}");
    assert_eq!(audit["verdict"], "unverified");
    let mut raw = crate::equipment_seeds::generated_record_with_skills_for(
        &repo.join("data"),
        &add,
        nioh3_domain::equipment_generation::PlayerState {
            type_class: 3,
            progress: [9999; 4],
        },
        None,
        Some(e),
    )
    .unwrap();
    let item =
        e.r.temper_items()
            .find(|i| {
                nioh3_pc30001::equipment_rules::hell_eligible(i, 0, true)
                    && e.r.hell_martial_skills().any(|s| s.matches(i, 200))
            })
            .unwrap();
    let item = crate::pc30001::word(item, 338);
    raw[..2].copy_from_slice(&item.to_le_bytes());
    let skill = e.hell_skills(item, 200)[0];
    let state = nioh3_domain::equipment_generation::PlayerState {
        type_class: 4,
        progress: [9999; 4],
    };
    let table = e
        .projected(
            &json!({"item_id":item,"hell":true,"rarity":5,"level":200,"mode_mask":4}),
            state,
        )
        .unwrap();
    let generator = e.generator(&table);
    let prepared = generator.prepare_hell(item, 4, state).unwrap();
    let mut built = prepared
        .build_record(&prepared.generate(42), 42, 200, 120)
        .unwrap();
    e.normalize(&mut built, 200, 5).unwrap();
    assert_eq!(built[48], 5);
    assert_eq!(built[6], 200);
    let mut patch: EquipmentPatch =
        serde_json::from_value(json!({"hell":true,"hell_skill":skill})).unwrap();
    e.patch(&raw, &mut patch).unwrap();
    assert!(
        equipment_fields(&patch_equipment(&raw, &patch).unwrap())
            .unwrap()
            .hell
    );
    for (at, byte) in [(6, 201), (48, 6), (10, 121), (64, 101)] {
        let mut broken = raw;
        broken[at] = byte;
        assert_eq!(e.audit(&broken, false)["verdict"], "unnatural");
    }
    raw[6] = 201;
    assert_eq!(e.audit(&raw, false)["verdict"], "unnatural");
    assert_eq!(std::fs::read(&save).unwrap(), bytes);
    verify_pc3_set_bonus_plus(&mut app, e, &id, &inv["source_sha256"]);
    std::fs::remove_dir_all(root).unwrap();
}

fn verify_pc3_set_bonus_plus(
    app: &mut SaveApplication,
    equipment: &'static crate::pc30001::Equipment,
    id: &str,
    source_sha256: &Value,
) {
    use crate::pc30001::word;
    use nioh3_pc30001::equipment_rules as eq;

    let state = nioh3_domain::equipment_generation::PlayerState {
        type_class: 3,
        progress: [9999; 4],
    };
    let template = |class: u8, fixed: bool, hell: bool| {
        equipment
            .r
            .item
            .rows()
            .iter()
            .find(|row| {
                row[386] == class
                    && eq::set_bonus_plus_eligible(row, 5) == fixed
                    && equipment.rules().item(word(*row, 0x152)).is_some()
                    && (fixed
                        || (eq::innate(row)[0] != 0
                            && equipment
                                .graces(row, 5, 1, false, state)
                                .is_ok_and(|pool| !pool.is_empty())))
                    && (!hell
                        || (eq::hell_eligible(row, 0, true)
                            && equipment
                                .r
                                .hell_martial_skills()
                                .any(|skill| skill.matches(row, 200))))
            })
            .unwrap()
    };
    let mut adds = Vec::new();
    let mut expected = Vec::new();
    for (row, rarity, hell, set_plus) in [
        (template(1, true, false), 5, false, true),
        (template(2, true, false), 5, false, true),
        (template(3, true, false), 5, false, true),
        (template(1, true, true), 5, true, true),
        (template(1, true, false), 4, false, false),
        (template(1, false, false), 5, false, false),
    ] {
        let item = word(row, 0x152);
        let mut manual = json!({"item_id":item,"rarity":rarity,"level":200,"effects":[]});
        if hell {
            manual["hell"] = json!(true);
            manual["hell_skill"] = json!(equipment.hell_skills(item, 200)[0]);
        }
        let mut seeded = manual.clone();
        seeded.as_object_mut().unwrap().remove("effects");
        seeded["difficulty"] = json!(3);
        seeded["progress"] = json!([9999, 9999, 9999, 9999]);
        seeded["limit"] = json!(1);
        let search = app.direct("save.equipment_seeds", &seeded).unwrap();
        let outcome = &search["outcomes"][0];
        assert_eq!(outcome["set_bonus_plus"], set_plus, "{search}");
        if rarity == 5 && !set_plus {
            assert!(
                outcome["effects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|entry| entry["role"] == "grace"),
                "{outcome}"
            );
        }
        for key in ["progress", "limit"] {
            seeded.as_object_mut().unwrap().remove(key);
        }
        for key in ["generation_level", "generation_context"] {
            seeded[key] = search[key].clone();
        }
        seeded["generation_progress"] = search["progress"].clone();
        for key in ["seed", "candidate_digest"] {
            seeded[key] = outcome[key].clone();
        }
        adds.extend([manual, seeded]);
        expected.extend([set_plus, set_plus]);
    }
    let plan = app
        .prepare_character_edit(&json!({
            "save_id":id, "source_sha256":source_sha256, "add":adds
        }))
        .unwrap();
    let added = plan["preview"]["added"].as_array().unwrap();
    assert_eq!(added.len(), expected.len());
    let receipt = app.commit(plan["plan_id"].as_str().unwrap()).unwrap();
    assert_eq!(receipt["commit_status"], "committed", "{receipt}");
    let reloaded = app.character(id).unwrap();
    for (entry, enabled) in added.iter().zip(expected) {
        assert_eq!(entry["after"]["set_bonus_plus"], enabled, "{entry}");
        let actual = reloaded["equipment"]
            .as_array()
            .unwrap()
            .iter()
            .find(|record| record["slot_index"] == entry["slot_index"])
            .unwrap();
        assert_eq!(actual["set_bonus_plus"], enabled, "{actual}");
    }

    let bytes = std::fs::read(app.save_path(id).unwrap()).unwrap();
    let inventory = DecryptedSave::from_container(&bytes).unwrap();
    let raw = equipment_record(
        inventory.as_bytes(),
        added[1]["slot_index"].as_u64().unwrap() as usize,
    )
    .unwrap();
    let original: &[u8; 240] = raw.try_into().unwrap();
    let mut corrupted = *original;
    corrupted[0x1A] ^= 0x08;
    assert!(crate::equipment_seeds::same_affixes(original, &corrupted));
    assert!(crate::equipment_seeds::check_pc3_install_parity(original, &corrupted).is_err());

    let edit = |source: &[u8], input: Value| {
        let mut patch = serde_json::from_value(input).unwrap();
        equipment.patch(source, &mut patch)?;
        patch_equipment(source, &patch).map_err(HostError::from_save)
    };
    let cleared = edit(raw, json!({"set_bonus_plus":false})).unwrap();
    assert_eq!(cleared.as_slice(), corrupted);
    let audit = equipment.audit(&cleared, false);
    assert!(audit["unverified"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["code"] == "set_bonus_plus_missing"));
    let untouched = edit(&cleared, json!({"locked":true})).unwrap();
    assert!(!equipment_fields(&untouched).unwrap().set_bonus_plus);
    assert_eq!(edit(&cleared, json!({"set_bonus_plus":true})).unwrap(), raw);
    let downgraded = edit(raw, json!({"rarity":4})).unwrap();
    assert!(!equipment_fields(&downgraded).unwrap().set_bonus_plus);
    for source in [
        downgraded.as_slice(),
        equipment_record(
            inventory.as_bytes(),
            added[11]["slot_index"].as_u64().unwrap() as usize,
        )
        .unwrap(),
    ] {
        assert_eq!(
            edit(source, json!({"set_bonus_plus":true}))
                .unwrap_err()
                .code,
            Some("EQUIPMENT_SET_BONUS_PLUS_UNSUPPORTED"),
        );
    }
}

// Validation stops before inspection. The transport is deliberately bound to
// PID 0 and never opens a process or takes a checkpoint.
#[cfg(windows)]
fn validate_live_candidates(root: &Path, digest: &str, live: &Value) {
    use nioh3_runtime::mutation::{
        catalog::DomainCatalogPolicy,
        live_add::LiveAddApplication,
        native_abi::PC_V30001_LIVE_ADD,
        native_executor::{NativeDebugTransport, NativeLiveAddExecutor},
    };
    let transport = NativeDebugTransport::new(
        0,
        PC_V30001_LIVE_ADD,
        nioh3_runtime::GAME_MODULE_NAME,
        &root.join("receipts"),
    )
    .unwrap();
    let executor = NativeLiveAddExecutor::new(
        transport,
        PC_V30001_LIVE_ADD,
        nioh3_runtime::pc30001::DISPLAY,
    );
    let mut app = LiveAddApplication::new(
        root,
        digest,
        Box::new(executor),
        Box::new(crate::runtime_backup::SaveBackupAdapter::new(root)),
        Box::new(DomainCatalogPolicy::new()),
    )
    .unwrap();
    for candidate in live["candidates"].as_array().unwrap() {
        let (verified, _) = app.validate_candidate(candidate).unwrap();
        assert_eq!(
            hex(verified.install_record()),
            candidate["installation_record_hex"]
        );
    }
}

#[test]
#[ignore = "Requires installed PC 3.0.2.0 data and the private PC3 fixture"]
fn equipment_batch_review_commit_reload() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = std::env::var("NIOH3_BATCH_FIXTURE").unwrap();
    let plain = std::fs::read(&path).unwrap();
    let root = std::env::temp_dir().join(format!(
        "nioh3-batch-reload-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let save = root.join("76561198000000123/SAVEDATA00/SAVEDATA.BIN");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    std::fs::write(&save, nioh3_save::encrypt_container(&plain).unwrap()).unwrap();
    let exe = crate::pc30001_test_input::game().unwrap();
    let (a, b, c, d) = nioh3_runtime::file_version(exe.to_str().unwrap())
        .unwrap()
        .tuple();
    let mut app = SaveApplication::from_pc30001_with_contract(
        root.join("state"),
        &repo.join("data"),
        exe,
        GameFileVersion(a, b, c, d),
        &repo.join("packages/contracts"),
        None,
    )
    .unwrap();
    let mut contract = crate::Contract::load(&repo.join("packages/contracts")).unwrap();
    contract.enable_pc30001().unwrap();
    let validate = |kind: &str, result: &Value| {
        assert!(contract.response_valid(&json!({"id":"t","ok":true,"protocol":1,"result":{
        "job_id":"a".repeat(32),"kind":kind,"state":"completed","sequence":1,"cancellable":false,"progress":null,"error":null,"result":result
    }})), "invalid job: {kind}")
    };
    let id = app.register(save.to_str().unwrap()).unwrap()["save_id"].clone();
    let args = json!({"save_id":id});
    let result = app.dispatch("equipment_collection", args.clone()).unwrap();
    validate("save.equipment_collection", &result);
    let collection = &result["equipment_collection"];
    let rows = collection["items"].as_array().unwrap();
    assert_eq!(rows.len(), 1505);
    for (container, expected, locked) in [
        ("bag", [300, 89, 677, 54, 348], 1297),
        ("storehouse", [14, 2, 16, 5, 0], 37),
    ] {
        let owned: Vec<_> = rows
            .iter()
            .filter(|r| r["container"] == container)
            .collect();
        let counts = ["melee", "ranged", "armor", "accessory", "soul_core"]
            .map(|class| owned.iter().filter(|r| r["class"] == class).count());
        assert_eq!(counts, expected, "{container}");
        assert_eq!(owned.iter().filter(|r| r["locked"] == true).count(), locked);
        assert!(owned.iter().all(|r| r["favorite"] == false));
        assert!(owned
            .iter()
            .all(|r| r["equipped"].is_null() == (container == "storehouse")));
    }
    assert_eq!(rows.iter().filter(|r| r["equipped"] == true).count(), 12);
    assert!(rows.iter().any(|r| r["grace_id"].is_number()));
    assert!(rows.iter().any(|r| r["set_id"].is_number()));
    let targets: Vec<_> = ["bag", "storehouse"]
        .into_iter()
        .map(|c| {
            rows.iter()
                .find(|r| r["container"] == c && r["favorite"] == false)
                .unwrap()["record_ref"]
                .clone()
        })
        .collect();
    let request = json!({"save_id":id,"source_sha256":collection["source_sha256"],"action":"favorite","policy":{"exclude_equipped":false,"exclude_favorites":false},"targets":targets});
    let prepare = "prepare_equipment_batch";
    assert_eq!(
        app.dispatch(prepare, request.clone()).unwrap_err().code,
        Some("EQUIPMENT_BATCH_REVIEW_MISMATCH")
    );
    let result = app
        .dispatch("equipment_batch_review", request.clone())
        .unwrap();
    validate("save.equipment_batch_review", &result);
    assert_eq!(result["equipment_batch_review"]["eligible"], 2);
    let mut changed = request.clone();
    changed["action"] = json!("unlock");
    assert_eq!(
        app.dispatch(prepare, changed).unwrap_err().code,
        Some("EQUIPMENT_BATCH_REVIEW_MISMATCH")
    );
    app.dispatch("equipment_batch_review", request.clone())
        .unwrap();
    let plan = app.dispatch(prepare, request).unwrap();
    validate("save.prepare_equipment_batch", &plan);
    let receipt = app.commit(plan["plan_id"].as_str().unwrap()).unwrap();
    assert_eq!(receipt["commit_status"], "committed");
    let after = app.dispatch("equipment_collection", args).unwrap();
    for row in after["equipment_collection"]["items"].as_array().unwrap() {
        let old = rows
            .iter()
            .find(|r| r["container"] == row["container"] && r["slot"] == row["slot"])
            .unwrap();
        if targets.contains(&old["record_ref"]) {
            assert_eq!(row["favorite"], true);
            assert_eq!(row["locked"], true);
        } else {
            assert_eq!(row, old)
        }
    }
    assert_eq!(plain, std::fs::read(path).unwrap());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn installed_affix_snapshot_projection_and_job() {
    let Some(exe) = std::env::var_os("NIOH3_PC30001_EXECUTABLE") else {
        return;
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = std::env::temp_dir().join(format!("w3-affix-{}", new_snapshot_id()));
    let save = root.join("76561198000000123/SAVEDATA00/SAVEDATA.BIN");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    let mut plain = fixture();
    for i in 0..5 {
        put(&mut plain, 0x176f6e + i * RECORD_BYTES + 0x28, i as u32 + 1);
    }
    // Same tags as fixture(), current journey two with positive counters on four.
    plain[0x73_d515 + 8] = 2;
    for i in 0..3 {
        put(&mut plain, 0x73_d515 + 9 + i * 44 + 28, 9999);
    }
    nioh3_save::patch_user_checksum(&mut plain).unwrap();
    let original = nioh3_save::encrypt_container(&plain).unwrap();
    std::fs::write(&save, &original).unwrap();
    let mut app = SaveApplication::from_pc30001_with_contract(
        root.join("state"),
        &repo.join("data"),
        exe.into(),
        GameFileVersion(3, 0, 1, 0),
        &repo.join("packages/contracts"),
        None,
    )
    .unwrap();
    let registered = app.register(save.to_str().unwrap()).unwrap();
    let id = registered["save_id"].as_str().unwrap();
    let inv = app.inventory(id).unwrap();
    assert_eq!(inv["highest_played"], 4);
    let mut contract = crate::Contract::load(&repo.join("packages/contracts")).unwrap();
    contract.enable_pc30001().unwrap();
    let response = |r: &Value| json!({"protocol":1,"id":"w3","ok":true,"result":r});
    let mut inventory_job = json!({"job_id":"a".repeat(32),"kind":"save.inventory","state":"completed",
        "sequence":1,"cancellable":false,"progress":null,"error":null,"result":inv});
    assert!(contract.response_valid(&response(&inventory_job)));
    inventory_job["result"]["highest_played"] = json!(6);
    assert!(!contract.response_valid(&response(&inventory_job)));
    inventory_job["result"]
        .as_object_mut()
        .unwrap()
        .remove("highest_played");
    assert!(contract.response_valid(&response(&inventory_job)));
    let installed_version = app
        .source
        .installed()
        .expect("installed PC 3 source")
        .file_version
        .dotted();
    let mut request = json!({"save_id":id,"snapshot_id":inv["snapshot_id"],"source_sha256":inv["source_sha256"],
        "version":installed_version,"context_digest":inv["context_digest"],"revision":1,"target":"live",
        "action":"catalog","major":"armor","subtype":20,"school":2048,"difficulty":4,"rarity":4,
        "level":190,"plus":0,"mode_mask":1,"hell":false,"set_plus":"any","want":[]});
    let method = "save.equipment_affix_search";
    assert!(
        contract.request_valid(&json!({"protocol":1,"id":"w3","method":method,"params":request}))
    );
    let action = app.affix_job(request.clone()).unwrap();
    let jobs = crate::jobs::ProtectedJobs::new();
    let initial = jobs.start(method, true, action).unwrap();
    assert!(contract.response_valid(&response(&initial)));
    let job_id = initial["job_id"].as_str().unwrap();
    jobs.join();
    let terminal = jobs.snapshot(job_id).unwrap();
    assert!(contract.response_valid(&response(&terminal)));
    let page = &terminal["result"]["equipment_affix"];
    assert_eq!(page["termination"], "catalog", "{:?}", terminal["error"]);
    assert_eq!(page["job_id"], job_id);
    assert!(!page["choices"].as_array().unwrap().is_empty());
    eprintln!(
        "installed projection {:?} {} bytes; synthetic fixture {}",
        page["counts"],
        terminal.to_string().len(),
        save.display()
    );
    request["snapshot_id"] = json!("stale");
    assert!(app.affix_job(request).is_err());
    assert_eq!(std::fs::read(&save).unwrap(), original);
}
