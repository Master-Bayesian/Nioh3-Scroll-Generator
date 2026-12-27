use super::*;

fn base_r5_query(playthrough: u8, calamity_extra: bool) -> Value {
    json!({
        "playthrough": playthrough,
        "calamity_extra": calamity_extra,
        "revision": 2,
        "rarity": 5,
        "level": 200,
        "primary_effect_ids": [],
        "required_secondary_ids": [],
        "required_secondary_id_groups": [],
        "grace_effect_id": null,
        "minimum_roll_percent_by_effect_id": [],
        "auxiliary": {
            "required_terrain_effect_keys": [],
            "required_terrain_effect_key_groups": [],
            "required_special_rule_keys": [],
            "required_special_rule_key_groups": [],
            "required_enemy_lookup_keys": [],
            "required_enemy_lookup_key_groups": []
        }
    })
}

fn load_source() -> Option<(PathBuf, Arc<engine::Materializer>)> {
    std::env::var_os("NIOH3_PC30001_EXECUTABLE")?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = Arc::new(engine::Materializer::with_resource_version(
        &root.join("data"),
        "r5 revision tests",
        Some(nioh3_data::PC30101_VERSION),
    ));
    Some((root, source))
}

#[test]
fn r5_revision_prediction_mapped_and_unmapped_invariants() {
    let Some((_, source)) = load_source() else {
        return;
    };
    let pc = source.pc().unwrap();

    // 1. Mapped R5 (NG5 Calamity Deep): 6 raw slots, Grace at slot 6 -> Revision at slot 6, Grace moved to slot 7.
    let mapped_params = json!({
        "playthrough": 5, "calamity_extra": true, "revision": 2, "rarity": 5, "level": 200, "seed": 0x13579
    });
    let (candidate, payload, transfer, _) = pc.compose(&mapped_params, Some(1)).unwrap();
    assert_eq!(candidate.effects.len(), 6);
    assert!(
        candidate.effects[5].metadata & 0x20000 != 0,
        "base R5 slot 6 is Grace"
    );
    assert!(
        transfer.get("revision_prediction").is_none(),
        "transfer must omit revision_prediction"
    );
    let pred = &payload["revision_prediction"];
    let pred_effects = pred["effects"].as_array().expect("7 projected effects");
    assert_eq!(pred_effects.len(), 7);
    assert_eq!(pred["painting_slot"].as_u64(), Some(6));
    assert!(pred["painting_attempts"]
        .as_u64()
        .is_some_and(|n| (1..=6).contains(&n)));
    assert_eq!(
        pred_effects[6]["metadata"].as_u64().unwrap() & 0x20000,
        0x20000,
        "Grace must shift to slot 7"
    );
    assert_eq!(
        pred_effects[6]["effect_id"].as_u64().unwrap(),
        u64::from(candidate.effects[5].effect_id),
        "Grace effect ID must remain unchanged"
    );
    for (idx, item) in pred_effects.iter().enumerate() {
        assert_eq!(item["slot"].as_u64(), Some(idx as u64 + 1));
    }

    // 2. Unmapped R5 (NG1, no Grace pool): 6 raw ordinary slots -> Revision appends at slot 7.
    let unmapped_params = json!({
        "playthrough": 1, "calamity_extra": false, "revision": 2, "rarity": 5, "level": 200, "seed": 0x2468a
    });
    let (u_candidate, u_payload, u_transfer, _) = pc.compose(&unmapped_params, Some(1)).unwrap();
    assert_eq!(u_candidate.effects.len(), 6);
    assert!(u_candidate
        .effects
        .iter()
        .all(|e| e.metadata & 0x20000 == 0));
    assert!(u_transfer.get("revision_prediction").is_none());
    let u_pred = &u_payload["revision_prediction"];
    let u_effects = u_pred["effects"]
        .as_array()
        .expect("7 projected unmapped effects");
    assert_eq!(u_effects.len(), 7);
    assert_eq!(u_pred["painting_slot"].as_u64(), Some(7));
    assert!(u_pred["painting_attempts"]
        .as_u64()
        .is_some_and(|n| (1..=6).contains(&n)));

    // 3. Reject include_revision_prediction=true outside R5.
    let mut bad = base_r5_query(5, true);
    bad["rarity"] = json!(4);
    bad["include_revision_prediction"] = json!(true);
    let err = SearchQuery::for_version(&bad, true).unwrap_err();
    assert_eq!(err.code, "REVISION_PREDICTION_UNSUPPORTED");

    // 4. Even without stage promotion, a reveal can supply a star before Revision.
    let mut ng1_star_off = base_r5_query(1, false);
    ng1_star_off["require_star_effect"] = json!(true);
    ng1_star_off["include_revision_prediction"] = json!(false);
    let mut q_off = SearchQuery::for_version(&ng1_star_off, true).unwrap();
    pc.resolve(&mut q_off).unwrap();
    let p_ng1 = Profile::parse(&query_params(&q_off, 0)).unwrap();
    let promo_ng1 = generation::promotion(&pc.r, p_ng1.ctx).unwrap();
    assert!(crate::feasibility::validate_pc30001_query_feasibility(
        &pc.r,
        p_ng1.ctx,
        p_ng1.revision,
        pc.map(p_ng1).is_some(),
        p_ng1.mask,
        promo_ng1,
        &q_off
    )
    .is_ok());
    let mut ng1_star_on = ng1_star_off.clone();
    ng1_star_on["include_revision_prediction"] = json!(true);
    let mut q_on = SearchQuery::for_version(&ng1_star_on, true).unwrap();
    pc.resolve(&mut q_on).unwrap();
    assert!(crate::feasibility::validate_pc30001_query_feasibility(
        &pc.r,
        p_ng1.ctx,
        p_ng1.revision,
        pc.map(p_ng1).is_some(),
        p_ng1.mask,
        promo_ng1,
        &q_on
    )
    .is_ok());
}

#[test]
fn r5_revision_gpu_relaxed_superset_matches_cpu_exhaustively() {
    let Some((root, source)) = load_source() else {
        return;
    };
    let pc = source.pc().unwrap();
    let cuda = pc3::Device::load(&root, None, pc3::Backend::Cuda).map(Arc::new);
    let dc = pc3::Device::load(&root, None, pc3::Backend::DirectCompute).map(Arc::new);
    if cuda.is_none() && dc.is_none() {
        eprintln!("Skipped GPU differential parity: no PC3 GPU device available");
        return;
    }

    // Find a real NG5 Calamity Deep R5 witness whose painted slot 6 carries an effect ID
    // NOT present in its base 6-effect scroll, plus a painted-only star witness if present.
    let mut q_base = SearchQuery::for_version(&base_r5_query(5, true), true).unwrap();
    pc.resolve(&mut q_base).unwrap();
    let p = Profile::parse(&query_params(&q_base, 0)).unwrap();
    let natural_pivot = Pivot::Natural {
        values: (0..=u16::MAX).collect(),
    };
    const TEST_SPAN: u64 = 16_384;
    let mut painted_only = None;
    let mut painted_star_only = None;
    for trial in 1..=TEST_SPAN {
        let Some(seed) = pivot_seed(&natural_pivot, trial).unwrap() else {
            continue;
        };
        let (cand, payload, _, _) = pc
            .compose(&query_params(&q_base, seed), Some(trial))
            .unwrap();
        let pred_effects = payload["revision_prediction"]["effects"]
            .as_array()
            .unwrap();
        let painted_id = pred_effects[5]["effect_id"].as_u64().unwrap() as u32;
        let painted_roll = pred_effects[5]["roll_percent"].as_u64().unwrap_or(0) as u32;
        let painted_star = pred_effects[5]["metadata"].as_u64().unwrap() & 0x40000 != 0;
        let revealed = payload["first_clear"]
            .get("effects")
            .unwrap_or(&payload["effects"])
            .as_array()
            .unwrap();
        let base_has_id = revealed.iter().any(|e| e["effect_id"] == painted_id);
        let base_has_star = revealed.iter().any(|e| {
            let metadata = e["metadata"].as_u64().unwrap();
            metadata & 0x60000 == 0x40000
        });
        if painted_only.is_none() && !base_has_id && painted_roll > 0 {
            painted_only = Some((
                seed,
                trial,
                cand.effects[0].effect_id,
                painted_id,
                painted_roll,
            ));
        }
        if painted_star_only.is_none() && painted_star && !base_has_star {
            painted_star_only = Some((seed, trial, painted_id));
        }
        if painted_only.is_some() && painted_star_only.is_some() {
            break;
        }
    }
    let (po_seed, _po_trial, po_primary, po_painted_id, po_roll) =
        painted_only.expect("painted-only secondary witness in first window");

    let run_compare = |label: &str, json_q: Value, start: u64, span: u64| {
        let mut q = SearchQuery::for_version(&json_q, true).unwrap();
        pc.resolve(&mut q).unwrap();
        let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
        let relaxed = fused_superset(&q);
        let plan_query = relaxed.as_ref().unwrap_or(&q);
        let plan = plan::Plan::compile(&pc.r, p, plan_query, &pivot, pc.map(p)).unwrap();
        let cpu_scan = Scan {
            preference: SeedBackendPreference::Auto,
            d3d11_mode: DirectComputeMode::Auto,
            backend: None,
            fused: None,
            continuation: None,
            pivot: pivot.clone(),
            source: source.clone(),
        };
        let req = BatchRequest {
            query: &q,
            level: q.level,
            result_count: 500,
            max_trials_per_batch: span,
            start_after_trial: start,
            allow_cpu_fallback: true,
        };
        let cpu_res = cpu_scan.collect(&req, &mut |_| {}, &|| false).unwrap();
        let cpu_seeds: Vec<u32> = cpu_res.matches.iter().map(|m| m.seed).collect();

        for (dev_name, dev) in [("CUDA", &cuda), ("DirectCompute", &dc)] {
            let Some(dev) = dev else { continue };
            let dev_relaxed = fused_superset_for_device(&q, dev.supports_full_projection());
            let dev_plan_query = dev_relaxed.as_ref().unwrap_or(&q);
            let gpu_plan = plan::Plan::compile(&pc.r, p, dev_plan_query, &pivot, pc.map(p)).unwrap();
            let gpu_scan = Scan {
                preference: SeedBackendPreference::Auto,
                d3d11_mode: DirectComputeMode::Auto,
                backend: None,
                fused: Some(
                    Fused::new(dev.clone(), gpu_plan, root.clone())
                        .with_relaxed_query(dev_relaxed),
                ),
                continuation: Some(continuation_identity_for_query(
                    plan.identity(),
                    p,
                    &q,
                    false,
                )),
                pivot: pivot.clone(),
                source: source.clone(),
            };
            let mut gpu_req = req.clone();
            gpu_req.allow_cpu_fallback = false;
            let gpu_res = gpu_scan.collect(&gpu_req, &mut |_| {}, &|| false).unwrap();
            let gpu_seeds: Vec<u32> = gpu_res.matches.iter().map(|m| m.seed).collect();
            assert_eq!(
                gpu_seeds, cpu_seeds,
                "{label}: {dev_name} seeds diverged from CPU"
            );
            assert_eq!(
                gpu_res.next_start_after_trial, cpu_res.next_start_after_trial,
                "{label}: {dev_name} cursor diverged from CPU"
            );
        }
        (cpu_seeds, plan.identity())
    };

    // Case A: painted-only secondary + roll min (inclusive=true must find witness, false must NOT).
    let mut q_sec = base_r5_query(5, true);
    q_sec["required_secondary_ids"] = json!([po_painted_id]);
    q_sec["minimum_roll_percent_by_effect_id"] = json!([[po_painted_id, po_roll]]);
    q_sec["include_revision_prediction"] = json!(true);
    let (hits_on, _) = run_compare(
        "painted_only_secondary_on",
        q_sec.clone(),
        0,
        TEST_SPAN,
    );
    assert!(
        hits_on.contains(&po_seed),
        "expected painted-only witness {po_seed}"
    );

    let mut q_sec_off = q_sec.clone();
    q_sec_off["include_revision_prediction"] = json!(false);
    let (hits_off, _) = run_compare(
        "painted_only_secondary_off",
        q_sec_off,
        0,
        TEST_SPAN,
    );
    assert!(
        !hits_off.contains(&po_seed),
        "opt-out must NOT match painted-only witness"
    );

    // Case B: continuation identity must differ between include_revision_prediction true and false.
    let q_on_parsed = SearchQuery::for_version(&q_sec, true).unwrap();
    let mut q_off_json = q_sec.clone();
    q_off_json["include_revision_prediction"] = json!(false);
    let q_off_parsed = SearchQuery::for_version(&q_off_json, true).unwrap();
    let id_on = continuation_identity_for_query("base".into(), p, &q_on_parsed, false);
    let id_off = continuation_identity_for_query("base".into(), p, &q_off_parsed, false);
    assert_ne!(id_on, id_off);

    // Case C: painted-only secondary WITH named primary (PrimaryPivot + relaxed superset!).
    let mut q_prim_sec = base_r5_query(5, true);
    q_prim_sec["primary_effect_ids"] = json!([po_primary]);
    q_prim_sec["required_secondary_ids"] = json!([po_painted_id]);
    q_prim_sec["include_revision_prediction"] = json!(true);
    let (hits_pp, _) = run_compare("primary_pivot_relaxed", q_prim_sec, 0, TEST_SPAN);
    assert!(!hits_pp.is_empty());

    // Case D: painted-only star (if witness found in first window).
    if let Some((star_seed, star_trial, _)) = painted_star_only {
        let mut q_star = base_r5_query(5, true);
        q_star["require_star_effect"] = json!(true);
        q_star["include_revision_prediction"] = json!(true);
        let win_start = (star_trial - 1) / TEST_SPAN * TEST_SPAN;
        let (star_on, _) = run_compare(
            "painted_star_on",
            q_star.clone(),
            win_start,
            TEST_SPAN,
        );
        assert!(star_on.contains(&star_seed));
        q_star["include_revision_prediction"] = json!(false);
        let (star_off, _) = run_compare("painted_star_off", q_star, win_start, TEST_SPAN);
        assert!(!star_off.contains(&star_seed));
    }

    // Case E: distinct effect_occurrences (painted slot cannot satisfy two requirements).
    let mut q_occ = base_r5_query(5, true);
    q_occ["include_revision_prediction"] = json!(true);
    q_occ["effect_occurrences"] = json!([
        {"scope": "secondary", "alternatives": [{"effect_id": po_painted_id, "minimum_roll_percent": 0}]},
        {"scope": "secondary", "alternatives": [{"effect_id": po_painted_id, "minimum_roll_percent": 0}]}
    ]);
    let (occ_hits, _) = run_compare("distinct_occurrences", q_occ, 0, TEST_SPAN);
    assert!(
        !occ_hits.contains(&po_seed),
        "single painted slot must not satisfy two distinct occurrences"
    );

    eprintln!(
        "R5 Revision differential parity OK (painted_only={po_seed}, primary_pivot_hits={})",
        hits_pp.len()
    );
}

#[test]
fn r5_revision_assembly_uses_stored_level_before_painting() {
    let Some((_, source)) = load_source() else {
        return;
    };
    let pc = source.pc().unwrap();
    let mut raw = base_r5_query(5, false);
    raw["primary_effect_ids"] = json!([41286]);
    raw["required_secondary_ids"] = json!([58081, 38873, 19976]);
    raw["grace_effect_id"] = json!(32462);
    raw["include_revision_prediction"] = json!(true);
    let mut query = SearchQuery::for_version(&raw, true).unwrap();
    pc.resolve(&mut query).unwrap();
    let seed = 0x1912_b0f0;
    let hit = pc.materialize(&query, seed, 1).unwrap();
    assert_eq!(hit.auxiliary_match, Some(true));
    assert_eq!(hit.projected_effects.unwrap()[5].effect_id, 19976);
    let mut params = query_params(&query, seed);
    let (candidate, payload, transfer, _) = pc.compose(&params, Some(1)).unwrap();
    assert_eq!(candidate.seed, seed);
    assert_eq!(transfer["record_type"], 0xd523);
    assert_eq!(transfer["mode_mask"], 2);
    assert_eq!(payload["revision_prediction"]["painting_attempts"], 1);
    let expected = [
        (41286, 0xecc5, 150, 0x44d5c, 0),
        (58081, 0x432, 0, 0xd5c, 1),
        (38873, 0x3800, 68, 0x195d, 0),
        (10966, 0xe538, 34, 0x962, 0),
        (41127, 0xf0be, 388, 0x145e, 0),
        (32462, 0xe3cd, 0, 0x20c00, 0),
    ];
    assert_eq!(candidate.effects.len(), expected.len());
    for (effect, (id, prefix, value, metadata, tail)) in candidate.effects.iter().zip(expected) {
        assert_eq!(
            (
                effect.effect_id,
                effect.prefix,
                effect.value,
                effect.metadata,
                effect.tail_0,
                effect.tail_1
            ),
            (id, prefix, value, metadata, 0, tail)
        );
    }
    for obj in [&payload, &transfer] {
        assert_eq!(obj["effects"], obj["stage_one_effects"]);
        assert_eq!(obj["effects"][4]["value"], 388);
    }
    let profile = Profile::parse(&params).unwrap();
    assert_eq!(profile.ctx.grade.value_level(200), 210);
    assert_eq!(
        pc.r.normalize_slot(41127, 94, 210, false, false)
            .unwrap()
            .value,
        407
    );
    params["level"] = json!(180);
    let (lower, _, _, _) = pc.compose(&params, None).unwrap();
    assert_eq!(
        lower.effects[4].value,
        pc.r.normalize_slot(41127, 94, 180, false, false)
            .unwrap()
            .value
    );
    assert_ne!(lower.effects[4].value, 388);
    for level in [0, 201] {
        params["level"] = json!(level);
        assert!(pc.compose(&params, None).is_err());
    }
    for (ng, grade, revision, extra) in [
        (3, 3, 1, false),
        (4, 4, 2, false),
        (5, 5, 1, true),
        (5, 5, 2, false),
    ] {
        let (_,data,tx,_)=pc.compose(&json!({"playthrough":ng,"seed":42,"revision":revision,"rarity":grade,"calamity_extra":extra}),None).unwrap();
        assert_eq!(tx["stage_one_effects"], data["stage_one_effects"]);
        assert_eq!(tx["effects"], data["effects"]);
        if grade == 4 {
            assert_ne!(tx["effects"], tx["stage_one_effects"]);
        }
    }
}

// Fresh installation, first clear, Finishing Touches and Revision have
// different effect blocks. These witnesses pin the public search contract.
#[test]
fn fresh_clear_search_and_green_upgrade_use_the_displayed_stage() {
    let Some((_, source)) = load_source() else {
        return;
    };
    let pc = source.pc().unwrap();
    let mut raw = base_r5_query(5, true);
    raw["level"] = json!(190);
    let make = |raw: &Value| {
        let mut q = SearchQuery::for_version(raw, true).unwrap();
        pc.resolve(&mut q).unwrap();
        q
    };
    let check = |q: &SearchQuery, seed, expected| {
        let m = pc.materialize(q, seed, 1).unwrap();
        assert_eq!(crate::jobs::accepts(q, &m), expected, "seed {seed}, {q:?}");
        if expected {
            let p = Profile::parse(&query_params(q, seed)).unwrap();
            let promo = generation::promotion(&pc.r, p.ctx).unwrap();
            crate::feasibility::validate_pc30001_query_feasibility(
                &pc.r,
                p.ctx,
                p.revision,
                pc.map(p).is_some(),
                p.mask,
                promo,
                q,
            )
            .unwrap();
        }
        m
    };
    let ids = |items: &Value| {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["effect_id"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    let seed = 981_716_930;
    let (candidate, data, transfer, _) =
        pc.compose(&query_params(&make(&raw), seed), None).unwrap();
    assert_eq!(candidate.effects[2].effect_id, 4949);
    assert_eq!(
        ids(&transfer["effects"]),
        [26518, 58081, 4949, 44092, 43928, 20120]
    );
    assert_eq!(transfer["stage_one_effects"], transfer["effects"]);
    assert_eq!(data["effects"], transfer["effects"]);
    assert_eq!(data["candidate_id"], transfer["candidate_id"]);
    for key in ["first_clear", "search_stage", "revision_prediction"] {
        assert!(transfer.get(key).is_none());
    }
    assert_eq!(data["first_clear"]["replacement_slot"], 3);
    let after = &data["first_clear"]["effects"];
    assert_eq!(ids(after), [26518, 58081, 44634, 44092, 43928, 20120]);
    assert_eq!(after[2]["roll_percent"], 93);
    assert_ne!(after[2]["metadata"].as_u64().unwrap() & 0x40000, 0);
    assert_eq!(after[3]["value"], 49);
    for i in [0, 1, 3, 4, 5] {
        assert_eq!(after[i], transfer["effects"][i]);
    }
    let revision = &data["revision_prediction"];
    assert_eq!(revision["painting_attempts"], 1);
    assert_eq!(
        ids(&revision["effects"]),
        [26518, 58081, 44634, 44092, 43928, 15994, 20120]
    );
    // Ordinary completion on the original six slots is a separate input.
    assert_eq!(data["completion"]["effects"][2]["effect_id"], 4949);
    assert_eq!(data["completion"]["effects"][5]["effect_id"], 41286);
    raw["primary_effect_ids"] = json!([26518]);
    raw["required_secondary_ids"] = json!([44634, 43928]);
    raw["minimum_roll_percent_by_effect_id"] = json!([[44634, 93]]);
    raw["require_star_effect"] = json!(true);
    let q = make(&raw);
    let hit = check(&q, seed, true);
    assert!(fused_superset(&q)
        .unwrap()
        .required_secondary_ids
        .is_empty());
    assert_eq!(hit.payload["first_clear"]["effects"], *after);
    assert_eq!(hit.payload["search_stage"], "first_clear");
    assert_eq!(hit.candidate.effects, candidate.effects);
    raw["minimum_roll_percent_by_effect_id"] = json!([[44634, 94]]);
    check(&make(&raw), seed, false);
    raw["minimum_roll_percent_by_effect_id"] = json!([]);
    raw["required_secondary_ids"] = json!([4949]);
    check(&make(&raw), seed, false);
    raw["required_secondary_ids"] = json!([15994, 44634, 43928]);
    check(&make(&raw), seed, false);
    raw["include_revision_prediction"] = json!(true);
    assert_eq!(
        check(&make(&raw), seed, true).payload["search_stage"],
        "revision"
    );
    raw["required_secondary_ids"] = json!([41286]);
    check(&make(&raw), seed, false);

    let mut green = base_r5_query(5, true);
    green["rarity"] = json!(4);
    green["level"] = json!(190);
    green["masterpiece_grace_ids"] = json!([52840]);
    for seed in [897_778_371, 897_778_563, 897_778_777] {
        let q = make(&green);
        let hit = check(&q, seed, true);
        let (_, preview, transfer, _) = pc.compose(&query_params(&q, seed), None).unwrap();
        assert_eq!(hit.payload["search_stage"], "finishing_touches");
        assert_eq!(transfer["rarity"], 4);
        assert_eq!(transfer["stage_one_effects"][4]["effect_id"], 1);
        assert_eq!(transfer["stage_one_effects"].as_array().unwrap().len(), 5);
        assert!(transfer.get("masterpiece_upgrade").is_none());
        let upgrade = &preview["masterpiece_upgrade"];
        assert_eq!(*upgrade, hit.payload["masterpiece_upgrade"]);
        let six = &upgrade["finishing_effects"];
        assert_eq!(six.as_array().unwrap().len(), 6);
        assert_eq!(six[5]["effect_id"], 52840);
        assert_eq!(six[5]["slot"], 6);
        assert_eq!(upgrade["finishing_attempts"], 1);
        assert_eq!(upgrade["painting_attempts"], 2);
        let seven = &upgrade["effects"];
        assert_eq!(seven[6]["effect_id"], 52840);
        assert_eq!(seven[6]["slot"], 7);
        assert_eq!(upgrade["painting_slot"], 6);
        for i in 0..5 {
            assert_eq!(six[i], seven[i]);
        }
        assert_eq!(hit.projected_effects.as_ref().unwrap().len(), 6);
    }
    let seed = 897_778_371;
    green["primary_effect_ids"] = json!([28203]);
    green["minimum_roll_percent_by_effect_id"] = json!([[28203, 90]]);
    let hit = check(&make(&green), seed, true);
    assert_eq!(hit.candidate.effects[0].roll_percent, Some(83));
    assert_eq!(
        hit.projected_effects.as_ref().unwrap()[0].roll_percent,
        Some(93)
    );
    green["required_secondary_ids"] = json!([60725]);
    check(&make(&green), seed, false);
    green["required_secondary_ids"] = json!([]);
    green["minimum_roll_percent_by_effect_id"] = json!([[28203, 94]]);
    check(&make(&green), seed, false);
    green["minimum_roll_percent_by_effect_id"] = json!([[28203, 90]]);
    green["masterpiece_grace_ids"] = json!([]);
    check(&make(&green), seed, false);
    green["minimum_roll_percent_by_effect_id"] = json!([]);
    green["primary_effect_ids"] = json!([]);
    green["grace_effect_ids"] = json!([52840]);
    green["masterpiece_grace_ids"] = json!([52840]);
    assert_eq!(
        check(&make(&green), 897_778_359, true).payload["search_stage"],
        "first_clear"
    );
    assert_eq!(
        check(&make(&green), seed, true).payload["search_stage"],
        "finishing_touches"
    );
}

#[test]
fn fresh_clear_stars_are_reachable_without_stage_promotion() {
    let Some((_, source)) = load_source() else {
        return;
    };
    let pc = source.pc().unwrap();
    for ng in [1, 2] {
        for rarity in [3, 5] {
            let mut raw = base_r5_query(ng, false);
            raw["rarity"] = json!(rarity);
            raw["require_star_effect"] = json!(true);
            let mut q = SearchQuery::for_version(&raw, true).unwrap();
            pc.resolve(&mut q).unwrap();
            let p = Profile::parse(&query_params(&q, 0)).unwrap();
            let promotion = generation::promotion(&pc.r, p.ctx).unwrap();
            let possible = crate::feasibility::validate_pc30001_query_feasibility(
                &pc.r,
                p.ctx,
                p.revision,
                pc.map(p).is_some(),
                p.mask,
                promotion,
                &q,
            );
            let mut found = None;
            for seed in 1..=128 {
                let m = pc.materialize(&q, seed, 1).unwrap();
                assert!(
                    m.candidate
                        .effects
                        .iter()
                        .all(|e| e.effect_id == 1 || e.metadata & 0x60000 != 0x40000),
                    "NG{ng} R{rarity} {seed} {:?}",
                    m.candidate.effects
                );
                if crate::jobs::accepts(&q, &m) {
                    let i = m.payload["first_clear"]["replacement_slot"]
                        .as_u64()
                        .unwrap() as usize
                        - 1;
                    let entry = m.projected_effects.as_ref().unwrap()[i];
                    assert!(i > 0 && entry.metadata & 0x40000 != 0);
                    found = Some((seed, i + 1, entry.effect_id));
                    break;
                }
            }
            eprintln!(
                "NG{ng} R{rarity} first-clear star, witness {found:?}, preflight {possible:?}"
            );
            assert_eq!(
                found,
                Some(if rarity == 3 {
                    (2, 2, 20781)
                } else {
                    (1, 4, 20781)
                })
            );
            possible.unwrap();
        }
    }
}
