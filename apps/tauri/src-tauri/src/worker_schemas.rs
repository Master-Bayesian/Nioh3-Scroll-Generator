//! Installed-only additions to the worker contracts. The byte digest always
//! identifies the unmodified files shared with the workers.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn allow_scroll_dispatched_unverified(response: &mut Value) {
    if let Some(states) =
        response["definitions"]["LiveAddOperation"]["properties"]["state"]["enum"].as_array_mut()
    {
        if !states.iter().any(|entry| entry == "dispatched_unverified") {
            states.push(json!("dispatched_unverified"));
        }
    }
}

pub(super) struct Schemas {
    pub request: jsonschema::Validator,
    pub response: jsonschema::Validator,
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
    let parse = |bytes: &[u8]| serde_json::from_slice::<Value>(bytes).map_err(|e| e.to_string());
    let mut request = parse(request_bytes)?;
    let mut response = parse(response_bytes)?;
    if matches!(role, "save" | "runtime") {
        allow_scroll_dispatched_unverified(&mut response);
    }
    if pc30001 {
        match role {
            "offline_search" => extend_search(&mut request, &mut response)?,
            "save" | "runtime" => extend_protected(&mut request, &mut response)?,
            _ => return Err("INVALID_ROLE".into()),
        }
    }
    let compile = |v: &Value| jsonschema::validator_for(v).map_err(|e| e.to_string());
    Ok(Schemas {
        request: compile(&request)?,
        response: compile(&response)?,
        digest: format!("{:x}", digest.finalize()),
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
            if let Some(Value::Object(p)) = map.get_mut("properties") {
                if let Some(report) = p.get_mut("compatibility") {
                    *report = nioh3_pc30001::compatibility_schema();
                }
                if p.contains_key("seed_accelerator_abi") && p.contains_key("context_digest") {
                    p.insert("game_file_version".into(), json!({"enum":["3.0.1.0","3.0.2.0"]}));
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
    response["definitions"]["InventorySnapshot"]["properties"]["game_version"] =
        json!({"enum":["2.0.2.0","3.0.1.0","3.0.2.0"]});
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
fn installed_inventory_snapshot_versions() -> Result<(), String> {
    let request = include_bytes!("../../../../packages/contracts/protected-request.schema.json");
    let response = include_bytes!("../../../../packages/contracts/protected-response.schema.json");
    let legacy = compile_schemas("runtime", request, response, false)?;
    let installed = compile_schemas("runtime", request, response, true)?;
    assert_eq!(installed.digest, legacy.digest);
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
    for version in ["3.0.1.0", "3.0.2.0"] {
        inventory["result"]["game_version"] = json!(version);
        assert!(installed.response.is_valid(&inventory), "{version}");
        assert!(!legacy.response.is_valid(&inventory), "{version}");
    }
    inventory["result"]["game_version"] = json!("3.0.3.0");
    assert!(!installed.response.is_valid(&inventory));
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
            "search.start" | "search.feasibility" => &mut props["query"]["properties"],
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
    for key in ["cuda_pivot", "directcompute_pivot"] {
        caps[key] = json!({"type":"boolean"});
    }
    let catalog = &mut definitions["SearchCatalog"]["properties"];
    catalog["record_type"] = json!({"enum":[0x1e82,0x516d,0xe604,0xdd82,0xd523]});
    catalog["revision"] = json!({"enum":[1,2]});
    catalog["mode_mask"] = json!({"enum":[1,2,4]});
    // Both the inline preview and job results carry the same candidate.
    let candidate = &mut definitions["JobSnapshot"]["properties"]["candidates"]["items"];
    let p = &mut candidate["properties"];
    p["playthrough"] = json!({"enum":[1,2,3,4,5]});
    p["level"] = json!({"type":"integer","minimum":1,"maximum":200});
    p["evidence"] = json!({"const":"bounded_installed_replay"});
    let aux = &mut p["auxiliary"]["anyOf"][0]["properties"];
    aux["descriptor_flags"] =
        json!({"type":"array","items":{"type":"boolean"},"minItems":3,"maxItems":3});
    for key in ["mode", "selector"] {
        aux[key] = json!({"type":"integer","minimum":0});
    }
    let effect = &p["effects"]["items"];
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
    Ok(())
}
