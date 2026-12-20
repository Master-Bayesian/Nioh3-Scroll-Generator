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
    let shop = object(
        json!({"id":string,"group":uint,"category":category,"item_type":kind,
        "price":uint,"bought":uint,"remaining":{"type":["integer","null"],"minimum":0}}),
    );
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
    let result = object(json!({"skill_capacity":report,"map_calibration":calibration}));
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
        extend_skill_capacity(&mut request, &mut response)?;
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
                    p.insert(
                        "game_file_version".into(),
                        json!({"enum":["3.0.1.0","3.0.2.0"]}),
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
    assert_eq!(
        installed.digest,
        "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7"
    );
    let save_edit = json!({
        "protocol": 1,
        "id": "enh",
        "method": "save.prepare_character_edit",
        "params": {
            "save_id": "b".repeat(32),
            "source_sha256": "a".repeat(64),
            "equipment": [{"slot_index": 0, "patch": {"enhanced_skill": 0x91B3}}]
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
