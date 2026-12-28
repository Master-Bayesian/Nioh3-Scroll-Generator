//! PC 3.x additions to the frozen protected schemas.
//!
//! The worker and the desktop host both compile this file. A field known to
//! only one of them makes the host drop a valid reply and close the worker.
use serde_json::{json, Value};

pub(super) fn extend(value: &mut Value) {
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
