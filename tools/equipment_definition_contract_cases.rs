// Both the worker and the Tauri broker must accept the same Save and Live projections.
fn check_unlocked_slots(valid: impl Fn(&Value) -> bool) {
    for mut result in [
        json!({"save_id":"a".repeat(32),"source_sha256":"a".repeat(64)}),
        json!({"source":"runtime","game_version":"3.0.2.0","process_id":42}),
    ] {
        result["equipment_slots"] = json!(1);
        result["currencies"] = json!({"amrita":0,"gold":0});
        result["equipment"] = json!([{
            "slot_index":0,"item_id":0x3ace,"appearance_id":0x3ace,"quantity":1,
            "level":190,"level_before_forge":190,"plus":46,"familiarity":0,
            "inventory_key":1,"seed":1,"rarity":5,
            "effects":[{"index":5,"effect_id":0x4fa3,"value":0}],
            "audit":{"natural":true,"findings":[],"unlocked_slots":[5],
                "info":[{"code":"blacksmith_temperable_grace","slot":5}]}
        }]);
        let save = result.get("save_id").is_some();
        if save {
            result = json!({"job_id":"a".repeat(32),"kind":"save.character","state":"completed",
                "sequence":1,"cancellable":false,"progress":null,"error":null,"result":result});
        }
        let mut reply = json!({"protocol":1,"id":"character","ok":true,"result":result});
        assert!(valid(&reply), "{reply}");
        let body = if save {
            &mut reply["result"]["result"]
        } else {
            &mut reply["result"]
        };
        body["equipment"][0]["audit"]["unlocked_slots"] = json!([7]);
        assert!(!valid(&reply));
    }
}
