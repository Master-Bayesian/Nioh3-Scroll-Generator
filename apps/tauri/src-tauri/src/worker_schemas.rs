//! Installed-only additions to the worker contracts. The byte digest always
//! identifies the unmodified files shared with the workers.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn extend_live_receipts(response: &mut Value) -> Result<(), String> {
    let states: Value = serde_json::from_str(include_str!(
        "../../../../packages/contracts/live-add-outcomes.json"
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
    let affix = include_str!("../../../../packages/contracts/equipment-affix-extension.json");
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
        include_str!("../../../../packages/contracts/player-editor-extension.json"),
        include_str!("../../../../packages/contracts/equipment-batch-extension.json"),
        include_str!("../../../../packages/contracts/grace-seeker-extension.json"),
        include_str!("../../../../packages/contracts/soul-core-extension.json"),
        include_str!("../../../../packages/contracts/scroll-route-extension.json"),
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

pub(super) struct ResponseSchema(jsonschema::Validator);

impl ResponseSchema {
    pub(super) fn is_valid(&self, frame: &Value) -> bool {
        self.0.is_valid(frame) && valid_player_response(frame)
    }
}

pub(super) struct Schemas {
    pub request: jsonschema::Validator,
    pub response: ResponseSchema,
    pub digest: String,
}
pub(super) fn compile_schemas(
    role: &str,
    request_bytes: &[u8],
    response_bytes: &[u8],
    pc30001: bool,
) -> Result<Schemas, String> {
    let mut digest = Sha256::new();
    digest.update(request_bytes);
    digest.update(response_bytes);
    let digest = format!("{:x}", digest.finalize());
    if matches!(role, "save" | "runtime")
        && digest != "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    {
        return Err("Protected schema digest mismatch before editor extensions".into());
    }
    let parse = |bytes: &[u8]| serde_json::from_slice::<Value>(bytes).map_err(|e| e.to_string());
    let mut request = parse(request_bytes)?;
    let mut response = parse(response_bytes)?;
    if matches!(role, "save" | "runtime") {
        extend_live_receipts(&mut response)?;
        extend_equipment_unlock(&mut request, &mut response)?;
        extend_player_editor(&mut request, &mut response)?;
        extend_skill_capacity(&mut request, &mut response)?;
        let ids = json!({"type":"array","maxItems":65536,"items":{"type":"integer","minimum":0,"maximum":65535}});
        response["definitions"]["EquipmentRules"]["properties"]["definition_ids"] = json!({
            "type":"object","additionalProperties":false,"required":["supported","grace","set","fixed_zero"],
            "properties":{"supported":ids,"grace":ids,"set":ids,"fixed_zero":ids}
        });
    }
    if pc30001 {
        match role {
            "offline_search" => extend_search(&mut request, &mut response)?,
            "save" | "runtime" => {
                extend_protected(&mut request, &mut response)?;
                merge_editor_extension(
                    &mut request,
                    &mut response,
                    include_str!("../../../../packages/contracts/loadout-extension.json"),
                )?;
            }
            _ => return Err("INVALID_ROLE".into()),
        }
    }
    if matches!(role, "save" | "runtime") {
        extend_affix(&mut request, &mut response)?;
        bind_protected_jobs(&mut response)?;
    }
    let compile = |v: &Value| jsonschema::validator_for(v).map_err(|e| e.to_string());
    Ok(Schemas {
        request: compile(&request)?,
        response: ResponseSchema(compile(&response)?),
        digest,
    })
}

// Mirror nioh3-protected's Contract::enable_pc30001.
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

fn extend_protected(request: &mut Value, response: &mut Value) -> Result<(), String> {
    extend(request);
    extend(response);
    merge_editor_extension(
        request,
        response,
        include_str!("../../../../packages/contracts/equipment-selection-extension.json"),
    )?;
    let phase = &mut response["definitions"]["AuditPhaseResult"]["properties"];
    phase["history_dependent"] = json!({"type":"boolean"});
    phase["context_note"] = json!({"type":"string","minLength":1,"maxLength":128});
    response["definitions"]["InventorySnapshot"]["properties"]["game_version"] =
        json!({"enum":["2.0.2.0","3.0.1.0","3.0.2.0","3.1.1.0"]});
    let variants = request["oneOf"]
        .as_array_mut()
        .ok_or("missing request variants")?;
    for variant in variants.iter_mut() {
        if variant["properties"]["method"]["const"]
            .as_str()
            .is_some_and(|m| {
                m.strip_prefix("runtime.")
                    .is_some_and(|q| QUERIES.contains(&q))
            })
        {
            let fields = &mut variant["properties"]["params"]["properties"];
            if fields.get("level").is_some() {
                fields["level"]["maximum"] = json!(200);
            }
        }
    }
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

    Ok(())
}

#[test]
fn pc3_protected_schemas_preserve_base_digest() -> Result<(), String> {
    let request = include_bytes!("../../../../packages/contracts/protected-request.schema.json");
    let response = include_bytes!("../../../../packages/contracts/protected-response.schema.json");
    let legacy = compile_schemas("runtime", request, response, false)?;
    let installed = compile_schemas("runtime", request, response, true)?;
    let mut batch = json!({"protocol":1,"id":"batch","ok":true,"result":{"live_batch":{
        "batch_id":"20000000-0000-4000-8000-000000000002", "plan_digest":"a".repeat(64),
        "state":"partial","count":3,"verified_count":1,
        "child_operation_ids":["20000000-0000-4000-8000-000000000001"],
        "item_states":["verified","not_started","not_started"]
    }}});
    assert!(legacy.response.is_valid(&batch) && installed.response.is_valid(&batch));
    for bad in [
        json!(["executed"]),
        json!([]),
        json!(vec!["unresolved"; 201]),
    ] {
        batch["result"]["live_batch"]["item_states"] = bad;
        assert!(!legacy.response.is_valid(&batch) && !installed.response.is_valid(&batch));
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
        assert!(legacy.response.is_valid(&child) && installed.response.is_valid(&child));
    }
    child["result"]["live_add"]["state"] = json!("unknown");
    assert!(!legacy.response.is_valid(&child) && !installed.response.is_valid(&child));
    assert_eq!(installed.digest, legacy.digest);
    let mut challenge = json!({"protocol":1,"id":"challenge","method":"runtime.start_override","params":{"profile":{
        "seed":42,"revision":2,"enemy_keys":[],"terrain_value":null,"special_rule_keys":null,
        "challenge_capacity":null,"encounter":{"version":1,"revision":2,"difficulty":4,
        "waves":vec![vec![0x41a50;5];5],"all_wraith":true,"recommended_level":3950}}}});
    assert!(!legacy.request.is_valid(&challenge));
    assert!(installed.request.is_valid(&challenge));
    let mut mixed = challenge.clone();
    mixed["params"]["profile"]["encounter"]["waves"] = json!([[747770, 747770], [268880]]);
    mixed["params"]["profile"]["encounter"]["enemy_levels"] = json!([300000, null, 1]);
    mixed["params"]["profile"]["encounter"]["growth"] = json!("full");
    assert!(installed.request.is_valid(&mixed));
    assert!(!legacy.request.is_valid(&mixed));
    mixed["params"]["profile"]["encounter"]["enemy_levels"] = json!([300000, null, 0]);
    assert!(!installed.request.is_valid(&mixed));
    challenge["params"]["profile"]["encounter"]["waves"] = json!([[1, 2, 3, 4, 5, 6]]);
    assert!(!installed.request.is_valid(&challenge));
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
    assert!(legacy.response.is_valid(&inventory));
    assert!(installed.response.is_valid(&inventory));
    for version in ["3.0.1.0", "3.0.2.0", "3.1.1.0"] {
        inventory["result"]["game_version"] = json!(version);
        assert!(installed.response.is_valid(&inventory), "{version}");
        assert!(!legacy.response.is_valid(&inventory), "{version}");
    }
    inventory["result"]["game_version"] = json!("3.0.3.0");
    assert!(!installed.response.is_valid(&inventory));
    assert_eq!(
        installed.digest,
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
    assert!(legacy.request.is_valid(&equipment_add));
    equipment_add["params"]["enhanced_skill"] = json!(0x0606);
    assert!(!legacy.request.is_valid(&equipment_add));
    assert!(installed.request.is_valid(&equipment_add));
    equipment_add["params"]["enhanced_skill"] = json!(65536);
    assert!(!installed.request.is_valid(&equipment_add));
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
    assert!(legacy.response.is_valid(&added));
    let addition = &mut added["result"]["equipment_add"];
    addition["enhanced_skill_unverified"] = json!(true);
    addition["preview"]["enhanced_skill"] = json!(0x0606);
    addition["preview"]["set_bonus_plus"] = json!(false);
    addition["preview"]["enhanced_skill_bonus_kind"] = json!("hell_override_no_extra");
    addition["preview"]["audit"]["info"] = json!([{"code":"enhanced_skill_dead_roll"},{"code":"crucible_r5_purification_five_affixes"}]);
    assert!(!legacy.response.is_valid(&added));
    assert!(installed.response.is_valid(&added));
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
    assert!(!legacy.request.is_valid(&save_edit));
    assert!(installed.request.is_valid(&save_edit));
    let rules_resp = json!({
        "protocol": 1,
        "id": "r",
        "ok": true,
        "result": {
            "item_id": 1,
            "known": true,
            "enhanced_skills": [
                {"skill": 0x91B3, "bonus_kind": "damage_50"},
                {"skill": 0x0606, "bonus_kind": "hell_override_no_extra"}
            ]
        }
    });
    assert!(!legacy.response.is_valid(&rules_resp));
    assert!(installed.response.is_valid(&rules_resp));
    Ok(())
}

#[test]
fn installed_star_search_schema_preserves_raw_digest() -> Result<(), String> {
    let requests = include_bytes!("../../../../packages/contracts/request.schema.json");
    let responses = include_bytes!("../../../../packages/contracts/response.schema.json");
    let legacy = compile_schemas("offline_search", requests, responses, false)?;
    let installed = compile_schemas("offline_search", requests, responses, true)?;
    assert_eq!(installed.digest, legacy.digest);
    assert_eq!(
        installed.digest,
        "ae7004f6211869ca41e663c497b07344ff95d3b916d2687ae7d8e0f8ee046adb"
    );
    let query = json!({
        "playthrough": 3, "rarity": 4, "level": 180,
        "primary_effect_ids": [], "required_secondary_ids": [], "required_secondary_id_groups": [],
        "grace_effect_id": null, "minimum_roll_percent_by_effect_id": [],
        "auxiliary": {
            "required_terrain_effect_keys": [], "required_terrain_effect_key_groups": [],
            "required_special_rule_keys": [], "required_special_rule_key_groups": [],
            "required_enemy_lookup_keys": [], "required_enemy_lookup_key_groups": []
        }
    });
    for method in ["search.start", "search.feasibility"] {
        let params = if method == "search.start" {
            json!({"query":query,"context_digest":"a".repeat(64),"result_count":1,
                   "page_trials":65536,"job_trials":65536,"allow_cpu_fallback":true,"resume_token":null})
        } else {
            json!({"query":query})
        };
        let envelope = json!({"protocol":1,"id":"star","method":method,"params":params});
        assert!(installed.request.is_valid(&envelope), "{envelope}");
        assert!(legacy.request.is_valid(&envelope), "{envelope}");
        for value in [
            json!(true),
            json!(false),
            Value::Null,
            json!(0),
            json!("true"),
        ] {
            let mut frame = envelope.clone();
            frame["params"]["query"]["require_star_effect"] = value.clone();
            assert_eq!(
                installed.request.is_valid(&frame),
                value.is_boolean(),
                "{frame}"
            );
            assert!(!legacy.request.is_valid(&frame), "{frame}");
        }
        let mut choice = envelope.clone();
        choice["params"]["query"]["masterpiece_grace_ids"] = json!([20120]);
        assert!(installed.request.is_valid(&choice));
        assert!(!legacy.request.is_valid(&choice));
        for invalid in [json!(1), json!([0]), json!([65536]), json!([20120, 20120])] {
            choice["params"]["query"]["masterpiece_grace_ids"] = invalid;
            assert!(!installed.request.is_valid(&choice));
        }
        let mut frame = envelope;
        frame["params"]["require_star_effect"] = json!(true);
        assert!(!installed.request.is_valid(&frame), "{frame}");
    }
    for (method, params) in [
        (
            "candidate.preview",
            json!({"seed":42,"playthrough":3,"rarity":4,"level":180}),
        ),
        (
            "search.catalog",
            json!({"playthrough":3,"rarity":4,"locale":"en-US"}),
        ),
    ] {
        let mut frame = json!({"protocol":1,"id":"star","method":method,"params":params});
        assert!(installed.request.is_valid(&frame), "{frame}");
        frame["params"]["require_star_effect"] = json!(true);
        assert!(!installed.request.is_valid(&frame), "{frame}");
    }
    let mut handshake = json!({"protocol":1,"id":"star","ok":true,"result":{
        "protocol":1,"role":"offline_search","contract_digest":installed.digest,
        "context":{"product_version":"test","game_profile":"test","game_file_version":"3.0.2.0",
            "versioned_resource_dir":"test","bundle_digest":"test","versioned_digest":"test",
            "resources_digest":"test","algorithm_version":"test","policy_version":"test",
            "context_digest":"test","legacy_context_digest":"test","production_authority":true,
            "seed_accelerator_abi":null,"seed_accelerator_build_id":null},
        "capabilities":{"playthroughs":[1,2,3,4,5],"rarities":[3,4,5],"cuda_pivot_and_auxiliary":false,
            "directcompute_effect_filter":false,"cpu_exact_replay":true,"bulk_cpu_requires_opt_in":true,
            "save_write":false,"runtime_calls":false}
    }});
    assert!(installed.response.is_valid(&handshake));
    handshake["result"]["capabilities"]["star_effect_filter"] = json!(true);
    assert!(installed.response.is_valid(&handshake));
    assert!(!legacy.response.is_valid(&handshake));
    handshake["result"]["capabilities"]["star_effect_filter"] = json!("true");
    assert!(!installed.response.is_valid(&handshake));

    let mut catalog = json!({"protocol":1,"id":"catalog","ok":true,"result":{
        "context_digest":"a".repeat(64),"record_type":0xd523,"revision":2,"mode_mask":4,
        "ordinary_effects":[{"effect_id":0x5a80,"name":"Path of the Demon","allowed_positions":[2],
            "raw_rarity_tier":5,"journey_start":1,"display_tier":"unknown"}],
        "grace_effects":[],
        "masterpiece_graces":[
            {"effect_id":20120,"name":"Grace A","raw_rarity_tier":5,"journey_start":1,"display_tier":"unknown"},
            {"effect_id":20121,"name":"Grace B","raw_rarity_tier":null,"journey_start":null,"display_tier":"unknown"}
        ],
        "grace_roster":[{"effect_id":0xedde,"name":"Grace of Atago Gongen","raw_rarity_tier":null,
            "journey_start":null,"display_tier":"unknown","profiles":[{"record_type":0xdd82,"mode_mask":1,"rarity":5}]}],
        "recommended_level":{"minimum_internal_level":1,"maximum_internal_level":200,
            "minimum_displayed_level":1,"maximum_displayed_level":350,
            "selection_policy":"lowest_canonical_internal_level","evidence":"captured_native_curve_prediction"}
    }});
    assert!(installed.response.is_valid(&catalog), "{catalog}");
    assert!(!legacy.response.is_valid(&catalog));
    let mut bad_tier = catalog.clone();
    bad_tier["result"]["masterpiece_graces"][0]["display_tier"] = json!("common");
    assert!(!installed.response.is_valid(&bad_tier));
    let mut extra_field = catalog.clone();
    extra_field["result"]["masterpiece_graces"][0]["unexpected"] = json!(true);
    assert!(!installed.response.is_valid(&extra_field));
    let mut bad_journey = catalog.clone();
    bad_journey["result"]["masterpiece_graces"][0]["journey_start"] = json!(2);
    assert!(!installed.response.is_valid(&bad_journey));
    let mut legacy_no_grace = catalog.clone();
    legacy_no_grace["result"]
        .as_object_mut()
        .unwrap()
        .remove("grace_roster");
    legacy_no_grace["result"]["ordinary_effects"] = json!([]);
    assert!(!legacy.response.is_valid(&legacy_no_grace));
    catalog["result"]["ordinary_effects"][0]["allowed_positions"] = json!([0]);
    assert!(!installed.response.is_valid(&catalog));

    let effect = |slot: u32, effect_id: u32, metadata: u32, tail_1: u32, roll_percent: Value| {
        json!({
            "slot": slot,
            "effect_id": effect_id,
            "value": 100,
            "metadata": metadata,
            "prefix": 1,
            "tail_0": 0,
            "tail_1": tail_1,
            "roll_percent": roll_percent
        })
    };
    let upgrade_effects: Vec<Value> = (1..=7)
        .map(|slot| {
            let metadata = if slot == 1 {
                0x40050
            } else if slot == 7 {
                0x820000
            } else {
                0x50
            };
            let tail_1 = if slot == 2 { 0x8000 } else { 0 };
            let roll = if slot == 7 { Value::Null } else { json!(80) };
            effect(slot, 1000 + slot, metadata, tail_1, roll)
        })
        .collect();
    let candidate = json!({
        "candidate_id": "a".repeat(64),
        "context_digest": "b".repeat(64),
        "seed": 1070826639u32,
        "playthrough": 5,
        "rarity": 4,
        "record_stage": "effect_sequence_only",
        "revision": 2,
        "record_type": 0xd523,
        "mode_mask": 4,
        "installable": true,
        "install_blocker": null,
        "effects": upgrade_effects[..6],
        "stage_one_effects": upgrade_effects[..5],
        "masterpiece_grace_id": 20120,
        "masterpiece_upgrade": {
            "finishing_attempts": 3,
            "painting_attempts": 12,
            "painting_slot": 6,
            "effects": upgrade_effects
        },
        "auxiliary": {
            "terrain": {"value": 1, "display_effect_keys": []},
            "enemy_groups": [],
            "special_rules": [],
            "mode": 1,
            "selector": 0,
            "descriptor_flags": [false, false, false]
        },
        "enemy_states": null,
        "cursor": null,
        "evidence": "bounded_installed_replay",
        "installation_available": true,
        "initial_challenge_capacity": 5
    });
    let transfer = json!({
        "candidate_id": "a".repeat(64),
        "context_digest": "b".repeat(64),
        "level": 200,
        "seed": 1070826639u32,
        "playthrough": 5,
        "rarity": 4,
        "record_stage": "effect_sequence_only",
        "revision": 2,
        "record_type": 0xd523,
        "mode_mask": 4,
        "installable": true,
        "record_hex": "",
        "installation_record_hex": null,
        "effects": upgrade_effects[..6],
        "stage_one_effects": upgrade_effects[..5]
    });
    let preview = json!({"protocol":1,"id":"mp-preview","ok":true,"result":{
        "candidate": candidate,
        "transfer": transfer
    }});
    let job_snapshot = json!({"protocol":1,"id":"mp-job","ok":true,"result":{
        "job_id": "c".repeat(32),
        "state": "completed",
        "sequence": 2,
        "query_digest": "d".repeat(64),
        "context_digest": "b".repeat(64),
        "cursor": 10,
        "start_cursor": 0,
        "candidates": [candidate],
        "progress": null,
        "stop_reason": "result_limit",
        "error": null,
        "resume_token": null,
        "elapsed_ms": 5
    }});
    assert!(installed.response.is_valid(&preview), "{preview}");
    assert!(!legacy.response.is_valid(&preview));
    assert!(installed.response.is_valid(&job_snapshot), "{job_snapshot}");
    assert!(!legacy.response.is_valid(&job_snapshot));
    let mut simulation = preview.clone();
    simulation["result"]["candidate"]["forecast_record"] = json!("ab".repeat(232));
    assert!(installed.response.is_valid(&simulation));
    simulation["result"]["candidate"]["forecast_record"] = json!("ab".repeat(231));
    assert!(!installed.response.is_valid(&simulation));
    let mut bad_transfer = preview.clone();
    bad_transfer["result"]["transfer"]["forecast_record"] = json!("ab".repeat(232));
    assert!(!installed.response.is_valid(&bad_transfer));
    let mut bad_job = job_snapshot.clone();
    bad_job["result"]["candidates"][0]["forecast_record"] = json!("ab".repeat(232));
    assert!(!installed.response.is_valid(&bad_job));
    let mut projected = job_snapshot.clone();
    let selected = &mut projected["result"]["candidates"][0];
    selected["search_stage"] = json!("finishing_touches");
    selected["masterpiece_upgrade"]["finishing_effects"] = json!(upgrade_effects[..6]);
    assert!(installed.response.is_valid(&projected));
    assert!(!legacy.response.is_valid(&projected));
    projected["result"]["candidates"][0]["masterpiece_upgrade"]["finishing_effects"] =
        json!(upgrade_effects);
    assert!(!installed.response.is_valid(&projected));
    let mut fresh = preview.clone();
    let direct = &mut fresh["result"]["candidate"];
    direct
        .as_object_mut()
        .unwrap()
        .remove("masterpiece_upgrade");
    direct
        .as_object_mut()
        .unwrap()
        .remove("masterpiece_grace_id");
    direct["rarity"] = json!(5);
    direct["first_clear"] = json!({"replacement_slot":3,"effects":upgrade_effects[..6]});
    direct["search_stage"] = json!("first_clear");
    assert!(installed.response.is_valid(&fresh));
    assert!(!legacy.response.is_valid(&fresh));
    for slot in [0, 1, 7] {
        let mut invalid = fresh.clone();
        invalid["result"]["candidate"]["first_clear"]["replacement_slot"] = json!(slot);
        assert!(!installed.response.is_valid(&invalid));
    }
    let mut unknown = fresh.clone();
    unknown["result"]["candidate"]["search_stage"] = json!("other");
    assert!(!installed.response.is_valid(&unknown));
    fresh["result"]["transfer"]["first_clear"] =
        json!({"replacement_slot":3,"effects":upgrade_effects[..6]});
    assert!(!installed.response.is_valid(&fresh));
    let mut bad_count = job_snapshot.clone();
    bad_count["result"]["candidates"][0]["masterpiece_upgrade"]["effects"] =
        json!(upgrade_effects[..6]);
    assert!(!installed.response.is_valid(&bad_count));
    let mut bad_slot = preview.clone();
    bad_slot["result"]["candidate"]["masterpiece_upgrade"]["painting_slot"] = json!(8);
    assert!(!installed.response.is_valid(&bad_slot));
    bad_slot["result"]["candidate"]["masterpiece_upgrade"]["painting_slot"] = json!(0);
    assert!(!installed.response.is_valid(&bad_slot));
    let mut extra_upgrade = preview.clone();
    extra_upgrade["result"]["candidate"]["masterpiece_upgrade"]["extra"] = json!(1);
    assert!(!installed.response.is_valid(&extra_upgrade));

    Ok(())
}

#[test]
fn installed_search_worker_catalog_and_masterpiece_preview_match_schema() -> Result<(), String> {
    use crate::pc30001_test_input::{game, input};
    use std::io::{Read, Write};
    use std::path::Path;
    use std::process::{Command, Stdio};

    let (Some(game), Some(worker)) = (game(), input("NIOH3_RUST_SEARCH_WORKER", None)) else {
        return Ok(());
    };
    let requests = include_bytes!("../../../../packages/contracts/request.schema.json");
    let responses = include_bytes!("../../../../packages/contracts/response.schema.json");
    let schemas = compile_schemas("offline_search", requests, responses, true)?;
    use crate::game_version::{FileVersionReader, WindowsFileVersionReader};
    let version = WindowsFileVersionReader.read(&game).unwrap().dotted();
    let mut child = Command::new(worker)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."))
        .env("NIOH3_PC30001_EXECUTABLE", &game)
        .args([
            "--dev-preview-only",
            "--game-file-version",
            &version,
            "--data-root",
            "data",
            "--contract-dir",
            "packages/contracts",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let mut stdin = child.stdin.take().ok_or("missing worker stdin")?;
    let mut stdout = child.stdout.take().ok_or("missing worker stdout")?;
    let mut send = |method: &str, params: Value| -> Result<Value, String> {
        let frame =
            json!({"protocol": 1, "id": "schema-smoke", "method": method, "params": params});
        assert!(schemas.request.is_valid(&frame), "{method}: {params}");
        let bytes = serde_json::to_vec(&frame).map_err(|error| error.to_string())?;
        stdin
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .map_err(|error| error.to_string())?;
        stdin.write_all(&bytes).map_err(|error| error.to_string())?;
        let mut size = [0u8; 4];
        stdout
            .read_exact(&mut size)
            .map_err(|error| error.to_string())?;
        let mut buf = vec![0u8; u32::from_le_bytes(size) as usize];
        stdout
            .read_exact(&mut buf)
            .map_err(|error| error.to_string())?;
        let reply: Value = serde_json::from_slice(&buf).map_err(|error| error.to_string())?;
        assert!(
            schemas.response.is_valid(&reply),
            "{method} response failed schema: {reply}"
        );
        Ok(reply)
    };

    let handshake = send("handshake", json!({}))?;
    assert_eq!(handshake["ok"], true, "{handshake}");
    let context_digest = handshake["result"]["context"]["context_digest"]
        .as_str()
        .ok_or("missing context_digest")?
        .to_owned();

    let forecast = send(
        "candidate.preview",
        json!({
            "playthrough":5, "revision":2, "level":190, "seed":441187179,
            "rarity":4, "forecast":true, "calamity_extra":false
        }),
    )?;
    let projection = forecast["result"]["candidate"]["forecast_record"]
        .as_str()
        .ok_or("missing simulation")?;
    assert_eq!(&projection[64..72], "6bfb4b1a");
    assert_eq!(&projection[96..100], "0404");
    assert_eq!(forecast["result"]["transfer"]["record_hex"], "");
    assert!(forecast["result"]["transfer"]
        .get("forecast_record")
        .is_none());

    let mut non_empty_masterpiece_catalogs = 0usize;
    for ng in [4u8, 5u8] {
        for revision in [1u8, 2u8] {
            let modes: &[bool] = if ng == 5 && revision == 2 {
                &[false, true]
            } else {
                &[false]
            };
            for &calamity_extra in modes {
                for rarity in [3u8, 4u8, 5u8] {
                    let reply = send(
                        "search.catalog",
                        json!({
                            "playthrough": ng,
                            "rarity": rarity,
                            "revision": revision,
                            "calamity_extra": calamity_extra,
                            "locale": "zh-CN"
                        }),
                    )?;
                    assert_eq!(
                        reply["ok"], true,
                        "ng={ng} rev={revision} extra={calamity_extra} r={rarity}: {reply}"
                    );
                    let mp = reply["result"]["masterpiece_graces"]
                        .as_array()
                        .ok_or("missing masterpiece_graces")?;
                    if matches!(rarity, 3 | 4) && !(rarity == 4 && revision == 1) {
                        assert!(
                            !mp.is_empty(),
                            "expected masterpiece_graces for ng={ng} rev={revision} extra={calamity_extra} r={rarity}"
                        );
                        non_empty_masterpiece_catalogs += 1;
                    }
                }
            }
        }
    }
    assert!(non_empty_masterpiece_catalogs > 0);

    let preview = send(
        "candidate.preview",
        json!({
            "playthrough": 5,
            "record_type": 0xd523,
            "calamity_extra": true,
            "rarity": 4,
            "revision": 2,
            "level": 200,
            "seed": 1070826639u32
        }),
    )?;
    assert_eq!(preview["ok"], true, "{preview}");
    let candidate = &preview["result"]["candidate"];
    assert_eq!(
        candidate["masterpiece_grace_id"], 20120,
        "unexpected masterpiece_grace_id: {candidate}"
    );
    assert_eq!(
        candidate["masterpiece_upgrade"]["effects"]
            .as_array()
            .map(Vec::len),
        Some(7),
        "missing 7-effect masterpiece_upgrade: {candidate}"
    );

    let transfer = json!({"protocol": 1, "id": "schema-smoke", "ok": true, "result": preview["result"]["transfer"]});
    assert!(schemas.response.is_valid(&transfer));

    let finishing = &candidate["masterpiece_upgrade"]["finishing_effects"];
    assert_eq!(finishing.as_array().map(Vec::len), Some(6));
    assert_eq!(finishing[5]["effect_id"], 20120);

    // The current PC worker returns separate original and revealed effects.
    let witness = send(
        "candidate.preview",
        json!({
            "playthrough":5, "record_type":0xd523,"calamity_extra":true,
            "rarity":5,"revision":2,"level":190,"seed":981_716_930
        }),
    )?;
    let result = &witness["result"];
    assert_eq!(result["candidate"]["first_clear"]["replacement_slot"], 3);
    assert_eq!(
        result["candidate"]["first_clear"]["effects"][2]["effect_id"],
        44634
    );
    assert_eq!(
        result["candidate"]["revision_prediction"]["effects"][2]["effect_id"],
        44634
    );
    assert_eq!(result["transfer"]["effects"][2]["effect_id"], 4949);
    assert!(result["transfer"].get("first_clear").is_none());

    let r5_preview = send(
        "candidate.preview",
        json!({
            "playthrough": 5,
            "record_type": 0xd523,
            "calamity_extra": true,
            "rarity": 5,
            "revision": 2,
            "level": 200,
            "seed": 0x13579u32
        }),
    )?;
    assert_eq!(r5_preview["ok"], true, "{r5_preview}");
    let r5_candidate = &r5_preview["result"]["candidate"];
    assert_eq!(r5_candidate["effects"].as_array().map(Vec::len), Some(6));
    assert!(r5_preview["result"]["transfer"]
        .get("revision_prediction")
        .is_none());
    let r5_pred = &r5_candidate["revision_prediction"];
    assert_eq!(
        r5_pred["effects"].as_array().map(Vec::len),
        Some(7),
        "{r5_candidate}"
    );
    let r5_slot = r5_pred["painting_slot"].as_u64().unwrap();
    assert!(
        (6..=7).contains(&r5_slot),
        "unexpected painting_slot: {r5_pred}"
    );
    assert!(r5_pred["painting_attempts"]
        .as_u64()
        .is_some_and(|n| (1..=256).contains(&n)));
    let r5_transfer = json!({"protocol": 1, "id": "r5-transfer", "ok": true, "result": r5_preview["result"]["transfer"]});
    assert!(schemas.response.is_valid(&r5_transfer));

    let r5_bad_query = json!({
        "playthrough": 5, "rarity": 4, "level": 200, "calamity_extra": true, "revision": 2,
        "include_revision_prediction": true,
        "primary_effect_ids": [], "required_secondary_ids": [], "required_secondary_id_groups": [],
        "grace_effect_id": null, "minimum_roll_percent_by_effect_id": [],
        "auxiliary": {
            "required_terrain_effect_keys": [], "required_terrain_effect_key_groups": [],
            "required_special_rule_keys": [], "required_special_rule_key_groups": [],
            "required_enemy_lookup_keys": [], "required_enemy_lookup_key_groups": []
        }
    });
    let r5_bad_start = send(
        "search.start",
        json!({
            "query": r5_bad_query,
            "context_digest": context_digest,
            "result_count": 1,
            "page_trials": 4096,
            "job_trials": 4096,
            "allow_cpu_fallback": true,
            "resume_token": null
        }),
    )?;
    assert_eq!(r5_bad_start["ok"], false, "{r5_bad_start}");
    assert_eq!(
        r5_bad_start["error"]["code"],
        "REVISION_PREDICTION_UNSUPPORTED"
    );

    let r5_search_query = json!({
        "playthrough": 5, "rarity": 5, "level": 200, "calamity_extra": true, "revision": 2,
        "include_revision_prediction": true,
        "primary_effect_ids": [], "required_secondary_ids": [], "required_secondary_id_groups": [],
        "grace_effect_id": null, "minimum_roll_percent_by_effect_id": [],
        "auxiliary": {
            "required_terrain_effect_keys": [], "required_terrain_effect_key_groups": [],
            "required_special_rule_keys": [], "required_special_rule_key_groups": [],
            "required_enemy_lookup_keys": [], "required_enemy_lookup_key_groups": []
        }
    });
    let mut first_hit = |query: &Value| -> Result<Value, String> {
        let start = send(
            "search.start",
            json!({
                "query":query,"context_digest":context_digest,"result_count":1,
                "page_trials":65536,"job_trials":65536,"allow_cpu_fallback":true,"resume_token":null
            }),
        )?;
        assert_eq!(start["ok"], true, "{start}");
        let job = &start["result"]["job_id"];
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            let reply = send("job.snapshot", json!({"job_id":job}))?;
            assert_eq!(reply["ok"], true, "{reply}");
            let state = &reply["result"]["state"];
            if state == "completed" {
                return Ok(reply["result"]["candidates"][0].clone());
            }
            assert!(
                matches!(state.as_str(), Some("queued" | "running"))
                    && std::time::Instant::now() < deadline,
                "{reply}"
            );
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    };
    let r5_hit = first_hit(&r5_search_query)?;
    assert_eq!(r5_hit["search_stage"], "revision");
    assert_eq!(
        r5_hit["effects"].as_array().map(Vec::len),
        Some(6),
        "{r5_hit}"
    );
    assert_eq!(
        r5_hit["revision_prediction"]["effects"]
            .as_array()
            .map(Vec::len),
        Some(7),
        "{r5_hit}"
    );

    let mut green = r5_search_query;
    green["rarity"] = json!(4);
    green["level"] = json!(190);
    green["include_revision_prediction"] = json!(false);
    green["masterpiece_grace_ids"] = json!([52840]);
    let hit = first_hit(&green)?;
    assert_eq!(hit["search_stage"], "finishing_touches", "{hit}");
    assert_eq!(
        hit["masterpiece_upgrade"]["finishing_effects"][5]["effect_id"],
        52840
    );
    assert_eq!(hit["stage_one_effects"][4]["effect_id"], 1);

    let bad_query = json!({
        "playthrough": 4, "rarity": 5, "level": 200,
        "primary_effect_ids": [], "required_secondary_ids": [], "required_secondary_id_groups": [],
        "grace_effect_id": null, "minimum_roll_percent_by_effect_id": [],
        "masterpiece_grace_ids": [20120],
        "auxiliary": {
            "required_terrain_effect_keys": [], "required_terrain_effect_key_groups": [],
            "required_special_rule_keys": [], "required_special_rule_key_groups": [],
            "required_enemy_lookup_keys": [], "required_enemy_lookup_key_groups": []
        }
    });
    let feasibility = send("search.feasibility", json!({"query": bad_query}))?;
    assert_eq!(feasibility["ok"], false, "{feasibility}");
    assert_eq!(
        feasibility["error"]["code"],
        "MASTERPIECE_GRACE_UNSUPPORTED"
    );
    let start_err = send(
        "search.start",
        json!({
            "query": bad_query,
            "context_digest": context_digest,
            "result_count": 1,
            "page_trials": 4096,
            "job_trials": 4096,
            "allow_cpu_fallback": true,
            "resume_token": null
        }),
    )?;
    assert_eq!(start_err["ok"], false, "{start_err}");
    assert_eq!(start_err["error"]["code"], "MASTERPIECE_GRACE_UNSUPPORTED");

    let stop = send("shutdown", json!({}))?;
    assert_eq!(stop["ok"], true, "{stop}");
    drop(stdin);
    let status = child.wait().map_err(|error| error.to_string())?;
    assert!(status.success(), "worker exited with {status}");
    Ok(())
}

fn extend_search(request: &mut Value, response: &mut Value) -> Result<(), String> {
    for branch in request["oneOf"]
        .as_array_mut()
        .ok_or("missing search variants")?
    {
        let method = branch["properties"]["method"]["const"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let props = &mut branch["properties"]["params"]["properties"];
        let fields = match method.as_str() {
            "candidate.preview" | "search.catalog" => props,
            "search.start" | "search.feasibility" => {
                let query = &mut props["query"]["properties"];
                query["require_star_effect"] = json!({"type":"boolean"});
                query["include_revision_prediction"] = json!({"type":"boolean"});
                query["masterpiece_grace_ids"] = json!({
                    "type":"array","items":{"type":"integer","minimum":1,"maximum":65535},
                    "uniqueItems":true,"maxItems":64
                });
                query
            }
            _ => continue,
        };
        fields["playthrough"] = json!({"enum":[1,2,3,4,5]});
        fields["record_type"] = json!({"enum":[0x1e82,0x516d,0xe604,0xdd82,0xd523]});
        fields["revision"] = json!({"enum":[0,1,2]});
        fields["calamity_extra"] = json!({"type":"boolean"});
        if method != "search.catalog" {
            fields["level"]["maximum"] = json!(200);
        }
        if method == "candidate.preview" {
            fields["forecast"] = json!({"type":"boolean"});
            for (key, max) in [
                ("counter", 65535),
                ("pity", 255),
                ("preservation_threshold", 10000),
                ("reroll_slot", 6),
            ] {
                fields[key] = json!({"type":"integer","minimum":0,"maximum":max});
            }
        }
    }
    extend(response);
    let definitions = &mut response["definitions"];
    let caps = &mut definitions["Handshake"]["properties"]["capabilities"]["properties"];
    caps["playthroughs"] = json!({"const":[1,2,3,4,5]});
    caps["revisions"] = json!({"const":[1,2]});
    caps["max_effect_level"] = json!({"const":200});
    for key in ["cuda_pivot", "directcompute_pivot", "star_effect_filter"] {
        caps[key] = json!({"type":"boolean"});
    }
    let catalog = &mut definitions["SearchCatalog"]["properties"];
    catalog["record_type"] = json!({"enum":[0x1e82,0x516d,0xe604,0xdd82,0xd523]});
    catalog["revision"] = json!({"enum":[1,2]});
    catalog["mode_mask"] = json!({"enum":[1,2,4]});
    for key in ["ordinary_effects", "grace_effects"] {
        let effect = &mut catalog[key]["items"]["properties"];
        effect["raw_rarity_tier"] =
            json!({"type":["integer","null"],"minimum":0,"maximum":u32::MAX});
        effect["journey_start"] = json!({"enum":[1,3,4,null]});
        effect["display_tier"] = json!({"const":"unknown"});
    }
    catalog["masterpiece_graces"] = catalog["grace_effects"].clone();
    catalog["ordinary_effects"]["items"]["properties"]["allowed_positions"] = json!({"type":"array","items":{"type":"integer","minimum":1,"maximum":8},"uniqueItems":true});
    let mut grace = catalog["grace_effects"]["items"].clone();
    grace["properties"]["profiles"] = json!({
        "type":"array","minItems":1,"items":{
            "type":"object","additionalProperties":false,
            "properties":{
                "record_type":{"enum":[0x1e82,0x516d,0xe604,0xdd82,0xd523]},
                "mode_mask":{"enum":[1,2,4]},
                "rarity":{"enum":[4,5]}
            },
            "required":["record_type","mode_mask","rarity"]
        }
    });
    grace["required"] = json!(["effect_id", "name", "profiles"]);
    catalog["grace_roster"] = json!({"type":"array","items":grace});
    // Both the inline preview and job results carry the same candidate.
    let candidate = &mut definitions["JobSnapshot"]["properties"]["candidates"]["items"];
    let p = &mut candidate["properties"];
    p["playthrough"] = json!({"enum":[1,2,3,4,5]});
    p["level"] = json!({"type":"integer","minimum":1,"maximum":200});
    p["evidence"] = json!({"const":"bounded_installed_replay"});
    p["masterpiece_grace_id"] = json!({"type":"integer","minimum":1,"maximum":65535});
    let aux = &mut p["auxiliary"]["anyOf"][0]["properties"];
    aux["descriptor_flags"] =
        json!({"type":"array","items":{"type":"boolean"},"minItems":3,"maxItems":3});
    for key in ["mode", "selector"] {
        aux[key] = json!({"type":"integer","minimum":0});
    }
    let effect = p["effects"]["items"].clone();
    // Predictions are output-only. The transfer definition must never
    // accept a future view as an installable effect sequence.
    p["search_stage"] = json!({"enum":["first_clear","finishing_touches","revision"]});
    p["first_clear"] = json!({
        "type":"object","additionalProperties":false,
        "required":["replacement_slot","effects"],
        "properties":{
            "replacement_slot":{"type":"integer","minimum":2,"maximum":6},
            "effects":{"type":"array","items":effect,"minItems":4,"maxItems":6}
        }
    });
    p["masterpiece_upgrade"] = json!({
        "type":"object","additionalProperties":false,
        "required":["finishing_attempts","painting_attempts","painting_slot","effects"],
        "properties":{
            "finishing_attempts":{"type":"integer","minimum":1,"maximum":101},
            "painting_attempts":{"type":"integer","minimum":1,"maximum":256},
            "painting_slot":{"type":"integer","minimum":1,"maximum":7},
            "finishing_effects":{"type":"array","items":effect,"minItems":6,"maxItems":6},
            "effects":{"type":"array","items":effect,"minItems":7,"maxItems":7}
        }
    });
    p["revision_prediction"] = json!({
        "type":"object","additionalProperties":false,
        "required":["painting_attempts","painting_slot","effects"],
        "properties":{
            "painting_attempts":{"type":"integer","minimum":1,"maximum":256},
            "painting_slot":{"type":"integer","minimum":6,"maximum":7},
            "effects":{"type":"array","items":effect,"minItems":7,"maxItems":7}
        }
    });
    p["completion"] = json!({"type":"object","additionalProperties":false,"properties":{
        "rerolls":{"type":"array","items":effect},"effects":{"type":"array","items":effect},
        "attempt_preserved":{"type":"boolean"},"remaining_attempts":{"type":"integer"},
        "next_counter":{"type":"integer"},"painting":{"type":"object"}
    }});
    let schema = candidate.clone();
    let preview = response["oneOf"][0]["properties"]["result"]["oneOf"]
        .as_array_mut()
        .and_then(|v| {
            v.iter_mut()
                .find(|x| x["properties"]["transfer"].is_object())
        })
        .ok_or("missing preview schema")?;
    preview["properties"]["candidate"] = schema;
    // Only an explicit preview may return this simulation. Neither a job
    // candidate nor a transfer is allowed to contain a projected record.
    preview["properties"]["candidate"]["properties"]["forecast_record"] =
        json!({"type":"string","pattern":"^[0-9a-f]{464}$"});
    Ok(())
}

#[test]
fn equipment_unlock_schema_accepts_jobs_without_changing_raw_digest() -> Result<(), String> {
    let request_bytes =
        include_bytes!("../../../../packages/contracts/protected-request.schema.json");
    let response_bytes =
        include_bytes!("../../../../packages/contracts/protected-response.schema.json");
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
        let schemas = compile_schemas("runtime", request_bytes, response_bytes, pc30001)?;
        assert_eq!(
            schemas.digest,
            "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
        );
        assert!(schemas.request.is_valid(&request));
        assert!(!schemas.request.is_valid(&malformed));
        assert!(schemas.response.is_valid(&result));
        assert!(!schemas.response.is_valid(&invalid_result));
        assert!(!schemas.response.is_valid(&invalid_code));
    }
    Ok(())
}

#[test]
fn title_progress_routes_preserve_raw_digest() -> Result<(), String> {
    let schemas = compile_schemas(
        "runtime",
        include_bytes!("../../../../packages/contracts/protected-request.schema.json"),
        include_bytes!("../../../../packages/contracts/protected-response.schema.json"),
        false,
    )?;
    assert_eq!(
        schemas.digest,
        "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    );
    let mut read = json!({"protocol":1,"id":"r","method":"runtime.title_progress_snapshot","params":{"edit_version":1,"prestige_snapshot_id":"a".repeat(64)}});
    assert!(schemas.request.is_valid(&read));
    read["params"]["edit_version"] = json!(2);
    assert!(!schemas.request.is_valid(&read));
    read["method"] = json!("runtime.title_progress_status");
    read["params"] = json!({});
    assert!(schemas.request.is_valid(&read));
    let mut sealed = json!({"protocol":1,"id":"r","ok":true,"result":{"title_progress_edit":{"state":"not_admitted","outcome":"not_applied","operation_id":"12345678-1234-4321-1234-0123456789ab"}}});
    assert!(schemas.response.is_valid(&sealed));
    sealed["result"]["title_progress_edit"]["extra"] = json!(1);
    assert!(!schemas.response.is_valid(&sealed));
    assert!(schemas.response.is_valid(&json!({"protocol":1,"id":"r","ok":true,"result":{"title_progress_edit":{"state":"none","operation_id":null}}})));
    Ok(())
}

#[test]
fn shura_jade_routes_preserve_raw_digest() -> Result<(), String> {
    let request = include_bytes!("../../../../packages/contracts/protected-request.schema.json");
    let response = include_bytes!("../../../../packages/contracts/protected-response.schema.json");
    for role in ["runtime", "save"] {
        let schemas = compile_schemas(role, request, response, false)?;
        assert_eq!(
            schemas.digest,
            "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
        );
        let mut prepare = json!({"protocol":1,"id":"jade","method":"save.shura_jade_prepare","params":{
            "save_id":"9".repeat(64),"source_sha256":"A".repeat(64),"field":"stat","value":"18446744073709551615"
        }});
        assert!(schemas.request.is_valid(&prepare));
        prepare["params"]["value"] = json!(1);
        assert!(!schemas.request.is_valid(&prepare));
        let mut edit = json!({"protocol":1,"id":"jade","method":"runtime.shura_jade_edit","params":{
            "operation_id":"ab123456-1111-4111-8111-111111111111",
            "process_id":42,"process_birth":"77","snapshot_id":"a".repeat(64),
            "field":"count_a","value":"1","confirmed":true
        }});
        assert!(schemas.request.is_valid(&edit));
        for legacy in [&prepare, &edit] {
            let mut gain = legacy.clone();
            let params = gain["params"]
                .as_object_mut()
                .ok_or("expected Jade params")?;
            params.remove("field");
            params.remove("value");
            params.insert("kind".into(), json!("gain"));
            params.insert("delta".into(), json!("7"));
            assert!(schemas.request.is_valid(&gain));
            for delta in ["0", "10000", "01"] {
                gain["params"]["delta"] = json!(delta);
                assert!(!schemas.request.is_valid(&gain));
            }
            gain["params"]["delta"] = json!("7");
            gain["params"]["field"] = json!("stat");
            gain["params"]["value"] = json!("7");
            assert!(!schemas.request.is_valid(&gain));
        }
        edit["params"]["address"] = json!(123);
        assert!(!schemas.request.is_valid(&edit));
        let mut snapshot = json!({"protocol":1,"id":"jade","ok":true,"result":{
            "save_id":"9".repeat(64),"source_sha256":"A".repeat(64),
            "shura_jade":{"owned":false,"quantity":null,"count_a":240,"unlocked":false,"count_b":231,"stat":"257"}
        }});
        assert!(schemas.response.is_valid(&snapshot));
        let values = snapshot["result"]["shura_jade"]
            .as_object_mut()
            .ok_or("expected Jade values")?;
        values.extend([
            ("notification_pending".into(), json!(false)),
            ("paid".into(), json!(110)),
            ("merchant_spent".into(), json!(30)),
            ("available".into(), json!(100)),
            ("cumulative_tier".into(), json!(22)),
            ("next_threshold".into(), json!(257)),
            ("attack_bonus".into(), json!(33)),
            ("defense_bonus".into(), json!(33)),
        ]);
        assert!(schemas.response.is_valid(&snapshot));
        snapshot["result"]["shura_jade"]["merchant_spent"] = json!(-1);
        assert!(!schemas.response.is_valid(&snapshot));
        snapshot["result"]["shura_jade"]["merchant_spent"] = json!(30);
        assert!(schemas.response.is_valid(&snapshot));
        snapshot["result"]["shura_jade"]["paid"] = Value::Null;
        snapshot["result"]["shura_jade"]["available"] = Value::Null;
        assert!(schemas.response.is_valid(&snapshot));
        let mut capped = snapshot["result"]["shura_jade"].clone();
        capped["count_b"] = json!(10003);
        capped["cumulative_tier"] = json!(100);
        capped["next_threshold"] = Value::Null;
        capped["attack_bonus"] = json!(150);
        capped["defense_bonus"] = json!(150);
        let mut receipt = json!({"protocol":1,"id":"jade","ok":true,"result":{"shura_jade_edit":{
            "operation_id":"ab123456-1111-4111-8111-111111111111",
            "state":"uncertain","before":snapshot["result"]["shura_jade"],"after":capped,"error":null
        }}});
        assert!(schemas.response.is_valid(&receipt));
        receipt["result"]["shura_jade_edit"]["intent"] = json!({"kind":"gain","delta":"7"});
        assert!(schemas.response.is_valid(&receipt));
        receipt["result"]["shura_jade_edit"]["intent"]["field"] = json!("count_b");
        assert!(!schemas.response.is_valid(&receipt));
        snapshot["result"]["shura_jade"]["cumulative_tier"] = json!(101);
        assert!(!schemas.response.is_valid(&snapshot));

        let category_ids = [50152, 19338, 41583, 29207, 60307, 1486, 18917, 50326, 41813];
        let categories: Vec<_> = category_ids.into_iter().map(|id| json!({
            "category_id":id,"rank":25,"fame":1250,"earned":100,"spent":20,"available":80,"editable":true
        })).collect();
        let mut prestige = json!({"protocol":1,"id":"prestige","ok":true,"result":{"prestige":{
            "process_id":42,"process_birth":"77","snapshot_id":"a".repeat(64),
            "max_budget":2000,"experimental":true,"categories":categories
        }}});
        assert!(schemas.response.is_valid(&prestige));
        prestige["result"]["prestige"]["categories"][0]["rank"] = json!(26);
        assert!(!schemas.response.is_valid(&prestige));
    }
    Ok(())
}

#[test]
fn skill_capacity_schemas_preserve_wire_digest_and_require_registered_ids() -> Result<(), String> {
    let request = include_bytes!("../../../../packages/contracts/protected-request.schema.json");
    let response = include_bytes!("../../../../packages/contracts/protected-response.schema.json");
    for installed in [false, true] {
        let wire = compile_schemas("save", request, response, installed)?;
        assert_eq!(
            wire.digest,
            "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
        );
        let mut frame = json!({"protocol":1,"id":"x","method":"save.skill_capacity","params":{"save_id":"a".repeat(32)}});
        assert!(wire.request.is_valid(&frame));
        frame["params"]["path"] = json!("SAVEDATA.BIN");
        assert!(!wire.request.is_valid(&frame));
        frame["method"] = json!("runtime.skill_capacity_markers");
        frame["params"] = json!({"action":"place","object_id":42});
        assert!(wire.request.is_valid(&frame));
        frame["params"]["address"] = json!(42);
        assert!(!wire.request.is_valid(&frame));
        assert!(wire.response.is_valid(&json!({"protocol":1,"id":"x","ok":true,"result":{
            "skill_markers":{"eras":[150],"markers":[{"era":150,"icon_id":21655,"x":4,"z":5,"owned":true}],"uncertain":false}
        }})));
        assert!(!wire
            .response
            .is_valid(&json!({"protocol":1,"id":"x","ok":true,"result":{
                "skill_capacity":{"summary":[]}
            }})));
    }
    Ok(())
}

#[test]
fn equipment_batch_routes_and_closed_targets() -> Result<(), String> {
    let request = include_bytes!("../../../../packages/contracts/protected-request.schema.json");
    let response = include_bytes!("../../../../packages/contracts/protected-response.schema.json");
    let extension: Value = serde_json::from_str(include_str!(
        "../../../../packages/contracts/equipment-batch-extension.json"
    ))
    .map_err(|e| e.to_string())?;
    let target = json!({
        "container":"bag","slot":4,"item_id":1,"inventory_key":2,
        "serial":"3","record_sha256":"a".repeat(64)
    });
    for role in ["save", "runtime"] {
        let schemas = compile_schemas(role, request, response, true)?;
        let mut changed = request.to_vec();
        changed.push(b' ');
        assert!(compile_schemas(role, &changed, response, true).is_err());
        for method in extension["job_kinds"].as_array().ok_or("missing methods")? {
            let name = method.as_str().ok_or("invalid name")?;
            if !name.starts_with(role) {
                continue;
            }
            let mut params = json!({});
            if name.ends_with("_status") || name.contains(".apply_") {
                params["operation_id"] = json!("d7987766-db02-4af1-91c8-bc3a73652f10");
            }
            if role == "save" {
                params["save_id"] = json!("b".repeat(32));
            }
            let selected = !name.ends_with("_collection") && !name.ends_with("_status");
            if selected {
                if role == "save" {
                    params["source_sha256"] = json!("c".repeat(64));
                } else {
                    params["process_id"] = json!(21);
                    params["process_birth"] = json!("12345");
                    params["snapshot_id"] = json!("c".repeat(64));
                }
                if name.contains(".apply_") {
                    params["confirmed"] = json!(true);
                }
                params["action"] = json!("unlock");
                params["policy"] = json!({"exclude_equipped":true,"exclude_favorites":true});
                params["targets"] = json!([target]);
            }
            let mut wire = json!({"protocol":1,"id":"fixture","method":method,"params":params});
            assert!(schemas.request.is_valid(&wire), "{name}");
            if selected {
                wire["params"]["targets"][0]["address"] = json!(1);
                assert!(!schemas.request.is_valid(&wire), "{name}");
            }
        }
    }
    Ok(())
}

#[test]
fn grace_seeker_extension_preserves_raw_digest_and_validates_closed_shapes() -> Result<(), String> {
    let request_bytes =
        include_bytes!("../../../../packages/contracts/protected-request.schema.json");
    let response_bytes =
        include_bytes!("../../../../packages/contracts/protected-response.schema.json");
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

    for role in ["save", "runtime"] {
        for pc3 in [false, true] {
            let schemas = compile_schemas(role, request_bytes, response_bytes, pc3)?;
            assert_eq!(
                schemas.digest,
                "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
            );
            assert!(schemas.request.is_valid(&request));
            for (field, invalid) in [
                ("slot_index", json!(2500)),
                ("target", json!(65536)),
                ("replace_mask", json!(128)),
                ("source_sha256", json!("not-a-hash")),
                ("extra", json!(1)),
            ] {
                let mut bad = request.clone();
                bad["params"][field] = invalid;
                assert!(!schemas.request.is_valid(&bad), "{role}/{pc3}: {field}");
            }
            assert!(schemas.response.is_valid(&direct_response));
            assert!(schemas.response.is_valid(&job_response));
            let mut bad_status = job_response.clone();
            bad_status["result"]["result"]["status"] = json!("unknown");
            assert!(!schemas.response.is_valid(&bad_status));
            assert!(schemas
                .response
                .is_valid(&wrap_save_char(base_item.clone())));
            assert!(schemas
                .response
                .is_valid(&wrap_save_char(with_flag.clone())));
            assert!(!schemas.response.is_valid(&wrap_save_char(bad_flag.clone())));
            assert!(!schemas
                .response
                .is_valid(&wrap_save_char(bad_extra.clone())));
        }
    }
    Ok(())
}

#[cfg(test)]
include!("../../../../tools/equipment_definition_contract_cases.rs");

#[test]
fn compact_selection_is_a_direct_installed_read() -> Result<(), String> {
    for role in ["save", "runtime"] {
        let schemas = compile_schemas(
            role,
            include_bytes!("../../../../packages/contracts/protected-request.schema.json"),
            include_bytes!("../../../../packages/contracts/protected-response.schema.json"),
            true,
        )?;
        let mut request = json!({"protocol":1,"id":"q","method":format!("{role}.equipment_selection"),"params":{
        "item_id":1,"rarity":4,"level":200,"mode_mask":2,"hell":false,"adding":true,"familiarity":0,"slots":[]}});
        assert!(schemas.request.is_valid(&request));
        request["params"]["slots"] =
            json!([{"effect_id":1,"index":7,"original_id":null,"original_applied":false}]);
        assert!(!schemas.request.is_valid(&request));
        let mut frame = json!({"protocol":1,"id":"q","ok":true,"result":{"definitions_revision":"fixture","rules":{"item_id":1,"known":true},
            "familiarity_active":false,"pools":{"random":[],"skill":[],"hell":[]},"comparison":{"random":[[1,63]],"skill":[],"hell":[],"grace":[]},"slots":[]}});
        assert!(schemas.response.is_valid(&frame));
        frame["result"]["comparison"]["random"][0][1] = json!(64);
        assert!(!schemas.response.is_valid(&frame));
    }
    Ok(())
}

#[test]
fn blacksmith_graces_extension_validates_in_worker_schemas() -> Result<(), String> {
    for role in ["save", "runtime"] {
        for pc3 in [true, false] {
            let schemas = compile_schemas(
                role,
                include_bytes!("../../../../packages/contracts/protected-request.schema.json"),
                include_bytes!("../../../../packages/contracts/protected-response.schema.json"),
                pc3,
            )?;
            assert_eq!(
                schemas.digest,
                "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
            );
            let mut response = json!({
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
            if pc3 {
                check_unlocked_slots(|reply| schemas.response.is_valid(reply));
            } else {
                response["result"]
                    .as_object_mut()
                    .unwrap()
                    .remove("blacksmith_graces");
                response["result"]["level"] = json!(180);
            }
            assert!(schemas.response.is_valid(&response), "{role} pc3={pc3}");
            let mut malformed = response.clone();
            malformed["result"]["definition_ids"]["grace"] = json!([65536]);
            assert!(!schemas.response.is_valid(&malformed));
            let mut bad = response.clone();
            bad["result"]["blacksmith_graces"] = json!(["0x4fa3"]);
            assert!(!schemas.response.is_valid(&bad));
        }
    }
    Ok(())
}

#[cfg(test)]
include!("../../../../tools/held_scroll_contract_cases.rs");

#[test]
fn installed_held_scroll_job_envelopes() -> Result<(), String> {
    let schemas = compile_schemas(
        "save",
        include_bytes!("../../../../packages/contracts/protected-request.schema.json"),
        include_bytes!("../../../../packages/contracts/protected-response.schema.json"),
        true,
    )?;
    check_held_scroll_jobs(|frame| schemas.response.is_valid(frame));
    Ok(())
}

#[test]
fn scroll_route_and_effect_metadata_validate_in_worker_schemas() -> Result<(), String> {
    let record_hex = "04".repeat(232);
    for role in ["save", "runtime"] {
        let schemas = compile_schemas(
            role,
            include_bytes!("../../../../packages/contracts/protected-request.schema.json"),
            include_bytes!("../../../../packages/contracts/protected-response.schema.json"),
            true,
        )?;
        assert_eq!(
            schemas.digest,
            "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
        );
        let method = format!("{role}.scroll_completion_plan");
        let req = json!({
            "protocol": 1,
            "id": "sr",
            "method": method,
            "params": {
                "record_hex": record_hex,
                "context_digest": "a".repeat(64),
                "target_effect_ids": [1234],
                "keep_effect_ids": [5678],
                "locked_mask": 3,
                "preservation_threshold": 5000,
                "max_depth": 5,
                "max_states": 50000,
                "max_solutions": 3,
                "time_budget_ms": 5000
            }
        });
        assert!(schemas.request.is_valid(&req), "{method}");
        for bad_mut in [
            json!({"target_effect_ids": []}),
            json!({"locked_mask": 128}),
            json!({"max_depth": 21}),
            json!({"max_solutions": 6}),
            json!({"extra": true}),
        ] {
            let mut bad = req.clone();
            if let (Some(dst), Some(src)) = (bad["params"].as_object_mut(), bad_mut.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            assert!(!schemas.request.is_valid(&bad), "{method} {bad_mut}");
        }
        let step = json!({
            "step": 1,
            "action": "replace",
            "target_slot": 1,
            "replaced_effect_id": 100,
            "gained_effect_id": 1234,
            "gained_value": -12,
            "gained_roll": 55,
            "painting_effect_id": null,
            "painting_slot": null,
            "attempt_preserved": false,
            "attempts_before": 5,
            "attempts_after": 4,
            "counter_after": 2,
            "pity_after": 1,
            "result_effects": [{
                "slot": 0,
                "effect_id": 1234,
                "value": -12,
                "roll_percent": 55,
                "star": true,
                "is_grace": false,
                "is_locked": false
            }]
        });
        let resp = json!({
            "protocol": 1,
            "id": "sr",
            "ok": true,
            "result": {
                "job_id": "a".repeat(32),
                "kind": method,
                "state": "completed",
                "sequence": 1,
                "cancellable": false,
                "progress": null,
                "result": {
                    "status": "found",
                    "reason_code": null,
                    "reason_detail": null,
                    "reason_effect_ids": [],
                    "solutions": [{ "steps": [step] }],
                    "metrics": {
                        "expanded_states": 1,
                        "discovered_states": 5,
                        "elapsed_ms": 2,
                        "deepest_complete_depth": 1,
                        "all_ties_enumerated": true
                    }
                },
                "error": null
            }
        });
        assert!(schemas.response.is_valid(&resp), "{method}");
        let mut changed = resp.clone();
        for code in [
            "transition_unavailable",
            "painting_residual_invalid",
            "pool_index_failed",
            "unreachable_in_scroll_pool",
            "counter_limit_reached",
        ] {
            changed["result"]["result"]["reason_code"] = json!(code);
            assert!(schemas.response.is_valid(&changed), "{method} {code}");
        }
        changed["result"]["result"]["reason_code"] = json!("obsolete");
        assert!(!schemas.response.is_valid(&changed), "{method}");

        let rules = json!({
            "protocol": 1, "id": "rules", "ok": true,
            "result": {
                "item_id": 0x3ACE, "known": true, "rarity": 5, "level": 190,
                "hell": false, "hell_capable": true, "soul_core": false,
                "familiarity_cap": 99900, "roles": [], "innate": [],
                "set_effect": null, "graces": [], "blacksmith_graces": [0x4FA3],
                "effect_metadata": {
                    "20387": {
                        "raw_rarity_tier": 4, "star": false, "hell": false,
                        "grace": true, "journey_start": 4, "scope": 5, "payload_group": null
                    }
                },
                "random_pool": [], "skill_pool": [], "hell_pool": [], "hell_skills": []
            }
        });
        assert!(schemas.response.is_valid(&rules), "{role} effect_metadata");
        let mut bad_meta = rules.clone();
        bad_meta["result"]["effect_metadata"]["20387"]["raw_rarity_tier"] = json!(6);
        assert!(!schemas.response.is_valid(&bad_meta));
    }
    Ok(())
}

#[test]
fn affix_schema_closed_and_bound() -> Result<(), String> {
    let c = compile_schemas(
        "save",
        include_bytes!("../../../../packages/contracts/protected-request.schema.json"),
        include_bytes!("../../../../packages/contracts/protected-response.schema.json"),
        true,
    )?;
    let request = json!({"protocol":1,"id":"a","method":"save.equipment_affix_search","params":{
        "save_id":"s","snapshot_id":"x","source_sha256":"A".repeat(64),"context_digest":"b".repeat(64),"version":"3.0.2.0","revision":1,
        "action":"search","target":"save","major":"weapon","level":180,"rarity":4,"plus":0,"difficulty":2,"hell":false,"set_plus":"any","want":[[1,2],[2]]}});
    assert!(c.request.is_valid(&request));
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
        assert!(!c.request.is_valid(&bad));
    }
    let mut bad = request.clone();
    bad["method"] = json!("runtime.equipment_affix_search");
    assert!(!c.request.is_valid(&bad));
    let mut response = json!({"protocol":1,"id":"a","ok":true,"result":{"equipment_affix":{"job_id":"j","query":request["params"],
        "progress":[0,0,0,0],"generation_context":"reward_zero_flags","termination":"exhausted","advanced":true,"cursor":null,"rows":[],"choices":[],"graces":[],
        "counts":{"scope":0,"unknown":0,"placeholders":0,"excluded":0,"unsupported":0,"blocked":0,"pending":0,"exhausted":0,"matched":0,"scanned":0,"total":0,"elapsed_ms":1}}}});
    assert!(c.response.is_valid(&response));
    let mut bad = response.clone();
    bad["result"]["equipment_affix"]["query"]["enhanced_skill"] = json!(42);
    assert!(!c.response.is_valid(&bad));
    let slots: Vec<_> = (0..7).map(|i| json!({"index":i,"effect_id":1,"value":1,"roll":0,"marker":0,"flags":0,"star":false})).collect();
    let mut projection = json!({"item_id":1,"seed":0,"level":180,"plus":0,"rarity":4,"set_bonus_plus":false,"slots":slots});
    let mut hit = projection.clone();
    hit["roles"] = json!(vec!["random"; 7]);
    hit["candidate_digest"] = json!("a".repeat(64));
    hit["quality"] = json!(0);
    response["result"]["equipment_affix"]["rows"] =
        json!([{"item_id":1,"covered":1,"empty":0,"matches":1,"hell_skills":[],"outcomes":[hit]}]);
    assert!(c.response.is_valid(&response));
    projection["operation_id"] = json!("cccccccc-cccc-cccc-cccc-cccccccccccc");
    projection["plan_digest"] = json!("a".repeat(64));
    projection["enhanced_skill"] = json!(0);
    let live = json!({"protocol":1,"id":"a","ok":true,"result":{"equipment_add":{
        "operation_id":projection["operation_id"],"plan_digest":projection["plan_digest"],"state":"prepared","process_id":42,"slot_index":7,"error":null,
        "preview":{"slot_index":7,"item_id":1,"appearance_id":1,"quantity":1,"level":180,"level_before_forge":180,"plus":0,"familiarity":0,"inventory_key":0,"seed":0,"rarity":4,"effects":[],"audit":{"natural":true,"verdict":"natural","findings":[]}},
        "comparison":projection}}});
    assert!(c.response.is_valid(&live));
    for key in ["mode_mask", "grace_mask"] {
        let mut bad = response.clone();
        bad["result"]["equipment_affix"]["rows"][0]["outcomes"][0][key] = json!(1);
        assert!(!c.response.is_valid(&bad));
        let mut bad = live.clone();
        bad["result"]["equipment_add"]["comparison"][key] = json!(1);
        assert!(!c.response.is_valid(&bad));
    }
    response["result"]["equipment_affix"]["rows"] = json!([{"item_id":1}]);
    assert!(!c.response.is_valid(&response));
    response["result"] = json!({"item_id":1,"seed":0,"candidate_digest":"a".repeat(64)});
    assert!(!c.response.is_valid(&response));
    let mut req: Value = serde_json::from_str(include_str!(
        "../../../../packages/contracts/protected-request.schema.json"
    ))
    .map_err(|e| e.to_string())?;
    let mut res: Value = serde_json::from_str(include_str!(
        "../../../../packages/contracts/protected-response.schema.json"
    ))
    .map_err(|e| e.to_string())?;
    let raw = include_str!("../../../../packages/contracts/equipment-affix-extension.json");
    merge_editor_extension(&mut req, &mut res, raw)?;
    assert!(merge_editor_extension(&mut req, &mut res, raw).is_err());
    Ok(())
}

#[test]
fn loadout_closed_jobs_and_frozen_digest() -> Result<(), String> {
    let request = include_bytes!("../../../../packages/contracts/protected-request.schema.json");
    let response = include_bytes!("../../../../packages/contracts/protected-response.schema.json");
    let hash = "b".repeat(64);
    let save = "c".repeat(32);
    let mut wire =
        json!({"protocol":1,"id":"q","method":"save.loadout_index","params":{"save_id":save}});
    assert!(!compile_schemas("save", request, response, false)?
        .request
        .is_valid(&wire));
    for role in ["save", "runtime"] {
        let schemas = compile_schemas(role, request, response, true)?;
        assert_eq!(
            schemas.digest,
            "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
        );
        for (method, params) in [
            ("save.loadout_index", json!({"save_id":save})),
            ("runtime.loadout_index", json!({})),
            (
                "save.loadout_detail",
                json!({"save_id":save,"snapshot_ref":hash,"selection":{"kind":"preset","index":19}}),
            ),
            (
                "runtime.loadout_detail",
                json!({"snapshot_ref":hash,"selection":{"kind":"active"}}),
            ),
            (
                "save.loadout_review",
                json!({"save_id":save,"source_sha256":hash,"scope":"all","package":"{}","choices":[]}),
            ),
            (
                "save.prepare_loadout_items",
                json!({"save_id":save,"source_sha256":hash,"family":"equipment","review_ref":hash,"selected_refs":["r01"]}),
            ),
            (
                "save.prepare_loadout_preset",
                json!({"save_id":save,"source_sha256":hash,"review_ref":hash,"preset_index":0,"preset_name":"Preset 1","lock_referenced_items":true}),
            ),
            (
                "save.prepare_loadout_equip",
                json!({"save_id":save,"source_sha256":hash,"review_ref":hash}),
            ),
        ] {
            if !method.starts_with(role) {
                continue;
            }
            wire["method"] = json!(method);
            wire["params"] = params;
            assert!(schemas.request.is_valid(&wire), "{method}");
            wire["params"]["path"] = json!("forbidden");
            assert!(!schemas.request.is_valid(&wire));
            let job = json!({"protocol":1,"id":"q","ok":true,"result":{"kind":method,"job_id":"a".repeat(32),"sequence":1,"state":"running","progress":null,"error":null,"cancellable":false,"result":null}});
            assert!(schemas.response.is_valid(&job), "{method}");
        }
        let mut reply = json!({"protocol":1,"id":"q","ok":true,"result":{"loadout_review":{"review_ref":hash,"expires_in_seconds":600,"rows":[
            {"ref":"r01","status":"missing","eligible":null,"exclusion":"scroll_modified_from_drop","choices":[],"audit":"unverified","legality":"illegal_modded","legality_reasons":["scroll_reroll_impossible"]},
            {"ref":"r02","status":"missing","eligible":null,"exclusion":"equipment_builder_rejected","choices":[],"audit":"unverified","legality":"unknown_legality","legality_reasons":[]},
            {"ref":"r03","status":"missing","eligible":null,"exclusion":"equipment_equivalence_mismatch","choices":[],"audit":"unverified","legality":"unknown_legality","legality_reasons":[]},
            {"ref":"r04","status":"unverified_coverage","eligible":null,"exclusion":"unverified_coverage","choices":[],"audit":"unverified","legality":"unknown_legality","legality_reasons":[]},
            {"ref":"r05","status":"missing","eligible":null,"exclusion":"capacity_full","choices":[],"audit":"unverified","legality":"unknown_legality","legality_reasons":[]}
        ],"counts":{"matched":0,"missing":4,"storage":0,"eligible":0,"ambiguous":0},"blocked":true,"unchanged":["r01","r02","r03","r04","r05"],"unsupported":["r01","r02","r03","r04","r05"],"eligible_families":[],"write_readiness":{
            "empty_preset_slots":[0,1,2],"occupied_positions_count":5,"resolved_held_count":0,
            "resolved_storage_count":0,"resolved_scroll_count":0,"already_locked_count":0,
            "to_lock_count":0,"preset_ready":false,"preset_blockers":["missing_items"],
            "equip_ready":false,"equip_blockers":["unsupported_feature"],
            "equip_all_ready":false,"equip_all_blockers":["unsupported_feature"]
        }}}});
        assert!(schemas.response.is_valid(&reply));
        let mut bad_excl = reply.clone();
        bad_excl["result"]["loadout_review"]["rows"][0]["exclusion"] = json!("freeform_reason");
        assert!(!schemas.response.is_valid(&bad_excl));
        let mut job = json!({"protocol":1,"id":"q","ok":true,"result":{
            "job_id":"a".repeat(32),"kind":"save.loadout_review","state":"completed","sequence":2,
            "cancellable":false,"progress":null,"result":reply["result"],"error":null
        }});
        assert!(schemas.response.is_valid(&job));
        job["result"]["kind"] = json!("save.loadout_detail");
        assert!(!schemas.response.is_valid(&job));
        reply["result"]["loadout_review"]["account"] = json!(1);
        assert!(!schemas.response.is_valid(&reply));

        // Module A preset prepare and Module B Scope 1 equip prepare bounds.
        let mut preset_req = json!({"protocol":1,"id":"p","method":"save.prepare_loadout_preset","params":{
            "save_id":save,"source_sha256":hash,"review_ref":hash,"preset_index":3,
            "preset_name":"Preset 4","lock_referenced_items":true
        }});
        assert!(schemas.request.is_valid(&preset_req));
        preset_req["params"]["lock_referenced_items"] = json!(false);
        assert!(!schemas.request.is_valid(&preset_req));
        preset_req["params"]["lock_referenced_items"] = json!(true);
        preset_req["params"]["preset_index"] = json!(20);
        assert!(!schemas.request.is_valid(&preset_req));
        preset_req["params"]["preset_index"] = json!(0);
        preset_req["params"]["preset_name"] = json!("a".repeat(33));
        assert!(!schemas.request.is_valid(&preset_req));
        assert!(schemas.request.is_valid(
            &json!({"protocol":1,"id":"b","method":"save.prepare_loadout_equip","params":{
                "save_id":save,"source_sha256":hash,"review_ref":hash
            }})
        ));
        assert!(!schemas.request.is_valid(
            &json!({"protocol":1,"id":"b2","method":"save.prepare_loadout_equip","params":{
                "save_id":save,"source_sha256":hash,"review_ref":hash,"lock_equipped_items":true
            }})
        ));
        assert!(!schemas.request.is_valid(
            &json!({"protocol":1,"id":"r","method":"runtime.prepare_loadout_preset","params":{}})
        ));
        assert!(!schemas.request.is_valid(
            &json!({"protocol":1,"id":"r2","method":"runtime.prepare_loadout_equip","params":{}})
        ));
        let preset_plan = json!({"plan_id":"plan-1","save_id":save,"kind":"edit","source_sha256":hash,"expires_in_seconds":600,
        "preview":{"loadout_preset":{
            "preset_index":3,"preset_name":"Preset 4","positions_written":5,"distinct_items":5,
            "held_items":3,"storage_items":1,"scroll_items":1,"items_newly_locked":4,
            "items_already_locked":1,"profile_source":"target_save"
        }}});
        let preset_job = json!({"protocol":1,"id":"p","ok":true,"result":{
            "job_id":"a".repeat(32),"kind":"save.prepare_loadout_preset","state":"completed","sequence":2,
            "cancellable":false,"progress":null,"result":preset_plan,"error":null
        }});
        assert!(schemas.response.is_valid(&preset_job));
        let mut swapped_preset = preset_job.clone();
        swapped_preset["result"]["kind"] = json!("save.prepare_loadout_items");
        assert!(!schemas.response.is_valid(&swapped_preset));

        let equip_plan = json!({"plan_id":"plan-2","save_id":save,"kind":"edit","source_sha256":hash,"expires_in_seconds":600,
        "preview":{"loadout_equip":{
            "positions_written":12,"equipment_changed":4,"scrolls_changed":1,
            "hell_bindings_updated":2,"active_melee_clamped":true,"soul_cores_untouched":true
        }}});
        let equip_job = json!({"protocol":1,"id":"e","ok":true,"result":{
            "job_id":"a".repeat(32),"kind":"save.prepare_loadout_equip","state":"completed","sequence":2,
            "cancellable":false,"progress":null,"result":equip_plan,"error":null
        }});
        assert!(schemas.response.is_valid(&equip_job));
        assert!(schemas.request.is_valid(
            &json!({"protocol":1,"id":"b3","method":"save.prepare_loadout_equip","params":{
                "save_id":save,"source_sha256":hash,"review_ref":hash,"equip_scope":"equipment_scrolls_and_cores"
            }})
        ));
        let equip_all_plan = json!({"plan_id":"plan-3","save_id":save,"kind":"edit","source_sha256":hash,"expires_in_seconds":600,
        "preview":{"loadout_equip":{
            "positions_written":15,"equipment_changed":4,"scrolls_changed":1,
            "hell_bindings_updated":2,"active_melee_clamped":true,"soul_cores_untouched":false,
            "soul_cores_changed":3,"prepared_onmyo_written":8,"serials_consumed":8,"seen_items_updated":1
        }}});
        let equip_all_job = json!({"protocol":1,"id":"e2","ok":true,"result":{
            "job_id":"a".repeat(32),"kind":"save.prepare_loadout_equip","state":"completed","sequence":2,
            "cancellable":false,"progress":null,"result":equip_all_plan,"error":null
        }});
        assert!(schemas.response.is_valid(&equip_all_job));
        let mut swapped_equip = equip_job.clone();
        swapped_equip["result"]["kind"] = json!("save.prepare_loadout_preset");
        assert!(!schemas.response.is_valid(&swapped_equip));

        // FB-07: shortcut_counts_unavailable is accepted in closed coverage arrays.
        let presets: Vec<_> = (0..20)
            .map(|index| json!({"index":index,"occupied":false,"level":0,"name":null,"utc_seconds":"0"}))
            .collect();
        let mut idx = json!({"protocol":1,"id":"idx","ok":true,"result":{"loadout_index":{
            "snapshot_ref":hash,"source_kind":role,
            "source_sha256": if role == "save" { json!(hash) } else { Value::Null },
            "build":"3.0.2.0","active":{"level":1,"attributes":[1,1,1,1,1,1,1]},
            "presets":presets,"coverage":["opaque_configuration","shortcut_counts_unavailable"],
            "capabilities": if role == "save" {
                json!(["inspect","export","review","prepare_items","prepare_preset","prepare_equip"])
            } else {
                json!(["inspect","export"])
            }
        }}});
        assert!(schemas.response.is_valid(&idx));
        let mut bad_cap = idx.clone();
        bad_cap["result"]["loadout_index"]["capabilities"] =
            json!(["inspect", "export", "unknown_capability"]);
        assert!(!schemas.response.is_valid(&bad_cap));
        idx["result"]["loadout_index"]["coverage"] = json!(["unknown_coverage_flag"]);
        assert!(!schemas.response.is_valid(&idx));

        // FB-04: PlayerResources closed ingot_ownership_state & ingot_ownership_reason.
        let mut pr = json!({"protocol":1,"id":"pr","ok":true,"result":{"player_resources":{
            "process_id":42,"process_birth":"77","snapshot_id":hash,"experimental":true,
            "ingot_owned":false,"ingot_ownership_state":"unavailable",
            "ingot_ownership_reason":"held_unrecognized_item_flags",
            "ingot":"0","ingot_max":"9999999999999","fragments":"10","fragments_max":"999999999",
            "glory":"500","glory_max":"2000000000","glory_editable":true,
            "current_clan_id":1,"clans":[]
        }}});
        assert!(schemas.response.is_valid(&pr));
        pr["result"]["player_resources"]["ingot_ownership_reason"] = json!("raw_pointer_leak");
        assert!(!schemas.response.is_valid(&pr));

        // B1: Scoped runtime.player_resources requests and per-module partial responses.
        assert!(schemas.request.is_valid(&json!({
            "protocol":1,"id":"pr-req-all","method":"runtime.player_resources","params":{}
        })));
        assert!(schemas.request.is_valid(&json!({
            "protocol":1,"id":"pr-req-scoped","method":"runtime.player_resources",
            "params":{"modules":["glory","clans"]}
        })));
        for bad_mods in [json!([]), json!(["ingot", "ingot"]), json!(["unknown"])] {
            assert!(!schemas.request.is_valid(&json!({
                "protocol":1,"id":"pr-req-bad","method":"runtime.player_resources",
                "params":{"modules":bad_mods}
            })));
        }
        let modules_obj = json!({
            "ingot":{"status":"not_requested"},
            "fragments":{"status":"unavailable","reason_code":"value_out_of_range"},
            "glory":{"status":"available","snapshot_id":hash,"value":"500","max":"2000000000","editable":true,"edit_block_reason":null},
            "clans":{"status":"available","snapshot_id":hash,"current_clan_id":7,"current_clan_state":"tenure_clock_unavailable","clock_reason":"clock_pointer_invalid","clans":[
                {"clan_id":3,"rank":5,"stored":"15000","tenure":"0","editable":true,"read_only_reason":null},
                {"clan_id":7,"rank":null,"stored":"15000","tenure":null,"editable":false,"read_only_reason":"tenure_clock_unavailable"}
            ]}
        });
        let mut pr_modules = json!({"protocol":1,"id":"pr-v2","ok":true,"result":{"player_resources":{
            "process_id":42,"process_birth":"77","snapshot_id":hash,"experimental":true,
            "ingot_owned":false,"ingot_ownership_state":"unavailable","ingot_ownership_reason":null,
            "ingot":"0","ingot_max":"9999999999999","fragments":"0","fragments_max":"999999999",
            "glory":"500","glory_max":"2000000000","glory_editable":true,
            "current_clan_id":7,"clans":[],
            "modules":modules_obj
        }}});
        assert!(schemas.response.is_valid(&pr_modules));
        pr_modules["result"]["player_resources"]["modules"]["fragments"]["reason_code"] =
            json!("unclosed_free_text");
        assert!(!schemas.response.is_valid(&pr_modules));
        assert!(!schemas.response.is_valid(&json!({
            "protocol":1,"id":"bad-helper-result","ok":true,"result":"signature_mismatch"
        })));

        // Boundary 1: title_progress_snapshot review & title_progress_edit accept kind: 1 (key 0..511, target "1").
        assert!(schemas.request.is_valid(&json!({
            "protocol":1,"id":"tp-ev-rev","method":"runtime.title_progress_snapshot",
            "params":{"edit_version":1,"prestige_snapshot_id":hash,"review":{"kind":1,"key":42,"snapshot_id":hash,"target":"1"}}
        })));
        assert!(!schemas.request.is_valid(&json!({
            "protocol":1,"id":"tp-ev-rev-bad","method":"runtime.title_progress_snapshot",
            "params":{"edit_version":1,"prestige_snapshot_id":hash,"review":{"kind":1,"key":512,"snapshot_id":hash,"target":"1"}}
        })));
        assert!(schemas.request.is_valid(&json!({
            "protocol":1,"id":"tp-ev-edit","method":"runtime.title_progress_edit",
            "params":{"kind":1,"key":42,"operation_id":"11111111-1111-4111-8111-111111111111",
                "process_id":42,"process_birth":"77","owner_binding":hash,"snapshot_id":hash,
                "prestige_snapshot_id":hash,"review_id":hash,"target":"1","confirmed":true}
        })));
        assert!(!schemas.request.is_valid(&json!({
            "protocol":1,"id":"tp-ev-edit-bad","method":"runtime.title_progress_edit",
            "params":{"kind":1,"key":42,"operation_id":"11111111-1111-4111-8111-111111111111",
                "process_id":42,"process_birth":"77","owner_binding":hash,"snapshot_id":hash,
                "prestige_snapshot_id":hash,"review_id":hash,"target":"2","confirmed":true}
        })));
    }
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
        let schemas = compile_schemas(
            "runtime",
            include_bytes!("../../../../packages/contracts/protected-request.schema.json"),
            include_bytes!("../../../../packages/contracts/protected-response.schema.json"),
            installed,
        )?;
        let valid = |frame: &Value| schemas.response.is_valid(frame);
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
        "../../../../packages/contracts/protected-response.schema.json"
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
        "../../../../packages/contracts/protected-response.schema.json"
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
