// Shared worker and broker response tests. No frozen schema edits.
fn check_held_scroll_jobs(valid: impl Fn(&Value) -> bool) {
    for (form, rarity, held) in [
        ("CarriedUnfinishedR5", 5, true),
        ("LegacySevenSlotR4", 4, true),
        ("Rev1EyeDemotedR4", 4, true),
        ("Standard", 4, false),
    ] {
        for matched in [true, false] {
            let phases = if rarity == 4 {
                vec!["stage_one", "final"]
            } else {
                vec!["final"]
            };
            let effects = (0..7)
                .map(|slot| {
                    let id = match (form, slot) {
                        ("CarriedUnfinishedR5", 2) => 1,
                        ("LegacySevenSlotR4", 6) => 42,
                        (_, 6) => u32::MAX,
                        _ => 100 + slot,
                    };
                    json!({"slot_index":slot,"prefix":0,"effect_id":id,"value":0,
                    "metadata":0,"tail_0":0,"tail_1":0})
                })
                .collect::<Vec<_>>();
            let observed = json!({"record_type":1,"playthrough":4,"seed":1,
                "level":180,"rarity":rarity,"effects":effects});
            let mut expected = observed.clone();
            if !matched {
                expected["effects"][0]["effect_id"] = json!(999);
            }
            let results = phases
                .into_iter()
                .map(|phase| {
                    let mut row = json!({"phase":phase,"matched":matched,
                    "expected_projection":expected,
                    "mismatches":if matched {vec![]} else {vec!["effects[0].effect_id"]}});
                    if held && !matched {
                        row["history_dependent"] = json!(true);
                        row["context_note"] = json!("prior_scroll_history_unknown");
                    }
                    row
                })
                .collect::<Vec<_>>();
            let context = json!({
                "product_version":"0.8.20","game_profile":"pc","game_file_version":"3.0.2.0",
                "versioned_resource_dir":null,"bundle_digest":null,"versioned_digest":null,
                "resources_digest":"test","algorithm_version":"test","policy_version":"test",
                "context_digest":"test","legacy_context_digest":null,"production_authority":false,
                "seed_accelerator_abi":null,"seed_accelerator_build_id":null
            });
            let status = if matched {
                "proven_reachable"
            } else {
                "no_violation_found_unproven"
            };
            let evidence = json!({
                "attempted":true,"matched":matched,"matched_phase":matched.then_some("final"),
                "compared_fields":["effects"],"ignored_fields":[],
                "observed_projection":observed,"phase_results":results
            });
            let row = json!({
                "slot_index":0,"record_offset":0,"record_sha256":"a".repeat(64),
                "record_type":1,"playthrough":4,"seed":1,"level":180,"rarity":rarity,
                "coverage_scope":"generated_effect_projection","status":status,
                "reasons":[],"replay_evidence":evidence
            });
            let audit = json!({
                "save_id":"fixture","snapshot_id":"fixture","source_sha256":"a".repeat(64),
                "status":status,"coverage_scope":"generated_effect_projection",
                "context":context,"rows":[row]
            });
            let frame = json!({"protocol":1,"id":"audit","ok":true,"result":{
                "job_id":"a".repeat(32),"kind":"save.audit_scrolls","state":"completed",
                "sequence":1,"cancellable":false,"progress":null,"error":null,"result":audit
            }});
            assert!(valid(&frame), "{form} matched={matched}");
            for (key, bad) in [
                ("unrelated", json!(true)),
                ("history_dependent", json!(1)),
                ("context_note", json!(false)),
            ] {
                let mut invalid = frame.clone();
                invalid["result"]["result"]["rows"][0]["replay_evidence"]["phase_results"][0]
                    [key] = bad;
                assert!(!valid(&invalid), "{form} {key}");
            }
        }
    }
}
