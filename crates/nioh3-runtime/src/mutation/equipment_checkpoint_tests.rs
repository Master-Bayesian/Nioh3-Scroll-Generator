//! Owned synthetic files only; none of these tests opens a process handle.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;

const ID: &str = "10000000-0000-4000-8000-000000000001";

struct Fixture {
    root: PathBuf,
    source: PathBuf,
    backup: PathBuf,
    checkpoint: Value,
}
impl Fixture {
    fn new() -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "nioh3-equipment-checkpoint-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        let source = root.join("source.bin");
        let backup = root.join("backup.bin");
        let raw = b"owned synthetic save bytes";
        std::fs::write(&source, raw).unwrap();
        std::fs::write(&backup, raw).unwrap();
        let checkpoint = json!({
            "operation_id": ID,
            "source_save_path": source,
            "source_save_sha256": sha256_hex(raw),
            "backup_path": backup,
        });
        Self {
            root,
            source,
            backup,
            checkpoint,
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_valid_checkpoint_is_read_only_and_bound_to_one_operation() {
    let fixture = Fixture::new();
    let source = std::fs::read(&fixture.source).unwrap();
    let backup = std::fs::read(&fixture.backup).unwrap();
    verify_equipment_checkpoint(ID, &fixture.checkpoint).unwrap();
    assert!(verify_equipment_checkpoint(
        "10000000-0000-4000-8000-000000000002",
        &fixture.checkpoint
    )
    .is_err());
    assert_eq!(std::fs::read(&fixture.source).unwrap(), source);
    assert_eq!(std::fs::read(&fixture.backup).unwrap(), backup);
}

#[test]
fn missing_or_changed_backup_and_source_are_never_accepted() {
    let fixture = Fixture::new();
    std::fs::write(&fixture.source, b"new source bytes").unwrap();
    let error = verify_equipment_checkpoint(ID, &fixture.checkpoint).unwrap_err();
    assert!(error.message().contains("Source save changed"));
    assert!(error.message().contains("prepare again"));
    std::fs::copy(&fixture.backup, &fixture.source).unwrap();
    std::fs::write(&fixture.backup, b"damaged backup").unwrap();
    assert!(verify_equipment_checkpoint(ID, &fixture.checkpoint)
        .unwrap_err()
        .message()
        .contains("Verified backup changed"));
    std::fs::remove_file(&fixture.backup).unwrap();
    assert!(verify_equipment_checkpoint(ID, &fixture.checkpoint).is_err());
}

#[test]
fn the_source_itself_cannot_stand_in_for_a_backup() {
    let fixture = Fixture::new();
    let mut checkpoint = fixture.checkpoint.clone();
    checkpoint["backup_path"] = json!(fixture.source);
    assert!(verify_equipment_checkpoint(ID, &checkpoint)
        .unwrap_err()
        .message()
        .contains("separate backup"));
}

#[test]
fn prepare_without_a_checkpoint_refuses_before_process_access_or_preview() {
    let fixture = Fixture::new();
    // Constructing this coordinator only opens its own journal directory.
    let mut app = EquipmentAddition::new(u32::MAX, &fixture.root).unwrap();
    let error = app
        .prepare(
            ID,
            &json!({
                "item_id": 1, "level": 1, "plus": 0, "rarity": 3, "seed": 7
            }),
        )
        .unwrap_err();
    assert!(error.message().contains("verified save checkpoint"));
    assert!(!app.request_path(ID).unwrap().exists());
    assert!(app.pending_preview().is_none());
}

#[test]
fn execute_rechecks_checkpoint_before_claim_or_process_access_and_cancel_stays_available() {
    let fixture = Fixture::new();
    let mut app = EquipmentAddition::new(u32::MAX, &fixture.root).unwrap();
    let plan = json!({
        "operation_id": ID, "kind": "equipment_native_add",
        "pid": u32::MAX,
        "save_checkpoint": fixture.checkpoint,
    });
    let snapshot = app.operations.prepare(ID, &plan).unwrap();
    std::fs::write(&fixture.source, b"changed after preparation").unwrap();
    let error = app.execute(ID, &snapshot.plan_digest).unwrap_err();
    assert!(error.message().contains("Source save changed"));
    assert!(app.operations.snapshot(ID).unwrap().can_dispatch);
    assert!(!app
        .operations
        .directory(ID)
        .unwrap()
        .join("claim.json")
        .exists());
    assert_eq!(app.cancel(ID).unwrap()["state"], "cancelled");
}

#[test]
fn checkpoint_metadata_is_covered_by_the_reviewed_plan_digest() {
    let fixture = Fixture::new();
    let operations = LiveAddOperations::new(&fixture.root.join("operations")).unwrap();
    let plan = json!({"operation_id": ID, "save_checkpoint": fixture.checkpoint});
    operations.prepare(ID, &plan).unwrap();
    let (before, _) = operations.plan(ID).unwrap();
    let mut changed = plan.clone();
    changed["save_checkpoint"]["source_save_sha256"] = json!("b".repeat(64));
    assert_ne!(
        before,
        sha256_hex(super::super::count::canonical_json(&changed).as_bytes())
    );
}

#[test]
fn an_acknowledged_insertion_whose_inventory_moved_on_settles_without_replay() {
    let fixture = Fixture::new();
    let operations = LiveAddOperations::new(&fixture.root.join("operations")).unwrap();
    let plan = json!({"operation_id": ID, "kind": "equipment_native_add"});
    operations.prepare(ID, &plan).unwrap();
    let (digest, _) = operations.plan(ID).unwrap();
    operations.claim(ID, &digest).unwrap();
    assert_eq!(operations.unresolved_ids().unwrap(), vec![ID.to_string()]);
    // Without the native acknowledgement it stays uncertain.
    let bare = json!({"operation_id": ID, "state": "dispatched_unverified",
        "dispatch_and_cleanup_verified": true});
    assert!(operations.complete_equipment(ID, &bare).is_err());
    let receipt = json!({"operation_id": ID, "state": "dispatched_unverified",
        "native_insertion_acknowledged": true, "dispatch_and_cleanup_verified": true,
        "unverified_reason": "inventory_changed"});
    let snapshot = operations.complete_equipment(ID, &receipt).unwrap();
    assert_eq!(snapshot.state.as_str(), "dispatched_unverified");
    assert!(!snapshot.can_dispatch);
    assert!(operations.unresolved_ids().unwrap().is_empty());
    assert!(
        operations.claim(ID, &digest).is_err(),
        "a settled addition never replays"
    );
}

#[test]
fn a_full_held_inventory_is_refused_before_any_slot_past_the_game_limit() {
    let mut container = vec![0u8; 2500 * 0xF0];
    for slot in 0..HELD_EQUIPMENT_LIMIT - 1 {
        container[slot * 0xF0] = 1;
    }
    assert!(require_held_room(&container).is_ok());
    container[(HELD_EQUIPMENT_LIMIT - 1) * 0xF0 + 1] = 1;
    let error = require_held_room(&container).unwrap_err().message();
    assert!(
        error.contains("EQUIPMENT_INVENTORY_FULL: 2000/2000"),
        "{error}"
    );
}

#[test]
fn held_limit_applies_across_versions_and_modes() {
    let mut container = vec![0u8; 0x927C0];
    for slot in container.as_chunks_mut::<0xF0>().0.iter_mut().take(2000) {
        slot[0] = 1;
    }
    assert!(require_insertion_room(&container, EquipmentAbi::Pc30001, 1).is_err());
    assert!(require_insertion_room(&container, EquipmentAbi::Pc30001, 0).is_err());
    assert!(require_insertion_room(&container, EquipmentAbi::Pc202, 0).is_err());
}

#[test]
fn skill_write_uses_the_decimal_filetime_captured_by_the_transport() {
    let plan = json!({"process_creation_time":"134421960996075830"});
    assert_eq!(equipment_creation_time(&plan).unwrap(), 134421960996075830);
    assert!(equipment_creation_time(&json!({"process_creation_time":"invalid"})).is_err());
}

#[test]
fn set_bonus_plus_is_checked_in_the_descriptor_and_inserted_record() {
    let mut record = [0; 0xF0];
    for rarity in [4, 5] {
        let descriptor = preview_descriptor(0x8D5B, 200, 0, rarity, false);
        assert_eq!(descriptor[0x11], 0);
        assert!(set_bonus_plus_matches(&descriptor, &record, false));
    }
    let mut descriptor = preview_descriptor(0x8D5B, 200, 0, 5, true);
    assert_eq!(descriptor[0x11], 1);
    assert!(!set_bonus_plus_matches(&descriptor, &record, true));
    record[0x1A] = 0x08;
    assert!(set_bonus_plus_matches(&descriptor, &record, true));
    descriptor[0x11] = 0;
    assert!(!set_bonus_plus_matches(&descriptor, &record, true));

    let mut inserted = record;
    inserted[0x1A] ^= 0x08;
    assert!(!equipment_matches(&inserted, &record, Some(0x91B3)));
}

#[test]
fn native_skill_reroll_allows_only_the_claimed_override_and_hashes_final_bytes() {
    let slot = 1;
    let offset = slot * 0xF0;
    let mut before = vec![0x5a; 3 * 0xF0];
    before[offset..offset + 0xF0].fill(0);
    before[offset + 0x30] = 5;
    let skill = 0x91B3u16;
    let reviewed = with_enhanced_skill(&before[offset..offset + 0xF0], skill).unwrap();
    let native = with_enhanced_skill(&reviewed, 0x1234).unwrap();
    assert!(!equipment_matches(&native, &reviewed, None));
    assert!(equipment_matches(&reviewed, &reviewed, None));
    for index in 0..0xF0 {
        let mut changed = native.clone();
        changed[index] ^= 1;
        assert_eq!(
            equipment_matches(&changed, &reviewed, Some(skill)),
            (0x12..0x14).contains(&index)
        );
    }
    assert!(equipment_matches(&native, &reviewed, Some(skill)));
    before[offset..offset + 0xF0].copy_from_slice(&native);
    let replacement = with_enhanced_skill(&before[offset..offset + 0xF0], skill).unwrap();
    let mut after = before.clone();
    after[offset + 0x12..offset + 0x14].copy_from_slice(&skill.to_le_bytes());
    assert_eq!(&before[offset..offset + 0xF0], native);
    assert_eq!(replacement, reviewed);
    assert_eq!(&after[offset..offset + 0xF0], reviewed);
    let before_digest = sha256_hex(&before);

    let receipt = verified_equipment_receipt(ID, slot, &json!({}), before, Some(&replacement));
    assert_eq!(receipt["state"], "verified");
    assert_eq!(receipt["container_sha256"], sha256_hex(&after));
    assert_ne!(receipt["container_sha256"], before_digest);
}

#[test]
fn enhanced_skill_is_plan_bound_and_only_changes_its_two_bytes() {
    let fixture = Fixture::new();
    let ops = LiveAddOperations::new(&fixture.root.join("ops")).unwrap();
    let mut record = [0xAB; 0xF0];
    record[0x30] = 5;
    record[0x1A] &= !0x10;
    let first = with_enhanced_skill(&record, 0x0606).unwrap();
    assert_eq!(&first[..0x12], &record[..0x12]);
    assert_eq!(&first[0x12..0x14], &0x0606u16.to_le_bytes());
    assert_eq!(&first[0x14..], &record[0x14..]);
    let plan = json!({"kind":"equipment_native_add","operation_id":ID,"enhanced_skill":0x0606});
    let digest = ops.prepare(ID, &plan).unwrap().plan_digest;
    assert!(ops.claim(ID, &"0".repeat(64)).is_err());
    ops.claim(ID, &digest).unwrap();
    ops.complete_equipment(
        ID,
        &json!({
            "operation_id":ID,"state":"dispatched_unverified","inserted_slot":3,
            "native_insertion_acknowledged":true,"dispatch_and_cleanup_verified":true,
            "unverified_reason":"enhanced_skill_write_unconfirmed",
        }),
    )
    .unwrap();
    let restarted = LiveAddOperations::new(&fixture.root.join("ops")).unwrap();
    let settled = restarted.snapshot(ID).unwrap();
    assert!(!settled.can_dispatch);
    assert_eq!(settled.receipt.unwrap()["inserted_slot"], 3);
    assert!(restarted.claim(ID, &digest).is_err());
    record[0x1A] |= 0x10;
    assert!(with_enhanced_skill(&record, 0x6EB6).is_err());
    record[0x1A] &= !0x10;
    record[0x30] = 4;
    assert!(with_enhanced_skill(&record, 0x6EB6).is_err());
    assert_eq!(requested_enhanced_skill(&json!({})).unwrap(), None);
    assert_eq!(
        requested_enhanced_skill(&json!({"enhanced_skill":0})).unwrap(),
        Some(0)
    );
    assert!(requested_enhanced_skill(&json!({"enhanced_skill":65536})).is_err());
}

#[test]
fn pre_insert_guard_diagnostic_covers_set_bonus_and_skill_matrix_and_faults() {
    let planned_serial = 0x1122_3344_5566_7788_u64;
    let allocation = 0x0000_0200_0000_0000_u64;
    for set_bonus_plus in [false, true] {
        for skill in [None, Some(0x91B3_u16)] {
            let mut preview = [0_u8; 0xF0];
            preview[0x30] = 5;
            if set_bonus_plus {
                preview[0x1A] |= 0x08;
            }
            preview[0x28..0x30].copy_from_slice(&[0xFF; 8]);
            let descriptor = preview_descriptor(0x8D5B, 200, 20, 5, set_bonus_plus);
            assert!(set_bonus_plus_matches(
                &descriptor,
                &preview,
                set_bonus_plus
            ));

            let mut source = preview;
            source[0x28..0x30].copy_from_slice(&planned_serial.to_le_bytes());
            if skill.is_some() {
                source[0x12..0x14].copy_from_slice(&0x1234_u16.to_le_bytes());
            }
            let base_receipt = json!({
                "allocation": allocation,
                "builder_result": allocation + DISPATCH_SOURCE_OFFSET,
                "source_hex": hex(&source),
                "equipment_preview_before": { "serial": planned_serial },
                "equipment_preview_after": { "serial": planned_serial + 1 },
            });
            let clean =
                classify_pre_insert_guard(&base_receipt, &preview, planned_serial, skill.is_some());
            assert_eq!(clean.branch, PreInsertGuardBranch::Unknown);

            // Pointer fault takes precedence even when bytes match.
            let mut ptr_fault = base_receipt.clone();
            ptr_fault["builder_result"] = json!(allocation + DISPATCH_SOURCE_OFFSET + 8);
            assert_eq!(
                classify_pre_insert_guard(&ptr_fault, &preview, planned_serial, skill.is_some())
                    .branch,
                PreInsertGuardBranch::BuilderPointer
            );

            // Bit 19 (offset 0x1A bit 3) fault is always detected.
            let mut bit19 = source;
            bit19[0x1A] ^= 0x08;
            let mut bit19_receipt = base_receipt.clone();
            bit19_receipt["source_hex"] = json!(hex(&bit19));
            let diag = classify_pre_insert_guard(
                &bit19_receipt,
                &preview,
                planned_serial,
                skill.is_some(),
            );
            assert_eq!(diag.branch, PreInsertGuardBranch::RebuiltRecordMismatch);
            assert_eq!(diag.first_diff_offset, Some(0x1A));
            assert_eq!(diag.field_category, Some("flags_or_bit19"));

            // Source serial fault is isolated.
            let mut bad_serial = source;
            bad_serial[0x28..0x30].copy_from_slice(&(planned_serial + 9).to_le_bytes());
            let mut serial_receipt = base_receipt.clone();
            serial_receipt["source_hex"] = json!(hex(&bad_serial));
            let diag = classify_pre_insert_guard(
                &serial_receipt,
                &preview,
                planned_serial,
                skill.is_some(),
            );
            assert_eq!(diag.branch, PreInsertGuardBranch::SourceSerialMismatch);
            assert_eq!(diag.first_diff_offset, Some(0x28));

            // Counter fault when rebuilt bytes and source serial match.
            let mut counter_receipt = base_receipt.clone();
            counter_receipt["equipment_preview_after"]["serial"] = json!(planned_serial + 2);
            let diag = classify_pre_insert_guard(
                &counter_receipt,
                &preview,
                planned_serial,
                skill.is_some(),
            );
            assert_eq!(diag.branch, PreInsertGuardBranch::CounterMismatch);
            assert_eq!(diag.field_category, Some("serial_counter"));
        }
    }
    // Non-skill byte fault when skill is requested is still rejected.
    let mut preview = [0_u8; 0xF0];
    preview[0x28..0x30].copy_from_slice(&[0xFF; 8]);
    let mut source = preview;
    source[0x28..0x30].copy_from_slice(&planned_serial.to_le_bytes());
    source[0x12..0x14].copy_from_slice(&0x1234_u16.to_le_bytes());
    source[0x40] = 0x7F;
    let receipt = json!({
        "allocation": allocation,
        "builder_result": allocation + DISPATCH_SOURCE_OFFSET,
        "source_hex": hex(&source),
        "equipment_preview_before": { "serial": planned_serial },
        "equipment_preview_after": { "serial": planned_serial + 1 },
    });
    let diag = classify_pre_insert_guard(&receipt, &preview, planned_serial, true);
    assert_eq!(diag.branch, PreInsertGuardBranch::RebuiltRecordMismatch);
    assert_eq!(diag.first_diff_offset, Some(0x40));
    assert_eq!(diag.field_category, Some("effects"));
}

#[test]
fn destination_diagnostic_classifies_every_range_and_preserves_free_padding() {
    let order = 0x0000_0042_u64;
    let mut source = [0_u8; 0xF0];
    source[0x00] = 0x11;
    source[0x12..0x14].copy_from_slice(&0x2222_u16.to_le_bytes());
    source[0x18..0x1C].copy_from_slice(&0x0008_0000_u32.to_le_bytes());
    source[0x22..0x24].copy_from_slice(&0x00AB_u16.to_le_bytes());
    source[0x30] = 4;
    source[0x40] = 0x55;

    let mut free = [0_u8; 0xF0];
    free[0x24..0x28].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
    free[0xE4..0xF0].fill(0xCC);

    let mut valid_dest = source;
    valid_dest[0x18] ^= 0x80; // bit 7 is masked out
    valid_dest[0x1C..0x20].copy_from_slice(&(order as u32).to_le_bytes());
    valid_dest[0x24..0x28].copy_from_slice(&free[0x24..0x28]);
    valid_dest[0xE4..0xF0].copy_from_slice(&free[0xE4..0xF0]);

    assert_eq!(
        classify_destination_mismatch(&valid_dest, &source, &free, order, false),
        Ok(())
    );

    let cases = [
        (0x05_usize, DestinationRange::HeaderAndSkill, "00-18"),
        (0x1A, DestinationRange::FlagsAndBit19, "18-1C"),
        (0x1C, DestinationRange::AcquisitionOrder, "1C-20"),
        (0x22, DestinationRange::SeedOrBase, "20-24"),
        (0x25, DestinationRange::FreePaddingMid, "24-28"),
        (0x40, DestinationRange::SerialRarityEffects, "28-E4"),
        (0xE8, DestinationRange::FreePaddingTail, "E4-F0"),
    ];
    for (offset, expected_range, expected_label) in cases {
        let mut mutated = valid_dest;
        mutated[offset] ^= 0x08; // toggles bit 19 at 0x1A as well
        let err =
            classify_destination_mismatch(&mutated, &source, &free, order, false).unwrap_err();
        assert_eq!(err.range, expected_range);
        assert_eq!(err.range.as_str(), expected_label);
        assert_eq!(err.first_diff_offset, offset);
    }

    // Skill override at 0x12 is allowed ONLY when the claim flag is enabled.
    let mut skill_changed = valid_dest;
    skill_changed[0x12] ^= 0x01;
    assert_eq!(
        classify_destination_mismatch(&skill_changed, &source, &free, order, false)
            .unwrap_err()
            .range,
        DestinationRange::HeaderAndSkill
    );
    assert_eq!(
        classify_destination_mismatch(&skill_changed, &source, &free, order, true),
        Ok(())
    );
}

#[test]
fn resolve_enhanced_skill_plan_covers_all_gear_and_version_cases() {
    // 1. PC 3.x ordinary R5 melee weapon with previewed skill 0x286E (10350).
    let mut r5_melee = [0_u8; 0xF0];
    r5_melee[0x30] = 5;
    r5_melee[0x12..0x14].copy_from_slice(&10350_u16.to_le_bytes());
    let pinned = resolve_enhanced_skill_plan(true, None, &r5_melee).unwrap();
    assert_eq!(pinned, EnhancedSkillPlan::PinnedFromPreview(10350));
    assert_eq!(pinned.target_skill(), Some(10350));
    let explicit = resolve_enhanced_skill_plan(true, Some(0x91B3), &r5_melee).unwrap();
    assert_eq!(explicit, EnhancedSkillPlan::ExplicitOverride(0x91B3));
    assert_eq!(explicit.target_skill(), Some(0x91B3));
    let cleared = resolve_enhanced_skill_plan(true, Some(0), &r5_melee).unwrap();
    assert_eq!(cleared, EnhancedSkillPlan::ExplicitOverride(0));
    assert_eq!(cleared.target_skill(), Some(0));

    // 2. PC 3.x R5 armor / accessory / ranged weapon (preview skill == 0).
    let mut r5_non_melee = [0_u8; 0xF0];
    r5_non_melee[0x30] = 5;
    let strict = resolve_enhanced_skill_plan(true, None, &r5_non_melee).unwrap();
    assert_eq!(strict, EnhancedSkillPlan::StrictNative);
    assert_eq!(strict.target_skill(), None);
    assert_eq!(
        resolve_enhanced_skill_plan(true, Some(0), &r5_non_melee).unwrap(),
        EnhancedSkillPlan::ExplicitOverride(0)
    );

    // 3. PC 3.x R4 weapon / armor.
    let mut r4 = [0_u8; 0xF0];
    r4[0x30] = 4;
    assert_eq!(
        resolve_enhanced_skill_plan(true, None, &r4).unwrap(),
        EnhancedSkillPlan::StrictNative
    );
    assert!(resolve_enhanced_skill_plan(true, Some(10350), &r4).is_err());
    // Fail closed if an R4 preview ever carried a non-zero +0x12.
    let mut r4_anomalous = r4;
    r4_anomalous[0x12..0x14].copy_from_slice(&10350_u16.to_le_bytes());
    assert!(resolve_enhanced_skill_plan(true, None, &r4_anomalous).is_err());

    // 4. PC 3.x R5 Hell weapon (+0x1A bit 4 / 0x10).
    let mut r5_hell = [0_u8; 0xF0];
    r5_hell[0x30] = 5;
    r5_hell[0x1A] |= 0x10;
    assert_eq!(
        resolve_enhanced_skill_plan(true, None, &r5_hell).unwrap(),
        EnhancedSkillPlan::StrictNative
    );
    assert!(resolve_enhanced_skill_plan(true, Some(10350), &r5_hell).is_err());
    let mut r5_hell_anomalous = r5_hell;
    r5_hell_anomalous[0x12..0x14].copy_from_slice(&10350_u16.to_le_bytes());
    assert!(resolve_enhanced_skill_plan(true, None, &r5_hell_anomalous).is_err());

    // 5. PC 2.x (is_pc3 == false).
    assert_eq!(
        resolve_enhanced_skill_plan(false, None, &r5_melee).unwrap(),
        EnhancedSkillPlan::StrictNative
    );
    assert!(resolve_enhanced_skill_plan(false, Some(0), &r5_melee).is_err());
    assert!(resolve_enhanced_skill_plan(false, Some(10350), &r5_melee).is_err());

    // 6. Malformed record length (checked unconditionally for PC 2.x and PC 3.x).
    assert!(resolve_enhanced_skill_plan(true, None, &[0_u8; 0xE8]).is_err());
    assert!(resolve_enhanced_skill_plan(true, Some(0), &[0_u8; 0xE8]).is_err());
    assert!(resolve_enhanced_skill_plan(false, None, &[0_u8; 0xE8]).is_err());
    assert!(resolve_enhanced_skill_plan(false, Some(0), &[0_u8; 0xE8]).is_err());
}

#[test]
fn pinned_preview_skill_matches_live_l1_reroll_and_binds_plan_digest() {
    let fixture = Fixture::new();
    let ops = LiveAddOperations::new(&fixture.root.join("pinned-ops")).unwrap();
    let planned_serial = 14_114_994_u64; // 0xD760B2 from live capture 13941c09
    let allocation = 0x0000_0200_0000_0000_u64;

    let mut preview = [0_u8; 0xF0];
    preview[0..2].copy_from_slice(&61230_u16.to_le_bytes());
    preview[0x12..0x14].copy_from_slice(&10350_u16.to_le_bytes()); // 0x286E from live capture 047b178a
    preview[0x1A] |= 0x08; // Set Bonus+ bit 19
    preview[0x22..0x24].copy_from_slice(&22222_u16.to_le_bytes());
    preview[0x28..0x30].copy_from_slice(&[0xFF; 8]);
    preview[0x30] = 5;
    preview[0x34..0x38].copy_from_slice(&0x0000_1234_u32.to_le_bytes());

    let skill_plan = resolve_enhanced_skill_plan(true, None, &preview).unwrap();
    assert_eq!(skill_plan, EnhancedSkillPlan::PinnedFromPreview(10350));
    let pinned_skill = skill_plan.target_skill().unwrap();

    let mut plan = json!({
        "operation_id": ID,
        "kind": "equipment_native_add",
        "preview_record_hex": hex(&preview),
        "enhanced_skill": pinned_skill,
    });
    let digest_10350 = ops.prepare(ID, &plan).unwrap().plan_digest;
    plan["enhanced_skill"] = json!(25061_u16);
    let digest_25061 = sha256_hex(super::super::count::canonical_json(&plan).as_bytes());
    assert_ne!(
        digest_10350, digest_25061,
        "plan_digest must bind the pinned enhanced_skill"
    );

    let mut expected = preview;
    expected[0x28..0x30].copy_from_slice(&planned_serial.to_le_bytes());

    // Live capture rerolls (13941c09 -> 0x61E5 = 25061; c5aac585 -> 0xF465 = 62565)
    // fail strict comparison (None) but pass with pinned skill Some(10350).
    for rerolled_skill in [25061_u16, 62565_u16] {
        let mut rebuilt = expected;
        rebuilt[0x12..0x14].copy_from_slice(&rerolled_skill.to_le_bytes());
        assert!(!equipment_matches(&rebuilt, &expected, None));
        assert!(equipment_matches(&rebuilt, &expected, Some(pinned_skill)));

        // Applying Option A CAS replacement restores exact byte-for-byte equality.
        let replacement = with_enhanced_skill(&rebuilt, pinned_skill).unwrap();
        assert_eq!(replacement.as_slice(), expected.as_slice());

        // Verified receipt hashes post-CAS container bytes.
        let slot = 1_usize;
        let offset = slot * 0xF0;
        let mut container = vec![0x33_u8; 3 * 0xF0];
        container[offset..offset + 0xF0].copy_from_slice(&rebuilt);
        let before_sha = sha256_hex(&container);
        let mut expected_post_cas = container.clone();
        expected_post_cas[offset..offset + 0xF0].copy_from_slice(&replacement);
        let receipt =
            verified_equipment_receipt(ID, slot, &json!({}), container, Some(&replacement));
        assert_eq!(receipt["container_sha256"], sha256_hex(&expected_post_cas));
        assert_ne!(receipt["container_sha256"], before_sha);
    }

    // Any non-skill mutation still fails equipment_matches and is diagnosed at its exact offset.
    let mut base_rebuilt = expected;
    base_rebuilt[0x12..0x14].copy_from_slice(&25061_u16.to_le_bytes());
    for (offset, expected_branch, expected_category) in [
        (
            0x1A_usize,
            PreInsertGuardBranch::RebuiltRecordMismatch,
            "flags_or_bit19",
        ),
        (
            0x34_usize,
            PreInsertGuardBranch::RebuiltRecordMismatch,
            "effects",
        ),
        (
            0x28_usize,
            PreInsertGuardBranch::SourceSerialMismatch,
            "serial",
        ),
    ] {
        let mut mutated = base_rebuilt;
        mutated[offset] ^= 0x08;
        assert!(!equipment_matches(&mutated, &expected, Some(pinned_skill)));
        let receipt = json!({
            "allocation": allocation,
            "builder_result": allocation + DISPATCH_SOURCE_OFFSET,
            "source_hex": hex(&mutated),
            "equipment_preview_before": { "serial": planned_serial },
            "equipment_preview_after": { "serial": planned_serial + 1 },
        });
        let diag = classify_pre_insert_guard(&receipt, &preview, planned_serial, true);
        assert_eq!(diag.branch, expected_branch);
        assert_eq!(diag.first_diff_offset, Some(offset));
        assert_eq!(diag.field_category, Some(expected_category));
    }

    // Coincidental match (insert rolled 10350) requires no CAS replacement and hashes observed container.
    let slot = 1_usize;
    let offset = slot * 0xF0;
    let mut container = vec![0x44_u8; 3 * 0xF0];
    container[offset..offset + 0xF0].copy_from_slice(&expected);
    let observed_sha = sha256_hex(&container);
    let receipt = verified_equipment_receipt(ID, slot, &json!({}), container, None);
    assert_eq!(receipt["container_sha256"], observed_sha);
}

// Complete the real post-insertion path using owned bytes and a durable
// journal. The only substituted boundary is the external field operation.
struct InsertedGear {
    plan: Value,
    source: Vec<u8>,
    ack: Option<Vec<u8>>,
    observed: Vec<u8>,
    owner: Value,
}

impl InsertedGear {
    fn new() -> Self {
        let mut preview = vec![0; 0xF0];
        preview[..2].copy_from_slice(&0x1234u16.to_le_bytes());
        preview[0x18..0x1C].copy_from_slice(&0x000a_0006u32.to_le_bytes());
        preview[0x22..0x24].copy_from_slice(&0x1234u16.to_le_bytes());
        preview[0x28..0x30].fill(0xff);
        preview[0x30] = 5;
        preview[0x34..0xE4].fill(0x35);
        let serial = 11u64;
        let order = 123u32;
        let mut free = vec![0; 0xF0];
        free[0x24..0x28].fill(0x23);
        free[0xE4..].fill(0x68);
        let mut plan = json!({
            "operation_id": ID, "kind": "equipment_native_add", "slot": 1,
            "pid": u32::MAX, "process_creation_time": "77", "manager": 5, "data": 6,
            "serial": serial, "acquisition_order": order,
            "preview_record_hex": hex(&preview), "container_hex": hex(&free.repeat(3)),
        });
        new_item::bind(EquipmentAbi::Pc30101, Some(1), &preview, &mut plan);
        let mut source = preview;
        source[0x28..0x30].copy_from_slice(&serial.to_le_bytes());
        let mut observed = source.clone();
        observed[0x18] = (source[0x18] | 0x80) & !2;
        observed[0x1C..0x20].copy_from_slice(&order.to_le_bytes());
        observed[0x24..0x28].copy_from_slice(&free[0x24..0x28]);
        observed[0xE4..].copy_from_slice(&free[0xE4..]);
        Self {
            owner: plan.clone(),
            plan,
            source,
            ack: Some(observed.clone()),
            observed,
        }
    }

    fn settle(
        self,
        observation: Observation,
        fail_at: Option<usize>,
    ) -> (Value, Value, Vec<Vec<u8>>) {
        let fixture = Fixture::new();
        let open = || {
            EquipmentAddition::new_for_abi(u32::MAX, &fixture.root, EquipmentAbi::Pc30101).unwrap()
        };
        let app = open();
        let digest = app.operations.prepare(ID, &self.plan).unwrap().plan_digest;
        app.operations.claim(ID, &digest).unwrap();
        let receipt = json!({
            "slot": 1, "source_hex": hex(&self.source),
            "destination_hex": self.ack.as_deref().map(hex),
        });
        let mut container = vec![0x33; 3 * 0xF0];
        container[0xF0..0x1E0].copy_from_slice(&self.observed);
        let mut observed = self.owner;
        observed["container_hex"] = json!(hex(&container));
        let mut edits = Vec::new();
        let state = app
            .settle_inserted_slot(
                ID,
                &self.plan,
                &receipt,
                &observed,
                observation,
                |owner, slot, before, after| {
                    assert_eq!(slot, 1);
                    assert_eq!(
                        owner,
                        Some(InventoryOwner {
                            manager: 5,
                            data: 6
                        })
                    );
                    assert_eq!(&container[0xF0..0x1E0], before);
                    edits.push(after.to_vec());
                    if fail_at == Some(edits.len()) {
                        return Ok(false);
                    }
                    container[0xF0..0x1E0].copy_from_slice(after);
                    Ok(true)
                },
            )
            .unwrap();
        drop(app);
        let mut restarted = open();
        let stored = restarted.operations.snapshot(ID).unwrap().receipt.unwrap();
        if state["state"] == "verified" {
            assert_eq!(stored["container_sha256"], sha256_hex(&container));
        }
        assert_eq!(restarted.status(ID).unwrap(), state);
        assert_eq!(restarted.recover(ID).unwrap(), state);
        assert_eq!(restarted.execute(ID, &digest).unwrap(), state);
        assert!(restarted.operations.claim(ID, &digest).is_err());
        (state, stored, edits)
    }
}

#[test]
fn new_item_clear_is_the_only_additional_destination_difference() {
    let sample = InsertedGear::new();
    let source = &sample.source;
    let free = hex_decode(sample.plan["container_hex"].as_str().unwrap()).unwrap();
    let check =
        |dst: &[u8], src: &[u8]| classify_destination_mismatch(dst, src, &free[..0xF0], 123, false);
    let observed = &sample.observed;
    assert_eq!(check(observed, source).unwrap_err().first_diff_offset, 0x18);
    let inspect = |dst: &[u8]| {
        MarkReview::inspect(
            EquipmentAbi::Pc30101,
            &sample.plan,
            Observation::JustInserted,
            source,
            Some(dst),
            dst,
        )
    };
    let review = inspect(observed);
    assert_eq!(review, MarkReview::Restore);
    assert!(check(observed, &review.comparison_source(source)).is_ok());
    // Even if the native acknowledgement and the first read agree on
    // corrupted bytes, the independent full-slot comparison must reject.
    for bit in 0..(0xF0 * 8) {
        let mut changed = observed.clone();
        changed[bit / 8] ^= 1 << (bit % 8);
        let review = inspect(&changed);
        let valid = check(&changed, &review.comparison_source(source)).is_ok();
        assert_eq!(valid, bit == 0x18 * 8 + 1, "bit {bit}");
        assert!(!valid || review == MarkReview::Marked);
    }
}

#[test]
fn new_item_correction_preserves_the_verified_skill_and_every_other_bit() {
    for skill in [None, Some(0x91b3)] {
        let mut gear = InsertedGear::new();
        let mut expected = gear.observed.clone();
        if let Some(id) = skill {
            gear.plan["enhanced_skill"] = json!(id);
            expected = with_enhanced_skill(&expected, id).unwrap();
        }
        let (state, _, edits) = gear.settle(Observation::JustInserted, None);
        assert_eq!(state["state"], "verified");
        assert_eq!(state["new_item_mark"], "present");
        assert_eq!(edits.len(), if skill.is_some() { 2 } else { 1 });
        if skill.is_some() {
            assert_eq!(edits[0], expected);
        }
        expected[0x18] |= 2;
        assert_eq!(edits.last(), Some(&expected));
    }
}

#[test]
fn new_item_does_not_remark_on_recovery_or_after_viewing() {
    for observation in [Observation::JustInserted, Observation::Recovery] {
        for (ack_new, observed_new, mark) in [(true, true, "present"), (true, false, "absent")] {
            let mut gear = InsertedGear::new();
            if ack_new {
                gear.ack.as_mut().unwrap()[0x18] |= 2;
            }
            if observed_new {
                gear.observed[0x18] |= 2;
            }
            let (result, _, edits) = gear.settle(observation, None);
            assert!(edits.is_empty());
            assert_eq!(result["state"], "verified");
            assert_eq!(result["new_item_mark"], mark);
        }
    }
    let (result, _, edits) = InsertedGear::new().settle(Observation::Recovery, None);
    assert_eq!(result["new_item_mark"], "absent");
    assert!(edits.is_empty());
}

#[test]
fn new_item_unconfirmed_is_durable_and_never_resubmits() {
    for (skill, rejected_edit) in [(false, 1), (true, 1), (true, 2)] {
        let mut gear = InsertedGear::new();
        if skill {
            gear.plan["enhanced_skill"] = json!(0x91b3);
        }
        let (result, stored, edits) = gear.settle(Observation::JustInserted, Some(rejected_edit));
        assert_eq!(edits.len(), rejected_edit);
        assert_eq!(result["state"], "dispatched_unverified");
        assert!(stored["container_sha256"].is_null());
        if skill && rejected_edit == 1 {
            assert!(result["new_item_mark"].is_null());
            assert_eq!(result["enhanced_skill_unverified"], true);
        } else {
            assert_eq!(result["new_item_mark"], "unconfirmed");
            assert!(result["enhanced_skill_unverified"].is_null());
        }
    }
}

#[test]
fn new_item_requires_bound_owner_source_and_acknowledgement() {
    for fault in [
        "manager",
        "data",
        "process_creation_time",
        "missing",
        "short",
        "stale",
        "no_pickup",
        "old_plan",
        "foreign_serial",
        "foreign_marked",
        "changed_flag",
        "changed_effect",
    ] {
        let mut gear = InsertedGear::new();
        match fault {
            "manager" | "data" | "process_creation_time" => gear.owner[fault] = json!(9),
            "missing" => gear.ack = None,
            "short" => gear.ack.as_mut().unwrap().truncate(0xef),
            "stale" => gear.ack.as_mut().unwrap()[0x28] ^= 1,
            "no_pickup" => {
                gear.observed[0x18] &= !0x80;
                gear.ack = Some(gear.observed.clone());
            }
            "old_plan" => {
                gear.plan.as_object_mut().unwrap().remove("new_item_policy");
            }
            "foreign_serial" | "foreign_marked" => {
                gear.plan["serial"] = json!(88);
                if fault == "foreign_marked" {
                    gear.observed[0x18] |= 2;
                    gear.ack = Some(gear.observed.clone());
                }
            }
            "changed_flag" => gear.observed[0x1a] ^= 8,
            "changed_effect" => gear.observed[0x4a] ^= 1,
            _ => unreachable!(),
        }
        let (result, _, edits) = gear.settle(Observation::JustInserted, None);
        assert!(edits.is_empty(), "{fault}");
        assert_eq!(result["state"], "dispatched_unverified", "{fault}");
        assert!(result["new_item_mark"].is_null(), "{fault}");
    }
}

#[test]
fn new_item_policy_is_only_bound_for_known_fresh_equipment() {
    for abi in [
        EquipmentAbi::Pc202,
        EquipmentAbi::Pc30001,
        EquipmentAbi::Pc30002,
        EquipmentAbi::Pc30101,
    ] {
        for class in [None, Some(0), Some(1), Some(2), Some(3), Some(4), Some(9)] {
            for flags in [0, 2, 0x80, 0x82] {
                let mut preview = [0; 0xf0];
                preview[0x18] = flags;
                let mut plan = json!({});
                new_item::bind(abi, class, &preview, &mut plan);
                assert_eq!(
                    new_item::enabled(abi, &plan),
                    abi == EquipmentAbi::Pc30101 && matches!(class, Some(1..=3)) && flags == 2
                );
            }
        }
    }
}
