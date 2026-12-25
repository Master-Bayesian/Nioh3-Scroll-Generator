#![allow(clippy::unwrap_used)]
use nioh3_protected::{Contract, RoleApplication, RuntimeApplication};
use serde_json::{json, Value};
use std::path::Path;
fn dir() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packages/contracts"
    ))
}
const ID: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
#[test]
fn title_progress_opt_in_only() {
    let c = Contract::load(dir()).unwrap();
    assert_eq!(
        c.digest(),
        "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    );
    let valid = |method: &str, p: &Value| {
        c.request_valid(&json!({"protocol":1,"id":"t","method":method,"params":p}))
    };
    let hash = "b".repeat(64);
    let mut query = json!({"edit_version":1,"prestige_snapshot_id":hash,"review":{"kind":0,"key":805,"snapshot_id":hash,"target":"10"}});
    let snap = "runtime.title_progress_snapshot";
    assert!(valid(snap, &query));
    if let Some(dir) = std::env::var_os("NIOH3_TITLE_EVIDENCE") {
        let file = std::path::PathBuf::from(dir).join("synthetic-review.json");
        let review: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let mut reply = json!({"protocol":1,"id":"r","ok":true,"result":review});
        assert!(c.response_valid(&reply));
        let field = "/result/title_progress_review/titles/428";
        reply.pointer_mut(field).unwrap()["read_only_reason"] = json!("writer_unavailable");
        assert!(!c.response_valid(&reply));
        let active = reply.pointer_mut(field).unwrap();
        active["read_only_reason"] = Value::Null;
        active["kind"] = json!(2);
        active["count"] = json!("0");
        active["max_delta"] = json!("4");
        assert!(!c.response_valid(&reply));
        reply.pointer_mut(field).unwrap()["max_delta"] = json!("3");
        assert!(c.response_valid(&reply));
        // Editable kind == 1 event row requires count "0", max_target "1", max_delta "1", key 0..=511.
        let ev = reply.pointer_mut(field).unwrap();
        ev["kind"] = json!(1);
        ev["key"] = json!(42);
        ev["count"] = json!("0");
        ev["max_target"] = json!("1");
        ev["max_delta"] = json!("1");
        assert!(c.response_valid(&reply));
        reply.pointer_mut(field).unwrap()["max_delta"] = json!("2");
        assert!(!c.response_valid(&reply));
    }
    // kind == 1 event review requires key <= 511 and target == "1".
    query["review"]["kind"] = json!(1);
    query["review"]["key"] = json!(42);
    query["review"]["target"] = json!("1");
    assert!(valid(snap, &query));
    query["review"]["target"] = json!("2");
    assert!(!valid(snap, &query));
    query["review"]["target"] = json!("1");
    query["review"]["key"] = json!(512);
    assert!(!valid(snap, &query));
    let edit = "runtime.title_progress_edit";
    let mut p = json!({"kind":2,"key":38347,"operation_id":ID,"process_id":42,"process_birth":"77","owner_binding":hash,
        "snapshot_id":hash,"prestige_snapshot_id":hash,"review_id":hash,"target":"20","confirmed":true});
    assert!(valid(edit, &p));
    let ev_edit = json!({"kind":1,"key":42,"operation_id":ID,"process_id":42,"process_birth":"77","owner_binding":hash,
        "snapshot_id":hash,"prestige_snapshot_id":hash,"review_id":hash,"target":"1","confirmed":true});
    assert!(valid(edit, &ev_edit));
    let mut bad_ev_edit = ev_edit.clone();
    bad_ev_edit["target"] = json!("2");
    assert!(!valid(edit, &bad_ev_edit));
    let mut bad_ev_key = ev_edit;
    bad_ev_key["key"] = json!(512);
    assert!(!valid(edit, &bad_ev_key));
    assert!(!valid("save.title_progress_edit", &p));
    for (k, v) in [
        ("confirmed", json!(false)),
        ("target", json!("01")),
        ("target", json!("0")),
        ("target", json!("1.0")),
        ("target", json!("100000000")),
        ("kind", json!(3)),
        ("operation_id", json!(ID.to_uppercase())),
        ("key", json!(4294967296u64)),
        ("process_id", json!(0)),
        ("address", json!(1)),
    ] {
        let mut bad = p.clone();
        bad[k] = v;
        assert!(!valid(edit, &bad), "{k}");
    }
    p["kind"] = json!(0);
    p["key"] = json!(900);
    assert!(!valid(edit, &p));
    assert!(valid("runtime.title_progress_status", &json!({})));
    assert!(valid(
        "runtime.title_progress_recover",
        &json!({"operation_id":ID})
    ));
    assert!(!valid("runtime.title_progress_recover", &json!({})));
    assert!(
        !c.response_valid(&json!({"protocol":1,"id":"r","ok":true,"result":{"review_id":hash}}))
    );
}
#[test]
fn title_progress_passive_status_without_process() {
    let root = std::env::temp_dir().join(format!("title-status-{}", std::process::id()));
    let mut runtime = RuntimeApplication::deferred(root.clone(), &root, dir(), None, None).unwrap();
    for p in [json!({}), json!({"operation_id":ID})] {
        let status = runtime.direct("runtime.title_progress_status", &p).unwrap();
        assert_eq!(
            status,
            json!({"title_progress_edit":{"state":"none","operation_id":p["operation_id"]}})
        );
    }
    assert!(!root.join("title-progress").exists());
}
