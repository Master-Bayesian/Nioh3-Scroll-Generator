//! The versioned protected request/response contract, evaluated in process.
//!
//! `protected_worker.py` loads `packages/contracts/protected-request.schema.json`
//! and `protected-response.schema.json` with `jsonschema.Draft7Validator` and
//! validates both directions, so the Rust host uses the same files with the same
//! validator crate the Tauri broker uses. The contract digest is the SHA-256 of
//! the two schema files, exactly as the Python worker computes it.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

const QUERIES: [&str; 5] = [
    "equipment_rules",
    "effect_values",
    "equipment_seeds",
    "equipment_grace_seeds",
    "scroll_completion_predict",
];

fn extend(value: &mut Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(extend),
        Value::Object(map) => {
            map.values_mut().for_each(extend);
            if map
                .get("properties")
                .and_then(|properties| properties.get("method"))
                .and_then(|method| method.get("const"))
                .and_then(Value::as_str)
                == Some("runtime.equipment_add_prepare")
            {
                if let Some(params) = map
                    .get_mut("properties")
                    .and_then(|properties| properties.get_mut("params"))
                    .and_then(|params| params.get_mut("properties"))
                    .and_then(Value::as_object_mut)
                {
                    params.insert(
                        "enhanced_skill".into(),
                        json!({"type":"integer","minimum":0,"maximum":65535}),
                    );
                }
            }
            if let Some(Value::Object(p)) = map.get_mut("properties") {
                if let Some(report) = p.get_mut("compatibility") {
                    *report = nioh3_pc30001::compatibility_schema();
                }
                if p.contains_key("seed_accelerator_abi") && p.contains_key("context_digest") {
                    p.insert(
                        "game_file_version".into(),
                        json!({"enum":["3.0.1.0","3.0.2.0","3.1.1.0"]}),
                    );
                }
                if p.contains_key("effect_id")
                    && p.contains_key("tail_0")
                    && p.contains_key("value")
                {
                    if let Some(v) = p.get_mut("value") {
                        v["minimum"] = json!(i32::MIN);
                    }
                }
                for key in ["level", "generation_level", "level_before_forge"] {
                    if let Some(field) = p.get_mut(key) {
                        if field["maximum"] == 180 {
                            field["maximum"] = json!(200);
                        }
                    }
                }
                if let Some(field) = p.get_mut("playthrough") {
                    if field["maximum"].as_u64().is_some_and(|x| x < 5) {
                        field["maximum"] = json!(5);
                    }
                }
                if p.contains_key("enemy_keys") && p.contains_key("terrain_value") {
                    p.insert(
                        "encounter".into(),
                        nioh3_runtime::mutation::trampoline::encounter::schema(),
                    );
                }
                if p.contains_key("challenge_capacity") || p.contains_key("record_stage") {
                    p.insert("revision".into(), json!({"enum":[1,2]}));
                }
                if p.contains_key("record_stage") {
                    p.insert(
                        "record_type".into(),
                        json!({"enum":[0x1e82,0x516d,0xe604,0xdd82,0xd523]}),
                    );
                    p.insert("calamity_extra".into(), json!({"type":"boolean"}));
                    p.insert("installable".into(), json!({"type":"boolean"}));
                    if let Some(effects) = p.get("effects").cloned() {
                        p.insert("stage_one_effects".into(), effects);
                    }
                }
                if p.contains_key("record_stage")
                    || p.contains_key("item_id") && p.contains_key("rarity")
                {
                    for k in ["mode_mask", "grace_mask"] {
                        p.insert(k.into(), json!({"enum":[1,2,4]}));
                    }
                }
                if p.contains_key("findings") && p.contains_key("verdict") {
                    for list_key in ["findings", "unverified"] {
                        if let Some(props) = p
                            .get_mut(list_key)
                            .and_then(|list| list.get_mut("items"))
                            .and_then(|items| items.get_mut("properties"))
                            .and_then(Value::as_object_mut)
                        {
                            props.insert(
                                "slots".into(),
                                json!({"type":"array","maxItems":7,"items":{"type":"integer","minimum":0,"maximum":6}}),
                            );
                            props.insert("lane".into(), json!({"type":"string","maxLength":64}));
                            props.insert(
                                "roll".into(),
                                json!({"type":"integer","minimum":0,"maximum":255}),
                            );
                            props.insert(
                                "expected_value".into(),
                                json!({"type":["integer","null"]}),
                            );
                            props.insert("familiarity_mismatch".into(), json!({"type":"boolean"}));
                            props.insert("out_of_range".into(), json!({"type":"boolean"}));
                        }
                    }
                    if let Some(findings) = p.get("findings").cloned() {
                        p.insert("info".into(), findings);
                        p.insert("unlocked_slots".into(), json!({"type":"array","maxItems":7,"items":{"type":"integer","minimum":0,"maximum":6}}));
                    }
                }
                if p.contains_key("plan_digest")
                    && p.contains_key("slot_index")
                    && p.contains_key("preview")
                {
                    p.insert(
                        "enhanced_skill_unverified".into(),
                        json!({"type":"boolean"}),
                    );
                    p.insert(
                        "new_item_mark".into(),
                        json!({"enum":["present","absent","unconfirmed"]}),
                    );
                }
                if (p.contains_key("level_before_forge") && p.contains_key("familiarity"))
                    || (p.contains_key("candidate_digest")
                        && p.contains_key("seed")
                        && p.contains_key("effects"))
                {
                    p.insert("set_bonus_plus".into(), json!({"type":"boolean"}));
                }
                if p.contains_key("hell_skills") && p.contains_key("random_pool") {
                    p.insert("set_bonus_plus_eligible".into(), json!({"type":"boolean"}));
                    p.insert(
                        "starred_effect_ids".into(),
                        json!({"type":"array","maxItems":8192,"items":{"type":"integer","minimum":0,"maximum":65535}}),
                    );
                    p.insert(
                        "known_effect_ranges".into(),
                        json!({"type":"array","maxItems":8192,"items":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"integer","minimum":0,"maximum":65535}}}),
                    );
                    p.insert(
                        "blacksmith_graces".into(),
                        json!({"type":"array","maxItems":64,"items":{"type":"integer","minimum":0,"maximum":65535}}),
                    );
                    p.insert(
                        "effect_metadata".into(),
                        json!({
                            "type": "object",
                            "additionalProperties": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["raw_rarity_tier", "star", "hell", "grace", "journey_start", "scope", "payload_group"],
                                "properties": {
                                    "raw_rarity_tier": {"type": "integer", "minimum": 0, "maximum": 5},
                                    "star": {"type": "boolean"},
                                    "hell": {"type": "boolean"},
                                    "grace": {"type": "boolean"},
                                    "journey_start": {"type": ["integer", "null"], "enum": [1, 3, 4, null]},
                                    "scope": {"type": "integer", "minimum": 0, "maximum": 63},
                                    "payload_group": {"type": ["integer", "null"], "minimum": 1, "maximum": 65535}
                                }
                            }
                        }),
                    );
                }
                if p.contains_key("hell_skill") && p.contains_key("inventory_key") {
                    p.insert(
                        "enhanced_skill_bonus_kind".into(),
                        json!({"enum":["damage_50","secondary_20","hell_override_no_extra"]}),
                    );
                }
                if p.contains_key("hell_skill") {
                    p.insert(
                        "enhanced_skill".into(),
                        json!({"type":"integer","minimum":0,"maximum":65535}),
                    );
                }
                if p.contains_key("hell_skills") && p.contains_key("random_pool") {
                    p.insert(
                        "enhanced_skills".into(),
                        json!({
                            "type":"array",
                            "maxItems":4096,
                            "items":{
                                "type":"object",
                                "additionalProperties":false,
                                "required":["skill","bonus_kind"],
                                "properties":{
                                    "skill":{"type":"integer","minimum":0,"maximum":65535},
                                    "bonus_kind":{"enum":["damage_50","secondary_20","hell_override_no_extra"]}
                                }
                            }
                        }),
                    );
                }
                if p.contains_key("record_hex")
                    && p.contains_key("context_digest")
                    && !p.contains_key("record_stage")
                {
                    p.insert(
                        "preservation_threshold".into(),
                        json!({"type":"integer","minimum":0,"maximum":10000}),
                    );
                }
            }
        }
        Value::Null | Value::Number(_) | Value::Bool(_) | Value::String(_) => {}
    }
}
use sha2::{Digest, Sha256};

/// Request schema file name.
pub const REQUEST_SCHEMA: &str = "protected-request.schema.json";
/// Response schema file name.
pub const RESPONSE_SCHEMA: &str = "protected-response.schema.json";

fn extend_live_receipts(response: &mut Value) -> Result<(), String> {
    let states: Value = serde_json::from_str(include_str!(
        "../../../packages/contracts/live-add-outcomes.json"
    ))
    .map_err(|error| error.to_string())?;
    let definitions = &mut response["definitions"];
    definitions["LiveAddOperation"]["properties"]["state"]["enum"] = states["operation"].clone();
    definitions["LiveBatch"]["properties"]["item_states"] = json!({
        "type":"array", "minItems":1, "maxItems":200, "items":{"enum":states["items"]}
    });
    Ok(())
}

fn extend_equipment_unlock(request: &mut Value, response: &mut Value) -> Result<(), String> {
    fn object(properties: Value, required: &[&str]) -> Value {
        json!({
            "type": "object", "additionalProperties": false,
            "properties": properties, "required": required,
        })
    }

    let save_id = json!({"type":"string", "pattern":"^[0-9a-f]{32,64}$"});
    let digest = json!({"type":"string", "pattern":"^[0-9a-f]{64}$"});
    let source_digest = json!({"type":"string", "pattern":"^[0-9a-fA-F]{64}$"});
    let pid = json!({"type":"integer", "minimum":1, "maximum":u32::MAX});
    let filetime = json!({"type":"string", "pattern":"^[0-9]{1,20}$"});
    let options = object(
        json!({
            "include_bag":{"type":"boolean"}, "include_storehouse":{"type":"boolean"},
            "exclude_equipped":{"type":"boolean"}, "also_remove_favorite":{"type":"boolean"},
        }),
        &["include_bag", "include_storehouse"],
    );
    let methods = [
        (
            "save.equipment_unlock_preview",
            object(json!({"save_id":save_id}), &["save_id"]),
        ),
        (
            "save.prepare_equipment_unlock_all",
            object(
                json!({
                    "save_id":save_id, "source_sha256":source_digest, "options":options,
                }),
                &["save_id", "source_sha256", "options"],
            ),
        ),
        ("runtime.equipment_unlock_preview", object(json!({}), &[])),
        (
            "runtime.equipment_unlock_all",
            object(
                json!({
                    "process_id":pid, "creation_filetime":filetime, "container_sha256":digest,
                    "options":options, "save_path":{"type":"string", "minLength":1, "maxLength":1024},
                    "operation_id":{"type":"string", "pattern":"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$"},
                }),
                &[
                    "process_id",
                    "creation_filetime",
                    "container_sha256",
                    "options",
                    "operation_id",
                ],
            ),
        ),
    ];
    let variants = request["oneOf"]
        .as_array_mut()
        .ok_or("missing request variants")?;
    let job = &mut response["definitions"]["ProtectedJob"]["properties"];
    let job_kinds = job["kind"]["enum"]
        .as_array_mut()
        .ok_or("missing job kinds")?;
    for (method, params) in methods {
        variants.push(object(
            json!({
                "protocol":{"const":1}, "id":{"type":"string","minLength":1,"maxLength":64},
                "method":{"const":method}, "params":params,
            }),
            &["protocol", "id", "method", "params"],
        ));
        job_kinds.push(json!(method));
    }

    let count = json!({"type":"integer", "minimum":0, "maximum":6500});
    let mut preview = object(
        json!({
            "bag_unequipped_locked":count, "bag_unequipped_favorite":count,
            "equipped_locked":count, "equipped_favorite":count,
            "storehouse_locked":count, "storehouse_favorite":count,
            "storehouse_verified":{"type":"boolean"},
            "storehouse_status":{"enum":["verified","layout_unverified"]},
            "source_sha256":source_digest, "process_id":pid, "creation_filetime":filetime,
            "container_sha256":digest,
        }),
        &[
            "bag_unequipped_locked",
            "bag_unequipped_favorite",
            "equipped_locked",
            "equipped_favorite",
            "storehouse_locked",
            "storehouse_favorite",
            "storehouse_verified",
            "storehouse_status",
        ],
    );
    preview["oneOf"] = json!([
        {"required":["source_sha256"], "not":{"anyOf":[{"required":["process_id"]},
            {"required":["creation_filetime"]}, {"required":["container_sha256"]}]}},
        {"required":["process_id","creation_filetime","container_sha256"], "not":{"required":["source_sha256"]}},
    ]);
    let verified = object(
        json!({
            "state":{"const":"verified"}, "verified_unlocked":count, "remaining_locked":{"const":0},
        }),
        &["state", "verified_unlocked", "remaining_locked"],
    );
    let uncertain = object(
        json!({
            "state":{"const":"uncertain"}, "verified_unlocked":count, "remaining_locked":count,
            "first_failed_container":{"enum":["bag","storehouse"]}, "first_failed_slot":count,
            "failure_code":{"enum":[
                "owner_check_failed","owner_changed","capacity_check_failed","record_read_failed",
                "record_changed_before_write","write_failed","readback_failed","readback_mismatch"
            ]},
            "error":{"type":"string"},
        }),
        &[
            "state",
            "verified_unlocked",
            "remaining_locked",
            "first_failed_container",
            "first_failed_slot",
            "failure_code",
            "error",
        ],
    );
    let results = job["result"]["anyOf"]
        .as_array_mut()
        .ok_or("missing job result variants")?;
    results.push(object(
        json!({"equipment_unlock_preview":preview}),
        &["equipment_unlock_preview"],
    ));
    results.push(object(
        json!({"equipment_unlock":{"oneOf":[verified,uncertain]}}),
        &["equipment_unlock"],
    ));
    Ok(())
}

fn inject_grace_candidate(response: &mut Value) -> Result<(), String> {
    let equipment = response["definitions"]["CharacterEquipment"]
        .as_object_mut()
        .ok_or("missing CharacterEquipment definition")?;
    if equipment.get("additionalProperties") != Some(&json!(false)) {
        return Err("CharacterEquipment must remain a closed object".into());
    }
    let props = equipment
        .get_mut("properties")
        .and_then(Value::as_object_mut)
        .ok_or("missing CharacterEquipment properties")?;
    if props.contains_key("grace_candidate") {
        return Err("duplicate CharacterEquipment.grace_candidate property".into());
    }
    props.insert("grace_candidate".into(), json!({"type": "boolean"}));
    Ok(())
}

// Install closed projections after the legacy PC 3 recursive expansion.
fn extend_affix(request: &mut Value, response: &mut Value) -> Result<(), String> {
    let affix = include_str!("../../../packages/contracts/equipment-affix-extension.json");
    merge_editor_extension(request, response, affix)?;
    let extension: Value = serde_json::from_str(affix).map_err(|e| e.to_string())?;
    response["definitions"]["EquipmentAddition"]["properties"]["equipment_add"]["properties"]
        ["comparison"] = extension["comparison"].clone();
    Ok(())
}

fn extend_player_editor(request: &mut Value, response: &mut Value) -> Result<(), String> {
    inject_grace_candidate(response)?;
    response["definitions"]["SaveInventory"]["properties"]["context_digest"] =
        json!({"type":"string","pattern":"^[a-fA-F0-9]{64}$"});
    response["definitions"]["SaveInventory"]["properties"]["highest_played"] =
        json!({"type":"integer","minimum":1,"maximum":5});
    for raw in [
        include_str!("../../../packages/contracts/player-editor-extension.json"),
        include_str!("../../../packages/contracts/equipment-batch-extension.json"),
        include_str!("../../../packages/contracts/grace-seeker-extension.json"),
        include_str!("../../../packages/contracts/soul-core-extension.json"),
        include_str!("../../../packages/contracts/scroll-route-extension.json"),
    ] {
        merge_editor_extension(request, response, raw)?;
    }
    Ok(())
}

fn merge_editor_extension(
    request: &mut Value,
    response: &mut Value,
    raw: &str,
) -> Result<(), String> {
    let extension: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    if let Some(plan) = extension["definitions"].get("ScrollRoutePlan") {
        let reasons = plan["properties"]["reason_code"]["enum"]
            .as_array()
            .ok_or("missing closed route reasons")?;
        if !reasons.contains(&Value::Null) || !reasons.iter().any(Value::is_string) {
            return Err("invalid route reasons".into());
        }
    }
    let requests = extension["requests"]
        .as_array()
        .ok_or("missing player requests")?;
    let req_variants = request["oneOf"]
        .as_array_mut()
        .ok_or("missing request variants")?;
    for entry in requests {
        if let Some(method) = entry["properties"]["method"]["const"].as_str() {
            if req_variants
                .iter()
                .any(|existing| existing["properties"]["method"]["const"].as_str() == Some(method))
            {
                return Err(format!("duplicate request method: {method}"));
            }
        }
    }
    if requests
        .iter()
        .filter_map(|v| v["properties"]["method"]["const"].as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != requests.len()
    {
        return Err("missing or duplicate extension method".into());
    }
    req_variants.extend(requests.iter().cloned());
    let definitions = extension["definitions"]
        .as_object()
        .ok_or("missing player responses")?;
    let defs = response["definitions"]
        .as_object()
        .ok_or("missing response definitions")?;
    for name in definitions.keys() {
        if defs.contains_key(name) {
            return Err(format!("duplicate response definition: {name}"));
        }
    }
    let helpers = extension
        .get("helper_definitions")
        .and_then(Value::as_array);
    let is_helper =
        |name: &str| helpers.is_some_and(|names| names.iter().any(|entry| entry == name));
    let direct = extension
        .get("direct_results")
        .map(|list| list.as_array().ok_or("invalid direct results"))
        .transpose()?;
    if let Some(names) = direct {
        let mut seen = std::collections::BTreeSet::new();
        for name in names {
            let name = name.as_str().ok_or("invalid direct result")?;
            if !definitions.contains_key(name) || is_helper(name) || !seen.insert(name) {
                return Err("unknown or duplicate direct result".into());
            }
        }
    }
    for (name, definition) in definitions {
        let reference = json!({"$ref": format!("#/definitions/{name}")});
        response["definitions"][name] = definition.clone();
        if is_helper(name) {
            continue;
        }
        if direct.is_none_or(|names| names.iter().any(|entry| entry == name)) {
            response["oneOf"][0]["properties"]["result"]["anyOf"]
                .as_array_mut()
                .ok_or("missing response variants")?
                .push(reference.clone());
        }
        // Only unpartitioned legacy extensions expose every definition in both unions.
        if direct.is_none() && extension.get("job_results").is_none() {
            response["definitions"]["ProtectedJob"]["properties"]["result"]["anyOf"]
                .as_array_mut()
                .ok_or("missing job result variants")?
                .push(reference);
        }
    }
    let kinds = extension["job_kinds"]
        .as_array()
        .ok_or("missing player job kinds")?;
    let job_kinds = response["definitions"]["ProtectedJob"]["properties"]["kind"]["enum"]
        .as_array_mut()
        .ok_or("missing job kinds")?;
    for kind in kinds {
        if job_kinds.contains(kind) {
            return Err(format!("duplicate job kind: {kind}"));
        }
    }
    if kinds
        .iter()
        .filter_map(Value::as_str)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != kinds.len()
    {
        return Err("missing or duplicate extension job".into());
    }
    job_kinds.extend(kinds.iter().cloned());
    // An additive result union alone permits swapping two completed jobs.
    if let Some(results) = extension.get("job_results") {
        let results = results
            .as_object()
            .filter(|map| map.len() == kinds.len())
            .ok_or("incomplete job results")?;
        for kind in kinds {
            let name = results
                .get(kind.as_str().ok_or("invalid job kind")?)
                .and_then(Value::as_str)
                .filter(|name| {
                    (definitions.contains_key(*name) || *name == "SavePlan")
                        && response["definitions"].get(*name).is_some()
                        && !is_helper(name)
                })
                .ok_or("missing job result")?;
            let reference = json!({"$ref":format!("#/definitions/{name}")});
            let job = &mut response["definitions"]["ProtectedJob"];
            let variants = job["properties"]["result"]["anyOf"]
                .as_array_mut()
                .ok_or("missing job result variants")?;
            if !variants.contains(&reference) {
                variants.push(reference.clone());
            }
            let guards = job
                .as_object_mut()
                .ok_or("missing job")?
                .entry("allOf")
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .ok_or("invalid job constraints")?;
            guards.push(json!({
                "if":{"properties":{"kind":{"const":kind},"state":{"const":"completed"}}},
                "then":{"properties":{"result":reference}}
            }));
        }
    }
    Ok(())
}

// Mirror this in both validators. Apply after widening the installed schemas so
// no resource-profile transformation can weaken a terminal result guard.
fn bind_protected_jobs(response: &mut Value) -> Result<(), String> {
    let job = &mut response["definitions"]["ProtectedJob"];
    // Preserve the frozen base and require the same closed retention state
    // for every listing returned by either backup job.
    let row = job["properties"]["result"]["anyOf"]
        .as_array_mut()
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.pointer("/properties/backups/items").is_some())
        })
        .and_then(|item| item.pointer_mut("/properties/backups/items"))
        .ok_or("missing backup row")?;
    row["properties"]["recycle_status"] =
        json!({"type":"string","enum":["ready","required","unverified"]});
    row["required"]
        .as_array_mut()
        .ok_or("missing backup fields")?
        .push(json!("recycle_status"));
    let kinds = job["properties"]["kind"]["enum"]
        .as_array()
        .ok_or("missing job kinds")?
        .clone();
    let guards = job
        .as_object_mut()
        .ok_or("missing job")?
        .entry("allOf")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or("invalid job constraints")?;
    // jobs.rs publishes the pair atomically. A cancelled business receipt
    // inside a completed result is distinct from the outer transport state.
    guards.push(json!({
        "if":{"properties":{"state":{"const":"completed"}}},
        "then":{"properties":{"result":{"type":"object"},"error":{"type":"null"}}},
        "else":{"properties":{"result":{"type":"null"}},
            "if":{"properties":{"state":{"enum":["failed","cancelled"]}}},
            "then":{"properties":{"error":{"type":"object"}}},
            "else":{"properties":{"error":{"type":"null"}}}}
    }));
    for kind in kinds {
        let method = kind.as_str().ok_or("invalid job kind")?;
        // Mapped extensions already constrain the full definition. Legacy
        // unions need a discriminating field as well, including private jobs.
        let key = match method {
            "save.register" => "save_slot",
            "save.discover" => "saves",
            "save.inventory" => "empty_slots",
            "save.audit_scrolls" => "coverage_scope",
            "save.character" => "currencies",
            "save.template" => "template_hex",
            "save.cached_grace" => "cache_json",
            "save.discard" => "discarded",
            "save.backups" | "save.recycle_backups" => "backups",
            "save.operation" | "save.commit" => "commit_status",
            "save.operations" => "operations",
            "save.live_add_source" => "save_path",
            "save.materialize_live_many" => "candidates",
            "save.backup_location" => "backup_directory",
            "save.data_directory" => "data_directory",
            "save.auxiliary_preview" => "auxiliary_json",
            "save.count_edit_source" => "count_source",
            "save.shura_jade_snapshot" => "shura_jade",
            "save.grace_search" => "grace_slot",
            "save.soul_core_search" => "soul_core_pool",
            "save.equipment_affix_search" => "equipment_affix",
            "save.equipment_unlock_preview" | "runtime.equipment_unlock_preview" => {
                "equipment_unlock_preview"
            }
            "save.scroll_completion_plan" | "runtime.scroll_completion_plan" => "solutions",
            "save.equipment_collection" | "runtime.equipment_collection" => "equipment_collection",
            "save.equipment_batch_review" | "runtime.equipment_batch_review" => {
                "equipment_batch_review"
            }
            "runtime.equipment_batch_status" | "runtime.apply_equipment_batch" => "equipment_batch",
            "runtime.equipment_unlock_all" => "equipment_unlock",
            "runtime.character_edit" => "character_edit",
            "runtime.player_edit" | "runtime.player_recover" => "player_edit",
            "runtime.prestige_edit" | "runtime.prestige_recover" => "prestige_edit",
            "runtime.title_progress_edit" | "runtime.title_progress_recover" => {
                "title_progress_edit"
            }
            "runtime.shura_jade_edit" | "runtime.shura_jade_recover" => "shura_jade_edit",
            "runtime.generate" | "runtime.search" => "candidate",
            "runtime.export" => "candidate_id",
            "runtime.capture_grace" => "captured",
            "runtime.start_override" | "runtime.stop_override" => "override_state",
            "runtime.scroll_edit_prepare" => "count_edit",
            m if m.starts_with("runtime.count_") => "count_edit",
            m if m.starts_with("runtime.equipment_add_") => "equipment_add",
            m if m.starts_with("runtime.live_add_") => "live_add",
            m if m.starts_with("runtime.live_batch_") => "live_batch",
            m if m.contains("loadout") => continue,
            m if m.starts_with("save.prepare_") || m == "save.shura_jade_prepare" => "plan_id",
            // The frozen enum also contains legacy control-plane names.
            "handshake" | "shutdown" | "job.snapshot" | "job.cancel" | "runtime.status" => {
                guards.push(json!({"not":{"properties":{"kind":{"const":kind}}}}));
                continue;
            }
            _ => return Err(format!("missing protected job binding: {method}")),
        };
        let mut result = json!({"required":[key]});
        if method == "save.live_add_source" {
            result["maxProperties"] = json!(1);
        } else if key == "player_edit" {
            // Discovery and passive absence belong to direct status reads.
            // Only recovery may complete a job with a durable, fieldless seal.
            let mut receipt = json!({"operation_id":{"type":"string"}});
            if method == "runtime.player_edit" {
                receipt["field"] = json!({"type":"string"});
            }
            result["properties"] = json!({"player_edit":{
                "properties":receipt,
                "if":{"properties":{"field":{"type":"null"}}},
                "then":{"properties":{"state":{"const":"not_applied"}}}
            }});
        } else if key == "plan_id" {
            let plan_kind = match method {
                "save.prepare_delete" => "delete",
                "save.prepare_install" => "install",
                "save.prepare_install_many" => "install_many",
                "save.prepare_restore" => "restore",
                "save.prepare_resign" => "resign",
                "save.prepare_edit"
                | "save.prepare_character_edit"
                | "save.prepare_equipment_batch"
                | "save.prepare_equipment_unlock_all"
                | "save.shura_jade_prepare" => "edit",
                _ => return Err(format!("missing save plan binding: {method}")),
            };
            let mut reserved = vec![
                json!({"required":["loadout"]}),
                json!({"required":["loadout_preset"]}),
                json!({"required":["loadout_equip"]}),
            ];
            if method != "save.shura_jade_prepare" {
                reserved.push(json!({"required":["shura_jade"]}));
            }
            result["properties"] = json!({
                "kind":{"const":plan_kind},
                "preview":{"not":{"anyOf":reserved}}
            });
        }
        guards.push(json!({
            "if":{"properties":{"kind":{"const":kind},"state":{"const":"completed"}}},
            "then":{"properties":{"result":result}}
        }));
    }
    Ok(())
}

fn extend_skill_capacity(request: &mut Value, response: &mut Value) -> Result<(), String> {
    fn object(fields: Value) -> Value {
        let required: Vec<_> = fields
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, _)| key)
            .collect();
        json!({"type":"object","additionalProperties":false,"required":required,"properties":fields})
    }

    let variants = request["oneOf"]
        .as_array_mut()
        .ok_or("missing request variants")?;
    let mut variant = variants
        .iter()
        .find(|v| v["properties"]["method"]["const"] == "save.character")
        .ok_or("missing registered-save request")?
        .clone();
    variant["properties"]["method"]["const"] = json!("save.skill_capacity");
    variants.push(variant);
    variants.push(object(json!({
        "protocol":{"const":1},"id":{"type":"string","minLength":1,"maxLength":64},
        "method":{"const":"runtime.skill_capacity_markers"},
        "params":{"oneOf":[
            object(json!({"action":{"const":"inspect"}})),
            object(json!({"action":{"enum":["place","clear"]},"object_id":{
                "type":"integer","minimum":1,"maximum":u32::MAX}}))
        ]}
    })));

    let int = json!({"type":"integer"});
    let uint = json!({"type":"integer","minimum":0});
    let string = json!({"type":"string"});
    let numeric = json!({"type":"number"});
    let flag = json!({"type":"boolean"});
    let category = json!({"enum":["common","samurai","ninja"]});
    let kind = json!({"enum":["scroll","note"]});
    let reward = object(json!({"category":category,"item_type":kind,"count":uint}));
    let rows = |items, max| json!({"type":"array","items":items,"maxItems":max});
    let summary = object(
        json!({"category":category,"base":uint,"added":uint,"total":uint,
        "notes_held":uint,"scrolls_held":uint,"explained_note_units":uint,"gap_notes":int}),
    );
    let region = object(
        json!({"id":uint,"name":string,"era":string,"score":uint,"level":uint,
        "tier_claimed":uint,"rewards":rows(object(json!({"tier":uint,"reward":reward,"claimed":flag})),16)}),
    );
    let shop = object(json!({
        "id": string,
        "shop_key": uint,
        "group": uint,
        "category": category,
        "item_type": kind,
        "price": uint,
        "bought": uint,
        "remaining": {"type": ["integer", "null"], "minimum": 0},
        "era": {"type": ["string", "null"]},
        "region": {"type": ["string", "null"]},
        "unpurchasable_bug": flag
    }));
    let point = object(
        json!({"object_id":uint,"era":string,"kind":string,"category":category,
        "item_type":kind,"count":uint,"x":numeric,"z":numeric,"opened":flag,"strict_confirmed":flag,
        "flag_present":{"type":["boolean","null"]},"ng_states":{"type":["array","null"],"minItems":4,
            "maxItems":4,"items":uint}}),
    );
    let mission = object(
        json!({"id":uint,"name":string,"era":string,"slots":rows(object(json!({
        "playthrough":uint,"cleared":flag,"items":rows(reward.clone(),16)})),5)}),
    );
    let enemy = object(json!({"id":uint,"defeated":{"type":["boolean","null"]},
        "in_auxiliary_table":flag,"items":rows(reward,16)}));
    let marker =
        object(json!({"group_value":uint,"slot_index":uint,"icon_id":uint,"x":uint,"z":uint}));
    let calibration = object(json!({
        "eras":{"type":"object","minProperties":5,"maxProperties":5,"additionalProperties":object(json!({
            "width":uint,"height":uint,"fit":object(json!({"formula":string,"x0":numeric,"z0":numeric,"s":numeric}))
        }))},
        "regions":rows(object(json!({"id":uint,"name":string,"era":string,"cx":numeric,"cz":numeric,
            "min_x":numeric,"min_z":numeric,"max_x":numeric,"max_z":numeric})),42)
    }));
    let report = object(
        json!({"dlc2":flag,"summary":{"type":"array","items":summary,"minItems":3,"maxItems":3},
        "regions":rows(region,42),"shops":rows(shop,64),"map_points":rows(point,128),
        "missions":rows(mission,64),"enemies":rows(enemy,16),"markers":rows(marker,600)}),
    );
    let result = object(
        json!({"skill_capacity":report,"map_calibration":calibration,"source_sha256":{"type":"string","pattern":"^[A-F0-9]{64}$"}}),
    );
    let marker_status = object(json!({"skill_markers":object(json!({
        "eras":rows(uint.clone(),16),
        "markers":rows(object(json!({"era":uint,"icon_id":uint,"x":uint,"z":uint,"owned":flag})),800),
        "uncertain":flag
    }))}));
    let marker_outcome = object(json!({
        "skill_marker_outcome":{"enum":["placed","already_present","cleared","not_owned"]}
    }));
    response["oneOf"][0]["properties"]["result"]["anyOf"]
        .as_array_mut()
        .ok_or("missing response variants")?
        .extend([result, marker_status, marker_outcome]);
    Ok(())
}

// Draft 7 cannot compare a row with a sibling ID or derive a rank from
// two decimal strings. Keep this check identical at both wire boundaries.
fn valid_clan_rows(data: &Value) -> bool {
    let (Some(current), Some(rows)) = (data["current_clan_id"].as_u64(), data["clans"].as_array())
    else {
        return false;
    };
    let state = data["current_clan_state"].as_str();
    let mut ids = std::collections::HashSet::new();
    for row in rows {
        let (Some(id), Some(stored)) = (
            row["clan_id"].as_u64(),
            row["stored"].as_str().and_then(|s| s.parse::<u64>().ok()),
        ) else {
            return false;
        };
        let blocked = id == current && state == Some("tenure_clock_unavailable");
        if !ids.insert(id) || (row["editable"] == false) != blocked {
            return false;
        }
        if blocked {
            // The schema already requires a null rank and tenure on this row.
            continue;
        }
        let Some(tenure) = row["tenure"].as_str().and_then(|s| s.parse::<u64>().ok()) else {
            return false;
        };
        let Some(total) = stored.checked_add(tenure) else {
            return false;
        };
        if (id != current && tenure != 0)
            || row["rank"].as_u64() != Some(nioh3_runtime::player_resources::rank(total) as u64)
        {
            return false;
        }
    }
    match state {
        Some("synced" | "tenure_clock_unavailable") => ids.contains(&current),
        Some("unaffiliated" | "record_missing") => !ids.contains(&current),
        None => true, // Legacy projection omits clock-blocked rows.
        Some(_) => false,
    }
}

fn valid_player_response(frame: &Value) -> bool {
    let result = &frame["result"];
    if let Some(data) = result.get("player_resources") {
        let module = &data["modules"]["clans"];
        return valid_clan_rows(data)
            && (module["status"] != "available"
                || (module["current_clan_id"] == data["current_clan_id"]
                    && valid_clan_rows(module)));
    }
    let job = result.get("job").unwrap_or(result);
    let receipt = result
        .get("player_edit")
        .unwrap_or(&job["result"]["player_edit"]);
    let Some(field) = receipt["field"].as_str() else {
        return true; // Fieldless variants are closed by the schema and method guard.
    };
    let Some(module) = nioh3_runtime::player_resources::ResourceModule::for_field(field) else {
        return false;
    };
    receipt["before"] != receipt["after"]
        && ["before", "after"].iter().all(|key| {
            receipt[*key]
                .as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .is_some_and(|value| value <= module.max_value())
        })
}

/// Validate the nested public phase without promoting helper definitions.
pub(crate) fn valid_title_receipt(value: &Value) -> bool {
    static SCHEMA: std::sync::OnceLock<Option<jsonschema::Validator>> = std::sync::OnceLock::new();
    SCHEMA
        .get_or_init(|| {
            let ext: Value = serde_json::from_str(include_str!(
                "../../../packages/contracts/player-editor-extension.json"
            ))
            .ok()?;
            jsonschema::validator_for(&ext["definitions"]["TitleProgressEdit"]).ok()
        })
        .as_ref()
        .is_some_and(|v| v.is_valid(value))
}

// A compact plan deliberately represents both origins with arithmetic
// current "0". Resolve origin only from every matching review row.
fn title_selection_matches(view: &Value, plan: &Value) -> bool {
    let Some(rows) = view["titles"].as_array() else {
        return false;
    };
    let Some(siblings) = plan["siblings"].as_array() else {
        return false;
    };
    let decimal = |v: &Value| {
        let s = v.as_str()?;
        let n = s.parse::<u64>().ok()?;
        (n.to_string() == s).then_some(n)
    };
    let (Some(current), Some(target)) = (decimal(&plan["current"]), decimal(&plan["target"]))
    else {
        return false;
    };
    let mut matched = std::collections::BTreeSet::new();
    let mut origin = None;
    for row in rows
        .iter()
        .filter(|r| r["kind"] == plan["kind"] && r["key"] == plan["key"])
    {
        let Some(id) = row["id"].as_u64() else {
            return false;
        };
        let (Some(max), Some(delta)) = (decimal(&row["max_target"]), decimal(&row["max_delta"]))
        else {
            return false;
        };
        let absent = match row["availability"].as_str() {
            Some("absent")
                if plan["kind"] == 2
                    && current == 0
                    && (1..=3).contains(&max)
                    && row.get("count").is_some_and(Value::is_null) =>
            {
                true
            }
            Some("present") if row["count"] == plan["current"] => false,
            _ => return false,
        };
        if row["editable"] != true
            || max < target
            || max.checked_sub(current) != Some(delta)
            || plan["category_id"] != row["category_id"]
            || !matched.insert(id)
            || origin.replace(absent).is_some_and(|old| old != absent)
            || !siblings.iter().any(|s| {
                s["id"] == id
                    && s["before"] == row["acquisition"]
                    && s["threshold"] == row["threshold"]
                    && s["nominal_fame"] == row["fame"]
            })
        {
            return false;
        }
    }
    !matched.is_empty() && matched.len() == siblings.len()
}

/// The global response union cannot express pairing with an earlier request.
pub(crate) fn title_reply_matches(request: &Value, reply: &Value) -> bool {
    let params = &request["params"];
    let method = request["method"].as_str().unwrap_or_default();
    let job = if method == "job.current" {
        &reply["job"]
    } else {
        reply
    };
    let kind = job["kind"].as_str().unwrap_or_default();
    let receipt = &job["result"]["title_progress_edit"];
    if matches!(
        kind,
        "runtime.title_progress_edit" | "runtime.title_progress_recover"
    ) {
        if !job["result"].is_null()
            && (!receipt.is_object()
                || kind == "runtime.title_progress_edit"
                    && matches!(receipt["state"].as_str(), Some("none" | "not_admitted")))
        {
            return false;
        }
    } else if receipt.is_object() {
        return false;
    }
    match method {
        "runtime.title_progress_snapshot" if params.get("edit_version").is_some() => {
            let view = &reply["title_progress_review"];
            let plan = &view["preview"];
            view["edit_version"] == 1
                && view["prestige_snapshot_id"] == params["prestige_snapshot_id"]
                && if let Some(selection) = params.get("review") {
                    view["snapshot_id"] == selection["snapshot_id"]
                        && ["kind", "key", "target"]
                            .iter()
                            .all(|k| plan[k] == selection[k])
                        && nioh3_runtime::title_progress::valid_plan(plan)
                        && title_selection_matches(view, plan)
                } else {
                    plan.is_null()
                }
        }
        "runtime.title_progress_snapshot" => reply["title_progress"].is_object(),
        "runtime.title_progress_status" => {
            reply["title_progress_edit"].is_object()
                && params
                    .get("operation_id")
                    .is_none_or(|id| id == &reply["title_progress_edit"]["operation_id"])
        }
        "runtime.title_progress_edit" | "runtime.title_progress_recover" => kind == method,
        _ => ![
            "title_progress",
            "title_progress_review",
            "title_progress_edit",
        ]
        .iter()
        .any(|k| reply.get(k).is_some()),
    }
}
#[test]
fn title_progress_rejects_swapped_reply_variants() {
    let legacy = json!({"method":"runtime.title_progress_snapshot","params":{}});
    let enhanced = json!({"method":"runtime.title_progress_snapshot","params":{"edit_version":1,"prestige_snapshot_id":"a".repeat(64)}});
    assert!(!title_reply_matches(
        &legacy,
        &json!({"title_progress_review":{}})
    ));
    assert!(!title_reply_matches(
        &enhanced,
        &json!({"title_progress":{}})
    ));
    assert!(!title_reply_matches(
        &json!({"method":"job.snapshot"}),
        &json!({"kind":"runtime.title_progress_edit","result":{"prestige_edit":{}}})
    ));
    assert!(!title_reply_matches(
        &json!({"method":"runtime.title_progress_status","params":{"operation_id":"1"}}),
        &json!({"title_progress_edit":{"operation_id":"2"}})
    ));
}

/// The loaded protected contract.
pub struct Contract {
    digest: String,
    schemas: [Value; 2],
    request: jsonschema::Validator,
    response: jsonschema::Validator,
}

impl Contract {
    /// Load both schema files from `contract_dir` and compute the digest.
    pub fn load(contract_dir: &Path) -> Result<Self, String> {
        let request_bytes = fs::read(contract_dir.join(REQUEST_SCHEMA))
            .map_err(|error| format!("cannot read the protected request schema: {error}"))?;
        let response_bytes = fs::read(contract_dir.join(RESPONSE_SCHEMA))
            .map_err(|error| format!("cannot read the protected response schema: {error}"))?;
        let parse = |bytes: &[u8]| {
            serde_json::from_slice::<Value>(bytes).map_err(|error| error.to_string())
        };
        let mut digest = Sha256::new();
        digest.update(&request_bytes);
        digest.update(&response_bytes);
        let digest = format!("{:x}", digest.finalize());
        if digest != "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7" {
            return Err("Protected schema digest mismatch before editor extensions".into());
        }
        let mut schemas = [parse(&request_bytes)?, parse(&response_bytes)?];
        let [request, response] = &mut schemas;
        extend_live_receipts(response)?;
        extend_equipment_unlock(request, response)?;
        extend_player_editor(request, response)?;
        extend_skill_capacity(request, response)?;
        let ids = json!({"type":"array","maxItems":65536,"items":{"type":"integer","minimum":0,"maximum":65535}});
        response["definitions"]["EquipmentRules"]["properties"]["definition_ids"] = json!({
            "type":"object","additionalProperties":false,"required":["supported","grace","set","fixed_zero"],
            "properties":{"supported":ids,"grace":ids,"set":ids,"fixed_zero":ids}
        });
        let legacy = schemas.clone();
        let [request, response] = &mut schemas;
        extend_affix(request, response)?;
        bind_protected_jobs(response)?;
        let request = jsonschema::validator_for(&schemas[0]).map_err(|error| error.to_string())?;
        let response = jsonschema::validator_for(&schemas[1]).map_err(|error| error.to_string())?;
        Ok(Self {
            digest,
            schemas: legacy,
            request,
            response,
        })
    }

    /// Compile the installed profile without changing the wire digest.
    pub fn enable_pc30001(&mut self) -> Result<(), String> {
        let [mut request, mut response] = self.schemas.clone();
        extend(&mut request);
        extend(&mut response);
        extend_affix(&mut request, &mut response)?;
        let phase = &mut response["definitions"]["AuditPhaseResult"]["properties"];
        phase["history_dependent"] = json!({"type":"boolean"});
        phase["context_note"] = json!({"type":"string","minLength":1,"maxLength":128});
        response["definitions"]["InventorySnapshot"]["properties"]["game_version"] =
            json!({"enum":["2.0.2.0","3.0.1.0","3.0.2.0","3.1.1.0"]});
        let variants = request["oneOf"]
            .as_array_mut()
            .ok_or("missing request variants")?;
        for query in QUERIES {
            let mut variant = variants
                .iter()
                .find(|v| v["properties"]["method"]["const"] == format!("runtime.{query}"))
                .ok_or("missing query schema")?
                .clone();
            variant["properties"]["method"]["const"] = json!(format!("save.{query}"));
            variants.push(variant);
        }
        for field in ["by_roll", "by_roll_familiar"] {
            response["definitions"]["EffectValues"]["properties"][field] =
                json!({"type":"array","minItems":101,"maxItems":101,"items":{"type":"integer"}});
        }
        let facts = &mut response["definitions"]["EquipmentRules"]["properties"]["installed_rules"];
        *facts = json!({"type":"object","additionalProperties":false,"properties":{
            "level_cap":{"const":200},"value_level":{"type":"integer","minimum":1,"maximum":210},
            "soul_core":{"type":["array","null"],"maxItems":2},
            "soul_price_base":{"type":"integer"},"soul_price_level":{"type":"integer"},
            "forge_recipes":{"type":"array","items":{"type":"object","additionalProperties":false,"properties":{"key":{"type":"integer"},"level_override":{"type":"integer"},"materials":{"type":"array","maxItems":4}}}},
            "temper_level":{"type":["integer","null"]},"temper_coefficient":{"type":"number"}
        }});
        for (key, n) in [
            ("roll_window", 2),
            ("plus_caps", 5),
            ("shrine_increase_caps", 5),
            ("direct_base", 6),
            ("penance_floors", 6),
            ("item_range", 2),
            ("soul_plus_prices", 121),
            ("restricted_skill_keys", 50),
        ] {
            facts["properties"][key] =
                json!({"type":"array","maxItems":n,"items":{"type":"integer","minimum":0}});
        }
        merge_editor_extension(
            &mut request,
            &mut response,
            include_str!("../../../packages/contracts/equipment-selection-extension.json"),
        )?;
        merge_editor_extension(
            &mut request,
            &mut response,
            include_str!("../../../packages/contracts/loadout-extension.json"),
        )?;
        bind_protected_jobs(&mut response)?;
        let req = jsonschema::validator_for(&request).map_err(|e| e.to_string())?;
        let res = jsonschema::validator_for(&response).map_err(|e| e.to_string())?;
        self.request = req;
        self.response = res;
        Ok(())
    }

    /// The handshake `contract_digest`.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// `VALIDATOR.is_valid(payload)` for one request frame.
    pub fn request_valid(&self, payload: &Value) -> bool {
        self.request.is_valid(payload)
    }

    /// `RESPONSE_VALIDATOR.is_valid(response)` for one response frame.
    pub fn response_valid(&self, payload: &Value) -> bool {
        self.response.is_valid(payload) && valid_player_response(payload)
    }
}

#[test]
fn pc3_contract_extensions_preserve_base_digest() -> Result<(), String> {
    let mut c =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    let digest = c.digest().to_owned();
    let mut q = json!({"protocol":1,"id":"q","method":"save.equipment_rules","params":{"item_id":1,"level":200,"rarity":5,"mode_mask":4}});
    assert!(!c.request_valid(&q));
    c.enable_pc30001()?;
    assert!(c.request_valid(&q));
    assert_eq!(digest, c.digest());
    q["params"]["mode_mask"] = json!(3);
    assert!(!c.request_valid(&q));
    let unverified_live_add = json!({
        "id": "r",
        "ok": true,
        "protocol": 1,
        "result": {
            "live_add": {
                "operation_id": "d7987766-db02-4af1-91c8-bc3a73652f10",
                "plan_digest": "a".repeat(64),
                "state": "dispatched_unverified",
                "can_dispatch": false,
                "can_cancel": false,
                "receipt": {
                    "state": "dispatched_unverified",
                    "unverified_reason": "inventory_changed"
                }
            }
        }
    });
    assert!(c.response_valid(&unverified_live_add));
    let base_contract =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    assert_eq!(digest, base_contract.digest());
    assert!(base_contract.response_valid(&unverified_live_add));
    let mut batch = json!({"protocol":1,"id":"batch","ok":true,"result":{"live_batch":{
        "batch_id":"20000000-0000-4000-8000-000000000002", "plan_digest":"a".repeat(64),
        "state":"partial","count":3,"verified_count":1,
        "child_operation_ids":["20000000-0000-4000-8000-000000000001"],
        "item_states":["verified","not_started","not_started"]
    }}});
    assert!(base_contract.response_valid(&batch) && c.response_valid(&batch));
    for bad in [
        json!(["executed"]),
        json!([]),
        json!(vec!["unresolved"; 201]),
    ] {
        batch["result"]["live_batch"]["item_states"] = bad;
        assert!(!base_contract.response_valid(&batch) && !c.response_valid(&batch));
    }
    let mut child = json!({"protocol":1,"id":"child","ok":true,"result":{"live_add":{
        "operation_id":"20000000-0000-4000-8000-000000000001","plan_digest":"b".repeat(64),
        "state":"uncertain","can_dispatch":false,"can_cancel":false,"receipt":null
    }}});
    for state in [
        "preparing_preview",
        "preview_completed",
        "rejected_after_preview",
        "rejected_before_insertion",
        "dispatched_unverified",
    ] {
        child["result"]["live_add"]["state"] = json!(state);
        assert!(base_contract.response_valid(&child) && c.response_valid(&child));
    }
    child["result"]["live_add"]["state"] = json!("unknown");
    assert!(!base_contract.response_valid(&child) && !c.response_valid(&child));
    let mut inventory = json!({
        "protocol": 1,
        "id": "r",
        "ok": true,
        "result": {
            "status": "observed",
            "game_version": "2.0.2.0",
            "observed_at": "2026-12-18T00:00:00Z",
            "process": {"pid": 41, "creation_filetime": "1"},
            "start": 0,
            "limit": 1,
            "observed_slot_count": 0,
            "next_start": null,
            "rows": [],
            "consistency": "reread_equal",
            "read_only": true
        }
    });
    assert!(base_contract.response_valid(&inventory));
    assert!(c.response_valid(&inventory));
    for version in ["3.0.1.0", "3.0.2.0", "3.1.1.0"] {
        inventory["result"]["game_version"] = json!(version);
        assert!(c.response_valid(&inventory), "{version}");
        assert!(!base_contract.response_valid(&inventory), "{version}");
    }
    inventory["result"]["game_version"] = json!("3.0.3.0");
    assert!(!c.response_valid(&inventory));

    // Verify protected contract digest stays pinned and enhanced_skill/enhanced_skills are PC3-only.
    assert_eq!(
        c.digest(),
        "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    );
    let mut equipment_add = json!({
        "protocol": 1,
        "id": "enh-add",
        "method": "runtime.equipment_add_prepare",
        "params": {
            "operation_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
            "item_id": 1, "rarity": 5, "level": 180, "plus": 0, "seed": 7
        }
    });
    assert!(base_contract.request_valid(&equipment_add));
    equipment_add["params"]["enhanced_skill"] = json!(0x0606);
    assert!(!base_contract.request_valid(&equipment_add));
    assert!(c.request_valid(&equipment_add));
    equipment_add["params"]["enhanced_skill"] = json!(65536);
    assert!(!c.request_valid(&equipment_add));
    let mut added = json!({
        "protocol": 1,
        "id": "enh-add",
        "ok": true,
        "result": {"equipment_add": {
            "operation_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
            "plan_digest": "a".repeat(64), "state": "dispatched_unverified",
            "process_id": 42, "slot_index": 7, "error": null,
            "preview": {
                "slot_index": 7, "item_id": 1, "appearance_id": 1, "quantity": 1,
                "level": 180, "level_before_forge": 180, "plus": 0,
                "familiarity": 0, "inventory_key": 0, "seed": 7, "rarity": 5,
                "effects": [], "audit": {"natural": true, "verdict": "natural", "findings": []}
            }
        }}
    });
    assert!(base_contract.response_valid(&added));
    for (state, mark) in [
        ("verified", "present"),
        ("verified", "absent"),
        ("dispatched_unverified", "unconfirmed"),
    ] {
        let mut marked = added.clone();
        marked["result"]["equipment_add"]["state"] = json!(state);
        marked["result"]["equipment_add"]["new_item_mark"] = json!(mark);
        assert!(c.response_valid(&marked));
        assert!(!base_contract.response_valid(&marked));
    }
    for invalid in [Value::Null, json!("restored"), json!(true)] {
        let mut damaged = added.clone();
        damaged["result"]["equipment_add"]["new_item_mark"] = invalid;
        assert!(!c.response_valid(&damaged));
    }
    let addition = &mut added["result"]["equipment_add"];
    addition["enhanced_skill_unverified"] = json!(true);
    addition["preview"]["enhanced_skill"] = json!(0x0606);
    addition["preview"]["set_bonus_plus"] = json!(false);
    addition["preview"]["enhanced_skill_bonus_kind"] = json!("hell_override_no_extra");
    addition["preview"]["audit"]["info"] = json!([{"code":"enhanced_skill_dead_roll"},{"code":"crucible_r5_purification_five_affixes"}]);
    assert!(!base_contract.response_valid(&added));
    assert!(c.response_valid(&added));
    let save_edit = json!({
        "protocol": 1,
        "id": "enh",
        "method": "save.prepare_character_edit",
        "params": {
            "save_id": "b".repeat(32),
            "source_sha256": "a".repeat(64),
            "equipment": [{"slot_index": 0, "patch": {"enhanced_skill": 0x91B3, "set_bonus_plus": true}}]
        }
    });
    assert!(!base_contract.request_valid(&save_edit));
    assert!(c.request_valid(&save_edit));
    let mut bad_edit = save_edit.clone();
    bad_edit["params"]["equipment"][0]["patch"]["enhanced_skill"] = json!(65536);
    assert!(!c.request_valid(&bad_edit));
    bad_edit["params"]["equipment"][0]["patch"]["enhanced_skill"] = json!(0);
    bad_edit["params"]["equipment"][0]["patch"]["set_bonus_plus"] = json!(1);
    assert!(!c.request_valid(&bad_edit));
    let rules_resp = json!({
        "protocol": 1,
        "id": "r",
        "ok": true,
        "result": {
            "item_id": 1,
            "known": true,
            "enhanced_skills": [
                {"skill": 0x91B3, "bonus_kind": "damage_50"},
                {"skill": 0xB953, "bonus_kind": "secondary_20"},
                {"skill": 0x0606, "bonus_kind": "hell_override_no_extra"}
            ]
        }
    });
    assert!(!base_contract.response_valid(&rules_resp));
    assert!(c.response_valid(&rules_resp));
    let mut bad_rules = rules_resp.clone();
    bad_rules["result"]["enhanced_skills"][0]["bonus_kind"] = json!("unknown");
    assert!(!c.response_valid(&bad_rules));
    Ok(())
}

#[test]
fn equipment_unlock_schema_accepts_jobs_without_changing_raw_digest() -> Result<(), String> {
    let mut contract =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    let request = json!({
        "protocol":1, "id":"unlock", "method":"runtime.equipment_unlock_all",
        "params":{
            "process_id":42,"creation_filetime":"133000000000000000",
            "container_sha256":"a".repeat(64),
            "operation_id":"d7987766-db02-4af1-91c8-bc3a73652f10",
            "options":{"include_bag":true,"include_storehouse":false}
        }
    });
    let mut malformed = request.clone();
    malformed["params"]["creation_filetime"] = json!(133000000000000000u64);
    let result = json!({
        "protocol":1, "id":"unlock", "ok":true,
        "result":{
            "job_id":"a".repeat(32), "kind":"runtime.equipment_unlock_all",
            "state":"completed", "sequence":2, "cancellable":false, "progress":null,
            "error":null, "result":{"equipment_unlock":{
                "state":"uncertain", "verified_unlocked":2, "remaining_locked":3,
                "first_failed_container":"storehouse","first_failed_slot":17,
                "failure_code":"write_failed","error":"fixture"
            }}
        }
    });
    let mut invalid_result = result.clone();
    invalid_result["result"]["result"]["equipment_unlock"]["first_failed_container"] =
        json!("storage");
    let mut invalid_code = result.clone();
    invalid_code["result"]["result"]["equipment_unlock"]["failure_code"] = json!("unknown");
    for pc30001 in [false, true] {
        if pc30001 {
            contract.enable_pc30001()?;
        }
        assert_eq!(
            contract.digest(),
            "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
        );
        assert!(contract.request_valid(&request));
        assert!(!contract.request_valid(&malformed));
        assert!(contract.response_valid(&result));
        assert!(!contract.response_valid(&invalid_result));
        assert!(!contract.response_valid(&invalid_code));
    }
    Ok(())
}

#[test]
fn grace_seeker_extension_preserves_raw_digest_and_validates_closed_shapes() -> Result<(), String> {
    let mut contract =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    let request = json!({
        "protocol": 1,
        "id": "grace-1",
        "method": "save.grace_search",
        "params": {
            "save_id": "a".repeat(32),
            "source_sha256": "B".repeat(64),
            "slot_index": 0,
            "target": 0,
            "replace_mask": 0
        }
    });
    let grace_result = json!({
        "grace_slot": 5,
        "sequence": [0x1b54, 0xe121],
        "cycle_start": 0,
        "targets": [0x6553, 0xae01],
        "editable_mask": 4,
        "status": "preview",
        "moves": []
    });
    let direct_response = json!({
        "protocol": 1,
        "id": "grace-1",
        "ok": true,
        "result": grace_result
    });
    let job_response = json!({
        "protocol": 1,
        "id": "grace-1",
        "ok": true,
        "result": {
            "job_id": "a".repeat(32),
            "kind": "save.grace_search",
            "state": "completed",
            "sequence": 1,
            "cancellable": false,
            "progress": null,
            "result": grace_result,
            "error": null
        }
    });
    let base_item = json!({
        "slot_index": 0, "item_id": 1, "appearance_id": 1, "quantity": 1,
        "level": 180, "level_before_forge": 180, "plus": 0,
        "familiarity": 0, "inventory_key": 0, "seed": 7, "rarity": 5,
        "effects": [], "audit": {"natural": true, "verdict": "natural", "findings": []}
    });
    let wrap_save_char = |item: Value| {
        json!({
            "protocol": 1, "id": "char", "ok": true,
            "result": {
                "job_id": "a".repeat(32),
                "kind": "save.character",
                "state": "completed",
                "sequence": 1,
                "cancellable": false,
                "progress": null,
                "error": null,
                "result": {
                    "save_id": "a".repeat(32),
                    "source_sha256": "b".repeat(64),
                    "currencies": {"amrita": 0, "gold": 0},
                    "equipment_slots": 1,
                    "equipment": [item]
                }
            }
        })
    };
    let mut with_flag = base_item.clone();
    with_flag["grace_candidate"] = json!(true);
    let mut bad_flag = base_item.clone();
    bad_flag["grace_candidate"] = json!("yes");
    let mut bad_extra = base_item.clone();
    bad_extra["unexpected"] = json!(true);

    for pc3 in [false, true] {
        if pc3 {
            contract.enable_pc30001()?;
        }
        assert_eq!(
            contract.digest(),
            "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
        );
        assert!(contract.request_valid(&request));
        for (field, invalid) in [
            ("slot_index", json!(2500)),
            ("target", json!(65536)),
            ("replace_mask", json!(128)),
            ("source_sha256", json!("not-a-hash")),
            ("extra", json!(1)),
        ] {
            let mut bad = request.clone();
            bad["params"][field] = invalid;
            assert!(!contract.request_valid(&bad), "should reject {field}");
        }
        assert!(contract.response_valid(&direct_response));
        assert!(contract.response_valid(&job_response));
        let mut bad_status = job_response.clone();
        bad_status["result"]["result"]["status"] = json!("unknown");
        assert!(!contract.response_valid(&bad_status));
        assert!(contract.response_valid(&wrap_save_char(base_item.clone())));
        assert!(contract.response_valid(&wrap_save_char(with_flag.clone())));
        assert!(!contract.response_valid(&wrap_save_char(bad_flag.clone())));
        assert!(!contract.response_valid(&wrap_save_char(bad_extra.clone())));
    }
    Ok(())
}

#[cfg(test)]
include!("../../../tools/equipment_definition_contract_cases.rs");

#[test]
fn blacksmith_graces_extension_preserves_digest() -> Result<(), String> {
    let mut contract =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    contract.enable_pc30001()?;
    assert_eq!(
        contract.digest(),
        "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    );
    let response = json!({
        "protocol": 1, "id": "rules", "ok": true,
        "result": {
            "item_id": 0x3ACE, "known": true, "rarity": 5, "level": 190,
            "hell": false, "hell_capable": true, "soul_core": false,
            "familiarity_cap": 99900, "roles": [], "innate": [],
            "set_effect": null, "graces": [], "blacksmith_graces": [0x4FA3],
            "definition_ids":{"supported":[22237,63158],"grace":[0x29af],"set":[63158],"fixed_zero":[22237]},
            "random_pool": [], "skill_pool": [], "hell_pool": [], "hell_skills": []
        }
    });
    assert!(contract.response_valid(&response));
    check_unlocked_slots(|reply| contract.response_valid(reply));
    let mut bad = response.clone();
    bad["result"]["blacksmith_graces"] = json!(["0x4fa3"]);
    assert!(!contract.response_valid(&bad));
    Ok(())
}

#[cfg(test)]
include!("../../../tools/held_scroll_contract_cases.rs");

#[test]
fn installed_held_scroll_job_envelopes() -> Result<(), String> {
    let mut contract =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    contract.enable_pc30001()?;
    check_held_scroll_jobs(|frame| contract.response_valid(frame));
    Ok(())
}

#[test]
fn affix_schema_closed_and_bound() -> Result<(), String> {
    let mut c =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    c.enable_pc30001()?;
    let request = json!({"protocol":1,"id":"a","method":"save.equipment_affix_search","params":{
        "save_id":"s","snapshot_id":"x","source_sha256":"A".repeat(64),"context_digest":"b".repeat(64),"version":"3.0.2.0","revision":1,
        "action":"search","target":"save","major":"weapon","level":180,"rarity":4,"plus":0,"difficulty":2,"hell":false,"set_plus":"any","want":[[1,2],[2]]}});
    assert!(c.request_valid(&request));
    for (field, value) in [
        ("path", json!("x")),
        ("version", json!("3.0.1.0")),
        ("want", json!([vec![1; 17]])),
        ("mode_mask", json!(8)),
        ("enhanced_skill", json!(42)),
        ("level", json!(201)),
    ] {
        let mut bad = request.clone();
        bad["params"][field] = value;
        assert!(!c.request_valid(&bad));
    }
    let mut bad = request.clone();
    bad["method"] = json!("runtime.equipment_affix_search");
    assert!(!c.request_valid(&bad));
    let mut response = json!({"protocol":1,"id":"a","ok":true,"result":{"equipment_affix":{"job_id":"j","query":request["params"],
        "progress":[0,0,0,0],"generation_context":"reward_zero_flags","termination":"exhausted","advanced":true,"cursor":null,"rows":[],"choices":[],"graces":[],
        "counts":{"scope":0,"unknown":0,"placeholders":0,"excluded":0,"unsupported":0,"blocked":0,"pending":0,"exhausted":0,"matched":0,"scanned":0,"total":0,"elapsed_ms":1}}}});
    assert!(c.response_valid(&response));
    let mut bad = response.clone();
    bad["result"]["equipment_affix"]["query"]["enhanced_skill"] = json!(42);
    assert!(!c.response_valid(&bad));
    let slots: Vec<_> = (0..7).map(|i| json!({"index":i,"effect_id":1,"value":1,"roll":0,"marker":0,"flags":0,"star":false})).collect();
    let mut projection = json!({"item_id":1,"seed":0,"level":180,"plus":0,"rarity":4,"set_bonus_plus":false,"slots":slots});
    let mut hit = projection.clone();
    hit["roles"] = json!(vec!["random"; 7]);
    hit["candidate_digest"] = json!("a".repeat(64));
    hit["quality"] = json!(0);
    response["result"]["equipment_affix"]["rows"] =
        json!([{"item_id":1,"covered":1,"empty":0,"matches":1,"hell_skills":[],"outcomes":[hit]}]);
    assert!(c.response_valid(&response));
    projection["operation_id"] = json!("cccccccc-cccc-cccc-cccc-cccccccccccc");
    projection["plan_digest"] = json!("a".repeat(64));
    projection["enhanced_skill"] = json!(0);
    let live = json!({"protocol":1,"id":"a","ok":true,"result":{"equipment_add":{
        "operation_id":projection["operation_id"],"plan_digest":projection["plan_digest"],"state":"prepared","process_id":42,"slot_index":7,"error":null,
        "preview":{"slot_index":7,"item_id":1,"appearance_id":1,"quantity":1,"level":180,"level_before_forge":180,"plus":0,"familiarity":0,"inventory_key":0,"seed":0,"rarity":4,"effects":[],"audit":{"natural":true,"verdict":"natural","findings":[]}},
        "comparison":projection}}});
    assert!(c.response_valid(&live));
    for key in ["mode_mask", "grace_mask"] {
        let mut bad = response.clone();
        bad["result"]["equipment_affix"]["rows"][0]["outcomes"][0][key] = json!(1);
        assert!(!c.response_valid(&bad));
        let mut bad = live.clone();
        bad["result"]["equipment_add"]["comparison"][key] = json!(1);
        assert!(!c.response_valid(&bad));
    }
    response["result"]["equipment_affix"]["rows"] = json!([{"item_id":1}]);
    assert!(!c.response_valid(&response));
    response["result"] = json!({"item_id":1,"seed":0,"candidate_digest":"a".repeat(64)});
    assert!(!c.response_valid(&response));
    let mut req: Value = serde_json::from_str(include_str!(
        "../../../packages/contracts/protected-request.schema.json"
    ))
    .map_err(|e| e.to_string())?;
    let mut res: Value = serde_json::from_str(include_str!(
        "../../../packages/contracts/protected-response.schema.json"
    ))
    .map_err(|e| e.to_string())?;
    let raw = include_str!("../../../packages/contracts/equipment-affix-extension.json");
    merge_editor_extension(&mut req, &mut res, raw)?;
    assert!(merge_editor_extension(&mut req, &mut res, raw).is_err());
    Ok(())
}

#[test]
fn loadout_preset_module_a_schema_closed_and_module_b_deferred() -> Result<(), String> {
    let mut c =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    c.enable_pc30001()?;
    assert_eq!(
        c.digest(),
        "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    );
    let hash = "a".repeat(64);
    let save = "b".repeat(32);
    let mut req = json!({
        "protocol": 1,
        "id": "preset-1",
        "method": "save.prepare_loadout_preset",
        "params": {
            "save_id": save,
            "source_sha256": hash,
            "review_ref": hash,
            "preset_index": 0,
            "preset_name": "Shrine 1",
            "lock_referenced_items": true
        }
    });
    assert!(c.request_valid(&req));
    req["params"]["lock_referenced_items"] = json!(false);
    assert!(!c.request_valid(&req));
    req["params"]["lock_referenced_items"] = json!(true);
    req["params"]["preset_index"] = json!(20);
    assert!(!c.request_valid(&req));
    req["params"]["preset_index"] = json!(0);
    req["params"]["preset_name"] = json!("x".repeat(33));
    assert!(!c.request_valid(&req));
    assert!(c.request_valid(&json!({
        "protocol": 1, "id": "b", "method": "save.prepare_loadout_equip",
        "params": {"save_id": save, "source_sha256": hash, "review_ref": hash}
    })));
    assert!(!c.request_valid(&json!({
        "protocol": 1, "id": "b-extra", "method": "save.prepare_loadout_equip",
        "params": {"save_id": save, "source_sha256": hash, "review_ref": hash, "lock_equipped_items": true}
    })));
    assert!(!c.request_valid(&json!({
        "protocol": 1, "id": "rt", "method": "runtime.prepare_loadout_preset", "params": {}
    })));
    assert!(!c.request_valid(&json!({
        "protocol": 1, "id": "rt2", "method": "runtime.prepare_loadout_equip", "params": {}
    })));
    Ok(())
}

#[cfg(test)]
fn check_clan_semantics(valid: impl Fn(&Value) -> bool) {
    let mut frame = json!({"protocol":1,"id":"clans","ok":true,"result":{"player_resources":{
        "process_id":42,"process_birth":"77","snapshot_id":"a".repeat(64),"experimental":true,
        "ingot_owned":false,"ingot_ownership_state":"unavailable","ingot_ownership_reason":null,
        "ingot":"0","ingot_max":"9999999999999","fragments":"0","fragments_max":"999999999",
        "glory":"0","glory_max":"2000000000","glory_editable":false,
        "current_clan_id":7,"clans":[],"modules":{
            "ingot":{"status":"not_requested"},"fragments":{"status":"not_requested"},
            "glory":{"status":"not_requested"},
            "clans":{"status":"available","snapshot_id":"a".repeat(64),"current_clan_id":7,
                "current_clan_state":"synced","clock_reason":null,"clans":[]}
        }
    }}});
    let row = json!({"clan_id":7,"rank":1,"stored":"999","tenure":"1",
        "editable":true,"read_only_reason":null});
    let blocked = json!({"clan_id":7,"rank":null,"stored":"999","tenure":null,
        "editable":false,"read_only_reason":"tenure_clock_unavailable"});
    let mut check = |state: &str, rows: Value, accepted: bool| {
        let clans = &mut frame["result"]["player_resources"]["modules"]["clans"];
        clans["current_clan_state"] = json!(state);
        clans["clock_reason"] = if state == "tenure_clock_unavailable" {
            json!("clock_pointer_invalid")
        } else {
            Value::Null
        };
        clans["clans"] = rows;
        assert_eq!(valid(&frame), accepted, "{state}");
    };
    check("synced", json!([row]), true);
    check("synced", json!([]), false);
    check("record_missing", json!([]), true);
    check("record_missing", json!([row]), false);
    check("synced", json!([row, row]), false);
    check("tenure_clock_unavailable", json!([blocked]), true);
    let mut wrong = blocked;
    wrong["clan_id"] = json!(3);
    check("tenure_clock_unavailable", json!([wrong]), false);
    for (key, value) in [
        ("rank", json!(0)),
        ("stored", json!(u64::MAX.to_string())),
        ("stored", json!("18446744073709551616")),
    ] {
        let mut wrong = row.clone();
        wrong[key] = value;
        check("synced", json!([wrong]), false);
    }
}

#[test]
fn protected_job_state_and_variant_are_bound_in_both_profiles() -> Result<(), String> {
    for installed in [false, true] {
        let mut contract = Contract::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"),
        )?;
        if installed {
            contract.enable_pc30001()?;
        }
        let valid = |frame: &Value| contract.response_valid(frame);
        let mut frame = json!({"protocol":1,"id":"q","ok":true,"result":{
            "job_id":"a".repeat(32),"kind":"save.discover","state":"running","sequence":1,
            "cancellable":true,"progress":null,"result":null,"error":null
        }});
        let error = json!({"code":"OPERATION_FAILED","message":"fixture"});
        let result = json!({"saves":[]});
        for state in ["running", "cancel_requested"] {
            frame["result"]["state"] = json!(state);
            assert!(valid(&frame));
            frame["result"]["error"] = error.clone();
            assert!(!valid(&frame));
            frame["result"]["error"] = Value::Null;
            frame["result"]["result"] = result.clone();
            assert!(!valid(&frame));
            frame["result"]["result"] = Value::Null;
        }
        frame["result"]["state"] = json!("failed");
        assert!(!valid(&frame));
        frame["result"]["error"] = error;
        assert!(valid(&frame));
        frame["result"]["result"] = result;
        assert!(!valid(&frame));
        frame["result"]["state"] = json!("completed");
        assert!(!valid(&frame));
        frame["result"]["error"] = Value::Null;
        assert!(valid(&frame));
        frame["result"]["result"] = json!({"cache_json":"private"});
        assert!(!valid(&frame));
        frame["result"]["kind"] = json!("runtime.player_edit");
        assert!(!valid(&frame));
        frame["result"]["result"] = json!({"player_edit":{"operation_id":null,"state":"rejected",
            "field":null,"clan_id":0,"before":null,"after":null,"error":null}});
        assert!(!valid(&frame));
        frame["result"]["kind"] = json!("runtime.player_recover");
        assert!(!valid(&frame));
        let id = "11111111-1111-4111-8111-111111111111";
        let discovery = frame["result"]["result"].clone();
        let mut status = json!({"protocol":1,"id":"s","ok":true,"result":discovery});
        assert!(valid(&status));
        status["result"]["player_edit"]["operation_id"] = json!(id);
        for state in [
            "verified",
            "rejected",
            "expired",
            "uncertain",
            "not_applied",
        ] {
            status["result"]["player_edit"]["state"] = json!(state);
            assert_eq!(valid(&status), matches!(state, "uncertain" | "not_applied"));
            frame["result"]["result"] = status["result"].clone();
            assert_eq!(valid(&frame), state == "not_applied");
        }
        for error in ["PLAYER_RESOURCE_SNAPSHOT_STALE", "PLAYER_RESOURCE_CANARY"] {
            status["result"]["player_edit"]["error"] = json!(error);
            frame["result"]["result"] = status["result"].clone();
            assert_eq!(valid(&status), error == "PLAYER_RESOURCE_SNAPSHOT_STALE");
            assert_eq!(valid(&frame), error == "PLAYER_RESOURCE_SNAPSHOT_STALE");
        }
        status["result"]["player_edit"]["error"] = json!("PLAYER_RESOURCE_SNAPSHOT_STALE");
        frame["result"]["kind"] = json!("runtime.player_edit");
        frame["result"]["result"] = status["result"].clone();
        assert!(!valid(&frame));
        status["result"]["player_edit"]["state"] = json!("uncertain");
        assert!(!valid(&status));
        let refusal = json!({"player_edit":{"operation_id":id,"state":"rejected",
            "field":"glory","clan_id":0,"before":"5","after":"7",
            "error":"PLAYER_RESOURCE_SNAPSHOT_STALE"}});
        status["result"] = refusal.clone();
        assert!(valid(&status));
        frame["result"]["result"] = refusal;
        assert!(valid(&frame));
        frame["result"]["kind"] = json!("runtime.player_recover");
        assert!(valid(&frame));
        frame["result"]["kind"] = json!("runtime.prestige_edit");
        assert!(!valid(&frame));

        for (method, kind) in [
            ("save.prepare_edit", "edit"),
            ("save.prepare_delete", "delete"),
            ("save.prepare_install", "install"),
            ("save.prepare_install_many", "install_many"),
            ("save.prepare_restore", "restore"),
            ("save.prepare_resign", "resign"),
            ("save.prepare_character_edit", "edit"),
            ("save.prepare_equipment_batch", "edit"),
            ("save.prepare_equipment_unlock_all", "edit"),
        ] {
            frame["result"]["kind"] = json!(method);
            frame["result"]["result"] = json!({
                "plan_id":"a".repeat(32),"save_id":"b".repeat(32),"kind":kind,
                "source_sha256":"c".repeat(64),"expires_in_seconds":30,"preview":{}
            });
            assert!(valid(&frame), "{method} must accept {kind}");
            frame["result"]["result"]["kind"] = if kind == "restore" {
                json!("delete")
            } else {
                json!("restore")
            };
            assert!(!valid(&frame), "{method} accepted a swapped plan");
        }
        check_clan_semantics(valid);
    }
    Ok(())
}

#[test]
fn backup_jobs_require_a_known_retention_status() -> Result<(), String> {
    let mut response: Value = serde_json::from_slice(include_bytes!(
        "../../../packages/contracts/protected-response.schema.json"
    ))
    .map_err(|e| e.to_string())?;
    bind_protected_jobs(&mut response)?;
    let validator = jsonschema::validator_for(&json!({
        "definitions":response["definitions"],
        "$ref":"#/definitions/ProtectedJob"
    }))
    .map_err(|e| e.to_string())?;
    for kind in ["save.backups", "save.recycle_backups"] {
        let mut job = json!({"job_id":"1".repeat(32),"kind":kind,"sequence":2,
            "state":"completed","error":null,"progress":null,"cancellable":false,
            "result":{"backups":[{"backup_id":"fixture","timestamp":"1","action":"test",
                "manifest_schema":"fixture","file_count":1}]}});
        assert!(!validator.is_valid(&job));
        for state in ["ready", "required", "unverified", "unknown", ""] {
            job["result"]["backups"][0]["recycle_status"] = json!(state);
            assert_eq!(
                validator.is_valid(&job),
                matches!(state, "ready" | "required" | "unverified"),
                "{kind} {state}"
            );
        }
    }
    Ok(())
}

#[test]
fn partitioned_job_results_reuse_the_frozen_save_plan() -> Result<(), String> {
    let mut request = json!({"oneOf":[]});
    let mut response: Value = serde_json::from_slice(include_bytes!(
        "../../../packages/contracts/protected-response.schema.json"
    ))
    .map_err(|e| e.to_string())?;
    let extension = json!({"requests":[],"definitions":{"OnlyJob":{"type":"object"}},
        "direct_results":[],"job_kinds":["save.fixture","save.other","save.more"],
        "job_results":{"save.fixture":"SavePlan","save.other":"OnlyJob","save.more":"OnlyJob"}});
    merge_editor_extension(&mut request, &mut response, &extension.to_string())?;
    let variants = response["definitions"]["ProtectedJob"]["properties"]["result"]["anyOf"]
        .as_array()
        .ok_or("missing variants")?;
    for name in ["SavePlan", "OnlyJob"] {
        let target = format!("#/definitions/{name}");
        assert_eq!(
            variants
                .iter()
                .filter(|item| item["$ref"] == target)
                .count(),
            1
        );
    }
    assert!(!response["oneOf"][0]["properties"]["result"]["anyOf"]
        .to_string()
        .contains("OnlyJob"));
    Ok(())
}

#[test]
fn encounter_is_an_installed_only_closed_request() -> Result<(), String> {
    let mut c =
        Contract::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"))?;
    let mut q = json!({"protocol":1,"id":"challenge","method":"runtime.start_override","params":{"profile":{
        "seed":0xdead_beefu32,"enemy_keys":[],"terrain_value":null,"special_rule_keys":null,
        "challenge_capacity":null,"encounter":{"version":1,"revision":2,"difficulty":4,
        "waves":vec![vec![0x41a50;5];5],"all_wraith":true,"spawn_interval":180,"skip_wait":true,"recommended_level":3950,"enemy_levels":vec![300000;25],"growth":"full"}}}});
    assert!(!c.request_valid(&q));
    c.enable_pc30001()?;
    assert!(c.request_valid(&q));
    let mut mixed = q.clone();
    let roster = &mut mixed["params"]["profile"]["encounter"];
    roster["waves"] = json!([[747770, 747770], [268880]]);
    roster["enemy_levels"] = json!([null, 1, 1000000]);
    assert!(c.request_valid(&mixed));
    for (name, v) in [
        ("version", json!(2)),
        ("difficulty", json!(5)),
        ("revision", json!(0)),
        ("waves", json!([[]])),
        ("waves", json!([[0]])),
        ("waves", json!([[4294967296u64]])),
        ("waves", json!(vec![vec![1; 6]])),
        ("waves", json!(vec![vec![1]; 6])),
        ("recommended_level", json!(2349)),
        ("recommended_level", json!(3951)),
        ("enemy_level", json!(300000)),
        ("enemy_levels", json!([1000001])),
        ("enemy_levels", json!(0)),
        ("enemy_levels", json!([0])),
        ("enemy_levels", json!(vec![1; 26])),
        ("enemy_levels", json!(["38106"])),
        ("growth", json!("other")),
        ("all_wraith", json!(1)),
        ("skip_wait", json!(1)),
        ("spawn_interval", json!(59)),
        ("terrain", json!(0)),
        ("role", json!(5)),
        ("address", json!(12)),
    ] {
        let mut bad = q.clone();
        bad["params"]["profile"]["encounter"][name] = v;
        assert!(!c.request_valid(&bad), "{name}");
    }
    let Some(obj) = q["params"]["profile"]["encounter"].as_object_mut() else {
        return Err("missing fixture".into());
    };
    obj.remove("waves");
    assert!(!c.request_valid(&q));
    q["params"]["profile"]["encounter"] =
        json!({"version":1,"revision":1,"difficulty":3,"recommended_level":2351});
    assert!(c.request_valid(&q));
    let mut missing_waves = q.clone();
    missing_waves["params"]["profile"]["encounter"]["enemy_levels"] = json!([300000]);
    assert!(!c.request_valid(&missing_waves));
    q["params"]["profile"]["encounter"] = json!({"version":1,"revision":1,"difficulty":3});
    assert!(!c.request_valid(&q));
    Ok(())
}
