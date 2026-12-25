//! Persistent resource edit receipts; recovery only reads the recorded target module.
use crate::{
    player_receipts::{load, operation_id, store},
    HostError,
};
use nioh3_runtime::{
    character::LiveEditOutcome,
    player_resources::{ModuleSnapshot, ResourceModule},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const NAMESPACE: &str = "player-resources";

fn fail(text: impl Into<String>) -> HostError {
    HostError::coded("PLAYER_RESOURCE_REFUSED", text)
}

fn stale(text: impl Into<String>) -> HostError {
    HostError::coded("PLAYER_RESOURCE_SNAPSHOT_STALE", text)
}

fn path(root: &Path, id: &str) -> PathBuf {
    root.join(NAMESPACE).join(format!("{id}.json"))
}

fn public(r: Value) -> Value {
    json!({"player_edit":{
        "operation_id":r["operation_id"],"state":r["state"],"field":r["field"],"clan_id":r["clan_id"],
        "before":r["before"],"after":r["after"],"error":r["error"]
    }})
}

pub fn status(root: &Path, params: &Value) -> Result<Value, HostError> {
    if params.as_object().is_some_and(|p| p.is_empty()) {
        let dir = root.join(NAMESPACE);
        if dir.try_exists().map_err(|e| fail(e.to_string()))? {
            for (count, file) in std::fs::read_dir(dir)
                .map_err(|e| fail(e.to_string()))?
                .enumerate()
            {
                if count >= 8192 {
                    return Err(fail("Resource edit history exceeds bounds"));
                }
                let file = file.map_err(|e| fail(e.to_string()))?.path();
                if file.extension().is_some_and(|e| e == "json") {
                    let receipt = load(&file)?;
                    if receipt["state"] == "uncertain" {
                        return Ok(public(receipt));
                    }
                }
            }
        }
        return Ok(public(
            json!({"operation_id":null,"state":"rejected","field":null,"clan_id":0,"before":null,"after":null,"error":null}),
        ));
    }
    let id = operation_id(params)?;
    if !path(root, id)
        .try_exists()
        .map_err(|e| fail(e.to_string()))?
    {
        return Ok(public(
            json!({"operation_id":id,"state":"rejected","field":null,"clan_id":0,
            "before":null,"after":null,"error":"No recorded resource write"}),
        ));
    }
    Ok(public(load(&path(root, id))?))
}

pub fn replay(root: &Path, params: &Value) -> Result<Option<Value>, HostError> {
    let id = operation_id(params)?;
    if !path(root, id)
        .try_exists()
        .map_err(|e| fail(e.to_string()))?
    {
        return Ok(None);
    }
    let r = load(&path(root, id))?;
    if r["request_digest"] != format!("{:x}", Sha256::digest(params.to_string())) {
        return Err(fail("Operation ID belongs to another request"));
    }
    Ok(Some(public(r)))
}

pub fn execute(
    root: &Path,
    params: &Value,
    read_module: impl FnOnce(ResourceModule) -> Result<ModuleSnapshot, HostError>,
    write: impl FnOnce(&ModuleSnapshot, &str, u32, u64) -> LiveEditOutcome,
) -> Result<Value, HostError> {
    let _lock = nioh3_runtime::mutation::native_executor::AdmissionLock::acquire(
        &root.join("player-edit-admission"),
    )
    .map_err(HostError::from_runtime)?;
    if let Some(r) = replay(root, params)? {
        return Ok(r);
    }
    crate::player_receipts::assert_no_pending(root)?;
    let id = operation_id(params)?;
    if params["confirmed"] != true {
        return Err(HostError::invalid_request());
    }
    let field = params["field"]
        .as_str()
        .ok_or_else(HostError::invalid_request)?;
    let target_module = ResourceModule::for_field(field).ok_or_else(HostError::invalid_request)?;
    let clan = params["clan_id"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(HostError::invalid_request)?;
    let value = params["value"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 20
                && s.bytes().all(|b| b.is_ascii_digit())
                && (*s == "0" || !s.starts_with('0'))
        })
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(HostError::invalid_request)?;
    let before = read_module(target_module)?;
    if before.module() != target_module {
        return Err(fail("Loaded module scope does not match requested field"));
    }
    if params["snapshot_id"] != before.id()
        || params["process_id"] != before.pid()
        || params["process_birth"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            != Some(before.birth())
    {
        return Err(stale(
            "Reload player resources before reviewing another change",
        ));
    }
    let (after, patches) = before
        .plan(field, clan, value)
        .map_err(HostError::from_runtime)?;
    let original = before.value(field, clan).map_err(HostError::from_runtime)?;
    let mut receipt = json!({
        "operation_id": id,
        "state": "uncertain",
        "scope": "module",
        "module": target_module.as_str(),
        "request_digest": format!("{:x}", Sha256::digest(params.to_string())),
        "process_id": before.pid(),
        "process_birth": before.birth().to_string(),
        "field": field,
        "clan_id": clan,
        "before": original.to_string(),
        "after": value.to_string(),
        "before_id": before.id(),
        "after_id": after.id(),
        "patches": patches.iter().map(|p| json!({"before": p.before, "after": p.after})).collect::<Vec<_>>(),
        "error": null,
    });
    store(root, NAMESPACE, &receipt)?;
    match write(&before, field, clan, value) {
        LiveEditOutcome::Verified => receipt["state"] = json!("verified"),
        LiveEditOutcome::Rejected(error) => {
            receipt["state"] = json!("rejected");
            receipt["error"] = json!(error);
        }
        LiveEditOutcome::Uncertain(error) => receipt["error"] = json!(error),
    }
    store(root, NAMESPACE, &receipt)?;
    Ok(public(receipt))
}

pub fn recover(
    root: &Path,
    params: &Value,
    read_module: impl FnOnce(ResourceModule) -> Result<ModuleSnapshot, HostError>,
    read_legacy_id: impl FnOnce() -> Result<Option<(u32, u64, String)>, HostError>,
    process_gone: impl FnOnce(u32, u64) -> Result<bool, HostError>,
) -> Result<Value, HostError> {
    let _lock = nioh3_runtime::mutation::native_executor::AdmissionLock::acquire(
        &root.join("player-edit-admission"),
    )
    .map_err(HostError::from_runtime)?;
    let id = operation_id(params)?;
    if !path(root, id)
        .try_exists()
        .map_err(|e| fail(e.to_string()))?
    {
        return status(root, params);
    }
    let mut r = load(&path(root, id))?;
    if r["state"] != "uncertain" {
        return Ok(public(r));
    }
    let pid = r["process_id"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(HostError::invalid_request)?;
    let birth = r["process_birth"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(HostError::invalid_request)?;
    if process_gone(pid, birth)? {
        r["state"] = json!("expired");
    } else if let Some(scope) = r.get("scope").and_then(Value::as_str) {
        if scope != "module" {
            return Err(fail("Unsupported resource receipt scope"));
        }
        let field = r["field"].as_str().ok_or_else(HostError::invalid_request)?;
        let expected_module =
            ResourceModule::for_field(field).ok_or_else(HostError::invalid_request)?;
        let recorded_module = r["module"]
            .as_str()
            .and_then(ResourceModule::from_name)
            .ok_or_else(HostError::invalid_request)?;
        if recorded_module != expected_module {
            return Err(fail("Recorded receipt module mismatches field"));
        }
        let actual = read_module(recorded_module)?;
        if actual.pid() != pid || actual.birth() != birth {
            return Err(fail("Recorded process differs"));
        }
        let actual_id = actual.id();
        if r["after_id"] == actual_id {
            r["state"] = json!("verified");
        } else if r["before_id"] == actual_id {
            r["state"] = json!("not_applied");
        }
    } else {
        // Legacy pre-0.8.26 receipt without "scope": never compare against a module
        // snapshot_id; use legacy full-snapshot digest comparison only.
        if let Some((actual_pid, actual_birth, actual_id)) = read_legacy_id()? {
            if actual_pid != pid || actual_birth != birth {
                return Err(fail("Recorded process differs"));
            }
            if r["after_id"] == actual_id {
                r["state"] = json!("verified");
            } else if r["before_id"] == actual_id {
                r["state"] = json!("not_applied");
            }
        }
    }
    store(root, NAMESPACE, &r)?;
    Ok(public(r))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use nioh3_runtime::player_build::PlayerBuild;
    use nioh3_runtime::player_resources::{
        apply_module_at, legacy_snapshot_id_at, read_module_at,
        test_fixture::{Memory, Writer, ACCOUNT, BASE, NOW, OWNER},
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static ID: AtomicU64 = AtomicU64::new(0);

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "nioh3-resource-test-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            if self.0.parent() == Some(std::env::temp_dir().as_path()) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn params_for(m: &Memory, field: &str, clan_id: u32, value: &str) -> Value {
        let module = ResourceModule::for_field(field).unwrap();
        let s = read_module_at(m, NOW, PlayerBuild::Pc202, module).unwrap();
        json!({
            "operation_id": "11111111-1111-4111-8111-111111111111",
            "confirmed": true,
            "process_id": s.pid(),
            "process_birth": s.birth().to_string(),
            "snapshot_id": s.id(),
            "field": field,
            "clan_id": clan_id,
            "value": value,
        })
    }

    fn params(m: &Memory) -> Value {
        params_for(m, "glory", 0, "100")
    }

    #[test]
    fn durable_before_write_exact_glory_mirrors_and_idempotent_replay() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params(&m);
        let result = execute(
            &root.0,
            &p,
            |module| {
                assert_eq!(module, ResourceModule::Glory);
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |before, field, clan, value| {
                let stored = load(&path(&root.0, p["operation_id"].as_str().unwrap())).unwrap();
                assert_eq!(stored["state"], "uncertain");
                assert_eq!(stored["scope"], "module");
                assert_eq!(stored["module"], "glory");
                let mut writer = Writer::new(&m);
                let r = apply_module_at(&m, &mut writer, before, field, clan, value, NOW);
                assert_eq!(writer.writes.len(), 2);
                r
            },
        )
        .unwrap();
        assert_eq!(result["player_edit"]["state"], "verified");
        assert_eq!(
            result,
            execute(
                &root.0,
                &p,
                |_| panic!("replay read"),
                |_, _, _, _| panic!("replay write")
            )
            .unwrap()
        );
        let mut changed = p;
        changed["value"] = json!("101");
        assert!(replay(&root.0, &changed).is_err());
    }

    #[test]
    fn uncertain_resource_edit_blocks_prestige_and_new_resource_edits_and_is_discovered() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params(&m);
        execute(
            &root.0,
            &p,
            |module| {
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |_, _, _, _| LiveEditOutcome::Uncertain("response loss".into()),
        )
        .unwrap();
        assert_eq!(
            status(&root.0, &json!({})).unwrap()["player_edit"]["operation_id"],
            p["operation_id"]
        );
        let mut fresh = p.clone();
        fresh["operation_id"] = json!("22222222-2222-4222-8222-222222222222");
        assert!(execute(
            &root.0,
            &fresh,
            |_| panic!("pending read"),
            |_, _, _, _| panic!("pending write")
        )
        .is_err());
        let prestige_memory = nioh3_runtime::prestige::test_fixture::Memory::fixture();
        let ps = nioh3_runtime::prestige::snapshot(&prestige_memory, PlayerBuild::Pc202).unwrap();
        let pp = json!({
            "operation_id": "33333333-3333-4333-8333-333333333333",
            "confirmed": true,
            "process_id": 42,
            "process_birth": "77",
            "snapshot_id": ps.id(),
            "category_id": 50152,
            "available": 123,
        });
        assert!(crate::prestige::execute(
            &root.0,
            &pp,
            || panic!("cross-scope read"),
            |_, _, _| panic!("cross-scope write")
        )
        .is_err());
        let recovered = recover(
            &root.0,
            &p,
            |module| {
                assert_eq!(module, ResourceModule::Glory);
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            || panic!("legacy read not needed for module receipt"),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(recovered["player_edit"]["state"], "not_applied");
        crate::player_receipts::assert_no_pending(&root.0).unwrap();
    }

    #[test]
    fn changed_snapshot_value_types_caps_and_unconfirmed_requests_never_dispatch() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params(&m);
        for (key, value) in [
            ("value", json!("2000000001")),
            ("value", json!("18446744073709551616")),
            ("value", json!("01")),
            ("value", json!(99)),
            ("confirmed", json!(false)),
            ("snapshot_id", json!("0".repeat(64))),
            ("field", json!("address")),
            ("clan_id", json!(7)),
        ] {
            let mut bad = p.clone();
            bad[key] = value;
            assert!(execute(
                &root.0,
                &bad,
                |module| {
                    read_module_at(&m, NOW, PlayerBuild::Pc202, module)
                        .map_err(HostError::from_runtime)
                },
                |_, _, _, _| panic!("invalid dispatched")
            )
            .is_err());
        }
        assert!(!path(&root.0, p["operation_id"].as_str().unwrap()).exists());
    }

    #[test]
    fn partial_glory_update_retains_durable_uncertainty_and_process_exit_can_resolve_it() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params(&m);
        let r = execute(
            &root.0,
            &p,
            |module| {
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |s, f, c, v| {
                let mut w = Writer::new(&m);
                w.fail_at = Some(2);
                apply_module_at(&m, &mut w, s, f, c, v, NOW)
            },
        )
        .unwrap();
        assert_eq!(r["player_edit"]["state"], "uncertain");
        assert!(read_module_at(&m, NOW, PlayerBuild::Pc202, ResourceModule::Glory).is_err());
        assert!(recover(
            &root.0,
            &p,
            |_| Err(fail("unreadable")),
            || panic!("legacy read not needed"),
            |_, _| Ok(false),
        )
        .is_err());
        assert_eq!(
            status(&root.0, &p).unwrap()["player_edit"]["state"],
            "uncertain"
        );
        let expired = recover(
            &root.0,
            &p,
            |_| panic!("exited process read"),
            || panic!("exited process legacy read"),
            |_, _| Ok(true),
        )
        .unwrap();
        assert_eq!(expired["player_edit"]["state"], "expired");
    }

    // R12: Scoped recovery succeeds even when unrelated modules are broken/mutated,
    // and legacy pre-0.8.26 receipts without "scope" never falsely verify against module IDs.
    #[test]
    fn r12_module_recovery_ignores_unrelated_corruption_and_handles_legacy_receipts() {
        let root = Scratch::new();
        let m = Memory::fixture();
        let p = params_for(&m, "fragments", 0, "777");
        execute(
            &root.0,
            &p,
            |module| {
                assert_eq!(module, ResourceModule::Fragments);
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            |s, f, c, v| {
                let mut w = Writer::new(&m);
                assert_eq!(
                    apply_module_at(&m, &mut w, s, f, c, v, NOW),
                    LiveEditOutcome::Verified
                );
                LiveEditOutcome::Uncertain("injected response loss".into())
            },
        )
        .unwrap();

        // Corrupt unrelated modules (account pointer, clan mirror, ingot value) before recovery!
        m.put(BASE + 0x45b9e70, &0u64.to_le_bytes());
        m.put(ACCOUNT + 0x21220, &19u32.to_le_bytes());
        m.put(OWNER + 0x30, &9999u64.to_le_bytes());

        // Module-scoped recovery still verifies fragments cleanly!
        let r = recover(
            &root.0,
            &p,
            |module| {
                assert_eq!(module, ResourceModule::Fragments);
                read_module_at(&m, NOW, PlayerBuild::Pc202, module).map_err(HostError::from_runtime)
            },
            || panic!("module receipt must not invoke legacy reader"),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(r["player_edit"]["state"], "verified");

        // Legacy pre-0.8.26 receipt (no "scope" field):
        let legacy_root = Scratch::new();
        let lm = Memory::fixture();
        let (_, _, legacy_before_id) = legacy_snapshot_id_at(&lm, NOW, PlayerBuild::Pc202)
            .unwrap()
            .unwrap();
        let legacy_op = "44444444-4444-4444-8444-444444444444";
        let legacy_receipt = json!({
            "operation_id": legacy_op,
            "state": "uncertain",
            "request_digest": "0".repeat(64),
            "process_id": 42,
            "process_birth": "77",
            "field": "fragments",
            "clan_id": 0,
            "before": "12345",
            "after": "777",
            "before_id": legacy_before_id,
            "after_id": "f".repeat(64),
            "patches": [],
            "error": "legacy crash",
        });
        store(&legacy_root.0, NAMESPACE, &legacy_receipt).unwrap();

        // Legacy receipt recovers via legacy full-snapshot digest (never calling module reader).
        let rec_legacy = recover(
            &legacy_root.0,
            &json!({"operation_id": legacy_op}),
            |_| panic!("legacy receipt must not compare against module snapshot_id"),
            || legacy_snapshot_id_at(&lm, NOW, PlayerBuild::Pc202).map_err(HostError::from_runtime),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(rec_legacy["player_edit"]["state"], "not_applied");

        // Legacy receipt with mismatched scope (e.g. if current_clan record is missing so legacy ID is None)
        // stays uncertain while process is alive, and expires cleanly when process exits.
        let legacy_root2 = Scratch::new();
        store(&legacy_root2.0, NAMESPACE, &legacy_receipt).unwrap();
        let stay_uncertain = recover(
            &legacy_root2.0,
            &json!({"operation_id": legacy_op}),
            |_| panic!("legacy receipt must not use module reader"),
            || Ok(None),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(stay_uncertain["player_edit"]["state"], "uncertain");
        let expired_legacy = recover(
            &legacy_root2.0,
            &json!({"operation_id": legacy_op}),
            |_| panic!("exited process must not read"),
            || panic!("exited process must not read legacy"),
            |_, _| Ok(true),
        )
        .unwrap();
        assert_eq!(expired_legacy["player_edit"]["state"], "expired");
    }
}
