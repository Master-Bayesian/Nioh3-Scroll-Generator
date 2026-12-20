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
