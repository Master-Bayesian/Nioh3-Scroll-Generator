use crate::broker::Broker;
use crate::worker::{protected_backend, search_backend, RustProtectedEnv, RustSearchEnv};
use base64::Engine;
use serde_json::json;

#[test]
fn packaged_worker_environment_keeps_the_manifest_authoritative() {
    use crate::worker::isolate_packaged_worker_environment;
    let names = [
        "NIOH3_RUST_SEARCH_WORKER",
        "NIOH3_RUST_PROTECTED_WORKER",
        "NIOH3_SEED_ACCELERATOR",
        "NIOH3_EFFECT_PREIMAGE_ACCELERATOR",
        "NIOH3_SAVE_HOST_FAULT",
        "NIOH3_SAVE_LEDGER_FAULT",
    ];
    for packaged in [false, true] {
        let mut command = tokio::process::Command::new("fixture.exe");
        for name in names {
            command.env(name, "old-folder-override");
        }
        command.env("NIOH3_SCROLL_LOCALE", "ja-JP");
        command.env("NIOH3_STATE_ROOT", "isolated-state");
        isolate_packaged_worker_environment(&mut command, packaged);
        let environment = command
            .as_std()
            .get_envs()
            .collect::<std::collections::HashMap<_, _>>();
        for name in names {
            assert_eq!(
                environment[std::ffi::OsStr::new(name)],
                if packaged {
                    None
                } else {
                    Some(std::ffi::OsStr::new("old-folder-override"))
                }
            );
        }
        assert_eq!(
            environment[std::ffi::OsStr::new("NIOH3_SCROLL_LOCALE")],
            Some(std::ffi::OsStr::new("ja-JP"))
        );
        assert_eq!(
            environment[std::ffi::OsStr::new("NIOH3_STATE_ROOT")],
            Some(std::ffi::OsStr::new("isolated-state"))
        );
    }
}

#[test]
fn qq_invite_accepts_only_the_official_group_protocol_shape() {
    let html = r#"<script>var qsig = "tencent:\/\/groupwpa\/?subcmd=all\u0026param=7b2267726f757055696e223a313130363330323437397d";</script>"#;
    assert_eq!(
        crate::qq_protocol_from_html(html).as_deref(),
        Some("tencent://groupwpa/?subcmd=all&param=7b2267726f757055696e223a313130363330323437397d&jump_from=webapi")
    );
    assert!(crate::qq_protocol_from_html(
        r#"var qsig = "https:\/\/attacker.invalid\/?subcmd=all\u0026param=7b22";"#
    )
    .is_none());
    assert!(crate::qq_protocol_from_html(
        r#"var qsig = "tencent:\/\/groupwpa\/?subcmd=other\u0026param=7b2267726f757055696e223a313130363330323437397d";"#
    )
    .is_none());
    assert!(crate::qq_protocol_from_html(
        r#"var qsig = "tencent:\/\/groupwpa\/?subcmd=all\u0026param=7b2267726f757055696e223a393939393939393939397d";"#
    )
    .is_none());
}

#[test]
fn javascript_signature_and_package_paths() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../test-fixtures/signed-update.json")).unwrap();
    let key: [u8; 32] = base64::engine::general_purpose::STANDARD
        .decode(fixture["publicKey"].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let manifest: crate::update::Manifest =
        serde_json::from_value(fixture["manifest"].clone()).unwrap();
    crate::update::validate_with_key(&manifest, key).unwrap();
    assert!(
        crate::update::validate(&manifest).is_err(),
        "Synthetic key cannot sign production updates"
    );
    let mut changed = manifest.clone();
    changed.notes.push('!');
    assert!(crate::update::validate_with_key(&changed, key).is_err());
    for path in [
        "../escape",
        "C:/escape",
        "NUL.zip",
        "COM1.zip",
        "con .zip",
        "a/../b",
        "a\\b",
        "/absolute",
        "trailing.",
    ] {
        assert!(!crate::package::safe_relative(path), "{path}");
    }
}

#[test]
fn real_update_helper_preserves_rollback_until_acknowledgement() {
    use crate::package::{hash_file, ENTRY};
    use std::path::Path;
    fn fixture(root: &Path, version: &str, valid: bool) {
        let paths = [
            ENTRY,
            "worker/nioh3-search-worker.exe",
            "worker/nioh3-protected-worker.exe",
            "packages/contracts/request.schema.json",
            "packages/contracts/response.schema.json",
            "packages/contracts/protected-request.schema.json",
            "packages/contracts/protected-response.schema.json",
        ];
        let mut files = vec![];
        for name in paths {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            if name == ENTRY && valid {
                std::fs::copy(
                    std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                        .join("System32/whoami.exe"),
                    &path,
                )
                .unwrap();
            } else {
                std::fs::write(&path, format!("{name} {version}")).unwrap();
            }
            files.push(json!({"path":name,"size":std::fs::metadata(&path).unwrap().len(),"sha256":hash_file(&path).unwrap()}));
        }
        crate::storage::write_json(
            &root.join("build-manifest.json"),
            &json!({"schema":"nioh3-tauri-manifest/v1","version":version,"files":files}),
        )
        .unwrap();
    }
    let root = std::env::temp_dir().join(format!("nioh3-tauri-install-{}", uuid::Uuid::new_v4()));
    let profile = root.join("profile");
    let cache = profile.join("updates");
    let folder = cache.join(uuid::Uuid::new_v4().to_string());
    let stage = folder.join("package");
    let target = root.join("installed");
    fixture(&target, "0.7.1", true);
    std::fs::write(target.join("uninstall.exe"), "installer-owned-uninstaller").unwrap();
    fixture(&stage, "0.7.2", true);
    let helper = cache.join("apply-update.ps1");
    std::fs::write(&helper, include_str!("../apply-update.ps1")).unwrap();
    let apply = |source: &Path| {
        let mut cmd = std::process::Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&helper)
        .args(["-ProcessId", "2147483647", "-Target"])
        .arg(&target)
        .arg("-Staged")
        .arg(source)
        .arg("-ManifestHash")
        .arg(hash_file(&source.join("build-manifest.json")).unwrap())
        .arg("-Profile")
        .arg(&profile)
        // Explorer and shortcuts may give Studio its own folder as the CWD.
        // The inherited handle must be released by the helper before rename.
        .current_dir(&target);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.output().unwrap()
    };
    let result = apply(&stage);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report = cache.join("last-update-result.json");
    let receipt: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap();
    let previous = std::path::PathBuf::from(receipt["previous"].as_str().unwrap());
    assert!(previous.exists());
    assert_eq!(
        std::fs::read(target.join("uninstall.exe")).unwrap(),
        b"installer-owned-uninstaller"
    );
    let before = std::fs::read(target.join("build-manifest.json")).unwrap();
    let broken = root.join("broken");
    fixture(&broken, "0.7.3", false);
    assert!(!apply(&broken).status.success());
    assert_eq!(
        std::fs::read(target.join("build-manifest.json")).unwrap(),
        before
    );
    assert!(std::fs::read_dir(&root).unwrap().all(|e| {
        let n = e.unwrap().file_name().to_string_lossy().into_owned();
        !n.contains(".failed-") && !n.contains(".update-")
    }));
    crate::storage::write_json(&report, &receipt).unwrap();
    let updater = crate::update::Updater::new(
        cache.clone(),
        crate::state_roots::ProfileMode::Isolated,
        true,
        || None,
    );
    std::fs::write(previous.join("user-save.bin"), "User file").unwrap();
    assert!(updater.cleanup(&target).unwrap_err().contains("USER_FILES"));
    assert!(previous.join("user-save.bin").exists());
    std::fs::remove_file(previous.join("user-save.bin")).unwrap();
    updater.cleanup(&target.canonicalize().unwrap()).unwrap();
    assert!(!previous.exists());
    assert!(!folder.exists());
    assert_eq!(
        std::fs::read(target.join("build-manifest.json")).unwrap(),
        before
    );
    updater.cleanup(&target).unwrap();
}

#[tokio::test]
#[ignore = "starts the built Rust workers: set NIOH3_RUST_SEARCH_WORKER and NIOH3_RUST_PROTECTED_WORKER"]
async fn real_worker_search_validation_and_private_transfers() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();
    let data = std::env::temp_dir().join(format!("nioh3-tauri-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data).unwrap();
    let broker = Broker::new(root, data.clone(), data, false);
    let hello = broker
        .dispatch("core:handshake", json!(null))
        .await
        .unwrap();
    assert_eq!(hello["role"], "offline_search");
    let params = json!({"context_digest":hello["context"]["context_digest"],"result_count":2,"page_trials":100000,"job_trials":1000000,"allow_cpu_fallback":true,"resume_token":null,"query":{"playthrough":3,"rarity":4,"level":180,"primary_effect_ids":[44634],"required_secondary_ids":[],"required_secondary_id_groups":[],"grace_effect_id":null,"minimum_roll_percent_by_effect_id":[],"auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],"required_special_rule_keys":[],"required_special_rule_key_groups":[],"required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}}});
    let mut invalid = params.clone();
    invalid["result_count"] = json!(true);
    assert!(broker
        .dispatch("core:start", invalid)
        .await
        .unwrap_err()
        .contains("INVALID_REQUEST"));
    let started = broker.dispatch("core:start", params.clone()).await.unwrap();
    let mut job = started.clone();
    for _ in 0..300 {
        job = broker
            .dispatch("core:snapshot", started["job_id"].clone())
            .await
            .unwrap();
        if ["completed", "failed", "cancelled"].contains(&job["state"].as_str().unwrap()) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    assert_eq!(job["state"], "completed", "{job}");
    assert_eq!(job["candidates"].as_array().unwrap().len(), 2);
    assert_eq!(job["candidates"][0]["effects"][0]["effect_id"], 44634);
    let retained = broker
        .dispatch(
            "review:retain",
            json!({"job_id":job["job_id"],"candidate_id":job["candidates"][0]["candidate_id"]}),
        )
        .await
        .unwrap();
    assert_eq!(retained.as_object().unwrap().len(), 1);
    assert!(retained["reference_id"].is_string());
    assert_eq!(
        broker.dispatch("core:current", json!(null)).await.unwrap()["submitted"],
        params
    );
    for method in [
        "save.template",
        "save.count_edit_source",
        "save.materialize_live_many",
        "runtime.export",
    ] {
        assert_eq!(
            broker
                .dispatch("operations:execute", json!({"method":method,"params":{}}))
                .await
                .unwrap_err(),
            "PRIVATE_OR_UNKNOWN_OPERATION"
        );
    }
    let host = broker.host("save").await.unwrap();
    host.handshake().await.unwrap();
    assert!(host.close().await);
    assert!(host.close().await, "Closing a safe host twice must succeed");
    assert!(broker.shutdown().await);
}

#[test]
fn support_log_persists_closed_metadata_only() {
    let data = std::env::temp_dir().join(format!("nioh3-log-test-{}", uuid::Uuid::new_v4()));
    let account = format!("7656{}", "1".repeat(13));
    let private = format!(
        "request={account} state=CANARY save_path=C:/Users/player/save\r\nrecord_hex={}",
        "ab".repeat(9000)
    );
    for category in [
        "worker-request",
        "worker-response",
        "visual-addon",
        "runtime-stderr",
        "client",
    ] {
        crate::storage::log(&data, category, &format!(
            "method=runtime.player_resources action=inspect elapsed_ms=12 {private} {{\"state\":\"CANARY\",\"params\":{{\"rows\":47291}}}}"
        ));
    }
    let text = std::fs::read_to_string(data.join("logs/desktop.log")).unwrap();
    assert_eq!(text.lines().count(), 5);
    assert!(text.lines().all(|line| line.len() <= 299
        && line.contains("Z [")
        && line.ends_with("method=runtime.player_resources action=inspect elapsed_ms=12")));
    assert!(!text.contains(&account));
    assert_eq!(crate::storage::support_log_tail(&data, 4096), text);
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn first_failures_are_bounded_per_session_and_distinct_per_root() {
    let fixture = std::env::temp_dir().join(format!("nioh3-logs-{}", uuid::Uuid::new_v4()));
    let session = crate::storage::SessionLog::default();
    let other = crate::storage::SessionLog::default();
    let held = fixture.join("0");
    session.log(&held, "worker-error", "code=WORKER_PIPE_CLOSED");
    for i in 0..5 {
        other.log(
            &fixture.join(i.to_string()),
            "worker-error",
            "code=PC30001_INVALID_DATA",
        );
    }
    assert!(other.first_failure(&held).is_none());
    for i in 1..5 {
        assert!(other
            .first_failure(&fixture.join(i.to_string()))
            .unwrap()
            .ends_with("code=PC30001_INVALID_DATA"));
    }
    session.log(&held, "worker-error", "code=PC30001_INVALID_DATA");
    assert!(session
        .first_failure(&held)
        .unwrap()
        .ends_with("code=WORKER_PIPE_CLOSED"));
    std::fs::remove_dir_all(fixture).unwrap();
}

#[test]
fn equipment_failure_cause_survives_both_projections_without_exporting_details() {
    let session = crate::storage::SessionLog::default();
    let root = std::env::temp_dir().join(format!("nioh3-equipment-log-{}", uuid::Uuid::new_v4()));
    for code in [
        "EQUIPMENT_ADDITION_RESULT_EXPECTED",
        "EQUIPMENT_BACKUP_SOURCE_REQUIRED",
        "EQUIPMENT_INVENTORY_FULL",
        "EQUIPMENT_ADD_PENDING",
        "EQUIPMENT_ADD_NATIVE_PENDING",
        "EQUIPMENT_ADD_BUSY",
        "EQUIPMENT_ADD_BUILD",
        "EQUIPMENT_ADD_PREVIEW_CHANGED",
        "EQUIPMENT_ADD_SOURCE_CHANGED",
        "EQUIPMENT_ADD_BACKUP_CHANGED",
        "EQUIPMENT_ADD_CHECKPOINT",
        "EQUIPMENT_ADD_INVENTORY_CHANGED",
        "EQUIPMENT_ADD_SKILL_UNVERIFIED",
        "EQUIPMENT_ADD_UNCERTAIN",
        "EQUIPMENT_ADD_UNVERIFIED",
        "EQUIPMENT_ADD_REJECTED",
    ] {
        let fields = json!({
            "method":"runtime.equipment_add_execute", "state":"rejected_before_insertion",
            "phase":"dispatch", "code":code, "operation_id":"PRIVATE_ID", "detail":"PRIVATE_INPUT",
        });
        session.log(
            &root,
            "client",
            &format!("[automatic-failure] channel=operations:snapshot {fields}"),
        );
    }
    let exported = crate::storage::support_log_tail(&root, 16_000);
    assert_eq!(exported.lines().count(), 16);
    assert!(exported.lines().all(|line| line.len() <= 299
        && line.contains("method=runtime.equipment_add_execute")
        && line.contains("phase=dispatch")
        && line.contains("state=rejected_before_insertion")
        && line.contains("code=EQUIPMENT_")
        && !line.contains("PRIVATE")));
    assert!(session
        .first_failure(&root)
        .unwrap()
        .contains("EQUIPMENT_ADDITION_RESULT_EXPECTED"));
    assert!(crate::storage::safe_code("EQUIPMENT_UNLISTED_CANARY").is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn client_channels_and_typed_outcomes_survive_pinning_and_export() {
    let session = crate::storage::SessionLog::default();
    for (channel, code) in [
        ("core:start", "SEARCH_INVALID_REQUEST"),
        ("operations:live-add", "INVALID_REQUEST"),
        ("review:update", "INVALID_REQUEST"),
        ("unknown:CANARY", "INVALID_REQUEST"),
    ] {
        let data = std::env::temp_dir().join(format!("nioh3-channel-{}", uuid::Uuid::new_v4()));
        let fields = json!({"code":code,"saved":"true","revealed":1});
        session.log(
            &data,
            "client",
            &format!("[automatic-failure] channel={channel} {fields}"),
        );
        let pinned = session.first_failure(&data).unwrap();
        assert_eq!(
            pinned.contains(&format!("channel={channel}")),
            channel != "unknown:CANARY"
        );
        assert!(pinned.ends_with(&format!("code={code}")));
        assert!(!pinned.contains("saved=") && !pinned.contains("revealed="));
        for fields in [
            json!({"channel":"review:export-loadout","saved":true}),
            json!({"channel":"review:reveal-exported-loadout","revealed":false}),
        ] {
            session.log(&data, "client", &format!("[loadout] {fields}"));
        }
        let text = std::fs::read_to_string(data.join("logs/desktop.log")).unwrap();
        assert_eq!(text.lines().next(), Some(pinned.as_str()));
        assert!(text.contains("channel=review:export-loadout saved=true"));
        assert!(text.contains("channel=review:reveal-exported-loadout revealed=false"));
        assert!(!text.contains("CANARY"));
        assert_eq!(crate::storage::support_log_tail(&data, 4096), text);
        std::fs::remove_dir_all(data).unwrap();
    }
}

#[test]
fn accepted_and_automatic_failure_fit_the_real_sink_with_four_modules() {
    let data = std::env::temp_dir().join(format!("nioh3-lines-{}", uuid::Uuid::new_v4()));
    let names = ["ingot", "fragments", "glory", "clans"];
    let all = names
        .map(|name| format!("{name}:unavailable(memory_read_failed)"))
        .join(",");
    let summary = json!({"method":"runtime.player_resources","role":"runtime","elapsed_ms":u64::MAX,
        "rows":u64::MAX,"modules":all,"cache":"bridge","item":991723});
    crate::storage::log(
        &data,
        "client",
        &format!(
            "[operation] accepted request={} channel=operations:execute {summary}",
            u64::MAX
        ),
    );
    let failures = names
        .map(|name| format!("{name}=memory_read_failed"))
        .join(",");
    crate::storage::log(&data,"client",&format!("[automatic-failure] operations:execute: PLAYER_RESOURCE_MODULE_UNAVAILABLE: runtime.player_resources {failures}"));
    // The TS clientLine formatter keeps two complete modules under its 265-byte body limit.
    let automatic = concat!(
        "[automatic-failure] channel=operations:execute ",
        r#"{"method":"runtime.player_resources","code":"PLAYER_RESOURCE_MODULE_UNAVAILABLE","#,
        r#""modules":"ingot:unavailable(memory_read_failed),fragments:unavailable(memory_read_failed)","omitted":2}"#
    );
    assert!(automatic.len() <= 299 - 34);
    crate::storage::log(&data, "client", automatic);
    let text = std::fs::read_to_string(data.join("logs/desktop.log")).unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(text.lines().last().unwrap().contains(
        "channel=operations:execute method=runtime.player_resources code=PLAYER_RESOURCE_MODULE_UNAVAILABLE"
    ));
    for line in text.lines() {
        assert!(line.len() <= 299 && !line.contains("991723"));
        let suffix = line.split_once(" modules=").unwrap().1;
        let (visible, omitted) = suffix.split_once(" omitted=").unwrap_or((suffix, "0"));
        assert!(visible
            .split(',')
            .all(|part| part.ends_with(":unavailable(memory_read_failed)")));
        assert_eq!(
            visible.split(',').count() + omitted.parse::<usize>().unwrap(),
            4
        );
    }
    assert!(text.contains("omitted=") && text.contains("code=PLAYER_RESOURCE_MODULE_UNAVAILABLE"));
    assert_eq!(crate::storage::support_log_tail(&data, 4096), text);
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn support_log_tail_crosses_rotated_file_boundaries_in_order() {
    let data = std::env::temp_dir().join(format!("nioh3-log-tail-test-{}", uuid::Uuid::new_v4()));
    let logs = data.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let line = |n| format!("2026-12-25T12:34:56.123Z [worker-response] rows={n}\n");
    std::fs::write(logs.join("desktop.2.log"), line(1)).unwrap();
    std::fs::write(logs.join("desktop.1.log"), line(2)).unwrap();
    std::fs::write(logs.join("desktop.log"), line(3)).unwrap();
    assert_eq!(
        crate::storage::support_log_tail(&data, 1024),
        [line(1), line(2), line(3)].concat()
    );
    assert_eq!(
        crate::storage::support_log_tail(&data, 3 * line(1).len() - 1),
        [line(2), line(3)].concat()
    );
    std::fs::write(logs.join("desktop.log"),
        "2026-12-25T12:34:56.123Z [client] [operation] runtime.player_edit {\"params\":{\"value\":47291},\"state\":\"CANARY\"}\nC:/Users/legacy\n").unwrap();
    let tail = crate::storage::support_log_tail(&data, 1024);
    assert!(tail.ends_with("[client] [operation] method=runtime.player_edit\n"));
    assert!(!tail.contains("CANARY") && !tail.contains("47291") && !tail.contains("Users"));
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn support_tail_skips_every_partial_utf8_prefix() {
    let data = std::env::temp_dir().join(format!("nioh3-utf8-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(data.join("logs")).unwrap();
    let line = "2026-12-25T12:34:56.123Z [worker-response] rows=3\n";
    std::fs::write(data.join("logs/desktop.log"), format!("错😀\n{line}")).unwrap();
    for count in 2..=4 {
        assert_eq!(
            crate::storage::support_log_tail(&data, count + line.len()),
            line
        );
    }
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn single_oversized_payload_cannot_exceed_the_segment_limit() {
    let data = std::env::temp_dir().join(format!("nioh3-cap-{}", uuid::Uuid::new_v4()));
    crate::storage::log(&data, "worker-request", &"字".repeat(8_000_000));
    let log = data.join("logs/desktop.log");
    assert!(std::fs::metadata(&log).unwrap().len() <= 300);
    std::fs::File::options()
        .write(true)
        .open(&log)
        .unwrap()
        .set_len(4 * 1024 * 1024)
        .unwrap();
    crate::storage::log(&data, "worker-request", "method=runtime.player_resources");
    assert_eq!(
        std::fs::metadata(data.join("logs/desktop.1.log"))
            .unwrap()
            .len(),
        4 * 1024 * 1024
    );
    assert!(std::fs::metadata(log).unwrap().len() <= 300);
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn live_binding_evidence_survives_the_final_feedback_projection() {
    let session = crate::storage::SessionLog::default();
    let data = std::env::temp_dir().join(format!("nioh3-binding-{}", uuid::Uuid::new_v4()));
    let evidence = "origin=runtime phase=verify game_version=3.1.1.0 reference_match=true";
    let cause = format!("PRESTIGE_UNSUPPORTED: {evidence}");
    let (code, fields) = crate::storage::binding_fields(&cause).expect("verified binding evidence");
    assert_eq!((code, fields.as_str()), ("PRESTIGE_UNSUPPORTED", evidence));
    let line=format!("role=runtime method=runtime.prestige_snapshot error={code} {fields} sha256=PRIVATE_HASH process_id=40001 path=D:/PRIVATE_PATH");
    session.log(&data, "worker-error", &line);
    let first = session.first_failure(&data).expect("saved cause");
    assert!(first.contains(evidence), "{first}");
    assert!(first.len() <= 299 && !first.contains("PRIVATE") && !first.contains("40001"));
    let diagnostic=format!("[automatic-failure] channel=operations:execute {evidence} {{\"method\":\"runtime.prestige_snapshot\",\"code\":\"PRESTIGE_UNSUPPORTED\",\"path\":\"D:/PRIVATE_PATH\"}}");
    session.log(&data, "client", &diagnostic);
    let tail = crate::storage::support_log_tail(&data, 8192);
    assert!(
        tail.lines().filter(|line| line.contains(evidence)).count() >= 2,
        "{tail}"
    );
    assert!(!tail.contains("PRIVATE") && !tail.contains("40001"));
    for bad in [
        cause.replace("3.1.1.0", "3.1.1.65536"),
        cause.replace("3.1.1.0", "3.1.1.01"),
        cause.replace("3.1.1.0", "C:/PRIVATE"),
        cause.replace("true", "false"),
        cause.replace("PRESTIGE_UNSUPPORTED", "PLAYER_RESOURCE_UNSUPPORTED"),
        cause.replace("PRESTIGE_UNSUPPORTED", "READ_FAILED"),
        format!("{cause} address=PRIVATE"),
        format!("{cause} reference_match=true"),
    ] {
        assert!(crate::storage::binding_fields(&bad).is_none());
    }
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn first_actionable_error_is_pinned_across_rotation_and_cleanup_errors() {
    let session = crate::storage::SessionLog::default();
    let data = std::env::temp_dir().join(format!("nioh3-first-{}", uuid::Uuid::new_v4()));
    session.log(
        &data,
        "worker-error",
        "code=PC30001_INVALID_DATA origin=runtime phase=archive_member member=31 C:/Users/CANARY",
    );
    let log = data.join("logs/desktop.log");
    std::fs::File::options()
        .write(true)
        .open(log)
        .unwrap()
        .set_len(4 * 1024 * 1024)
        .unwrap();
    session.log(&data, "worker-error", "code=WORKER_PIPE_CLOSED");
    let pinned = session.first_failure(&data).unwrap();
    assert!(
        pinned.ends_with("code=PC30001_INVALID_DATA origin=runtime phase=archive_member member=31")
    );
    assert!(!pinned.contains("CANARY"));
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn worker_stderr_preserves_utf8_across_arbitrary_pipe_splits() {
    let value = "失败😀 C:/存档/SAVEDATA.BIN";
    for split in 0..=value.len() {
        let mut decoder = crate::storage::Utf8LogDecoder::default();
        let mut decoded = decoder.push(&value.as_bytes()[..split]);
        decoded.push_str(&decoder.push(&value.as_bytes()[split..]));
        decoded.push_str(&decoder.finish());
        assert_eq!(decoded, value);
    }
    let mut decoder = crate::storage::Utf8LogDecoder::default();
    assert_eq!(decoder.push(&[0xff, 0xe4]), "\u{FFFD}");
    assert_eq!(decoder.finish(), "\u{FFFD}");
}

#[tokio::test]
#[ignore = "starts the built Rust workers: set NIOH3_RUST_SEARCH_WORKER and NIOH3_RUST_PROTECTED_WORKER"]
async fn dead_protected_worker_is_replaced_only_after_its_process_exits() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = std::env::temp_dir().join(format!("nioh3-recover-{}", uuid::Uuid::new_v4()));
    let broker = Broker::new(root, data.clone(), data.clone(), false);
    let old = broker.host("save").await.unwrap();
    old.handshake().await.unwrap();
    assert!(!old.can_replace().await);
    old.disconnect_for_test().await; // EOF, not process kill; no game dispatch.
    for _ in 0..100 {
        if old.can_replace().await {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(old.can_replace().await);
    let replacement = broker.host("save").await.unwrap();
    assert!(!std::sync::Arc::ptr_eq(&old, &replacement));
    replacement.handshake().await.unwrap();
    assert!(broker.shutdown().await);
    let _ = std::fs::remove_dir_all(data);
}

/// A protected host owns live game or save state, so a broken pipe may only
/// close its input and let it finish. Shutdown requires an exit observation
/// when the transport can no longer deliver a safe-close acknowledgement.
#[tokio::test]
#[ignore = "starts the built Rust workers: set NIOH3_RUST_SEARCH_WORKER and NIOH3_RUST_PROTECTED_WORKER"]
async fn a_broken_pipe_never_force_kills_a_protected_host() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = std::env::temp_dir().join(format!("nioh3-guard-{}", uuid::Uuid::new_v4()));
    let broker = Broker::new(root, data.clone(), data.clone(), false);
    let host = broker.host("save").await.unwrap();
    host.handshake().await.unwrap();
    host.disconnect_for_test().await; // EOF, exactly the Tauri broken-pipe rule.
    if host.close().await {
        assert!(
            host.exit_status().await.is_some(),
            "lost transport alone cannot prove exit"
        );
    }
    for _ in 0..200 {
        if host.can_replace().await {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(
        host.can_replace().await,
        "the protected host must exit on EOF"
    );
    let status = host
        .exit_status()
        .await
        .expect("the protected host must have exited");
    assert_eq!(
        status.code(),
        Some(0),
        "a protected host must finish by itself, never by force"
    );
    assert!(
        broker.shutdown().await,
        "the retained, exited worker must allow window shutdown"
    );
    let _ = std::fs::remove_dir_all(data);
}

/// The read-only search worker owns no game or save state, so it stays the one
/// role a transport failure may reap.
#[tokio::test]
#[ignore = "starts the built Rust workers: set NIOH3_RUST_SEARCH_WORKER and NIOH3_RUST_PROTECTED_WORKER"]
async fn a_broken_pipe_reclaims_the_readonly_search_worker() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = std::env::temp_dir().join(format!("nioh3-reap-{}", uuid::Uuid::new_v4()));
    let broker = Broker::new(root, data.clone(), data.clone(), false);
    let host = broker.host("offline_search").await.unwrap();
    host.handshake().await.unwrap();
    host.disconnect_with_held_input_for_test().await;
    for _ in 0..200 {
        if host.can_replace().await {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(host.can_replace().await);
    let status = host.exit_status().await.expect("the search worker exited");
    assert!(
        !status.success(),
        "the read-only worker is the role this layer may terminate"
    );
    let _ = std::fs::remove_dir_all(data);
}

/// Without a Rust search worker there is nothing to run, so every launch shape
/// that names none fails closed by name.
#[test]
fn a_host_without_a_rust_search_worker_fails_closed() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let named = RustSearchEnv {
        executable: Some(root.join("Cargo.toml").display().to_string()),
        data_root: Some("elsewhere".to_string()),
        ..RustSearchEnv::default()
    };
    let packaged = search_backend(root, true, &named).unwrap_err();
    assert!(packaged.starts_with("WORKER_BACKEND_MISSING"), "{packaged}");
    for executable in [None, Some("   ".to_string())] {
        let error = search_backend(
            root,
            false,
            &RustSearchEnv {
                executable,
                ..RustSearchEnv::default()
            },
        )
        .unwrap_err();
        assert!(error.starts_with("RUST_WORKER_MISSING"), "{error}");
    }
    let missing = search_backend(
        root,
        false,
        &RustSearchEnv {
            executable: Some(root.join("does-not-exist.exe").display().to_string()),
            ..RustSearchEnv::default()
        },
    )
    .expect_err("a named but absent binary fails closed");
    assert!(missing.starts_with("RUST_WORKER_MISSING"), "{missing}");
}

/// The development launch must run the real Rust binary with its own arguments,
/// and must use the working-tree paths by default.
#[test]
fn the_development_rust_launch_names_the_binary_and_its_paths() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let binary = root.join("Cargo.toml");
    let backend = search_backend(
        root,
        false,
        &RustSearchEnv {
            executable: Some(binary.display().to_string()),
            ..RustSearchEnv::default()
        },
    )
    .unwrap();
    let launch = backend;
    assert_eq!(launch.executable, binary);
    assert_eq!(launch.data_root, root.join("data"));
    assert_eq!(launch.contract_dir, root.join("packages/contracts"));
    assert_eq!(
        launch.accelerator,
        root.join("bin/nioh3_seed_accelerator.dll")
    );
    let arguments = launch.arguments();
    assert_eq!(arguments[0], "--dev-preview-only");
    assert_eq!(
        arguments,
        vec![
            "--dev-preview-only",
            "--data-root",
            &launch.data_root.display().to_string(),
            "--contract-dir",
            &launch.contract_dir.display().to_string(),
            "--accelerator",
            &launch.accelerator.display().to_string(),
        ]
    );
    assert!(
        !arguments
            .iter()
            .any(|value| value.contains("search_worker")),
        "the development launch runs the named binary"
    );

    // Explicit overrides win, so an isolated profile or harness can point the
    // worker at its own data root without touching the working tree.
    let overridden = search_backend(
        root,
        false,
        &RustSearchEnv {
            executable: Some(binary.display().to_string()),
            data_root: Some("/tmp/data".to_string()),
            contract_dir: Some("/tmp/contracts".to_string()),
            accelerator: Some("/tmp/accelerator.dll".to_string()),
            ..RustSearchEnv::default()
        },
    )
    .unwrap();
    assert_eq!(overridden.data_root, std::path::PathBuf::from("/tmp/data"));
    assert_eq!(
        overridden.contract_dir,
        std::path::PathBuf::from("/tmp/contracts")
    );
    assert_eq!(
        overridden.accelerator,
        std::path::PathBuf::from("/tmp/accelerator.dll")
    );
}

/// Without a Rust protected worker there is nothing to run, so every launch shape
/// that names none fails closed by name.
#[test]
fn a_host_without_a_rust_protected_worker_fails_closed() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let named = RustProtectedEnv {
        executable: Some(root.join("Cargo.toml").display().to_string()),
        data_root: Some("elsewhere".to_string()),
        ..RustProtectedEnv::default()
    };
    let packaged = protected_backend(root, true, &named).unwrap_err();
    assert!(packaged.starts_with("WORKER_BACKEND_MISSING"), "{packaged}");
    for executable in [None, Some("   ".to_string())] {
        let error = protected_backend(
            root,
            false,
            &RustProtectedEnv {
                executable,
                ..RustProtectedEnv::default()
            },
        )
        .unwrap_err();
        assert!(
            error.starts_with("RUST_PROTECTED_WORKER_MISSING"),
            "{error}"
        );
    }
    let missing = protected_backend(
        root,
        false,
        &RustProtectedEnv {
            executable: Some(root.join("does-not-exist.exe").display().to_string()),
            ..RustProtectedEnv::default()
        },
    )
    .expect_err("a named but absent binary fails closed");
    assert!(
        missing.starts_with("RUST_PROTECTED_WORKER_MISSING"),
        "{missing}"
    );
}

/// The development protected launch must run the real Rust binary with its own
/// arguments and must carry the role plus state root.
#[test]
fn the_development_protected_launch_names_the_binary_and_its_paths() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let binary = root.join("Cargo.toml");
    let backend = protected_backend(
        root,
        false,
        &RustProtectedEnv {
            executable: Some(binary.display().to_string()),
            ..RustProtectedEnv::default()
        },
    )
    .unwrap();
    let launch = backend;
    assert_eq!(launch.executable, binary);
    assert_eq!(launch.data_root, root.join("data"));
    assert_eq!(launch.contract_dir, root.join("packages/contracts"));
    assert_eq!(
        launch.accelerator,
        root.join("bin/nioh3_seed_accelerator.dll")
    );
    let state = std::path::PathBuf::from(r"D:\state");
    let arguments = launch.arguments("save", &state);
    assert_eq!(
        arguments,
        vec![
            "--role",
            "save",
            "--dev-protected-only",
            "--state-root",
            &state.display().to_string(),
            "--data-root",
            &launch.data_root.display().to_string(),
            "--contract-dir",
            &launch.contract_dir.display().to_string(),
            "--accelerator",
            &launch.accelerator.display().to_string(),
        ]
    );
    assert!(
        !arguments
            .iter()
            .any(|value| value.contains("protected_worker")),
        "the development launch runs the named binary"
    );
}

/// Build a minimal but structurally real staged Rust package: the manifest the
/// staging tool writes, both declared worker EXEs at their packaged names, and
/// the package-confined data/contract/helper roots the workers resolve.
/// The lock every test that binds, forces, or observes the packaged session
/// version holds.
///
/// The packaged session value is process-wide by design - one session, one
/// identity - so a test that installs one must not overlap another test that
/// reads the same value. Tests that need a resolved session take this guard for
/// their whole body, which makes a parallel run deterministic without changing
/// the production shape under test.
fn session_version_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Install a resolved packaged session version for one test.
///
/// The packaged resolvers in this module always establish the session's
/// installed version before they hand an argv to a worker; the real source reads
/// the game executable this machine happens to have. A test that only wants the
/// resolver's argv shape therefore installs a fixed version through the same
/// test hook the packaged resolver reads, so the argv under test is the argv a
/// host with a verified install would spawn.
///
/// The pinned value is the Tauri package version, which is the only four-part
/// spelling already recorded in this crate. It keeps every test that binds a
/// session version in agreement without teaching them a product version.
fn bind_packaged_session_version(version: &str) {
    crate::worker::set_packaged_game_file_version_for_test(Some(version.to_string()))
        .expect("the test hook installs the session version");
    crate::worker::set_packaged_game_file_version_error_for_test(None)
        .expect("the test hook clears the forced failure");
}

/// Release the packaged session version a test installed, so no later test can
/// inherit it. Every test that binds one calls this before it returns.
fn release_packaged_session_version() {
    crate::worker::set_packaged_game_file_version_for_test(None)
        .expect("the test hook releases the session version");
    crate::worker::set_packaged_game_file_version_error_for_test(None)
        .expect("the test hook releases the forced failure");
}

fn staged_rust_package(name: &str) -> std::path::PathBuf {
    use std::path::Path;
    let root = std::env::temp_dir().join(format!("nioh3-staged-{name}-{}", uuid::Uuid::new_v4()));
    let write = |relative: &str, body: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    };
    write("worker/nioh3-search-worker.exe", "staged search worker");
    write(
        "worker/nioh3-protected-worker.exe",
        "staged protected worker",
    );
    write("worker/runtime/data/tables.bin", "tables");
    write(
        "worker/runtime/bin/nioh3_seed_accelerator.dll",
        "shipped helper",
    );
    write("packages/contracts/request.schema.json", "{}");
    write("packages/contracts/response.schema.json", "{}");
    write("packages/contracts/protected-request.schema.json", "{}");
    write("packages/contracts/protected-response.schema.json", "{}");
    let sha = |relative: &str| crate::package::hash_file(&root.join(relative)).unwrap();
    // Build the manifest with the real staged paths already inside the JSON
    // strings: substituting a Windows path into serialized JSON afterwards would
    // need its backslashes re-escaped.
    let data_root = root.join("worker/runtime/data").display().to_string();
    let contract_dir = root.join("packages/contracts").display().to_string();
    let manifest = json!({
        "schema": "nioh3-worker-backend/v1",
        "backend": "rust",
        "binaries": [
            {"packagedName": "nioh3-search-worker.exe", "sha256": sha("worker/nioh3-search-worker.exe")},
            {"packagedName": "nioh3-protected-worker.exe", "sha256": sha("worker/nioh3-protected-worker.exe")},
        ],
        "invocation": {
            "offline_search": {"mode": "packaged", "binary": "nioh3-search-worker.exe", "argv": [
                "--packaged-worker",
                "--data-root", data_root.clone(),
                "--contract-dir", contract_dir.clone()]},
            "save": {"mode": "packaged", "binary": "nioh3-protected-worker.exe", "argv": [
                "--role", "save",
                "--state-root", "<state root>",
                "--data-root", data_root.clone(),
                "--contract-dir", contract_dir.clone()]},
            "runtime": {"mode": "packaged", "binary": "nioh3-protected-worker.exe", "argv": [
                "--role", "runtime",
                "--state-root", "<state root>",
                "--data-root", data_root.clone(),
                "--contract-dir", contract_dir.clone()]},
        },
        "launchContract": {
            "schema": "nioh3-worker-launch-contract/v1",
            "roles": ["offline_search", "save", "runtime"],
            "stateRoot": {"policy": "broker-injected-external", "placeholder": "<state root>", "packageConfined": false},
        },
    });
    std::fs::write(
        root.join("worker/worker-backend.json"),
        manifest.to_string(),
    )
    .unwrap();
    assert!(Path::new(&root.join("worker/nioh3-search-worker.exe")).is_file());
    root
}

/// The packaged resolver is driven from the staged manifest, so every role
/// receives the roots and the binary the package actually staged.
#[test]
fn packaged_manifest_resolves_every_role_to_the_staged_binary_and_roots() {
    use crate::worker::{normalize_path, resolve_role_launch, staged_backend_manifest};
    let _guard = session_version_guard();
    let root = staged_rust_package("packaged-resolve");
    let staged = staged_backend_manifest(&root)
        .unwrap()
        .expect("staged manifest");
    let staged_data = root.join("worker").join("runtime").join("data");
    let staged_contracts = root.join("packages").join("contracts");
    let staged_helper = root
        .join("worker")
        .join("runtime")
        .join("bin")
        .join("nioh3_seed_accelerator.dll");
    bind_packaged_session_version("0.7.5.0");
    assert_eq!(normalize_path(&staged.data_root), staged_data);
    assert_eq!(normalize_path(&staged.contract_dir), staged_contracts);
    assert_eq!(normalize_path(&staged.accelerator), staged_helper);
    let state = std::env::temp_dir().join("nioh3-state-outside-package");
    for role in ["offline_search", "save", "runtime"] {
        let (executable, arguments) = resolve_role_launch(&root, role, true, &state).unwrap();
        assert_eq!(executable.parent().unwrap(), root.join("worker"));
        assert_eq!(
            normalize_path(&executable),
            root.join("worker").join(if role == "offline_search" {
                "nioh3-search-worker.exe"
            } else {
                "nioh3-protected-worker.exe"
            })
        );
        let value = |flag: &str| {
            let index = arguments
                .iter()
                .position(|token| token == flag)
                .unwrap_or_else(|| panic!("{role} argv lacks {flag}: {arguments:?}"));
            arguments[index + 1].clone()
        };
        assert_eq!(
            normalize_path(std::path::Path::new(&value("--data-root"))),
            staged_data
        );
        assert_eq!(
            normalize_path(std::path::Path::new(&value("--contract-dir"))),
            staged_contracts
        );
        assert_eq!(
            normalize_path(std::path::Path::new(&value("--accelerator"))),
            staged_helper
        );
        // F3: the packaged and development shapes pin the helper identically.
        assert!(
            arguments.contains(&"--accelerator".to_string()),
            "{role} must pin the accelerator explicitly: {arguments:?}"
        );
        if role == "offline_search" {
            assert_eq!(arguments[0], "--packaged-worker");
            assert!(!arguments.iter().any(|token| token == "--dev-preview-only"));
        } else {
            assert_eq!(arguments[0], "--role");
            assert_eq!(arguments[1], role);
            assert_eq!(value("--state-root"), state.display().to_string());
            assert!(!arguments
                .iter()
                .any(|token| token == "--dev-protected-only"));
        }
        if role == "runtime" {
            assert!(!arguments.iter().any(|token| token == "--game-file-version"));
            assert!(!arguments
                .iter()
                .any(|token| token == "--legacy-test-context"));
        } else {
            assert_eq!(value("--game-file-version"), "0.7.5.0");
        }
    }
    release_packaged_session_version();
    let _ = std::fs::remove_dir_all(&root);
}

/// A staged package that declares a binary or a root it does not carry is a
/// named refusal.
#[test]
fn packaged_manifest_fails_closed_for_missing_or_escaping_declarations() {
    use crate::worker::{search_backend, staged_backend_manifest, RustSearchEnv};
    let _guard = session_version_guard();
    let root = staged_rust_package("packaged-refuse");
    bind_packaged_session_version("0.7.5.0");
    assert!(search_backend(&root, true, &RustSearchEnv::default()).is_ok());

    let missing = staged_rust_package("packaged-missing");
    std::fs::remove_file(missing.join("worker/nioh3-protected-worker.exe")).unwrap();
    let error = search_backend(&missing, true, &RustSearchEnv::default())
        .expect_err("a declared but absent binary must refuse");
    assert!(error.starts_with("RUST_WORKER_MISSING"), "{error}");

    let escaping = staged_rust_package("packaged-escaping");
    let manifest_path = escaping.join("worker/worker-backend.json");
    let outside = std::env::temp_dir().join("nioh3-outside-data-root");
    std::fs::create_dir_all(&outside).unwrap();
    // Substitute through the JSON value so a Windows path is escaped for us.
    let mut manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    for role in ["offline_search", "save", "runtime"] {
        let argv = manifest["invocation"][role]["argv"].as_array_mut().unwrap();
        let index = argv
            .iter()
            .position(|token| token == "--data-root")
            .expect("declared data root");
        argv[index + 1] = json!(outside.display().to_string());
    }
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    let error = search_backend(&escaping, true, &RustSearchEnv::default())
        .expect_err("a path escaping the package must refuse");
    assert!(
        error.starts_with("WORKER_BACKEND_ESCAPES_PACKAGE"),
        "{error}"
    );

    let unsupported = staged_rust_package("packaged-unsupported");
    let manifest_path = unsupported.join("worker/worker-backend.json");
    let text = std::fs::read_to_string(&manifest_path).unwrap();
    std::fs::write(&manifest_path, text.replace("\"rust\"", "\"other\"")).unwrap();
    let error =
        staged_backend_manifest(&unsupported).expect_err("an unknown declared backend must refuse");
    assert!(error.contains("WORKER_BACKEND_UNSUPPORTED"), "{error}");

    // A package without a manifest has no worker to run.
    let plain = std::env::temp_dir().join(format!("nioh3-unstaged-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(plain.join("worker")).unwrap();
    assert!(search_backend(&plain, true, &RustSearchEnv::default())
        .unwrap_err()
        .starts_with("WORKER_BACKEND_MISSING"));
    for path in [&missing, &escaping, &unsupported, &plain] {
        let _ = std::fs::remove_dir_all(path);
    }
    release_packaged_session_version();
    let _ = std::fs::remove_dir_all(&outside);
}

/// A staged binary whose bytes no longer match the declared sha256 is refused by
/// name. The manifest is a declaration, not an oracle, so replacing the file
/// after staging must not be launchable.
#[test]
fn packaged_manifest_refuses_a_binary_that_changed_after_staging() {
    use crate::worker::{resolve_role_launch, staged_backend_manifest, verify_declared_binary};
    let _guard = session_version_guard();
    let root = staged_rust_package("packaged-mutation");
    bind_packaged_session_version("0.7.5.0");
    let manifest = staged_backend_manifest(&root)
        .unwrap()
        .expect("staged manifest");
    let binary = root.join("worker").join("nioh3-search-worker.exe");
    // The untouched file passes the declared identity.
    verify_declared_binary(&manifest, "offline_search", &binary).expect("declared bytes match");

    let mut bytes = std::fs::read(&binary).unwrap();
    bytes.extend_from_slice(b"tampered-after-staging");
    std::fs::write(&binary, bytes).unwrap();
    let error = verify_declared_binary(&manifest, "offline_search", &binary)
        .expect_err("a changed binary must be refused");
    assert!(error.starts_with("RUST_WORKER_CHANGED"), "{error}");

    // The packaged resolver propagates the same refusal, so a tampered package
    // cannot reach a launch through the acceptance entry point either.
    let error = resolve_role_launch(
        &root,
        "offline_search",
        true,
        &std::env::temp_dir().join("nioh3-mutation-state"),
    )
    .expect_err("the resolver must refuse a changed binary");
    assert!(error.starts_with("RUST_WORKER_CHANGED"), "{error}");
    release_packaged_session_version();
    let _ = std::fs::remove_dir_all(&root);
}

/// A harmless libtest copy exits on the unknown worker arguments. This drives
/// the production role slot, real child observer and a second launch decision.
#[test]
fn broker_reverifies_every_packaged_binary_on_respawn() {
    let _guard = session_version_guard();
    bind_packaged_session_version("2.0.2.0");
    let root = staged_rust_package("respawn");
    let contracts =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/contracts");
    for schema in [
        "request.schema.json",
        "response.schema.json",
        "protected-request.schema.json",
        "protected-response.schema.json",
    ] {
        std::fs::copy(
            contracts.join(schema),
            root.join("packages/contracts").join(schema),
        )
        .unwrap();
    }
    let binary = root.join("worker/nioh3-search-worker.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &binary).unwrap();
    let protected = root.join("worker/nioh3-protected-worker.exe");
    std::fs::copy(&binary, &protected).unwrap();
    let path = root.join("worker/worker-backend.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let digest = crate::package::hash_file(&binary).unwrap();
    for index in [0_usize, 1] {
        manifest["binaries"][index]["sha256"] = json!(digest);
    }
    std::fs::write(path, manifest.to_string()).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let broker = Broker::new(root.clone(), root.join("profile"), root.join("state"), true);
        let roles = ["offline_search", "save", "runtime"];
        for role in roles {
            let old = broker.host(role).await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                while !old.can_replace().await {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            assert!(old.exit_status().await.is_some());
        }
        std::fs::write(binary, b"changed").unwrap();
        std::fs::write(protected, b"changed").unwrap();
        for role in roles {
            let error = broker
                .host(role)
                .await
                .err()
                .expect("refuse changed fixture");
            assert!(error.starts_with("RUST_WORKER_CHANGED"), "{role} {error}");
            assert!(error.contains("phase=binary_identity"));
        }
    });
    drop(runtime);
    release_packaged_session_version();
    let _ = std::fs::remove_dir_all(root);
}

/// The staged manifest declares `<runtime>/a/b` with POSIX separators while the
/// packaged host's root is canonical (`\\?\...`). A canonical path is never
/// normalized, so a mixed-separator path is looked up literally: without the
/// separator conversion every declared resource reads as missing and no packaged
/// launch can start its workers. This is the shape `resource_dir()` hands the
/// host, not the raw environment path the development acceptance uses.
#[test]
fn packaged_manifest_resolves_placeholder_paths_under_a_canonical_root() {
    use crate::worker::{normalize_path, resolve_role_launch, staged_backend_manifest};
    let _guard = session_version_guard();
    let root = std::env::temp_dir().join(format!("nioh3-canonical-{}", uuid::Uuid::new_v4()));
    let write = |relative: &str, body: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    };
    write("worker/nioh3-search-worker.exe", "staged search worker");
    write(
        "worker/nioh3-protected-worker.exe",
        "staged protected worker",
    );
    write("worker/runtime/data/tables.bin", "tables");
    write("worker/runtime/bin/nioh3_seed_accelerator.dll", "helper");
    write("packages/contracts/request.schema.json", "{}");
    write("packages/contracts/response.schema.json", "{}");
    write("packages/contracts/protected-request.schema.json", "{}");
    write("packages/contracts/protected-response.schema.json", "{}");
    let sha = |relative: &str| crate::package::hash_file(&root.join(relative)).unwrap();
    // Exactly what `tools/stage_rust_workers.py` writes: a `<runtime>` placeholder
    // with forward slashes, never a pre-resolved absolute path.
    let manifest = json!({
        "schema": "nioh3-worker-backend/v1",
        "backend": "rust",
        "binaries": [
            {"packagedName": "nioh3-search-worker.exe", "sha256": sha("worker/nioh3-search-worker.exe")},
            {"packagedName": "nioh3-protected-worker.exe", "sha256": sha("worker/nioh3-protected-worker.exe")},
        ],
        "invocation": {
            "offline_search": {"mode": "packaged", "binary": "nioh3-search-worker.exe", "argv": [
                "--packaged-worker",
                "--data-root", "<runtime>/worker/runtime/data",
                "--contract-dir", "<runtime>/packages/contracts"]},
            "save": {"mode": "packaged", "binary": "nioh3-protected-worker.exe", "argv": [
                "--role", "save",
                "--state-root", "<state root>",
                "--data-root", "<runtime>/worker/runtime/data",
                "--contract-dir", "<runtime>/packages/contracts"]},
            "runtime": {"mode": "packaged", "binary": "nioh3-protected-worker.exe", "argv": [
                "--role", "runtime",
                "--state-root", "<state root>",
                "--data-root", "<runtime>/worker/runtime/data",
                "--contract-dir", "<runtime>/packages/contracts"]},
        },
        "launchContract": {
            "schema": "nioh3-worker-launch-contract/v1",
            "roles": ["offline_search", "save", "runtime"],
            "stateRoot": {"policy": "broker-injected-external", "placeholder": "<state root>", "packageConfined": false},
        },
    });
    std::fs::write(
        root.join("worker/worker-backend.json"),
        manifest.to_string(),
    )
    .unwrap();

    // `resource_dir()` hands the host the canonical form, which is why the raw
    // development override never reproduced this.
    let canonical = std::path::PathBuf::from(format!(r"\\?\{}", root.display()));
    assert!(
        canonical.to_string_lossy().starts_with(r"\\?\"),
        "the packaged root must be canonical: {}",
        canonical.display()
    );
    let staged = staged_backend_manifest(&canonical)
        .unwrap()
        .expect("staged manifest");
    assert_eq!(
        normalize_path(&staged.data_root),
        normalize_path(&root.join("worker/runtime/data"))
    );
    assert!(
        staged.data_root.is_dir(),
        "the declared data root must resolve: {}",
        staged.data_root.display()
    );
    assert!(staged.contract_dir.is_dir());
    assert!(staged.accelerator.is_file());
    let state = std::env::temp_dir().join("nioh3-canonical-state");
    bind_packaged_session_version("0.7.5.0");
    for role in ["offline_search", "save", "runtime"] {
        let (executable, arguments) = resolve_role_launch(&canonical, role, true, &state)
            .unwrap_or_else(|error| panic!("{role} did not resolve: {error}"));
        assert!(
            executable.is_file(),
            "{role} binary {}",
            executable.display()
        );
        let value = |flag: &str| {
            let index = arguments
                .iter()
                .position(|token| token == flag)
                .unwrap_or_else(|| panic!("{role} argv lacks {flag}: {arguments:?}"));
            arguments[index + 1].clone()
        };
        assert!(
            std::path::Path::new(&value("--data-root")).is_dir(),
            "{role} data root {}",
            value("--data-root")
        );
        assert!(std::path::Path::new(&value("--contract-dir")).is_dir());
        assert!(std::path::Path::new(&value("--accelerator")).is_file());
    }
    release_packaged_session_version();
    let _ = std::fs::remove_dir_all(&root);
}

/// The installed-version grammar is exactly the four-component spelling the
/// worker binaries parse, so a value this host produces is never refused
/// downstream for its shape.
#[test]
fn the_game_version_grammar_accepts_only_four_numeric_components() {
    use crate::game_version::GameFileVersion;
    assert_eq!(
        GameFileVersion::parse("2.0.2.0").unwrap().dotted(),
        "2.0.2.0"
    );
    assert_eq!(
        GameFileVersion::parse("65535.0.65535.1").unwrap().dotted(),
        "65535.0.65535.1"
    );
    assert_eq!(
        GameFileVersion::parse("0.0.0.0").unwrap().to_string(),
        "0.0.0.0",
        "an all-zero build is still a four-component spelling"
    );

    for rejected in [
        "2.02",           // two components
        "2.0.2",          // three components
        "2.0.2.0.1",      // five components
        "2.0.2.0.0.0",    // six components
        "",               // empty
        "2.0..0",         // empty component
        "2.0.2.x",        // non-numeric
        "2.0.2.-1",       // signed
        "2.0.2.65536",    // above u16
        "2.0.2.99999999", // far above u16
        "v2.0.2.0",       // prefixed
        "2.0.2.0 ",       // trailing space
        " 2.0.2.0",       // leading space
        "  2.0.1.0  ",    // surrounding space
        "2.0. 2.0",       // inner space
        "2.0.2.0\t",      // trailing tab
        "\t2.0.2.0",      // leading tab
        "2.0.2.0\n",      // trailing newline
        "\n2.0.2.0",      // leading newline
    ] {
        let error = GameFileVersion::parse(rejected).unwrap_err();
        assert!(
            error.starts_with("GAME_VERSION_MALFORMED"),
            "{rejected:?} was accepted or mislabelled: {error}"
        );
    }
}

/// The host grammar sits inside the worker grammar, with no trimming on either
/// side.
///
/// Both parsers split on `.` and require four components; the workers then parse
/// each component with `u16::from_str`
/// (`crates/nioh3-worker/src/main.rs:182-198`,
/// `crates/nioh3-protected/src/main.rs:187-202`), which reads no whitespace. The
/// host is stricter in exactly one direction: it never produces the leading `+`
/// a component may carry, so refusing that spelling keeps the host value one both
/// workers accept.
#[test]
fn the_host_grammar_stays_inside_the_worker_grammar() {
    use crate::game_version::GameFileVersion;

    // The worker's own shape, spelled out here so the direction of the relation
    // is executed rather than asserted in prose.
    fn worker_accepts(raw: &str) -> bool {
        let parts: Vec<&str> = raw.split('.').collect();
        parts.len() == 4 && parts.iter().all(|part| part.parse::<u16>().is_ok())
    }

    for accepted in ["2.0.2.0", "0.0.0.0", "65535.65535.65535.65535", "2.0.1.0"] {
        assert!(GameFileVersion::parse(accepted).is_ok(), "{accepted:?}");
        assert!(worker_accepts(accepted), "{accepted:?}");
    }
    for raw in [
        "2.0.2.0 ",
        " 2.0.2.0",
        "  2.0.1.0  ",
        "2.0.2.0\t",
        "2.0.2.0\n",
        "\n2.0.2.0",
        "2.0. 2.0",
    ] {
        assert!(
            GameFileVersion::parse(raw).is_err(),
            "the host must not trim: {raw:?}"
        );
        assert!(
            !worker_accepts(raw),
            "the worker parser does not trim either: {raw:?}"
        );
    }
    // The single place the two accepted sets differ, in the safe direction.
    assert!(worker_accepts("+2.0.1.0"));
    assert!(GameFileVersion::parse("+2.0.1.0").is_err());
}

/// One session reads the installed executable once and every later question is
/// answered from that same value, so all roles share one identity.
#[test]
fn the_session_version_is_detected_once_and_then_cached() {
    use crate::game_version::{
        FileVersionReader, GameFileVersion, GameFileVersionSource, GameVersionSource,
    };
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Counting {
        reads: AtomicUsize,
        answer: Result<GameFileVersion, String>,
    }
    impl FileVersionReader for Counting {
        fn read(&self, _executable: &Path) -> Result<GameFileVersion, String> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            self.answer.clone()
        }
    }

    // A real file is required because the source refuses a non-file path before
    // it ever asks the reader.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let executable = root.join("Cargo.toml");
    let reader = Counting {
        reads: AtomicUsize::new(0),
        answer: Ok(GameFileVersion::parse("2.0.2.0").unwrap()),
    };
    let source = GameFileVersionSource::new(
        reader,
        GameVersionSource::with_development_executable(Some(executable)),
    );
    for _ in 0..5 {
        assert_eq!(source.resolve().unwrap().dotted(), "2.0.2.0");
    }
    assert_eq!(
        source.reads_for_test(),
        1,
        "the executable must be read exactly once per session"
    );

    // A failure is cached the same way: a session that cannot establish the
    // identity must not retry into a different answer.
    let failing_reader = Counting {
        reads: AtomicUsize::new(0),
        answer: Err("GAME_VERSION_UNREADABLE: no version resource".to_string()),
    };
    let failing = GameFileVersionSource::new(
        failing_reader,
        GameVersionSource::with_development_executable(Some(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
        )),
    );
    for _ in 0..3 {
        let error = failing.resolve().unwrap_err();
        assert_eq!(error.code, "GAME_VERSION_UNREADABLE");
    }
    assert_eq!(
        failing.reads_for_test(),
        1,
        "a failed resolution is cached rather than retried"
    );
}

/// Offline search/save retain their installed identity; packaged runtime starts
/// without one and cannot silently inherit the offline generation context.
#[test]
fn packaged_roles_resolve_only_the_identity_their_role_requires() {
    use crate::worker::{protected_backend_for_role, resolve_role_launch};
    let _guard = session_version_guard();
    bind_packaged_session_version("0.7.5.0");
    let root = staged_rust_package("version-plumbing");
    let state = std::env::temp_dir().join("nioh3-version-plumbing-state");
    for role in ["offline_search", "save", "runtime"] {
        let (_, arguments) = resolve_role_launch(&root, role, true, &state).unwrap();
        let version = arguments
            .iter()
            .position(|token| token == "--game-file-version");
        if role == "runtime" {
            assert!(version.is_none(), "{arguments:?}");
        } else {
            assert_eq!(
                arguments[version.expect("offline role version") + 1],
                "0.7.5.0"
            );
        }
        assert!(!arguments
            .iter()
            .any(|token| token == "--legacy-test-context"));
    }
    let runtime =
        protected_backend_for_role(&root, "runtime", true, &RustProtectedEnv::default()).unwrap();
    assert!(runtime.game_file_version.is_none());
    assert!(!runtime.legacy_test_context);
    // The compatibility entry point keeps its original save/test semantics.
    let save = protected_backend(&root, true, &RustProtectedEnv::default()).unwrap();
    assert_eq!(save.game_file_version.as_deref(), Some("0.7.5.0"));
    release_packaged_session_version();
    let _ = std::fs::remove_dir_all(&root);
}

/// A search launch must name its installed identity rather than passing a
/// default or an environment guess. Runtime uses a separate deferred shape.
#[test]
fn a_packaged_role_without_a_resolved_version_fails_closed() {
    use crate::worker::{packaged_rust_launch, staged_backend_manifest};
    let root = staged_rust_package("version-fail-closed");
    let manifest = staged_backend_manifest(&root)
        .unwrap()
        .expect("staged manifest");
    // The packaged constructor has no version-less shape: it takes the resolved
    // value, so a session that cannot resolve one cannot build a launch at all.
    let launch = packaged_rust_launch(&manifest, "offline_search", "2.0.0.2")
        .unwrap()
        .1;
    assert_eq!(launch.game_file_version.as_deref(), Some("2.0.0.2"));
    assert!(
        !launch.legacy_test_context,
        "the packaged shape must never carry the legacy opt-in"
    );
    let arguments = launch.arguments();
    assert!(arguments.contains(&"--game-file-version".to_string()));
    assert!(arguments.contains(&"2.0.0.2".to_string()));
    // There is no fallback constant anywhere in the produced argv.
    assert!(
        !arguments
            .iter()
            .any(|token| token == "--legacy-test-context"),
        "{arguments:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Missing installed identity blocks offline search/save, while runtime keeps its independent role-only launch.
#[test]
fn the_packaged_gate_refuses_when_the_session_version_is_unavailable() {
    use crate::worker::{
        resolve_role_launch, set_packaged_game_file_version_error_for_test,
        set_packaged_game_file_version_for_test,
    };
    let _guard = session_version_guard();
    let staged = staged_rust_package("unavailable-version");
    let root = staged.as_path();
    let state = std::env::temp_dir().join("nioh3-unavailable-version-state");
    set_packaged_game_file_version_for_test(None).unwrap();
    set_packaged_game_file_version_error_for_test(Some(
        "GAME_EXECUTABLE_NOT_FOUND: no installed Nioh3.exe under the known Steam roots".to_string(),
    ))
    .unwrap();
    for role in ["offline_search", "save"] {
        let error = resolve_role_launch(root, role, true, &state)
            .expect_err("a packaged role without a resolved version must be refused");
        assert!(
            error.starts_with("GAME_EXECUTABLE_NOT_FOUND"),
            "{role} was refused with the wrong code: {error}"
        );
    }
    let (_, runtime_arguments) = resolve_role_launch(root, "runtime", true, &state).unwrap();
    assert!(!runtime_arguments
        .iter()
        .any(|token| token == "--game-file-version"));
    set_packaged_game_file_version_error_for_test(None).unwrap();
    let _ = std::fs::remove_dir_all(&staged);
}

/// One session resolves the installed version once for offline search/save.
/// Runtime defers its own context.
#[test]
fn the_session_resolves_one_version_for_offline_search_and_save() {
    use crate::game_version::{
        FileVersionReader, GameFileVersion, GameFileVersionSource, GameVersionSource,
    };
    use crate::worker::{launch_command, resolve_role_launch, RoleLaunch};
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let _guard = session_version_guard();

    struct Counting {
        reads: AtomicUsize,
    }
    impl FileVersionReader for Counting {
        fn read(&self, _executable: &Path) -> Result<GameFileVersion, String> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            GameFileVersion::parse("0.7.5.0")
        }
    }

    // A real file is required because the source refuses a non-file path before
    // it ever asks the reader.
    let source = GameFileVersionSource::new(
        Counting {
            reads: AtomicUsize::new(0),
        },
        GameVersionSource::with_development_executable(Some(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
        )),
    );
    let resolved = source.resolve().expect("the fake reader answers").dotted();

    // The packaged resolvers repeat the one session value this host established.
    bind_packaged_session_version(&resolved);
    let root = staged_rust_package("session-one-version");
    let state = std::env::temp_dir().join("nioh3-session-one-version-state");
    let search = search_backend(&root, true, &RustSearchEnv::default()).unwrap();
    let protected =
        protected_backend(&root, true, &crate::worker::RustProtectedEnv::default()).unwrap();

    // Only offline search/save argv names the installed identity.
    let mut seen: Vec<(String, String)> = Vec::new();
    for (role, launch) in [
        ("offline_search", RoleLaunch::Search(search)),
        ("save", RoleLaunch::Protected(protected)),
    ] {
        let (_, arguments) = launch_command(role, &launch, &state);
        let index = arguments
            .iter()
            .position(|token| token == "--game-file-version")
            .unwrap_or_else(|| panic!("{role} argv lacks the version flag: {arguments:?}"));
        seen.push((role.to_string(), arguments[index + 1].clone()));
    }
    let (_, runtime_arguments) = resolve_role_launch(&root, "runtime", true, &state).unwrap();
    assert!(!runtime_arguments
        .iter()
        .any(|token| token == "--game-file-version"));
    assert!(!runtime_arguments
        .iter()
        .any(|token| token == "--legacy-test-context"));
    for (role, version) in &seen {
        assert_eq!(
            version, &resolved,
            "{role} must receive the session's one resolved version"
        );
    }
    assert!(
        resolve_role_launch(&root, "offline_search", true, &state)
            .expect("the packaged gate resolves the search launch")
            .1
            .iter()
            .any(|token| token == "--game-file-version"),
        "the packaged gate's argv names the session version"
    );
    assert_eq!(
        source.reads_for_test(),
        1,
        "the session must read the executable exactly once"
    );
    release_packaged_session_version();
    let _ = std::fs::remove_dir_all(&root);
}

/// Discovery reads only Steam roots that can be named without walking a
/// filesystem, and the version resource parse is exact.
#[test]
fn discovery_is_bounded_to_named_steam_roots() {
    use crate::game_version::GameFileVersionSource;
    use crate::game_version::GameVersionSource;
    use crate::game_version::WindowsFileVersionReader;

    // A version source for a directory, not a file, refuses by name.
    let source = GameFileVersionSource::new(
        WindowsFileVersionReader,
        GameVersionSource::with_development_executable(Some(std::path::PathBuf::from(env!(
            "CARGO_MANIFEST_DIR"
        )))),
    );
    let error = source.resolve().unwrap_err();
    assert_eq!(
        error.code,
        "GAME_EXECUTABLE_UNREADABLE",
        "{}",
        error.message()
    );

    // The named-executable override does not silently become a disk search: an
    // absent file is a refusal, never a fallback to discovery.
    let missing = GameFileVersionSource::new(
        WindowsFileVersionReader,
        GameVersionSource::with_development_executable(Some(std::path::PathBuf::from(
            r"D:\definitely-absent\Nioh3.exe",
        ))),
    );
    let error = missing.resolve().unwrap_err();
    assert_eq!(
        error.code,
        "GAME_EXECUTABLE_UNREADABLE",
        "{}",
        error.message()
    );
}

/// The `libraryfolders.vdf` reader takes only Valve's `path` pairs.
#[test]
fn libraryfolders_reader_takes_only_declared_paths() {
    let vdf = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"1325200"		"123"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}
"#;
    let declared = crate::game_version::declared_libraries_for_test(vdf);
    assert_eq!(
        declared,
        vec![
            std::path::PathBuf::from(r"C:\Program Files (x86)\Steam"),
            std::path::PathBuf::from(r"D:\SteamLibrary"),
        ],
        "only path pairs are library roots, and each appears once"
    );
    assert!(
        !declared
            .iter()
            .any(|path| path.to_string_lossy().contains("1325200")),
        "an app id is not a library root"
    );
}

/// Discovery derives one exact expected path per known Steam root and library,
/// takes only the candidates that exist, and deduplicates by the directory a
/// candidate actually resolves to - so one install never reads as an ambiguous
/// pair and two installs never read as one.
#[test]
fn discovery_derives_exact_candidate_paths_from_temp_fixtures() {
    use crate::game_version::derive_candidate_paths_for_test;
    use std::path::PathBuf;

    let libraries: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\Program Files (x86)\Steam"),
        PathBuf::from(r"D:\SteamLibrary"),
        // A library named twice in different spellings is still one library.
        PathBuf::from(r"d:\steamlibrary"),
    ];
    let candidates = derive_candidate_paths_for_test(&libraries);
    assert_eq!(
        candidates,
        vec![
            PathBuf::from(r"C:\Program Files (x86)\Steam")
                .join("steamapps")
                .join("common")
                .join("Nioh3")
                .join("Nioh3.exe"),
            PathBuf::from(r"D:\SteamLibrary")
                .join("steamapps")
                .join("common")
                .join("Nioh3")
                .join("Nioh3.exe"),
        ],
        "one exact expected path per distinct library, in declaration order"
    );
    for candidate in &candidates {
        assert_eq!(
            candidate
                .file_name()
                .map(|name| name.to_string_lossy().to_string()),
            Some("Nioh3.exe".to_string()),
            "every candidate is the exact game executable, never a directory scan"
        );
        assert!(
            candidate
                .to_string_lossy()
                .replace('/', "\\")
                .ends_with(r"steamapps\common\Nioh3\Nioh3.exe"),
            "every candidate is the Steam install layout: {}",
            candidate.display()
        );
    }
}

/// Zero, one, and more than one trustworthy candidate are three different
/// answers, and only exactly one is an identity this host will bind to.
#[test]
fn discovery_answers_zero_one_and_many_distinctly() {
    use crate::game_version::{trustworthy_game_executable_for_test, GameFileVersionSource};
    use std::path::PathBuf;

    let empty: Vec<PathBuf> = Vec::new();
    let error =
        trustworthy_game_executable_for_test(&empty).expect_err("no candidate is not an identity");
    assert!(
        error.starts_with("GAME_EXECUTABLE_NOT_FOUND"),
        "zero candidates must be named as not-found: {error}"
    );

    let root = std::env::temp_dir().join(format!("nioh3-candidates-{}", uuid::Uuid::new_v4()));
    let make = |relative: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not a real executable").unwrap();
        path
    };
    let first = make("one/Nioh3.exe");
    let one = trustworthy_game_executable_for_test(std::slice::from_ref(&first))
        .expect("exactly one candidate is the identity");
    assert_eq!(
        one.canonicalize().unwrap(),
        first.canonicalize().unwrap(),
        "a single candidate is canonicalized before it is returned"
    );

    // The same file named twice is still one install, not an ambiguous pair.
    let aliased = trustworthy_game_executable_for_test(&[first.clone(), first.clone()])
        .expect("one install named twice is not ambiguous");
    assert_eq!(aliased.canonicalize().unwrap(), one.canonicalize().unwrap());

    let second = make("two/Nioh3.exe");
    let error = trustworthy_game_executable_for_test(&[first.clone(), second.clone()])
        .expect_err("two distinct installs are ambiguous");
    assert!(
        error.starts_with("GAME_EXECUTABLE_AMBIGUOUS"),
        "two candidates must be named as ambiguous: {error}"
    );

    // A named candidate that is present but is not a readable file is refused by
    // name, and the refusal never resolves to a different candidate. A directory
    // is the shape of a wrong file name, so it must not be reported as "not
    // found" - that text would send a player to reinstall a game they have.
    let directory = root.join("three");
    std::fs::create_dir_all(&directory).unwrap();
    let error = trustworthy_game_executable_for_test(&[directory])
        .expect_err("a directory is not an executable");
    assert!(
        error.starts_with("GAME_EXECUTABLE_UNREADABLE"),
        "an unusable candidate must be named: {error}"
    );

    // A candidate set where nothing was ever present is still "not found".
    let absent = root.join("four").join("Nioh3.exe");
    let error = trustworthy_game_executable_for_test(&[absent])
        .expect_err("an absent candidate is not an identity");
    assert!(
        error.starts_with("GAME_EXECUTABLE_NOT_FOUND"),
        "absence must stay distinct from an unusable install: {error}"
    );

    // The reader is never consulted for a candidate set this host refused, and
    // the source refuses a directory before it ever asks the reader.
    let source = GameFileVersionSource::new(
        crate::game_version::WindowsFileVersionReader,
        crate::game_version::GameVersionSource::with_development_executable(Some(
            root.join("three"),
        )),
    );
    let error = source.resolve().unwrap_err();
    assert_eq!(
        error.code,
        "GAME_EXECUTABLE_UNREADABLE",
        "{}",
        error.message()
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Every refusal a player reads has to be actionable in this host, so none of
/// them names an environment override: a packaged host reads no executable
/// variable, and a dead-end instruction is worse than no instruction.
#[test]
fn the_discovery_refusals_name_no_environment_override() {
    use crate::game_version::trustworthy_game_executable_for_test;

    let root = std::env::temp_dir().join(format!("nioh3-refusals-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let make = |relative: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not a real executable").unwrap();
        path
    };

    let not_found = trustworthy_game_executable_for_test(&[root.join("absent/Nioh3.exe")])
        .expect_err("an absent candidate is not an identity");
    let unreadable = trustworthy_game_executable_for_test(std::slice::from_ref(&root))
        .expect_err("a directory is not an executable");
    let ambiguous =
        trustworthy_game_executable_for_test(&[make("one/Nioh3.exe"), make("two/Nioh3.exe")])
            .expect_err("two distinct installs are ambiguous");

    for message in [&not_found, &unreadable, &ambiguous] {
        assert!(
            !message.contains("NIOH3_"),
            "a refusal must not name a variable this host does not read: {message}"
        );
        assert!(
            !message.contains("environment"),
            "a refusal must not point at an override this host cannot apply: {message}"
        );
    }
    // The two refusals a player can act on name the bounded Steam lookup and the
    // Steam-side repair, so the text describes what this host really does.
    for message in [&not_found, &unreadable] {
        assert!(message.contains("Steam"), "{message}");
    }
    assert!(
        unreadable.contains(&root.display().to_string()),
        "the unreadable refusal names the path it refused: {unreadable}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A Windows system executable whose version resource every supported install
/// ships, chosen under the system directory instead of a hardcoded drive path.
#[cfg(windows)]
fn system_executable_with_a_version_resource() -> std::path::PathBuf {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let system32 = std::path::Path::new(&system_root).join("System32");
    for name in [
        "whoami.exe",
        "cmd.exe",
        "reg.exe",
        "icacls.exe",
        "tasklist.exe",
    ] {
        let candidate = system32.join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("no system executable under {}", system32.display());
}

/// The shipped reader executes the real Windows version-resource API, and the
/// source a packaged host caches answers every later question from that one read.
///
/// The executable comes from the system directory, so this test needs no game
/// install and copies nothing into the repository, and it asserts the structural
/// shape - four `u16` components that survive the argv grammar - rather than any
/// particular OS version.
#[cfg(windows)]
#[test]
fn the_shipped_reader_reads_a_real_system_executable_once_per_session() {
    use crate::game_version::{
        FileVersionReader, GameFileVersion, GameFileVersionSource, GameVersionSource,
        WindowsFileVersionReader,
    };

    let executable = system_executable_with_a_version_resource();
    let direct = WindowsFileVersionReader
        .read(&executable)
        .unwrap_or_else(|error| {
            panic!(
                "the shipped reader must read {}: {error}",
                executable.display()
            )
        });
    let dotted = direct.dotted();
    let components: Vec<&str> = dotted.split('.').collect();
    assert_eq!(components.len(), 4, "{dotted}");
    for component in &components {
        assert!(
            component.parse::<u16>().is_ok(),
            "{component:?} in {dotted} is not a 16-bit component"
        );
    }
    assert_eq!(
        GameFileVersion::parse(&dotted).expect("the argv grammar reads what the reader produced"),
        direct,
        "the reader's value and the worker-facing spelling agree"
    );

    // The session source a packaged host caches answers from its first read, so
    // one launch binds every role to one identity without touching the disk
    // again.
    let source = GameFileVersionSource::new(
        WindowsFileVersionReader,
        GameVersionSource::with_development_executable(Some(executable)),
    );
    let resolved = source.resolve().expect("a real system executable resolves");
    assert_eq!(source.reads_for_test(), 1, "the first resolve reads once");
    assert_eq!(
        source
            .resolve()
            .expect("a cached answer is still an answer"),
        resolved
    );
    assert_eq!(
        source.reads_for_test(),
        1,
        "every later resolve answers from the session cache"
    );
    assert_eq!(
        resolved.dotted(),
        dotted,
        "the cached value is the read value"
    );
}

/// Off Windows there is no version-resource API to run, so the shipped reader
/// has to refuse by name; this keeps that branch covered rather than skipped.
#[cfg(not(windows))]
#[test]
fn the_shipped_reader_refuses_a_windows_version_resource_off_windows() {
    use crate::game_version::{FileVersionReader, WindowsFileVersionReader};

    let error = WindowsFileVersionReader
        .read(std::path::Path::new(r"C:\Windows\System32\whoami.exe"))
        .expect_err("a Windows version resource cannot be read off Windows");
    assert!(
        error.starts_with("GAME_VERSION_UNSUPPORTED_PLATFORM"),
        "{error}"
    );
}

/// Acceptance probe for the packaged gate.
///
/// It is `#[ignore]`d so it never runs in a normal build or test pass; the gate
/// invokes it with `--ignored --exact --nocapture` and reads the single JSON line
/// this prints. That keeps the argv the gate compares against the argv the real
/// host resolver produces, rather than a second copy of the staging tool's rules.
#[test]
#[ignore]
fn dump_role_launch_for_acceptance() {
    use crate::worker::resolve_role_launch;
    let root = std::path::PathBuf::from(std::env::var("NIOH3_ACCEPTANCE_ROOT").unwrap());
    let role = std::env::var("NIOH3_ACCEPTANCE_ROLE").unwrap();
    let packaged = std::env::var("NIOH3_ACCEPTANCE_PACKAGED").as_deref() == Ok("1");
    // The dump exists so a gate compares the real resolver's argv. A packaged
    // dump names the installed version only for roles that require one, taken
    // from the gate's environment rather than from a constant in this file.
    if packaged && role != "runtime" {
        bind_packaged_session_version(
            &std::env::var("NIOH3_ACCEPTANCE_GAME_FILE_VERSION")
                .expect("a packaged dump must name the game file version under test"),
        );
    }
    let state = std::env::var("NIOH3_ACCEPTANCE_STATE_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("nioh3-acceptance-state"));
    let (executable, arguments) = resolve_role_launch(&root, &role, packaged, &state)
        .unwrap_or_else(|error| panic!("resolve failed: {error}"));
    println!(
        "NIOH3_LAUNCH {}",
        json!({
            "root": root.display().to_string(),
            "role": role,
            "packaged": packaged,
            "stateRoot": state.display().to_string(),
            "executable": executable.display().to_string(),
            "argv": arguments,
        })
    );
}

/// Resolver-only fixtures never execute their synthetic worker bytes.
#[test]
fn packaged_runtime_resolution_survives_missing_or_unsupported_installed_identity() {
    use crate::worker::{
        protected_backend_for_role, resolve_role_launch,
        set_packaged_game_file_version_error_for_test,
    };
    let _guard = session_version_guard();
    release_packaged_session_version();
    let root = staged_rust_package("runtime-independent");
    let state = root.join("owned-state");
    let unsupported = crate::game_version::GameFileVersion::parse("9.9.9.9")
        .unwrap()
        .ensure_supported()
        .unwrap_err();
    // Inject the same cached discovery/registry failures production returns.
    for failure in [
        "GAME_EXECUTABLE_NOT_FOUND: selected synthetic Nioh3.exe is absent".to_string(),
        unsupported,
    ] {
        set_packaged_game_file_version_error_for_test(Some(failure.clone())).unwrap();
        let runtime =
            protected_backend_for_role(&root, "runtime", true, &RustProtectedEnv::default())
                .unwrap();
        assert!(runtime.game_file_version.is_none());
        assert!(!runtime.legacy_test_context);
        let (executable, arguments) = resolve_role_launch(&root, "runtime", true, &state).unwrap();
        assert_eq!(executable, root.join("worker/nioh3-protected-worker.exe"));
        assert!(!arguments.iter().any(|token| token == "--game-file-version"));
        assert!(!arguments
            .iter()
            .any(|token| token == "--legacy-test-context"));
        assert_eq!(&arguments[..2], ["--role", "runtime"]);
        for role in ["offline_search", "save"] {
            assert_eq!(
                resolve_role_launch(&root, role, true, &state).unwrap_err(),
                failure
            );
        }
    }
    release_packaged_session_version();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn packaged_runtime_resolution_still_rejects_changed_binary_and_invalid_manifest() {
    use crate::worker::{
        protected_backend_for_role, resolve_role_launch,
        set_packaged_game_file_version_error_for_test,
    };
    let _guard = session_version_guard();
    release_packaged_session_version();
    set_packaged_game_file_version_error_for_test(Some(
        "GAME_EXECUTABLE_NOT_FOUND: no synthetic install".into(),
    ))
    .unwrap();
    for corrupt_manifest in [false, true] {
        let root = staged_rust_package("runtime-integrity");
        let expected = if corrupt_manifest {
            std::fs::write(root.join("worker/worker-backend.json"), "{invalid").unwrap();
            "WORKER_BACKEND_MALFORMED"
        } else {
            std::fs::write(
                root.join("worker/nioh3-protected-worker.exe"),
                b"changed worker bytes",
            )
            .unwrap();
            "RUST_WORKER_CHANGED"
        };
        let error =
            protected_backend_for_role(&root, "runtime", true, &RustProtectedEnv::default())
                .unwrap_err();
        assert!(error.starts_with(expected), "{error}");
        let error =
            resolve_role_launch(&root, "runtime", true, &root.join("owned-state")).unwrap_err();
        assert!(error.starts_with(expected), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }
    release_packaged_session_version();
}

#[test]
fn feedback_compares_record_digests_without_exporting_receipts() {
    let data = std::env::temp_dir().join(format!("nioh3-live-add-digest-{}", uuid::Uuid::new_v4()));
    let operation = data
        .join("live-add")
        .join("eefeee57-ffd6-4251-b61c-cbdf58973ca7");
    std::fs::create_dir_all(&operation).unwrap();
    std::fs::create_dir_all(data.join("live-add").join("native-executor")).unwrap();
    std::fs::write(
        operation.join("plan.json"),
        r#"{"digest":"x","plan":{"expected_record_hex":"821e","profile_id":"pc-v2.02","before":{"entries":[1,2,3]}}}"#,
    )
    .unwrap();
    std::fs::write(
        operation.join("execution.json"),
        r#"{"destination_hex":"821f","business_outcome":"rejected","diagnostics":{"x":1}}"#,
    )
    .unwrap();
    std::fs::write(
        data.join("live-add")
            .join("native-executor")
            .join("eefeee57-ffd6-4251-b61c-cbdf58973ca7.json"),
        r#"{"source_hex":"821d","record_review":"mismatch","after":{"RAX":1}}"#,
    )
    .unwrap();
    let receipt = operation.join("execution.json");
    let before = std::fs::read(&receipt).unwrap();
    let digest = crate::storage::live_add_digest(&data, 8);
    let entry = &digest["recent-1"];
    assert_eq!(entry["native-executor.json"]["record_review"], "mismatch");
    for (file, key) in [
        ("native-executor.json", "source_hex"),
        ("plan.json", "expected_record_hex"),
        ("execution.json", "destination_hex"),
    ] {
        assert_eq!(entry[file][key]["bytes"], 2);
        assert!(entry[file][key]["hexSha256"]
            .as_str()
            .is_some_and(crate::storage::safe_digest));
    }
    assert_ne!(
        entry["native-executor.json"]["source_hex"],
        entry["plan.json"]["expected_record_hex"]
    );
    assert!(!digest.to_string().contains("eefeee57"));
    assert_eq!(std::fs::read(receipt).unwrap(), before);
    assert_eq!(entry["execution.json"]["business_outcome"], "rejected");
    assert!(entry["plan.json"].get("before").is_none());
    assert!(digest.get("native-executor").is_none());
    let _ = std::fs::remove_dir_all(data);
}

#[test]
fn loadout_export_filename_sanitization_and_payload_validation() {
    assert_eq!(
        crate::sanitize_loadout_export_filename(None),
        "nioh3-loadout-v1.json"
    );
    for fallback in [
        "",
        "   ",
        "...",
        ".json",
        "../../",
        "CON",
        "nul.json",
        "COM1.json",
        "lpt9.txt",
        "\\/:*?\"<>|",
    ] {
        assert_eq!(
            crate::sanitize_loadout_export_filename(Some(fallback)),
            "nioh3-loadout-v1.json",
            "expected fallback for {fallback:?}"
        );
    }
    assert_eq!(
        crate::sanitize_loadout_export_filename(Some("nioh3-loadout-preset-6.json")),
        "nioh3-loadout-preset-6.json"
    );
    assert_eq!(
        crate::sanitize_loadout_export_filename(Some("my-build")),
        "my-build.json"
    );
    assert_eq!(
        crate::sanitize_loadout_export_filename(Some("..\\..\\evil:name\x00\r\n.JSON")),
        "evilname.json"
    );
    assert_eq!(
        crate::sanitize_loadout_export_filename(Some("配装")),
        "配装.json"
    );
    let long_ascii = format!("{}.json", "a".repeat(120));
    let sanitized_ascii = crate::sanitize_loadout_export_filename(Some(&long_ascii));
    assert_eq!(sanitized_ascii.chars().count(), 80);
    assert!(sanitized_ascii.ends_with(".json"));
    let long_cjk = "配".repeat(120);
    let sanitized_cjk = crate::sanitize_loadout_export_filename(Some(&long_cjk));
    assert_eq!(sanitized_cjk.chars().count(), 80);
    assert!(sanitized_cjk.ends_with(".json"));

    let valid = include_str!("../../../desktop/tests/loadout-canary.json");
    assert_eq!(
        crate::validate_loadout_export_content(&json!({ "content": valid })),
        Ok(valid)
    );
    let oversized = format!(
        "{{\"schema\":\"nioh3-loadout/v1\",\"pad\":\"{}\"}}",
        "x".repeat(1_048_576)
    );
    for invalid in [
        json!({}),
        json!({ "content": 123 }),
        json!({ "content": "" }),
        json!({ "content": "not json" }),
        json!({ "content": "[]" }),
        json!({ "content": "{\"schema\":\"nioh3-loadout/v2\"}" }),
        json!({ "content": "{\"schema\":\"nioh3.loadout.v1\"}" }),
        json!({ "content": "{}" }),
        json!({ "content": oversized }),
    ] {
        assert_eq!(
            crate::validate_loadout_export_content(&invalid),
            Err("INVALID_LOADOUT_EXPORT"),
            "expected rejection for {invalid:?}"
        );
    }
}

#[test]
fn loadout_export_file_write_and_reveal_confinement() {
    let slot = std::sync::Mutex::new(None);
    assert_eq!(
        crate::resolved_exported_loadout_path(&slot),
        Err("EXPORTED_LOADOUT_NOT_FOUND".to_owned())
    );
    let root = std::env::temp_dir().join(format!("nioh3-loadout-export-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    // Directory path is rejected (must be a regular file).
    *slot.lock().unwrap() = Some(root.clone());
    assert_eq!(
        crate::resolved_exported_loadout_path(&slot),
        Err("EXPORTED_LOADOUT_NOT_FOUND".to_owned())
    );
    // Missing file is rejected.
    let target = root.join("nioh3-loadout-preset-3.json");
    *slot.lock().unwrap() = Some(target.clone());
    assert_eq!(
        crate::resolved_exported_loadout_path(&slot),
        Err("EXPORTED_LOADOUT_NOT_FOUND".to_owned())
    );
    // Writing creates the file atomically and overwrite replaces it cleanly.
    let body_v1 = r#"{"schema":"nioh3-loadout/v1","v":1}"#;
    crate::write_loadout_export_file(&target, body_v1).unwrap();
    assert_eq!(
        crate::resolved_exported_loadout_path(&slot),
        Ok(target.clone())
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), body_v1);
    let body_v2 = r#"{"schema":"nioh3-loadout/v1","v":2}"#;
    crate::write_loadout_export_file(&target, body_v2).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), body_v2);
    // After user deletes the exported file, reveal rejects cleanly.
    std::fs::remove_file(&target).unwrap();
    assert_eq!(
        crate::resolved_exported_loadout_path(&slot),
        Err("EXPORTED_LOADOUT_NOT_FOUND".to_owned())
    );
    let _ = std::fs::remove_dir_all(&root);
}
