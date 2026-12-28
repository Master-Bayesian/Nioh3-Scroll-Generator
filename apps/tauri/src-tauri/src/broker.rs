use crate::worker::{self, Reply, Worker};
use serde_json::{json, Value};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::sync::Mutex;

/// What "reset the tool" moves aside: operation records, save transaction
/// journals and account locks, the state a stuck operation can leave behind.
const RESET_DIRECTORIES: [&str; 6] = [
    "equipment-add",
    "live-add",
    "count-edits",
    "v2-operations",
    "protected-internal",
    "locks",
];

// Omitted single-add fields request the template level and unlimited transfers.
fn single_live_settings(params: &Value) -> Result<(u16, u32), String> {
    let level = match params.get("recommended_level") {
        None | Some(Value::Null) => 0,
        Some(value) => value
            .as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .ok_or("INVALID_RECOMMENDED_LEVEL")?,
    };
    let count = match params.get("transfer_count") {
        None | Some(Value::Null) => u32::MAX,
        Some(value) => value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or("INVALID_TRANSFER_COUNT")?,
    };
    Ok((level, count))
}

#[test]
fn single_live_defaults_preserve_explicit_zero_and_refuse_overflow() {
    assert_eq!(single_live_settings(&json!({})), Ok((0, u32::MAX)));
    assert_eq!(
        single_live_settings(&json!({"recommended_level":170,"transfer_count":0})),
        Ok((170, 0))
    );
    for bad in [
        json!({"recommended_level":65536}),
        json!({"transfer_count":-1}),
        json!({"transfer_count":"2"}),
    ] {
        assert!(single_live_settings(&bad).is_err());
    }
}

const PUBLIC_METHODS: &[&str] = &[
    "save.equipment_rules",
    "save.equipment_selection",
    "save.equipment_definitions",
    "save.effect_values",
    "save.equipment_seeds",
    "save.equipment_grace_seeds",
    "save.scroll_completion_predict",
    "save.scroll_completion_plan",
    "catalog.import_names",
    "runtime.count_execute",
    "runtime.count_status",
    "runtime.count_recover",
    "save.recycle_backups",
    "save.discover",
    "save.inventory",
    "save.audit_scrolls",
    "save.character",
    "save.equipment_affix_search",
    "save.grace_search",
    "save.soul_core_search",
    "save.loadout_index",
    "runtime.loadout_index",
    "save.loadout_detail",
    "runtime.loadout_detail",
    "save.loadout_review",
    "save.prepare_loadout_items",
    "save.prepare_loadout_preset",
    "save.prepare_loadout_equip",
    "save.equipment_collection",
    "runtime.equipment_collection",
    "save.equipment_batch_review",
    "runtime.equipment_batch_review",
    "save.prepare_equipment_batch",
    "runtime.apply_equipment_batch",
    "runtime.equipment_batch_status",
    "save.equipment_unlock_preview",
    "save.prepare_equipment_unlock_all",
    "runtime.equipment_unlock_preview",
    "runtime.equipment_unlock_all",
    "save.skill_capacity",
    "save.prepare_character_edit",
    "save.prepare_edit",
    "save.prepare_delete",
    "save.backups",
    "save.prepare_restore",
    "save.discard",
    "save.commit",
    "save.operation",
    "save.operations",
    "runtime.status",
    "runtime.inventory_snapshot",
    "runtime.compatibility",
    "runtime.character_snapshot",
    "runtime.prestige_snapshot",
    "runtime.title_progress_snapshot",
    "runtime.title_progress_status",
    "runtime.prestige_status",
    "runtime.prestige_recover",
    "runtime.title_progress_edit",
    "runtime.title_progress_recover",
    "runtime.prestige_edit",
    "runtime.player_resources",
    "runtime.player_status",
    "runtime.shura_jade_snapshot",
    "runtime.shura_jade_status",
    "runtime.shura_jade_recover",
    "runtime.shura_jade_edit",
    "save.shura_jade_snapshot",
    "save.shura_jade_prepare",
    "runtime.player_recover",
    "runtime.player_edit",
    "runtime.menu_selection",
    "runtime.skill_capacity_markers",
    "runtime.reset_live_add_lock",
    "runtime.character_edit",
    "runtime.equipment_rules",
    "runtime.equipment_selection",
    "runtime.equipment_definitions",
    "runtime.effect_values",
    "runtime.equipment_seeds",
    "runtime.equipment_grace_seeds",
    "runtime.scroll_completion_predict",
    "runtime.scroll_completion_plan",
    "runtime.equipment_add_prepare",
    "runtime.equipment_add_execute",
    "runtime.equipment_add_status",
    "runtime.equipment_add_recover",
    "runtime.equipment_add_cancel",
    "runtime.start_override",
    "runtime.stop_override",
    "runtime.live_batch_execute",
    "runtime.live_batch_status",
    "runtime.live_batch_cancel",
    "runtime.live_add_execute",
    "runtime.live_add_status",
    "runtime.live_add_recover",
    "runtime.live_add_cancel",
];

pub(crate) fn known_method(method: &str) -> bool {
    PUBLIC_METHODS.contains(&method)
        || matches!(
            method,
            "handshake"
                | "shutdown"
                | "job.current"
                | "job.snapshot"
                | "job.cancel"
                | "candidate.preview"
                | "candidate.export"
                | "cache.register"
                | "search.catalog"
                | "search.start"
                | "search.feasibility"
                | "recommended_level.resolve"
                | "save.register"
                | "save.prepare_resign"
                | "save.template"
                | "save.backup_location"
                | "save.data_directory"
                | "save.prepare_install"
                | "save.prepare_install_many"
                | "save.materialize_live_many"
                | "save.live_add_source"
                | "save.count_edit_source"
                | "save.auxiliary_preview"
                | "save.cached_grace"
                | "runtime.count_prepare"
                | "runtime.scroll_edit_prepare"
                | "runtime.live_add_prepare"
                | "runtime.live_batch_prepare"
                | "runtime.export"
                | "runtime.generate"
                | "runtime.search"
                | "runtime.capture_grace"
                | "pc30001:catalog"
        )
}

struct ReadTrace {
    id: uuid::Uuid,
    started: std::time::Instant,
    frame_bytes: u64,
    generation: Option<u64>,
}

impl ReadTrace {
    fn generation_field(&self) -> String {
        self.generation
            .map_or_else(String::new, |id| format!(" generation={id}"))
    }
}

fn loadout_method(method: &str) -> bool {
    matches!(
        method,
        "save.loadout_index"
            | "runtime.loadout_index"
            | "save.loadout_detail"
            | "runtime.loadout_detail"
            | "save.loadout_review"
            | "save.prepare_loadout_items"
            | "save.prepare_loadout_preset"
            | "save.prepare_loadout_equip"
    )
}
fn loadout_summary(method: &str, value: &Value, trace: &ReadTrace, failed: bool) -> String {
    let bytes = value["package"]
        .as_str()
        .map_or(trace.frame_bytes, |s| s.len() as u64);
    let count = value["choices"]
        .as_array()
        .or_else(|| value["selected_refs"].as_array())
        .map_or_else(
            || {
                value["preview"]["loadout_preset"]["positions_written"]
                    .as_u64()
                    .or_else(|| {
                        value["result"]["preview"]["loadout_preset"]["positions_written"].as_u64()
                    })
                    .or_else(|| value["preview"]["loadout_equip"]["positions_written"].as_u64())
                    .or_else(|| {
                        value["result"]["preview"]["loadout_equip"]["positions_written"].as_u64()
                    })
                    .map_or(0, |n| (n as usize).min(30))
            },
            |r| r.len().min(30),
        );
    let code = if failed || value["state"] == "failed" {
        " code=LOADOUT_FAILED"
    } else {
        ""
    };
    format!(
        "method={method}{} elapsed_ms={} bytes={bytes} count={count}{code}",
        trace.generation_field(),
        trace.started.elapsed().as_millis()
    )
}

fn routine_read(method: &str) -> bool {
    matches!(
        method,
        "job.cancel"
            | "candidate.preview"
            | "job.snapshot"
            | "job.current"
            | "recommended_level.resolve"
    ) || matches!(
        method.rsplit('.').next(),
        Some(
            "equipment_rules"
                | "equipment_selection"
                | "equipment_affix_search"
                | "equipment_definitions"
                | "effect_values"
                | "character"
                | "character_snapshot"
                | "inventory"
                | "inventory_snapshot"
                | "backups"
                | "skill_capacity"
                | "catalog"
                | "equipment_seeds"
                | "equipment_grace_seeds"
                | "title_progress_snapshot"
                | "prestige_snapshot"
                | "player_resources"
                | "shura_jade_snapshot"
        )
    )
}

fn request_summary(role: &str, method: &str, params: &Value, trace: &ReadTrace) -> String {
    let mut line = format!(
        "role={role} method={method}{} request={}",
        trace.generation_field(),
        trace.id.as_u64_pair().0
    );
    if method == "runtime.player_resources" {
        line.push_str(&format!(
            " modules={}",
            requested_player_resource_modules(params)
        ));
    }
    line
}

fn player_resources_modules_summary(data: &Value) -> Option<String> {
    let modules = data["player_resources"]["modules"].as_object()?;
    let mut parts = Vec::new();
    for name in ["ingot", "fragments", "glory", "clans"] {
        let Some(entry) = modules.get(name).and_then(Value::as_object) else {
            continue;
        };
        let Some(status) = entry.get("status").and_then(Value::as_str) else {
            continue;
        };
        match status {
            "not_requested" => {}
            "unavailable" => {
                let reason = entry
                    .get("reason_code")
                    .and_then(Value::as_str)
                    .and_then(crate::storage::safe_reason)
                    .unwrap_or("unknown");
                parts.push(format!("{name}:unavailable({reason})"));
            }
            "available" => {
                let part = match name {
                    "ingot" => match entry.get("ingot_ownership_state").and_then(Value::as_str) {
                        Some("unavailable") => {
                            let reason = entry
                                .get("ingot_ownership_reason")
                                .and_then(Value::as_str)
                                .and_then(crate::storage::safe_reason)
                                .unwrap_or("unknown");
                            format!("ingot:ok({reason})")
                        }
                        Some("absent") => "ingot:ok(absent)".to_string(),
                        _ => "ingot:ok".to_string(),
                    },
                    "glory" => {
                        if entry.get("editable") == Some(&Value::Bool(false)) {
                            let reason = entry
                                .get("edit_block_reason")
                                .and_then(Value::as_str)
                                .and_then(crate::storage::safe_reason)
                                .unwrap_or("blocked");
                            format!("glory:ok({reason})")
                        } else {
                            "glory:ok".to_string()
                        }
                    }
                    "clans" => match entry.get("current_clan_state").and_then(Value::as_str) {
                        Some("record_missing") => "clans:ok(record_missing)".to_string(),
                        Some("tenure_clock_unavailable") => {
                            let reason = entry
                                .get("clock_reason")
                                .and_then(Value::as_str)
                                .and_then(crate::storage::safe_reason)
                                .unwrap_or("unknown");
                            format!("clans:ok(clock:{reason})")
                        }
                        _ => "clans:ok".to_string(),
                    },
                    _ => format!("{name}:ok"),
                };
                parts.push(part);
            }
            _ => {}
        }
    }
    (!parts.is_empty()).then(|| parts.join(","))
}

fn requested_player_resource_modules(params: &Value) -> String {
    let Some(list) = params.get("modules").and_then(Value::as_array) else {
        return "all".to_string();
    };
    let mut names = Vec::new();
    for entry in list {
        if let Some(name) = entry
            .as_str()
            .filter(|s| matches!(*s, "ingot" | "fragments" | "glory" | "clans"))
        {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    if names.is_empty() {
        "all".to_string()
    } else {
        names.join(",")
    }
}

fn worker_error_summary(
    role: &str,
    method: &str,
    requested_modules: Option<&str>,
    error: &str,
    trace: &ReadTrace,
) -> String {
    if role == "runtime" {
        if let Some((code, fields)) = crate::storage::binding_fields(error) {
            // Keep the cause and module scope ahead of optional trace counters.
            let modules = requested_modules
                .map(|value| format!(" modules={value}"))
                .unwrap_or_default();
            return crate::storage::budget("worker-error",&format!(
                "role={role} method={method} error={code} {fields}{modules}{} request={} elapsed_ms={} frame_bytes={}",
                trace.generation_field(), trace.id.as_u64_pair().0,trace.started.elapsed().as_millis(),trace.frame_bytes));
        }
    }
    let reason = if matches!(method, "job.snapshot" | "job.current") {
        "JOB_OBSERVE_FAILED"
    } else {
        crate::storage::safe_code(error).unwrap_or(if routine_read(method) {
            "READ_FAILED"
        } else {
            "WORKER_ERROR"
        })
    };
    let mut line = format!(
        "role={role} method={method}{} error={reason} request={} elapsed_ms={} frame_bytes={}",
        trace.generation_field(),
        trace.id.as_u64_pair().0,
        trace.started.elapsed().as_millis(),
        trace.frame_bytes
    );
    if let Some(modules) = requested_modules {
        line.push_str(&format!(" modules={modules}"));
    }
    if let Some(fields) = crate::storage::startup_fields(error) {
        line.push(' ');
        line.push_str(&fields);
    }
    crate::storage::budget("worker-error", &line)
}

fn read_summary(role: &str, method: &str, value: &Value, trace: &ReadTrace) -> String {
    read_summary_at(
        role,
        method,
        value,
        trace,
        trace.started.elapsed().as_millis(),
    )
}

fn read_summary_at(
    role: &str,
    method: &str,
    value: &Value,
    trace: &ReadTrace,
    elapsed_ms: u128,
) -> String {
    let data = value.get("result").unwrap_or(value);
    let rows = [
        "slots",
        "values",
        "equipment",
        "items",
        "backups",
        "rows",
        "seeds",
        "random_pool",
        "effects",
        "results",
        "candidates",
    ]
    .iter()
    .find_map(|key| data[*key].as_array().map(Vec::len))
    .or_else(|| data["candidate"]["effects"].as_array().map(Vec::len))
    .or_else(|| {
        data["title_progress_review"]["titles"]
            .as_array()
            .map(Vec::len)
    })
    .or_else(|| data["title_progress"]["titles"].as_array().map(Vec::len))
    .or_else(|| data["prestige"]["categories"].as_array().map(Vec::len))
    .or_else(|| data["player_resources"]["clans"].as_array().map(Vec::len))
    .unwrap_or_default();
    let state = value["state"]
        .as_str()
        .or_else(|| data["player_edit"]["state"].as_str())
        .and_then(crate::storage::safe_state)
        .unwrap_or("direct");
    let mut line = format!(
        "role={role} method={method}{} request={} elapsed_ms={elapsed_ms} frame_bytes={} rows={rows} state={state}",
        trace.generation_field(),trace.id.as_u64_pair().0, trace.frame_bytes
    );
    if let Some(code) = value["error"]["code"]
        .as_str()
        .and_then(crate::storage::safe_code)
    {
        line.push_str(&format!(" code={code}"));
    }
    if method == "runtime.player_resources" {
        if let Some(modules) = player_resources_modules_summary(data) {
            line.push_str(&format!(" modules={modules}"));
        }
    }
    crate::storage::budget("worker-response", &line)
}

#[test]
fn routine_read_trace_is_bounded() {
    let trace = ReadTrace {
        generation: None,
        id: uuid::Uuid::nil(),
        started: std::time::Instant::now(),
        frame_bytes: 38895,
    };
    let payload =
        json!({"rules":{"item_id":31292},"path":"private","slots":vec!["raw".repeat(4096);7]});
    let line = read_summary("save", "save.equipment_selection", &payload, &trace);
    assert!(line.len() < 256 && line.contains("rows=7") && line.contains("frame_bytes=38895"));
    assert!(!line.contains("private") && !line.contains("raw"));
    assert!(routine_read("save.equipment_affix_search"));
    let summary = read_summary("save", "save.equipment_affix_search", &payload, &trace);
    assert!(summary.len() < 256 && !summary.contains("private") && !summary.contains("raw"));
    for (method, key) in [
        ("candidate.preview", "effects"),
        ("job.snapshot", "results"),
        ("job.current", "candidates"),
    ] {
        assert!(routine_read(method));
        let data = json!({(key): vec!["raw".repeat(2300); 2]});
        let payload = if method == "candidate.preview" {
            json!({"candidate": data})
        } else {
            json!({"state": "completed", "result": data})
        };
        let summary = read_summary("offline_search", method, &payload, &trace);
        assert!(summary.len() < 300 && summary.contains("rows=2"));
        assert!(!summary.contains("raw"));
    }
    assert!(routine_read("recommended_level.resolve"));
    assert!(routine_read("job.cancel"));

    // Player-editor routine snapshots remain bounded with zero payload leaks or chunk splits.
    assert!(routine_read("runtime.title_progress_snapshot"));
    let title_secret = "raw_title_secret_payload_";
    let titles: Vec<Value> = (0..477)
        .map(|index| {
            json!({
                "id": 10000 + index,
                "category_id": 50152,
                "kind": 0,
                "key": 800 + (index % 50),
                "count": "50",
                "threshold": 250,
                "acquisition": "unacquired",
                "availability": "present",
                "editable": true,
                "fame": 25,
                "detail": title_secret.repeat(8),
            })
        })
        .collect();
    let title_review_payload = json!({
        "title_progress_review": {
            "edit_version": 1,
            "snapshot_id": "snap-secret",
            "titles": titles,
        }
    });
    let title_review_bytes = title_review_payload.to_string().len();
    assert!(title_review_bytes > 100 * 1024);
    let title_trace = ReadTrace {
        generation: None,
        id: uuid::Uuid::nil(),
        started: std::time::Instant::now(),
        frame_bytes: title_review_bytes as u64,
    };
    let title_line = read_summary(
        "runtime",
        "runtime.title_progress_snapshot",
        &title_review_payload,
        &title_trace,
    );
    assert!(
        title_line.len() < 300 && title_line.contains("rows=477"),
        "unexpected title_progress_review summary: {title_line}"
    );
    assert!(!title_line.contains(title_secret) && !title_line.contains("snap-secret"));

    let legacy_title_payload = json!({
        "title_progress": {
            "snapshot_id": "legacy-secret",
            "titles": vec![json!({"id": 1, "detail": title_secret}); 3],
        }
    });
    let legacy_title_line = read_summary(
        "runtime",
        "runtime.title_progress_snapshot",
        &legacy_title_payload,
        &trace,
    );
    assert!(legacy_title_line.len() < 300 && legacy_title_line.contains("rows=3"));
    assert!(
        !legacy_title_line.contains(title_secret) && !legacy_title_line.contains("legacy-secret")
    );

    let log_root =
        std::env::temp_dir().join(format!("nioh3-broker-trace-{}", uuid::Uuid::new_v4()));
    let trace_broker = Broker::new(log_root.clone(), log_root.clone(), log_root.clone(), false);
    trace_broker.trace_worker(
        "worker-request",
        "runtime",
        "runtime.title_progress_snapshot",
        &json!({"prestige_snapshot_id": "snap-secret", "detail": title_secret}),
        &title_trace,
    );
    trace_broker.trace_worker(
        "worker-response",
        "runtime",
        "runtime.title_progress_snapshot",
        &title_review_payload,
        &title_trace,
    );
    let traced_log = std::fs::read_to_string(log_root.join("logs/desktop.log")).unwrap();
    assert!(!traced_log.contains("part="));
    assert!(!traced_log.contains("payload="));
    assert!(!traced_log.contains(title_secret) && !traced_log.contains("snap-secret"));
    assert!(traced_log.contains("rows=477"));
    assert!(traced_log.lines().all(|entry| entry.len() < 300));
    std::fs::remove_dir_all(&log_root).unwrap();

    assert!(routine_read("runtime.prestige_snapshot"));
    let prestige_payload = json!({
        "prestige": {
            "snapshot_id": "prestige-secret",
            "categories": vec![json!({"category_id": 50152, "note": "prestige_raw_secret"}); 9],
        }
    });
    let prestige_line = read_summary(
        "runtime",
        "runtime.prestige_snapshot",
        &prestige_payload,
        &trace,
    );
    assert!(prestige_line.len() < 300 && prestige_line.contains("rows=9"));
    assert!(
        !prestige_line.contains("prestige-secret")
            && !prestige_line.contains("prestige_raw_secret")
    );

    assert!(routine_read("runtime.player_resources"));
    let resources_payload = json!({
        "player_resources": {
            "snapshot_id": "resources-secret",
            "ingot": "987654321",
            "glory": "555555",
            "clans": vec![json!({"clan_id": 37, "name": "clan_raw_secret"}); 5],
            "modules": {
                "ingot": { "status": "not_requested" },
                "fragments": { "status": "not_requested" },
                "glory": { "status": "available", "snapshot_id": "glory-secret", "value": "555555", "max": "2000000000", "editable": true, "edit_block_reason": null },
                "clans": { "status": "unavailable", "reason_code": "current_clan_mirror_mismatch" }
            }
        }
    });
    let resources_line = read_summary(
        "runtime",
        "runtime.player_resources",
        &resources_payload,
        &trace,
    );
    assert!(
        resources_line.len() < 300
            && resources_line.contains("rows=5")
            && resources_line
                .contains("modules=glory:ok,clans:unavailable(current_clan_mirror_mismatch)"),
        "unexpected player_resources summary: {resources_line}"
    );
    assert!(
        !resources_line.contains("resources-secret")
            && !resources_line.contains("glory-secret")
            && !resources_line.contains("clan_raw_secret")
            && !resources_line.contains("987654321")
            && !resources_line.contains("555555")
            && !resources_line.contains("not_requested")
    );
    // Sanitized error summary preserves closed PLAYER_RESOURCE_* code and requested modules (<300B, zero leaks).
    let requested =
        requested_player_resource_modules(&json!({"modules": ["glory", "clans", "C:\\secret"]}));
    assert_eq!(requested, "glory,clans");
    let err_line = worker_error_summary(
        "runtime",
        "runtime.player_resources",
        Some(&requested),
        "PLAYER_RESOURCE_CHARACTER_UNLOADED: C:\\Users\\secret\\path 0x7ff1234",
        &trace,
    );
    assert!(
        err_line.len() < 300
            && err_line.contains("modules=glory,clans")
            && err_line.contains("error=PLAYER_RESOURCE_CHARACTER_UNLOADED"),
        "unexpected player_resources error summary: {err_line}"
    );
    assert!(!err_line.contains("secret") && !err_line.contains("0x7ff1234"));
    let refusal = "PLAYER_RESOURCE_UNSUPPORTED: origin=runtime phase=binary_identity game_version=3.1.1.0 reference_match=false";
    let line = worker_error_summary(
        "runtime",
        "runtime.player_resources",
        Some(&requested),
        refusal,
        &trace,
    );
    assert!(line.contains("error=PLAYER_RESOURCE_UNSUPPORTED origin=runtime phase=binary_identity game_version=3.1.1.0 reference_match=false modules=glory,clans"));
    assert!(line.len() + 24 + 4 + "worker-error".len() <= 299);
    // Worst-case all-4 unavailable summary stays strictly < 300 bytes.
    let worst_payload = json!({
        "player_resources": {
            "clans": [],
            "modules": {
                "ingot": { "status": "unavailable", "reason_code": "state_changed_while_reading" },
                "fragments": { "status": "unavailable", "reason_code": "state_changed_while_reading" },
                "glory": { "status": "unavailable", "reason_code": "state_changed_while_reading" },
                "clans": { "status": "unavailable", "reason_code": "current_clan_mirror_mismatch" }
            }
        }
    });
    let large = ReadTrace {
        generation: Some(u64::MAX),
        id: uuid::Uuid::from_u128(u128::MAX),
        started: std::time::Instant::now(),
        frame_bytes: u64::MAX,
    };
    let worst_line = read_summary_at(
        "runtime",
        "runtime.player_resources",
        &worst_payload,
        &large,
        u128::from(u64::MAX),
    );
    crate::storage::log(&log_root, "worker-response", &worst_line);
    let disk = std::fs::read_to_string(log_root.join("logs/desktop.log")).unwrap();
    let line = disk.strip_suffix('\n').unwrap();
    assert!(line.len() <= 299 && line.ends_with(&worst_line));
    assert!(line.contains(&format!("request={} elapsed_ms={}", u64::MAX, u64::MAX)));
    let (modules, omitted) = line
        .split_once(" modules=")
        .unwrap()
        .1
        .split_once(" omitted=")
        .unwrap();
    let total = modules.split(',').count() + omitted.parse::<usize>().unwrap();
    assert_eq!(total, 4);
    assert!(modules.split(',').all(|entry| entry
        .ends_with(":unavailable(state_changed_while_reading)")
        || entry == "clans:unavailable(current_clan_mirror_mismatch)"));
    assert_eq!(crate::storage::support_log_tail(&log_root, 4096), disk);
    std::fs::remove_dir_all(&log_root).unwrap();

    for (role, method) in [
        ("runtime", "runtime.shura_jade_snapshot"),
        ("save", "save.shura_jade_snapshot"),
    ] {
        assert!(routine_read(method));
        let jade_payload = json!({
            "state": "completed",
            "result": {
                "shura_jade": {
                    "snapshot_id": "jade-secret",
                    "owner_path": "private_jade_path",
                }
            }
        });
        let jade_line = read_summary(role, method, &jade_payload, &trace);
        assert!(jade_line.len() < 300);
        assert!(!jade_line.contains("jade-secret") && !jade_line.contains("private_jade_path"));
    }

    assert!(!routine_read("runtime.title_progress_edit"));
    assert!(!routine_read("runtime.prestige_edit"));
    assert!(!routine_read("runtime.player_edit"));
    assert!(!routine_read("runtime.shura_jade_edit"));
    assert!(!routine_read("save.shura_jade_prepare"));
    assert!(!routine_read("save.commit"));
    if let Some(dir) = std::env::var_os("NIOH3_SELECTION_FIXTURE_DIR") {
        let dir = PathBuf::from(dir);
        let data = dir.join(uuid::Uuid::new_v4().to_string());
        let fixture: Value =
            serde_json::from_slice(&std::fs::read(dir.join("selection.json")).unwrap()).unwrap();
        let broker = Broker::new(data.clone(), data.clone(), data.clone(), false);
        for (method, params, result) in [
            (
                "save.equipment_selection",
                &fixture["cases"][1]["params"],
                &fixture["cases"][1]["result"],
            ),
            (
                "save.equipment_definitions",
                &Value::Null,
                &fixture["definitions"],
            ),
        ] {
            broker.trace_worker("worker-request", "save", method, params, &trace);
            broker.trace_worker("worker-response", "save", method, result, &trace);
        }
        let text = std::fs::read_to_string(data.join("logs/desktop.log")).unwrap();
        assert!(!text.contains("part=") && !text.contains("payload=") && text.len() < 2048);
        std::fs::write(dir.join("selection-host.log"), text).unwrap();
        std::fs::remove_dir_all(data).unwrap();
    }
}

#[test]
fn player_traces_and_role_guards_are_closed() {
    let trace = ReadTrace {
        generation: None,
        id: uuid::Uuid::nil(),
        started: std::time::Instant::now(),
        frame_bytes: 17,
    };
    let private = json!({"snapshot_id":"CANARY","state":"CANARY\nforged","value":"911732",
        "operation_id":"CANARY","path":"D:/CANARY","modules":["glory","CANARY"]});
    for method in [
        "runtime.player_resources",
        "runtime.player_edit",
        "runtime.player_status",
        "runtime.player_recover",
    ] {
        for line in [
            request_summary("runtime", method, &private, &trace),
            read_summary("runtime", method, &private, &trace),
            worker_error_summary("runtime", method, None, "CANARY: D:/CANARY\n911732", &trace),
        ] {
            assert!(
                line.contains(method)
                    && !line.contains("CANARY")
                    && !line.contains("911732")
                    && !line.contains('\n')
            );
        }
    }
    let unscoped = json!({"player_resources":{"clans":[]}});
    let scoped = json!({"modules":["glory"]});
    assert!(valid_direct_reply(
        "runtime.player_resources",
        &json!({}),
        &unscoped
    ));
    assert!(!valid_direct_reply(
        "runtime.player_resources",
        &scoped,
        &unscoped
    ));
    let mut read = json!({"player_resources":{"clans":[],"modules":{
        "glory":{"status":"available","editable":true,"edit_block_reason":null},
        "ingot":{"status":"not_requested"},"fragments":{"status":"not_requested"},"clans":{"status":"not_requested"}
    }}});
    assert!(valid_direct_reply(
        "runtime.player_resources",
        &scoped,
        &read
    ));
    read["player_resources"]["modules"]["glory"]["value"] = json!("18446744073709551616");
    assert!(!valid_direct_reply(
        "runtime.player_resources",
        &scoped,
        &read
    ));
    assert!(!valid_direct_reply(
        "runtime.player_status",
        &json!({"operation_id":"a"}),
        &json!({"player_edit":{"operation_id":"b"}})
    ));
    let mut index = json!({"result":{"loadout_index":{"source_kind":"runtime","capabilities":["inspect","export"]}}});
    assert!(valid_job_reply(
        "runtime",
        "runtime.loadout_index",
        &index,
        None
    ));
    index["result"]["loadout_index"]["capabilities"] = json!(["prepare_equip"]);
    assert!(!valid_job_reply(
        "runtime",
        "runtime.loadout_index",
        &index,
        None
    ));
}

// Serialize process replacement per role. Read-only diagnostics can still
// inspect the old generation while that role's close is waiting on cleanup.
#[derive(Default)]
struct RoleSlot {
    transition: Mutex<()>,
    host: std::sync::Mutex<Option<Arc<Worker>>>,
}

impl RoleSlot {
    fn current(&self) -> Option<Arc<Worker>> {
        self.host.lock().expect("role slot").clone()
    }

    fn set(&self, host: Option<Arc<Worker>>) {
        *self.host.lock().expect("role slot") = host;
    }
}

pub struct Broker {
    pub root: PathBuf,
    pub data: PathBuf,
    pub profile: PathBuf,
    packaged: bool,
    workers: HashMap<&'static str, RoleSlot>,
    reset: tokio::sync::RwLock<()>,
    records: Mutex<HashMap<String, Value>>,
    submitted: Mutex<Value>,
    pub storage: Mutex<()>,
}
impl Broker {
    fn trace_worker_method(method: &str) -> bool {
        !matches!(
            method,
            "handshake"
                | "job.current"
                | "job.snapshot"
                | "search.catalog"
                | "search.feasibility"
                | "recommended_level.resolve"
        )
    }

    fn trace_worker(
        &self,
        category: &str,
        role: &str,
        method: &str,
        value: &Value,
        trace: &ReadTrace,
    ) {
        let message = if matches!(category, "worker-request" | "worker-run") {
            request_summary(role, method, value, trace)
        } else if loadout_method(method) {
            let failed = category == "worker-error";
            loadout_summary(
                method,
                if failed { &Value::Null } else { value },
                trace,
                failed,
            )
        } else {
            read_summary(role, method, value, trace)
        };
        crate::storage::log(&self.data, category, &message);
    }

    pub async fn diagnostics(&self) -> Value {
        let hosts: Vec<_> = self
            .workers
            .values()
            .filter_map(RoleSlot::current)
            .collect();
        let mut workers = vec![];
        for host in hosts {
            workers.push(host.diagnostics().await);
        }
        json!(workers)
    }
    pub fn new(root: PathBuf, profile: PathBuf, data: PathBuf, packaged: bool) -> Self {
        Self {
            root,
            profile,
            data,
            packaged,
            workers: ["offline_search", "save", "runtime"]
                .into_iter()
                .map(|role| (role, RoleSlot::default()))
                .collect(),
            reset: tokio::sync::RwLock::new(()),
            records: Mutex::new(HashMap::new()),
            submitted: Mutex::new(Value::Null),
            storage: Mutex::new(()),
        }
    }
    #[cfg(test)]
    pub async fn host(&self, role: &str) -> Result<Arc<Worker>, String> {
        self.host_until(role, tokio::time::Instant::now() + worker::REQUEST_LIMIT)
            .await
    }

    async fn host_until(
        &self,
        role: &str,
        deadline: tokio::time::Instant,
    ) -> Result<Arc<Worker>, String> {
        let slot = self.workers.get(role).ok_or("INVALID_ROLE")?;
        tokio::time::timeout_at(deadline, async {
            let _admission = self.reset.try_read().map_err(|_| "RESET_WORKER_BUSY")?;
            let _transition = slot.transition.lock().await;
            if let Some(worker) = slot.current() {
                if !worker.can_replace().await {
                    return Ok(worker);
                }
            }
            // Only this role's slot is reserved. No new process until the prior
            // generation has a safe shutdown acknowledgement or observed exit.
            let worker = Worker::spawn(
                &self.root,
                role,
                self.packaged,
                self.data.clone(),
                &self.profile,
            )
            .await?;
            slot.set(Some(worker.clone()));
            Ok(worker)
        })
        .await
        .map_err(|_| "WORKER_TIMEOUT: origin=host phase=timeout".to_owned())?
    }

    async fn close_role(&self, role: &str) -> bool {
        let deadline = tokio::time::Instant::now() + worker::CLOSE_LIMIT;
        let slot = &self.workers[role];
        let Ok(_transition) = tokio::time::timeout_at(deadline, slot.transition.lock()).await
        else {
            return false;
        };
        if let Some(host) = slot.current() {
            if !host.close_until(deadline).await && !host.can_replace().await {
                return false;
            }
        }
        slot.set(None);
        true
    }

    pub(crate) async fn negotiate(&self, role: &str, deadline: tokio::time::Instant) -> Reply {
        let result = async {
            self.host_until(role, deadline)
                .await?
                .handshake_until(deadline)
                .await
        }
        .await;
        if let Err(error) = &result {
            self.log_startup_failure(role, "handshake", error);
        }
        result
    }

    pub(crate) fn log_startup_failure(&self, role: &str, method: &str, error: &str) {
        let code = crate::storage::safe_code(error).unwrap_or("WORKER_ERROR");
        let fields = crate::storage::startup_fields(error).unwrap_or_default();
        crate::storage::log(
            &self.data,
            "worker-error",
            &format!("role={role} method={method} code={code} {fields}"),
        );
    }

    pub async fn call(&self, role: &str, method: &str, params: Value) -> Reply {
        self.dispatch_worker(role, method, params, false).await
    }
    pub async fn run(&self, role: &str, method: &str, params: Value) -> Reply {
        self.dispatch_worker(role, method, params, true).await
    }
    async fn dispatch_worker(&self, role: &str, method: &str, params: Value, run: bool) -> Reply {
        let deadline = tokio::time::Instant::now() + worker::REQUEST_LIMIT;
        let traced = Self::trace_worker_method(method);
        let mut trace = ReadTrace {
            generation: None,
            id: uuid::Uuid::new_v4(),
            started: std::time::Instant::now(),
            frame_bytes: 0,
        };
        let mut requested_modules = None;
        let (result, bytes) = worker::measured(async {
            let worker = self.host_until(role, deadline).await?;
            trace.generation = Some(worker.generation());
            worker.validate_request(method, &params)?;
            if method == "runtime.player_resources" {
                requested_modules = Some(requested_player_resource_modules(&params));
            }
            if traced {
                self.trace_worker(
                    if run { "worker-run" } else { "worker-request" },
                    role,
                    method,
                    &params,
                    &trace,
                );
            }
            if run {
                worker.run_until(method, &params, deadline).await
            } else {
                let result = worker.call_until(method, &params, deadline).await?;
                if role != "offline_search" && matches!(method, "job.snapshot" | "job.cancel") {
                    require_public(&result)?;
                }
                Ok(result)
            }
        })
        .await;
        trace.frame_bytes = bytes;
        match &result {
            Ok(value) if traced => self.trace_worker(
                if run {
                    "worker-result"
                } else {
                    "worker-response"
                },
                role,
                method,
                value,
                &trace,
            ),
            Err(_) if loadout_method(method) => {
                self.trace_worker("worker-error", role, method, &Value::Null, &trace)
            }
            Err(error) => {
                let message =
                    worker_error_summary(role, method, requested_modules.as_deref(), error, &trace);
                crate::storage::log(&self.data, "worker-error", &message);
            }
            _ => {}
        }
        result
    }
    async fn retain(&self, transfer: Value) -> Reply {
        let key = transfer["candidate_id"]
            .as_str()
            .ok_or("CANDIDATE_TRANSFER_EXPECTED")?
            .to_string();
        if !transfer["record_hex"].is_string() {
            return Err("CANDIDATE_TRANSFER_EXPECTED".into());
        }
        let mut records = self.records.lock().await;
        if records.len() >= 350 && !records.contains_key(&key) {
            return Err("CART_CAPACITY_REACHED".into());
        }
        records.insert(key.clone(), transfer);
        Ok(json!({"reference_id":key}))
    }
    async fn resolve_records(&self, values: &Value) -> Result<Vec<Value>, String> {
        let keys = values.as_array().ok_or("INVALID_CART_SELECTION")?;
        if keys.is_empty() || keys.len() > 50 {
            return Err("INVALID_CART_SELECTION".into());
        }
        let records = self.records.lock().await;
        let mut used = std::collections::HashSet::new();
        keys.iter()
            .map(|key| {
                let key = key.as_str().ok_or("INVALID_CART_SELECTION")?;
                if !used.insert(key) {
                    return Err("INVALID_CART_SELECTION".into());
                }
                records
                    .get(key)
                    .cloned()
                    .ok_or_else(|| "CART_REFERENCE_EXPIRED".into())
            })
            .collect()
    }
    async fn candidate(&self, p: &Value) -> Reply {
        match p["source"].as_str().unwrap_or("search") {
            "search" => {
                self.call(
                    "offline_search",
                    "candidate.export",
                    json!({"job_id":p["job_id"],"candidate_id":p["candidate_id"]}),
                )
                .await
            }
            "runtime" => {
                self.run(
                    "runtime",
                    "runtime.export",
                    json!({"candidate_id":p["candidate_id"]}),
                )
                .await
            }
            _ => Err("INVALID_CANDIDATE_SOURCE".into()),
        }
    }
    pub async fn dispatch(&self, channel: &str, p: Value) -> Reply {
        match channel {
            "core:handshake" => {
                self.negotiate(
                    "offline_search",
                    tokio::time::Instant::now() + worker::REQUEST_LIMIT,
                )
                .await
            }
            "core:catalog" => {
                let mut params = json!({"playthrough":3,"rarity":p["rarity"],"locale":p["locale"]});
                for key in ["playthrough", "record_type", "revision", "calamity_extra"] {
                    if !p[key].is_null() {
                        params[key] = p[key].clone();
                    }
                }
                self.call("offline_search", "search.catalog", params).await
            }
            // Asked on every condition change, so it is neither traced nor a job.
            "core:feasibility" => {
                self.call("offline_search", "search.feasibility", json!({"query": p}))
                    .await
            }
            "core:recommended-level" => {
                self.call(
                    "offline_search",
                    "recommended_level.resolve",
                    json!({"displayed_level":p}),
                )
                .await
            }
            "core:start" => {
                let job = self
                    .call("offline_search", "search.start", p.clone())
                    .await
                    .map_err(search_start_error)?;
                *self.submitted.lock().await = json!({"job_id":job["job_id"],"params":p});
                Ok(job)
            }
            "core:current" => {
                let value = self
                    .call("offline_search", "job.current", json!({}))
                    .await?;
                let submitted = self.submitted.lock().await;
                Ok(
                    json!({"job":value["job"],"submitted":if !value["job"].is_null() && value["job"]["job_id"] == submitted["job_id"] { submitted["params"].clone() } else {Value::Null}}),
                )
            }
            "core:snapshot" | "core:cancel" => {
                self.call(
                    "offline_search",
                    if channel.ends_with("cancel") {
                        "job.cancel"
                    } else {
                        "job.snapshot"
                    },
                    json!({"job_id":p}),
                )
                .await
            }
            "core:restart" => {
                let deadline = tokio::time::Instant::now() + worker::REQUEST_LIMIT;
                if !self.close_role("offline_search").await {
                    return Err("WORKER_TIMEOUT: origin=host phase=timeout".into());
                }
                *self.submitted.lock().await = Value::Null;
                self.negotiate("offline_search", deadline).await
            }
            "operations:execute" => {
                let method = p["method"].as_str().ok_or("PRIVATE_OR_UNKNOWN_OPERATION")?;

                if method == "save.loadout_review"
                    && p["params"]["package"]
                        .as_str()
                        .is_none_or(|s| s.len() > 1 << 20)
                {
                    self.trace_worker(
                        "worker-error",
                        "save",
                        method,
                        &Value::Null,
                        &ReadTrace {
                            generation: None,
                            id: uuid::Uuid::new_v4(),
                            started: std::time::Instant::now(),
                            frame_bytes: 0,
                        },
                    );
                    return Err("LOADOUT_PACKAGE".into());
                }
                if !PUBLIC_METHODS.contains(&method) {
                    return Err("PRIVATE_OR_UNKNOWN_OPERATION".into());
                }
                let result = self
                    .call(
                        if method.starts_with("save.") || method == "catalog.import_names" {
                            "save"
                        } else {
                            "runtime"
                        },
                        method,
                        p["params"].clone(),
                    )
                    .await?;
                if method.contains("loadout")
                    && (result["kind"] != method || require_public(&result).is_err())
                {
                    return Err("INVALID_LOADOUT_RESULT".into());
                }
                check_title_reply(method, &p["params"], &result)?;
                Ok(result)
            }
            "operations:prepare-count" => {
                if p["new_count"].as_u64().is_none_or(|v| v > 7) {
                    return Err("INVALID_COUNT".into());
                }
                let source = self.run("save", "save.count_edit_source", json!({"save_id":p["save_id"],"snapshot_id":p["snapshot_id"],"slot_index":p["slot_index"]})).await?;
                self.call(
                    "runtime",
                    "runtime.count_prepare",
                    json!({"source":source["count_source"],"new_count":p["new_count"]}),
                )
                .await
            }
            "operations:prepare-scroll-edit" => {
                if !p["edit"].is_object() {
                    return Err("INVALID_SCROLL_EDIT".into());
                }
                let source = self.run("save", "save.count_edit_source", json!({"save_id":p["save_id"],"snapshot_id":p["snapshot_id"],"slot_index":p["slot_index"]})).await?;
                self.call(
                    "runtime",
                    "runtime.scroll_edit_prepare",
                    json!({"source":source["count_source"],"edit":p["edit"]}),
                )
                .await
            }
            "operations:current" => {
                let role = p.as_str().ok_or("INVALID_ROLE")?;
                if !["save", "runtime"].contains(&role) {
                    return Err("INVALID_ROLE".into());
                }
                let deadline = tokio::time::Instant::now() + worker::REQUEST_LIMIT;
                match self.workers[role].current() {
                    None => Ok(json!({"job":null,"busy":false})),
                    Some(_) => {
                        let host = self.host_until(role, deadline).await?;
                        let value = host.call_until("job.current", &json!({}), deadline).await?;
                        public_current(&value["job"])
                    }
                }
            }
            "operations:snapshot" | "operations:cancel" => {
                let role = p["role"].as_str().ok_or("INVALID_ROLE")?;
                if !["save", "runtime"].contains(&role) {
                    return Err("INVALID_ROLE".into());
                }
                let snapshot = self
                    .call(role, "job.snapshot", json!({"job_id":p["jobId"]}))
                    .await?;
                require_public(&snapshot)?;
                if channel.ends_with("cancel") {
                    let job = self
                        .call(role, "job.cancel", json!({"job_id":p["jobId"]}))
                        .await?;
                    require_public(&job)?;
                    Ok(job)
                } else {
                    Ok(snapshot)
                }
            }
            "review:retain" => self.retain(self.candidate(&p).await?).await,
            "review:favorites" => self.favorites(p).await,
            "review:release" => {
                self.records
                    .lock()
                    .await
                    .remove(p.as_str().ok_or("INVALID_REFERENCE")?);
                Ok(Value::Null)
            }
            "review:preview" => {
                let mut params = json!({"seed":p["seed"],"rarity":p["rarity"],"level":p["level"]});
                for key in [
                    "playthrough",
                    "record_type",
                    "revision",
                    "calamity_extra",
                    "counter",
                    "pity",
                    "preservation_threshold",
                    "reroll_slot",
                ] {
                    if !p[key].is_null() {
                        params[key] = p[key].clone();
                    }
                }
                let simulate = p["forecast"] == true && p["retain"] == false;
                if simulate {
                    params["forecast"] = json!(true);
                }
                let mut value = self
                    .call("offline_search", "candidate.preview", params)
                    .await?;
                let reference = if p["retain"] == false {
                    Value::Null
                } else {
                    self.retain(value["transfer"].clone()).await?["reference_id"].clone()
                };
                let mut candidate = value["candidate"].take();
                let forecast = candidate
                    .as_object_mut()
                    .and_then(|map| map.remove("forecast_record"));
                let mut result = json!({"candidate":candidate,"reference_id":reference});
                if simulate {
                    result["forecast_record"] = forecast.ok_or("AFFIX_PREVIEW")?;
                }
                Ok(result)
            }
            "review:prepare-cart" => {
                let candidates = self.resolve_records(&p["references"]).await?;
                let request = json!({"save_id":p["save_id"],"snapshot_id":p["snapshot_id"],"candidates":candidates,"recommended_level":p["recommended_level"],"transfer_count":p["transfer_count"]});
                match p["mode"].as_str() {
                    Some("save") => {
                        self.call("save", "save.prepare_install_many", request)
                            .await
                    }
                    Some("live") => {
                        let value = self
                            .run("save", "save.materialize_live_many", request)
                            .await?;
                        self.call("runtime", "runtime.live_batch_prepare", json!({"candidates":value["candidates"],"save_path":value["save_path"]})).await
                    }
                    _ => Err("INVALID_ADDITION_MODE".into()),
                }
            }
            "review:auxiliary" => {
                let value = self.run("save", "save.auxiliary_preview", p).await?;
                serde_json::from_str(
                    value["auxiliary_json"]
                        .as_str()
                        .ok_or("AUXILIARY_EXPECTED")?,
                )
                .map_err(|e| e.to_string())
            }
            "operations:install" | "operations:live-add" => {
                let candidate = self.candidate(&p).await?;
                if channel.ends_with("install") {
                    self.call("save", "save.prepare_install", json!({"save_id":p["save_id"],"snapshot_id":p["snapshot_id"],"candidate":candidate,"recommended_level":p["recommended_level"],"transfer_count":p["transfer_count"]})).await
                } else if matches!(
                    candidate["record_stage"].as_str(),
                    Some("effect_sequence_only" | "native_stage_one")
                ) {
                    let (level, count) = single_live_settings(&p)?;
                    let source = self
                        .run(
                            "save",
                            "save.materialize_live_many",
                            json!({
                                "save_id": p["save_id"],
                                "snapshot_id": p["snapshot_id"],
                                "candidates": [candidate],
                                "recommended_level": level,
                                "transfer_count": count,
                            }),
                        )
                        .await?;
                    let [materialized] = source["candidates"]
                        .as_array()
                        .ok_or("INVALID_MATERIALIZED_BATCH")?
                        .as_slice()
                    else {
                        return Err("INVALID_MATERIALIZED_BATCH".into());
                    };
                    if materialized["record_stage"] != "final_record"
                        || ["context_digest", "seed", "rarity", "playthrough"]
                            .iter()
                            .any(|key| {
                                candidate.get(key).is_none() || materialized[key] != candidate[key]
                            })
                    {
                        return Err("MATERIALIZED_CANDIDATE_MISMATCH".into());
                    }
                    self.call(
                        "runtime",
                        "runtime.live_add_prepare",
                        json!({"candidate":materialized,"save_path":source["save_path"]}),
                    )
                    .await
                } else if candidate["record_stage"] == "final_record" {
                    let source = self
                        .run(
                            "save",
                            "save.live_add_source",
                            json!({"save_id":p["save_id"],"snapshot_id":p["snapshot_id"]}),
                        )
                        .await?;
                    self.call(
                        "runtime",
                        "runtime.live_add_prepare",
                        json!({"candidate":candidate,"save_path":source["save_path"]}),
                    )
                    .await
                } else {
                    Err("INVALID_CANDIDATE_STAGE".into())
                }
            }
            "operations:generate" | "operations:native-search" | "operations:capture-grace" => {
                let template = self.run("save", "save.template", json!({"save_id":p["save_id"],"snapshot_id":p["snapshot_id"],"playthrough":p["playthrough"]})).await?;
                let mut params = json!({"template":template,"playthrough":p["playthrough"],"rarity":p["rarity"],"level":p["level"],"recommended_level":p["recommended_level"],"title_screen_confirmed":p["title_screen_confirmed"]});
                let method = if channel.ends_with("capture-grace") {
                    "runtime.capture_grace"
                } else {
                    params["seed"] = p["seed"].clone();
                    if channel.ends_with("native-search") {
                        params["criteria"] = p["criteria"].clone();
                        params["max_seeds"] = p["max_seeds"].clone();
                        params["after_trial"] = p.get("after_trial").cloned().unwrap_or(json!(0));
                        "runtime.search"
                    } else {
                        "runtime.generate"
                    }
                };
                self.call("runtime", method, params).await
            }
            "operations:bind-cache" => {
                let value = self.run("save", "save.cached_grace", p).await?;
                self.call(
                    "offline_search",
                    "cache.register",
                    json!({"cache_json":value["cache_json"]}),
                )
                .await
            }
            _ => Err(format!("UNKNOWN_DESKTOP_COMMAND: {channel}")),
        }
    }
    pub async fn shutdown(&self) -> bool {
        let (save, runtime, search) = tokio::join!(
            self.close_role("save"),
            self.close_role("runtime"),
            self.close_role("offline_search")
        );
        save && runtime && search
    }
    /// Reset the tool (settings): stop every worker, then move the operation
    /// records and locks a stuck or interrupted operation leaves behind into
    /// `reset-archive/<time>`. Backups, favorites, preferences and logs stay.
    /// Refused while the game runs, so no archived record can still own a
    /// live game process.
    pub async fn reset_state(&self) -> Result<(), String> {
        match nioh3_runtime::single_process_id("Nioh3.exe") {
            Err(nioh3_runtime::RuntimeError::ProcessAbsent { .. }) => {}
            _ => return Err("RESET_GAME_RUNNING".into()),
        }
        let _reset = tokio::time::timeout(worker::CLOSE_LIMIT, self.reset.write())
            .await
            .map_err(|_| "RESET_WORKER_BUSY")?;
        if !self.shutdown().await {
            return Err("RESET_WORKER_BUSY".into());
        }
        let _guard = self.storage.lock().await;
        let archive = self
            .data
            .join("reset-archive")
            .join(chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string());
        for name in RESET_DIRECTORIES {
            let source = self.data.join(name);
            if !source.exists() {
                continue;
            }
            std::fs::create_dir_all(&archive).map_err(|e| e.to_string())?;
            // A worker that just exited can hold a handle for a moment.
            let mut attempt = 0;
            while let Err(error) = std::fs::rename(&source, archive.join(name)) {
                attempt += 1;
                if attempt == 20 {
                    return Err(format!("RESET_ARCHIVE_FAILED: {name}: {error}"));
                }
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
        }
        crate::storage::log(&self.data, "support-reset", "status=ok");
        Ok(())
    }
    async fn favorites(&self, params: Value) -> Reply {
        let _guard = self.storage.lock().await;
        let path = self.data.join("favorites.json");
        let mut entries = match std::fs::metadata(&path) {
            Ok(metadata) => {
                if metadata.len() > 4_000_000 {
                    return Err("FAVORITES_FILE_INVALID".into());
                }
                let value: Value =
                    serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                if value["version"] != 1 {
                    return Err("FAVORITES_FILE_INVALID".into());
                }
                value["entries"]
                    .as_array()
                    .filter(|a| a.len() <= 50)
                    .ok_or("FAVORITES_FILE_INVALID")?
                    .clone()
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(error) => return Err(error.to_string()),
        };
        for entry in &entries {
            validate_favorite(entry)?;
        }
        match params["action"].as_str() {
            Some("list") => {}
            Some("add") => {
                let transfer = self
                    .resolve_records(&json!([params["reference_id"]]))
                    .await?
                    .remove(0);
                let mut sample = params["sample"].clone();
                if let Some(object) = sample.as_object_mut() {
                    object.remove("backend");
                    object.remove("saveEntry");
                }
                let entry = json!({"sample":sample,"transfer":transfer});
                validate_favorite(&entry)?;
                let key = sample_key(&sample);
                if let Some(index) = entries.iter().position(|e| sample_key(&e["sample"]) == key) {
                    entries[index] = entry;
                } else {
                    if entries.len() >= 50 {
                        return Err("FAVORITES_CAPACITY_REACHED".into());
                    }
                    entries.push(entry);
                }
                crate::storage::write_json(&path, &json!({"version":1,"entries":entries}))?;
            }
            Some("remove") => {
                let key = params["key"].as_str().ok_or("INVALID_FAVORITES_KEY")?;
                entries.retain(|e| sample_key(&e["sample"]) != key);
                crate::storage::write_json(&path, &json!({"version":1,"entries":entries}))?;
            }
            _ => return Err("INVALID_FAVORITES_ACTION".into()),
        }
        let mut samples = vec![];
        for entry in entries {
            let mut sample = entry["sample"].clone();
            let transfer = &entry["transfer"];
            let reference = self.retain(transfer.clone()).await?;
            sample["backend"] = json!({"candidateId":transfer["candidate_id"],"referenceId":reference["reference_id"],"installable":true});
            samples.push(sample);
        }
        Ok(json!(samples))
    }
}
fn favorite_profile(sample: &Value) -> String {
    let mut suffix = String::new();
    let mask = sample["mode_mask"].as_u64().unwrap_or(1);
    if sample["revision"] == 1 {
        suffix.push_str(":r1");
    }
    if mask != 1 {
        suffix.push_str(&format!(":m{mask}"));
    }
    if sample["calamity_extra"] == true || mask == 4 {
        suffix.push_str(":extra");
    }
    suffix
}
fn sample_key(sample: &Value) -> String {
    format!(
        "{}:{}:{}:{}",
        sample["playthrough"].as_u64().unwrap_or(3),
        sample["rarity"],
        sample["level"].as_u64().unwrap_or(180),
        sample["seed"].as_str().unwrap_or("")
    ) + &favorite_profile(sample)
}
#[test]
fn favorite_identity_preserves_legacy_keys_and_separates_installed_modes() {
    let mut entry = json!({"sample":{"seed":"42","rarity":4,"effects":[],"rules":[],"enemies":[]},
        "transfer":{"seed":42,"rarity":4,"level":180,"playthrough":3,"candidate_id":"ref"}});
    assert!(validate_favorite(&entry).is_ok());
    assert_eq!(sample_key(&entry["sample"]), "3:4:180:42");
    for key in ["sample", "transfer"] {
        entry[key]["playthrough"] = json!(5);
        entry[key]["revision"] = json!(1);
        entry[key]["mode_mask"] = json!(4);
    }
    entry["sample"]["calamity_extra"] = json!(true);
    assert_eq!(sample_key(&entry["sample"]), "5:4:180:42:r1:m4:extra");
    assert!(validate_favorite(&entry).is_ok());
    entry["transfer"]["mode_mask"] = json!(2);
    assert!(validate_favorite(&entry).is_err());
}
fn validate_favorite(entry: &Value) -> Result<(), String> {
    let sample = &entry["sample"];
    let transfer = &entry["transfer"];
    if sample["seed"].as_str() != Some(transfer["seed"].to_string().as_str())
        || sample["rarity"] != transfer["rarity"]
        || favorite_profile(sample) != favorite_profile(transfer)
        || sample["record_type"] != transfer["record_type"]
        || sample["playthrough"].as_u64().unwrap_or(3)
            != transfer["playthrough"].as_u64().unwrap_or(0)
        || sample["level"].as_u64().unwrap_or(180) != transfer["level"].as_u64().unwrap_or(0)
        || !transfer["candidate_id"].is_string()
        || !sample["effects"].is_array()
        || !sample["rules"].is_array()
        || !sample["enemies"].is_array()
        || entry.to_string().len() > 70000
    {
        return Err("FAVORITE_INVALID".into());
    }
    Ok(())
}

fn search_start_error(error: String) -> String {
    if crate::storage::safe_code(&error) == Some("INVALID_REQUEST") {
        "SEARCH_INVALID_REQUEST".to_owned()
    } else {
        error
    }
}

#[test]
fn search_start_only_reclassifies_invalid_requests_and_discards_details() {
    for error in ["INVALID_REQUEST", "INVALID_REQUEST: CANARY"] {
        assert_eq!(search_start_error(error.into()), "SEARCH_INVALID_REQUEST");
    }
    assert_eq!(
        search_start_error("WORKER_TIMEOUT".into()),
        "WORKER_TIMEOUT"
    );
}

// Bind only IDs supplied by the request. Preparation methods that mint
// fresh receipts (including a live-add replacement) have no prior owner ID.
#[derive(Clone)]
pub(crate) struct ReceiptBinding {
    path: &'static str,
    id: String,
}

impl ReceiptBinding {
    pub(crate) fn for_request(method: &str, params: &Value) -> Option<Self> {
        let (key, path) = match method {
            "save.commit" | "save.operation" => ("plan_id", "/operation_id"),
            "runtime.live_batch_execute"
            | "runtime.live_batch_status"
            | "runtime.live_batch_cancel" => ("batch_id", "/live_batch/batch_id"),
            "runtime.live_add_execute"
            | "runtime.live_add_status"
            | "runtime.live_add_recover"
            | "runtime.live_add_cancel" => ("operation_id", "/live_add/operation_id"),
            "runtime.count_execute" | "runtime.count_status" | "runtime.count_recover" => {
                ("operation_id", "/count_edit/operation_id")
            }
            "runtime.equipment_add_prepare"
            | "runtime.equipment_add_execute"
            | "runtime.equipment_add_status"
            | "runtime.equipment_add_recover"
            | "runtime.equipment_add_cancel" => ("operation_id", "/equipment_add/operation_id"),
            "runtime.apply_equipment_batch" | "runtime.equipment_batch_status" => {
                ("operation_id", "/equipment_batch/operation_id")
            }
            "runtime.player_edit" | "runtime.player_recover" | "runtime.player_status" => {
                ("operation_id", "/player_edit/operation_id")
            }
            "runtime.prestige_edit" | "runtime.prestige_recover" | "runtime.prestige_status" => {
                ("operation_id", "/prestige_edit/operation_id")
            }
            "runtime.shura_jade_edit"
            | "runtime.shura_jade_recover"
            | "runtime.shura_jade_status" => ("operation_id", "/shura_jade_edit/operation_id"),
            "runtime.title_progress_edit"
            | "runtime.title_progress_recover"
            | "runtime.title_progress_status" => {
                ("operation_id", "/title_progress_edit/operation_id")
            }
            _ => return None,
        };
        let id = if method == "save.operation" {
            params.get(key).or_else(|| params.get("operation_id"))?
        } else {
            params.get(key)?
        };
        Some(Self {
            path,
            id: id.as_str()?.to_owned(),
        })
    }

    pub(crate) fn matches(&self, result: &Value) -> bool {
        result.pointer(self.path).and_then(Value::as_str) == Some(self.id.as_str())
            && (self.path != "/equipment_add/operation_id"
                || result
                    .pointer("/equipment_add/comparison/operation_id")
                    .is_none_or(|id| id == self.id.as_str()))
    }
}

// The schema closes the payload. Only an unscoped discovery can report
// no pending operation, or discover a pending edit under a new UUID.
fn valid_player_status(params: &Value, receipt: &Value) -> bool {
    if let Some(id) = params.get("operation_id") {
        return id.is_string()
            && id == &receipt["operation_id"]
            && (receipt["field"].is_string()
                || matches!(receipt["state"].as_str(), Some("uncertain" | "not_applied")));
    }
    match receipt["state"].as_str() {
        Some("rejected") => receipt["operation_id"].is_null() && receipt["field"].is_null(),
        Some("uncertain") => receipt["operation_id"].is_string() && receipt["field"].is_string(),
        Some(_) | None => false,
    }
}

/// Called only after the wire schema and the pending method's direct variant
/// have both matched, before the reader can deliver or trace the result.
pub(crate) fn valid_direct_reply(method: &str, params: &Value, reply: &Value) -> bool {
    if check_title_reply(method, params, reply).is_err() {
        return false;
    }
    let key = match method {
        "runtime.player_resources" => {
            return valid_player_scope(params, &reply["player_resources"])
        }
        "runtime.player_status" => return valid_player_status(params, &reply["player_edit"]),
        "runtime.prestige_status" => "prestige_edit",
        "runtime.shura_jade_status" => "shura_jade_edit",
        "runtime.shura_jade_snapshot" => return reply.get("process_birth").is_some(),
        _ => return true,
    };
    reply[key].is_object()
        && params
            .get("operation_id")
            .is_none_or(|id| id == &reply[key]["operation_id"])
}

fn valid_player_scope(params: &Value, data: &Value) -> bool {
    let valid_numbers = |record: &Value, keys: &[&str]| {
        keys.iter().all(|key| {
            record[*key]
                .as_str()
                .is_none_or(|s| s.parse::<u64>().is_ok())
        })
    };
    let valid_clans = |rows: &Value| {
        let mut seen = std::collections::HashSet::new();
        rows.as_array().is_some_and(|rows| {
            rows.iter().all(|row| {
                row["clan_id"].as_u64().is_some_and(|id| seen.insert(id))
                    && valid_numbers(row, &["stored", "tenure"])
            })
        })
    };
    if !valid_numbers(
        data,
        &[
            "process_birth",
            "ingot",
            "ingot_max",
            "fragments",
            "fragments_max",
            "glory",
            "glory_max",
        ],
    ) || !valid_clans(&data["clans"])
    {
        return false;
    }
    let requested = params["modules"].as_array();
    let Some(modules) = data.get("modules") else {
        // A legacy producer may answer the original unscoped read only.
        return requested.is_none();
    };
    for name in ["ingot", "fragments", "glory", "clans"] {
        let wanted = requested.is_none_or(|names| names.iter().any(|entry| entry == name));
        let value = &modules[name];
        match value["status"].as_str() {
            Some("not_requested") if !wanted => {}
            Some("unavailable") if wanted => {}
            Some("available") if wanted => {
                if !valid_numbers(value, &["value", "max"])
                    || name == "glory"
                        && (value["editable"] == true) != value["edit_block_reason"].is_null()
                    || name == "clans" && !valid_clans(&value["clans"])
                {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

pub(crate) fn valid_job_reply(
    role: &str,
    kind: &str,
    job: &Value,
    receipt: Option<&ReceiptBinding>,
) -> bool {
    if kind
        .split_once('.')
        .is_none_or(|(prefix, _)| role != prefix)
    {
        return false;
    }
    let payload = &job["result"];
    if payload.is_null() {
        return true;
    }
    if receipt.is_some_and(|binding| !binding.matches(payload)) {
        return false;
    }
    if kind.ends_with(".loadout_index") {
        let index = &payload["loadout_index"];
        return index["source_kind"] == role
            && (role == "save"
                || index["capabilities"].as_array().is_some_and(|caps| {
                    caps.iter()
                        .all(|cap| matches!(cap.as_str(), Some("inspect" | "export")))
                }));
    }
    if kind == "runtime.title_progress_edit"
        && matches!(
            payload["title_progress_edit"]["state"].as_str(),
            Some("none" | "not_admitted")
        )
    {
        return false;
    }
    true
}

fn check_title_reply(method: &str, p: &Value, result: &Value) -> Result<(), String> {
    let matches = match method {
        "runtime.title_progress_snapshot" if p.get("edit_version").is_some() => {
            let r = &result["title_progress_review"];
            r["edit_version"] == 1
                && r["prestige_snapshot_id"] == p["prestige_snapshot_id"]
                && if let Some(selection) = p.get("review") {
                    r["snapshot_id"] == selection["snapshot_id"]
                        && ["kind", "key", "target"]
                            .iter()
                            .all(|k| r["preview"][k] == selection[k])
                } else {
                    r["preview"].is_null()
                }
        }
        "runtime.title_progress_snapshot" => result["title_progress"].is_object(),
        "runtime.title_progress_status" => {
            result["title_progress_edit"].is_object()
                && p.get("operation_id")
                    .is_none_or(|id| id == &result["title_progress_edit"]["operation_id"])
        }
        "runtime.title_progress_edit" | "runtime.title_progress_recover" => {
            result["kind"] == method && require_public(result).is_ok()
        }
        _ => true,
    };
    if matches {
        Ok(())
    } else {
        Err("INVALID_TITLE_PROGRESS_RESULT".into())
    }
}
fn require_public(job: &Value) -> Result<(), String> {
    let kind = job["kind"].as_str().unwrap_or("");
    const PUBLIC: &[&str] = &[
        "save.equipment_rules",
        "save.effect_values",
        "save.equipment_seeds",
        "save.equipment_grace_seeds",
        "save.scroll_completion_predict",
        "save.scroll_completion_plan",
        "runtime.scroll_completion_plan",
        "runtime.count_prepare",
        "runtime.scroll_edit_prepare",
        "runtime.count_execute",
        "runtime.count_status",
        "runtime.count_recover",
        "save.recycle_backups",
        "save.discover",
        "save.register",
        "save.inventory",
        "save.audit_scrolls",
        "save.character",
        "save.equipment_affix_search",
        "save.grace_search",
        "save.soul_core_search",
        "save.loadout_index",
        "runtime.loadout_index",
        "save.loadout_detail",
        "runtime.loadout_detail",
        "save.loadout_review",
        "save.prepare_loadout_items",
        "save.prepare_loadout_preset",
        "save.prepare_loadout_equip",
        "save.equipment_collection",
        "runtime.equipment_collection",
        "save.equipment_batch_review",
        "runtime.equipment_batch_review",
        "save.prepare_equipment_batch",
        "runtime.apply_equipment_batch",
        "runtime.equipment_batch_status",
        "save.equipment_unlock_preview",
        "save.prepare_equipment_unlock_all",
        "runtime.equipment_unlock_preview",
        "runtime.equipment_unlock_all",
        "save.prepare_character_edit",
        "runtime.character_edit",
        "runtime.prestige_recover",
        "runtime.title_progress_edit",
        "runtime.title_progress_recover",
        "runtime.prestige_edit",
        "runtime.player_recover",
        "runtime.shura_jade_edit",
        "runtime.shura_jade_recover",
        "save.shura_jade_snapshot",
        "save.shura_jade_prepare",
        "runtime.player_edit",
        "runtime.equipment_add_prepare",
        "runtime.equipment_add_execute",
        "runtime.equipment_add_status",
        "runtime.equipment_add_recover",
        "runtime.equipment_add_cancel",
        "save.prepare_edit",
        "save.prepare_delete",
        "save.prepare_install_many",
        "runtime.live_batch_prepare",
        "runtime.live_batch_execute",
        "runtime.live_batch_status",
        "runtime.live_batch_cancel",
        "save.prepare_install",
        "save.backups",
        "save.prepare_restore",
        "save.prepare_resign",
        "save.discard",
        "save.commit",
        "save.operation",
        "save.operations",
        "runtime.generate",
        "runtime.search",
        "runtime.capture_grace",
        "runtime.start_override",
        "runtime.stop_override",
        "runtime.live_add_prepare",
        "runtime.live_add_execute",
        "runtime.live_add_status",
        "runtime.live_add_recover",
        "runtime.live_add_cancel",
    ];
    if !job["result"].is_null() {
        let title = matches!(
            kind,
            "runtime.title_progress_edit" | "runtime.title_progress_recover"
        );
        if title != job["result"]["title_progress_edit"].is_object()
            || job["result"].get("title_progress_review").is_some()
            || job["result"].get("title_progress").is_some()
            || kind == "runtime.title_progress_edit"
                && matches!(
                    job["result"]["title_progress_edit"]["state"].as_str(),
                    Some("none" | "not_admitted")
                )
        {
            return Err("INVALID_TITLE_PROGRESS_RESULT".into());
        }
    }
    if !PUBLIC.contains(&kind) {
        return Err("PRIVATE_OPERATION_JOB".into());
    }
    Ok(())
}
fn public_current(job: &Value) -> Reply {
    if job.is_null() {
        return Ok(json!({"job":null,"busy":false}));
    }
    let busy = job["state"] == "running" || job["state"] == "cancel_requested";
    Ok(json!({"job":if require_public(job).is_ok() { job.clone() } else {Value::Null},"busy":busy}))
}

#[test]
fn title_progress_broker_pairs_only_matching_results() {
    let status = "runtime.title_progress_status";
    let edit = "runtime.title_progress_edit";
    let snap = "runtime.title_progress_snapshot";
    assert!(require_public(&json!({"kind":status})).is_err());
    assert!(require_public(&json!({"kind":edit})).is_ok());
    assert!(require_public(&json!({"kind":"runtime.title_progress_recover"})).is_ok());
    assert!(require_public(
        &json!({"kind":edit,"result":{"title_progress_edit":{"state":"none"}}})
    )
    .is_err());
    assert!(check_title_reply(snap, &json!({}), &json!({"title_progress_review":{}})).is_err());
    assert!(check_title_reply(
        snap,
        &json!({"edit_version":1}),
        &json!({"title_progress":{}})
    )
    .is_err());
    assert!(check_title_reply(status, &json!({}), &json!({"kind":edit})).is_err());
}

#[test]
#[allow(clippy::unwrap_used)]
fn loadout_private_documents_never_reach_support_copies() {
    let data = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let broker = Broker::new(data.clone(), data.clone(), data.clone(), false);
    let trace = ReadTrace {
        generation: None,
        id: uuid::Uuid::new_v4(),
        started: std::time::Instant::now(),
        frame_bytes: 123,
    };
    let canary = "LOADOUT_PRIVATE_CANARY_710";
    for method in [
        "save.loadout_index",
        "runtime.loadout_index",
        "save.loadout_detail",
        "runtime.loadout_detail",
        "save.loadout_review",
        "save.prepare_loadout_items",
        "save.prepare_loadout_preset",
        "save.prepare_loadout_equip",
    ] {
        for (category, repeat) in [
            ("worker-request", false),
            ("worker-response", false),
            ("worker-response", true),
            ("worker-error", true),
        ] {
            let raw = include_str!("../../../desktop/tests/loadout-canary.json")
                .replace("\"styles\":", &format!("\"styles\":{}", " ".repeat(900000)));
            let package = if category == "worker-error" {
                raw.replacen('{', "{\"private\":true,", 1)
            } else {
                raw
            };
            let payload = json!({"package":package,"source_sha256":canary,"choices":if repeat {vec![canary]} else {vec![]},
                "error":canary,"name":canary,"preset_name":canary,"review_ref":canary,"save_id":canary});
            broker.trace_worker(category, "save", method, &payload, &trace);
        }
    }
    let log = std::fs::read_to_string(data.join("logs/desktop.log")).unwrap();
    assert!(log.contains("LOADOUT_FAILED") && log.contains("count=1") && log.len() < 8192);
    for line in log.lines() {
        assert!(
            line.len() <= 190,
            "loadout log line exceeded 190B bound ({}B): {line}",
            line.len()
        );
        assert!(!line.contains("part="), "unexpected chunked line: {line}");
    }
    for text in [
        log,
        crate::storage::support_log_tail(&data, 128000),
        crate::storage::support_log_tail(&data, 1000000),
        crate::storage::first_failure(&data).unwrap_or_default(),
    ] {
        assert!(
            !text.contains(canary)
                && !text.contains("710427163")
                && !text.contains("payload=")
                && !text.contains("part=")
        );
    }
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn loadout_broker_limits_methods_and_results() {
    for method in [
        "save.loadout_index",
        "runtime.loadout_index",
        "save.loadout_detail",
        "runtime.loadout_detail",
        "save.loadout_review",
        "save.prepare_loadout_items",
        "save.prepare_loadout_preset",
        "save.prepare_loadout_equip",
    ] {
        assert!(require_public(&json!({"kind":method})).is_ok());
        assert!(crate::pc30001::allowed(
            "operations:execute",
            &json!({"method":method,"params":{}})
        ));
    }
    for method in [
        "runtime.prepare_loadout_items",
        "runtime.prepare_loadout_preset",
        "runtime.prepare_loadout_equip",
        "runtime.loadout_review",
        "runtime.loadout_apply",
        "save.loadout_register",
        "save.loadout_detail_extra",
    ] {
        assert!(require_public(&json!({"kind":method})).is_err());
        assert!(!crate::pc30001::allowed(
            "operations:execute",
            &json!({"method":method,"params":{}})
        ));
    }
}

#[tokio::test]
async fn closing_role_does_not_block_diagnostics_or_another_role() {
    let broker = Broker::new(PathBuf::new(), PathBuf::new(), PathBuf::new(), false);
    let host = worker::installed_tests::fixture_worker();
    broker.workers["runtime"].set(Some(host));
    let close = broker.close_role("runtime");
    tokio::pin!(close);
    tokio::select! {
        biased;
        _ = &mut close => panic!("protected shutdown requires a reply"),
        _ = tokio::task::yield_now() => {}
    }
    assert!(broker.workers["runtime"].transition.try_lock().is_err());
    assert!(broker.close_role("offline_search").await);
    let diagnostics = broker.diagnostics().await;
    assert_eq!(diagnostics[0]["closing"], true);
    assert_eq!(diagnostics[0]["generation"], 7);
    assert_eq!(diagnostics[0]["pendingRequests"], 1);
}
