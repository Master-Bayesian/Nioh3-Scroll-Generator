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
        let mut schemas = [parse(&request_bytes)?, parse(&response_bytes)?];
        let [request_schema, response_schema] = &mut schemas;
        allow_scroll_dispatched_unverified(response_schema);
        extend_skill_capacity(request_schema, response_schema)?;
        let request = jsonschema::validator_for(&schemas[0]).map_err(|error| error.to_string())?;
        let response = jsonschema::validator_for(&schemas[1]).map_err(|error| error.to_string())?;
        let mut digest = Sha256::new();
        digest.update(&request_bytes);
        digest.update(&response_bytes);
        Ok(Self {
            digest: format!("{:x}", digest.finalize()),
            schemas,
            request,
            response,
        })
    }

    /// Compile the installed profile without changing the wire digest.
    pub fn enable_pc30001(&mut self) -> Result<(), String> {
        let [mut request, mut response] = self.schemas.clone();
        extend(&mut request);
        extend(&mut response);
        response["definitions"]["InventorySnapshot"]["properties"]["game_version"] =
            json!({"enum":["2.0.2.0","3.0.1.0","3.0.2.0"]});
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
        self.response.is_valid(payload)
    }
}

#[test]
fn installed_contract() -> Result<(), String> {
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
    for version in ["3.0.1.0", "3.0.2.0"] {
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
    assert!(!base_contract.request_valid(&save_edit));
    assert!(c.request_valid(&save_edit));
    let mut bad_edit = save_edit.clone();
    bad_edit["params"]["equipment"][0]["patch"]["enhanced_skill"] = json!(65536);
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
