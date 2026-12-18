use serde_json::{json, Value};

/// The broker and protected host accept the same three runtime reports.
pub fn compatibility_schema() -> Value {
    json!({"oneOf":[
        {"const":{"present":false}},
        {"const":{"cancelled":true,"accepted":false}},
        {"type":"object","additionalProperties":false,
         "required":["present","game_version","accepted","warning","differences","reference_match","hard_blocks","backup","plan"],
         "properties":{
            "present":{"const":true},"process_id":{"type":"integer"},"process_creation_time":{"type":"integer"},
            "executable":{"type":"string"},"game_version":{"type":"string"},"sha256":{"type":"string"},
            "reference_match":{"type":"boolean"},"warning":{"type":"boolean"},"accepted":{"type":"boolean"},
            "backup":{"type":["object","null"]},"plan":{"type":["object","null"]},"probe":{"type":"object"},
            "features":{"type":"object","additionalProperties":{"type":"boolean"}},
            "operation_scoped_features":{"type":"array","items":{"type":"string"}},
            "hard_blocks":{"type":"array","items":{"type":"object","additionalProperties":false,
                "required":["code","detail"],"properties":{"code":{"type":"string"},"detail":{"type":"string"}}}},
            "differences":{"type":"array","items":{"type":"object","additionalProperties":false,
                "required":["code","expected","actual"],"properties":{
                    "code":{"enum":["live_write_acceptance_pending","game_version","executable_sha256","character_layout_evidence"]},
                    "expected":{"type":"string"},"actual":{"type":"string"}
                }}}
         },
         "if":{"properties":{"game_version":{"enum":["3.0.1.0","3.0.2.0"]}}},
         "then":{"properties":{"reference_match":{"const":false},"warning":{"const":true},
             "differences":{"contains":{"properties":{"code":{"const":"live_write_acceptance_pending"}}}}}}
        }
    ]})
}
