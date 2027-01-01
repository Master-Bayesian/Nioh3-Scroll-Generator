#![allow(clippy::unwrap_used, clippy::expect_used)]
//! No game discovery: wire contracts, exact-build admission and receipt routing.
use nioh3_protected::compatibility::{validate_feature, ExecutableIdentity};
use nioh3_protected::{Contract, RoleApplication, RuntimeApplication};
use nioh3_runtime::prestige::{snapshot, test_fixture::Memory};
use serde_json::json;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}
#[test]
fn prestige_contract_rejects_unknown_categories_addresses_and_unconfirmed_writes() {
    let contract = Contract::load(&root().join("packages/contracts")).unwrap();
    let build = nioh3_runtime::player_build::PlayerBuild::Pc30002;
    let snapshot3 = snapshot(&Memory::for_build(build), build).unwrap();
    let mut envelope = json!({"protocol":1,"id":"snapshot","ok":true,"result":snapshot3.json()});
    assert!(contract.response_valid(&envelope));
    let binding = &mut envelope["result"]["prestige"]["owner_binding"];
    use sha2::{Digest, Sha256};
    assert_eq!(
        *binding,
        json!(format!(
            "{:x}",
            Sha256::digest(format!(
                "nioh3-title-owner/v1:{}:{}:{}:{}:{}",
                snapshot3.pid, snapshot3.birth, 0x200000000u64, 0x200200000u64, 0x200300000u64
            ))
        ))
    );
    *binding = json!("raw address");
    assert!(!contract.response_valid(&envelope));
    let request = json!({"protocol":1,"id":"points","method":"runtime.prestige_edit","params":{
        "operation_id":"11111111-1111-4111-8111-111111111111","process_id":42,"process_birth":"77",
        "snapshot_id":"a".repeat(64),"category_id":50152,"available":100,"confirmed":true}});
    assert!(contract.request_valid(&request));
    for (key, value) in [
        ("category_id", json!(1)),
        ("available", json!(-1)),
        ("available", json!(2001)),
        ("confirmed", json!(false)),
        ("address", json!(123)),
    ] {
        let mut invalid = request.clone();
        invalid["params"][key] = value;
        assert!(!contract.request_valid(&invalid));
    }
    assert!(
        contract.response_valid(&json!({"protocol":1,"id":"snapshot","ok":true,
        "result":snapshot(&Memory::fixture(), nioh3_runtime::player_build::PlayerBuild::Pc202).unwrap().json()}))
    );
}
#[test]
fn prestige_requires_a_supported_layout() {
    let mut identity = ExecutableIdentity {
        pid: 42,
        creation_filetime: 77,
        path: "D:/synthetic/Nioh3.exe".into(),
        version: "2.0.2.0".into(),
        sha256: nioh3_runtime::INVENTORY_EXECUTABLE_SHA256.into(),
    };
    assert!(validate_feature(&identity, "live_prestige").is_ok());
    identity.version = "2.0.1.0".into();
    assert!(validate_feature(&identity, "live_prestige").is_err());
    identity.version = "2.0.2.0".into();
    identity.sha256 = "0".repeat(64);
    assert!(!identity.reference());
    assert!(validate_feature(&identity, "live_prestige").is_ok());
}
#[test]
fn production_receipt_route_needs_no_game_or_generation_resources() {
    let state = std::env::temp_dir().join(format!("nioh3-prestige-route-{}", std::process::id()));
    std::fs::create_dir_all(&state).unwrap();
    let repo = root();
    let contracts = repo.join("packages/contracts");
    let mut runtime = RuntimeApplication::deferred(
        state.clone(),
        &repo.join("not-present"),
        &contracts,
        None,
        None,
    )
    .unwrap();
    let result = runtime
        .direct("runtime.prestige_status", &json!({}))
        .unwrap();
    assert_eq!(
        result["prestige_edit"]["operation_id"],
        serde_json::Value::Null
    );
    let contract = Contract::load(&contracts).unwrap();
    assert!(
        contract.response_valid(&json!({"protocol":1,"id":"receipt","ok":true,"result":result}))
    );
    drop(runtime);
    if state.parent() == Some(std::env::temp_dir().as_path()) {
        std::fs::remove_dir_all(state).unwrap();
    }
}

#[test]
fn title_progress_legacy_view_is_strictly_read_only_and_pc30002_only() {
    let contract = Contract::load(&root().join("packages/contracts")).unwrap();
    assert!(contract.request_valid(&json!({
        "protocol": 1,
        "id": "tp-read",
        "method": "runtime.title_progress_snapshot",
        "params": {}
    })));
    for bad_method in [
        "runtime.title_progress_edit",
        "save.title_progress_status",
        "runtime.title_progress_recover",
    ] {
        assert!(!contract.request_valid(&json!({
            "protocol": 1,
            "id": "tp-bad",
            "method": bad_method,
            "params": {}
        })));
    }
    let ranks: Vec<_> = [
        include_str!("../../nioh3-runtime/src/title_progress_catalog.json"),
        include_str!("../../nioh3-runtime/src/title_progress_30002.json"),
    ]
    .into_iter()
    .flat_map(|raw| {
        serde_json::from_str::<serde_json::Value>(raw).unwrap()["ranks"]
            .as_array()
            .unwrap()
            .clone()
    })
    .collect();
    let titles: Vec<_> = (0..477)
        .map(|i| {
            json!({
                "id": i + 1,
                "category_id": 50152,
                "kind": 0,
                "key": i,
                "count": "0",
                "availability": "present",
                "threshold": 10,
                "fame": 10,
                "acquisition": "unacquired",
                "editable": false
            })
        })
        .collect();
    let valid_response = json!({
        "protocol": 1,
        "id": "tp-ok",
        "ok": true,
        "result": {
            "title_progress": {
                "snapshot_id": "a".repeat(64),
                "process_id": 42,
                "process_birth": "77",
                "owner_binding": "b".repeat(64),
                "ranks": ranks,
                "titles": titles,
            }
        }
    });
    assert!(contract.response_valid(&valid_response));

    let mut editable_true = valid_response.clone();
    editable_true["result"]["title_progress"]["titles"][0]["editable"] = json!(true);
    assert!(!contract.response_valid(&editable_true));

    let mut zero_pid = valid_response.clone();
    zero_pid["result"]["title_progress"]["process_id"] = json!(0);
    assert!(!contract.response_valid(&zero_pid));

    let mut bad_enum = valid_response.clone();
    bad_enum["result"]["title_progress"]["titles"][0]["acquisition"] = json!("claimed");
    assert!(!contract.response_valid(&bad_enum));

    let mut missing_owner = valid_response;
    missing_owner["result"]["title_progress"]
        .as_object_mut()
        .unwrap()
        .remove("owner_binding");
    assert!(!contract.response_valid(&missing_owner));

    let mut id = ExecutableIdentity {
        pid: 42,
        creation_filetime: 77,
        path: "D:/synthetic/Nioh3.exe".into(),
        version: "3.0.2.0".into(),
        sha256: nioh3_runtime::pc30001::V30002_SHA256.into(),
    };
    assert!(validate_feature(&id, "live_title_progress").is_ok());
    id.version = "2.0.2.0".into();
    id.sha256 = nioh3_runtime::INVENTORY_EXECUTABLE_SHA256.into();
    assert!(validate_feature(&id, "live_title_progress").is_err());
    id.version = "3.0.1.0".into();
    id.sha256 = nioh3_runtime::pc30001::SHA256.into();
    assert!(validate_feature(&id, "live_title_progress").is_err());
}
