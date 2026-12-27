//! Restore proof uses the complete set of intended roles. No OS recycling.

#[test]
fn restart_pins_every_required_bundle_before_moving_any_selected_backup() {
    let root = TempRoot::new("recovery-dependencies");
    let save = write_generation(&root.0);
    let state = root.0.join("public");
    let private = root.0.join("private");
    let open = || SaveTransactionHost::new(&private).with_backup_root(state.join("backups"));
    let host = open();
    let make = |action: &str| {
        host.write_backup(
            &entropy_id(),
            action,
            &capture_related_fingerprints(&save).unwrap(),
        )
        .unwrap()
        .id
    };
    let source = make("edit");
    let unrelated = make("pre-restore-checkpoint");
    let ordinary = make("edit");
    let (op, checkpoint, mut j) =
        pending_restore(&host, &save, b"new-main", b"new-backup", &source);
    let mut r = receipt_record(&entropy_id(), ReceiptOutcome::Pending);
    r.backup_id = Some(ordinary.clone());
    host.write_receipt(&r).unwrap();
    r.outcome = ReceiptOutcome::Uncertain;
    host.write_receipt(&r).unwrap();
    let unlocked = host.backup_dependencies().unwrap();
    for id in [&source, &checkpoint, &ordinary] {
        assert!(unlocked.requires(id));
    }
    assert!(!unlocked.requires(&unrelated));
    let host = open();
    let mut seen = Vec::new();
    let mut recycle = |ids: &[&str]| {
        let names = ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        host.recycle_with(&state, &save, &names, true, |_, id| {
            seen.push(id.to_owned());
            Ok(())
        })
    };
    for id in [&source, &checkpoint, &ordinary] {
        assert!(matches!(
            recycle(&[&unrelated, id]),
            Err(SaveReadError::BackupRequired)
        ));
    }
    assert!(recycle(&[&unrelated, "not-a-bundle"]).is_err());
    recycle(&[&unrelated, &unrelated]).unwrap();
    assert_eq!(seen, vec![unrelated]);
    // A checkpoint can be visible without a journal. After a reviewed
    // acknowledgement, only the still outstanding independent edit is pinned.
    j["source_backup_directory"] = json!("conflict");
    set_journal(&host, &checkpoint, &j);
    assert_eq!(
        host.settle_unresolved(&op, &save, None, true)
            .unwrap()
            .unwrap()
            .outcome,
        ReceiptOutcome::Acknowledged
    );
    let after = open().backup_dependencies().unwrap();
    assert!(!after.requires(&source));
    assert!(!after.requires(&checkpoint));
    assert!(after.requires(&ordinary));
    assert!(host.backup_dir(&source).is_dir());
    assert!(host.backup_dir(&checkpoint).is_dir());
}

use super::*;
use serde_json::json;

#[test]
fn a_shared_backup_root_protects_both_ledgers_and_different_save_copies() {
    let root = TempRoot::new("mixed-ledgers");
    let original = write_generation(&root.0.join("local"));
    let copy = write_generation(&root.0.join("copy"));
    let state = root.0.join("public");
    let public = SaveTransactionHost::new(&state);
    let private = SaveTransactionHost::new(&state.join("protected-internal"))
        .with_backup_root(public.backup_root.clone());
    let files = capture_related_fingerprints(&original).unwrap();
    let mut ids = Vec::new();
    for host in [&public, &private] {
        let id = entropy_id();
        let backup = host.write_backup(&id, "edit", &files).unwrap().id;
        let mut pending = receipt_record(&id, ReceiptOutcome::Pending);
        pending.backup_id = Some(backup.clone());
        host.write_receipt(&pending).unwrap();
        ids.push(backup);
    }
    let independent = public
        .write_backup(&entropy_id(), "edit", &files)
        .unwrap()
        .id;
    let cli = SaveTransactionHost::for_backup_management(&state);
    for host in [&private, &cli] {
        for name in &ids {
            assert!(host.backup_dependencies().unwrap().requires(name));
            assert!(matches!(
                host.recycle_with(
                    &state,
                    &copy,
                    std::slice::from_ref(name),
                    true,
                    |_, _| panic!("moved a pinned backup")
                ),
                Err(SaveReadError::BackupRequired)
            ));
        }
    }
    let lane = private.lock_backup_root().unwrap();
    assert!(cli
        .recycle_with(
            &state,
            &copy,
            std::slice::from_ref(&independent),
            true,
            |_, _| panic!("shared lane was bypassed")
        )
        .is_err());
    drop(lane);
    cli.recycle_with(&state, &copy, &[independent], true, |_, _| {
        assert!(private.lock_backup_root().is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn an_outer_restore_cannot_lose_its_checkpoint_if_the_private_record_is_missing() {
    let root = TempRoot::new("outer-restore");
    let save = write_generation(&root.0);
    let state = root.0.join("state");
    let public = SaveTransactionHost::new(&state);
    let private = SaveTransactionHost::new(&state.join("protected-internal"))
        .with_backup_root(public.backup_root.clone());
    let (op, id, j) = pending_restore(&private, &save, b"new-main", b"new-backup", "source");
    set_journal(&private, &id, &j);
    fs::create_dir_all(public.receipt_dir()).unwrap();
    let file = public.receipt_dir().join(format!("{op}.json"));
    let mut intent = json!({"operation_id":op,"save_id":"example","commit_status":"executing","details":{"kind":"restore"}});
    fs::write(&file, intent.to_string()).unwrap();
    let record = private.receipt_dir().join(format!("{op}.json"));
    fs::rename(&record, record.with_extension("detached")).unwrap();
    assert!(!private.restore_not_started(&op).unwrap());
    assert!(private.restore_not_started(&entropy_id()).unwrap());
    let pins = private.backup_dependencies().unwrap();
    assert!(pins.requires("source") && pins.requires(&id));
    fs::rename(private.backup_dir(&id), private.backup_dir("renamed")).unwrap();
    let pins = private.backup_dependencies().unwrap();
    assert!(pins.requires("source"));
    let page = crate::backup::backup_page(&state, 76561198000000000, 0, true).unwrap();
    assert!(page
        .iter()
        .any(|row| row.entry.backup_id == "renamed" && pins.requires_listing(row)));
    assert!(matches!(
        private.recycle_with(&state, &save, &["renamed".into()], true, |_, _| panic!(
            "renamed checkpoint must survive"
        )),
        Err(SaveReadError::BackupRequired)
    ));
    intent["commit_status"] = json!("acknowledged");
    fs::write(&file, intent.to_string()).unwrap();
    let released = private.backup_dependencies().unwrap();
    assert!(!released.requires("source") && !released.requires(&id));
}

#[test]
fn an_inaccessible_ledger_cannot_approve_cleanup() {
    let root = TempRoot::new("unreadable-claims");
    let host = SaveTransactionHost::new(&root.0);
    fs::write(host.receipt_dir(), b"not a directory").unwrap();
    assert!(host.backup_dependencies().is_err());
    assert!(host.authoritative_receipts().is_err());
}

fn pending_restore(
    host: &SaveTransactionHost,
    save: &Path,
    main: &[u8],
    backup: &[u8],
    source_id: &str,
) -> (String, String, Value) {
    let operation = entropy_id();
    let mut receipt = receipt_record(&operation, ReceiptOutcome::Pending);
    receipt.kind = PlanKind::Restore.label().to_owned();
    receipt.backup_id = Some(source_id.to_owned());
    receipt.candidate_sha256 = Some(sha256_hex(main));
    let prior = capture_related_fingerprints(save).unwrap();
    let written = host
        .write_backup(&operation, "pre-restore-checkpoint", &prior)
        .unwrap();
    // The real writer binds both the role list and source digests to a
    // separate manifest. Exercise that binding even in byte-sized fixtures.
    let source = host.backup_dir(source_id);
    let manifest_path = source.join("backup-manifest.json");
    if !manifest_path.exists() {
        let bytes = fs::read(host.backup_dir(&written.id).join("backup-manifest.json")).unwrap();
        let mut manifest: crate::backup::BackupManifest = serde_json::from_slice(&bytes).unwrap();
        manifest.operation_id = entropy_id();
        manifest.action = "edit".into();
        fs::create_dir_all(&source).unwrap();
        manifest.backup_files = [
            (SaveRole::Main, save.to_owned(), main),
            (SaveRole::GameBackup, backup_path(save), backup),
        ]
        .into_iter()
        .map(|(role, path, bytes)| {
            let file = crate::backup::role_backup_file(role);
            fs::write(source.join(file), bytes).unwrap();
            crate::backup::BackupFileEntry {
                source_role: role.label().into(),
                source_path: path.display().to_string(),
                backup_file: file.into(),
                size: bytes.len() as u64,
                sha256: sha256_hex(bytes),
            }
        })
        .collect();
        fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    }
    let journal = json!({
        "schema":"nioh3-save-restore-journal/v1","operation_id":operation,
        "state":"prepared","steam_account_id":76561198000000000u64,"save_slot_index":0,
        "rollback_checkpoint_directory":written.id,"source_backup_directory":source_id,
        "source_manifest_sha256":sha256_hex(&fs::read(manifest_path).unwrap()),
        "targets":["main_save","game_backup"],"role_results":[
            {"role":"main_save","target_path":save,"source_sha256":sha256_hex(main),
                "target_before_sha256":prior[0].sha256,"target_existed_before":true},
            {"role":"game_backup","target_path":backup_path(save),"source_sha256":sha256_hex(backup),
                "target_before_sha256":prior[1].sha256,"target_existed_before":prior[1].exists}
        ]
    });
    host.write_receipt(&receipt).unwrap();
    (operation, written.id, journal)
}

fn set_journal(host: &SaveTransactionHost, id: &str, journal: &Value) {
    fs::write(
        host.backup_dir(id).join("restore-journal.json"),
        journal.to_string(),
    )
    .unwrap();
}

#[test]
fn interrupted_restore_accounts_for_every_target_including_unchanged_and_absent() {
    use ReceiptOutcome::{Committed, NotCommitted, Pending};
    for (name, outcome) in [
        ("different", NotCommitted),
        ("unchanged-companion", NotCommitted),
        ("absent-companion", NotCommitted),
        ("mixed", Pending),
        ("after", Committed),
        ("after-unchanged", Committed),
        ("after-absent", Committed),
        ("both", Committed),
        ("external", Pending),
        ("missing", Pending),
    ] {
        let root = TempRoot::new(name);
        let save = write_generation(&root.0);
        let host = SaveTransactionHost::new(&root.0.join("state"));
        let target = backup_path(&save);
        if name.contains("absent") {
            fs::remove_file(&target).unwrap();
        }
        let a = if name == "both" {
            b"main-generation".as_slice()
        } else {
            b"new-main"
        };
        let b = if name == "both" || name.contains("unchanged") {
            b"game-backup".as_slice()
        } else {
            b"new-backup"
        };
        let (operation, id, journal) = pending_restore(&host, &save, a, b, "source");
        set_journal(&host, &id, &journal);
        if name.starts_with("after") {
            fs::write(&save, a).unwrap();
            fs::write(&target, b).unwrap();
        }
        if name == "mixed" {
            fs::write(&target, b).unwrap();
        }
        if name == "external" {
            fs::write(&target, b"unrelated").unwrap();
        }
        if name == "missing" {
            fs::remove_file(&target).unwrap();
        }
        let old = fs::read(&save).unwrap();
        let receipt = host
            .settle_unresolved(&operation, &save, None, false)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.outcome, outcome, "{name}");
        if name == "both" {
            assert!(receipt
                .settlement_proof()
                .is_some_and(|p| p.contains("identical")));
        }
        assert_eq!(fs::read(&save).unwrap(), old);
        assert_eq!(
            host.unresolved_target_operation(&save).unwrap().is_some(),
            outcome == Pending
        );
        if outcome == Pending {
            assert_eq!(
                host.settle_unresolved(&operation, &save, None, true)
                    .unwrap()
                    .unwrap()
                    .outcome,
                ReceiptOutcome::Acknowledged
            );
        }
    }
}

#[test]
fn incomplete_or_contradictory_evidence_cannot_reduce_the_set_of_restore_targets() {
    for case in [
        "skipped",
        "absent-flag",
        "extra",
        "missing-path",
        "wrong-path",
        "wrong-slot",
        "no-targets",
        "duplicate",
        "invalid-before",
        "wrong-source",
        "malformed",
        "truncated-targets",
        "truncated-both",
        "missing-source",
        "corrupt-source",
        "wrong-operation",
    ] {
        let root = TempRoot::new(case);
        let save = write_generation(&root.0);
        let host = SaveTransactionHost::new(&root.0.join("state"));
        let (operation, id, mut j) =
            pending_restore(&host, &save, b"new-main", b"new-backup", "source");
        match case {
            "skipped" => {
                j["role_results"].as_array_mut().unwrap().pop();
            }
            "absent-flag" => j["role_results"][1]["target_existed_before"] = json!(false),
            "extra" => j["targets"] = json!(["main_save", "game_backup", "system_save"]),
            "missing-path" => j["role_results"][1]["target_path"] = Value::Null,
            "wrong-path" => j["role_results"][1]["target_path"] = json!(save),
            "wrong-slot" => j["save_slot_index"] = json!(256),
            "no-targets" => j["targets"] = Value::Null,
            "duplicate" => j["role_results"][1] = j["role_results"][0].clone(),
            "invalid-before" => j["role_results"][1]["target_before_sha256"] = json!("bad"),
            "wrong-source" => j["source_backup_directory"] = json!("different"),
            "malformed" => j = Value::Null,
            "truncated-targets" => j["targets"] = json!(["main_save"]),
            "truncated-both" | "missing-source" | "corrupt-source" => {
                j["targets"] = json!(["main_save"]);
                j["role_results"].as_array_mut().unwrap().pop();
                fs::write(backup_path(&save), b"new-backup").unwrap();
                let manifest = host.backup_dir("source").join("backup-manifest.json");
                if case == "missing-source" {
                    fs::rename(&manifest, manifest.with_extension("detached")).unwrap();
                }
                if case == "corrupt-source" {
                    fs::write(&manifest, b"bad").unwrap();
                }
            }
            "wrong-operation" => j["operation_id"] = json!(entropy_id()),
            _ => unreachable!(),
        }
        set_journal(&host, &id, &j);
        if case == "corrupt-source" {
            let unrelated = root.0.join("2222/SAVEDATA00/SAVEDATA.BIN");
            assert!(host
                .unresolved_target_operation(&unrelated)
                .unwrap()
                .is_none());
        }
        let receipt = host
            .settle_unresolved(&operation, &save, None, false)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Pending, "{case}");
        assert!(host.unresolved_target_operation(&save).unwrap().is_some());
    }
}
