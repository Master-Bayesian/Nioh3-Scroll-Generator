use nioh3_pc30001::{scroll_engine as sc, Resources, Revision};
use nioh3_worker::transport::{read_frame, write_frame};
use serde_json::{json, Value};
use std::{
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn check_proof(r: &Resources) {
    let proof=Path::new("D:/Nioh3_v080_deliverables/deliverables/dlc2-pc30001-rea-20261217/01_scroll_core/B1_UNICORN_PROOF.json");
    // B1 painting_ticket, also available to installed-game CI without private evidence.
    let t = r.painting_ticket(0, 0).unwrap();
    assert_eq!((t.draw, t.threshold, t.state), (9999, 2999, 4294898228));
    if !proof.is_file() {
        assert!(
            !std::env::var_os("NIOH3_REQUIRE_PC30001_TESTS").is_some_and(|v| v == "1"),
            "missing {}",
            proof.display()
        );
        eprintln!(
            "Skipping optional B1 comparisons without {}",
            proof.display()
        );
        return;
    }
    let proof: Value = serde_json::from_slice(&std::fs::read(proof).unwrap()).unwrap();
    let mut count = 0;
    for group in [
        "rules",
        "grace_draw",
        "painting_ticket",
        "attempt_preservation",
        "reroll_seed",
        "stage_random_slots",
    ] {
        let cases = proof["cases"][group].as_array().unwrap();
        assert!(!cases.is_empty(), "{group}");
        for case in cases {
            let v = &case["inputs"];
            let actual = match group {
                "rules" => {
                    let (ng, rev, seed, blocked): (u8, u8, u32, Vec<u16>) =
                        serde_json::from_value(v.clone()).unwrap();
                    let sel = r
                        .scroll_math
                        .native_select(Revision::read(rev).unwrap(), ng, seed, &blocked)
                        .unwrap();
                    let mut g = sc::Stream::new(seed & sc::DISPLAY_MASK);
                    for _ in 0..sel.draws {
                        g.high_word();
                    }
                    json!([sel.keys, g.state()])
                }
                "grace_draw" => {
                    let (grade, mask, kind, seed) = serde_json::from_value(v.clone()).unwrap();
                    let ctx = sc::ScrollContext::new(0xdd82, grade).unwrap();
                    let pool = r
                        .grace_pool(ctx.weight().unwrap(), mask, kind, false)
                        .unwrap();
                    let mut g = sc::Stream::new(seed);
                    json!([sc::draw_weighted(&pool, &mut g).unwrap(), g.state()])
                }
                "painting_ticket" => {
                    let (seed, pity) = serde_json::from_value(v.clone()).unwrap();
                    let t = r.painting_ticket(seed, pity).unwrap();
                    json!([t.draw, t.threshold, t.state])
                }
                "attempt_preservation" => {
                    let (seed, t) = serde_json::from_value(v.clone()).unwrap();
                    json!(u8::from(sc::preserve_attempt(seed, 37, t)))
                }
                "reroll_seed" => {
                    let (_, grade, slot, counter, seed, ids, rolls): (
                        u16,
                        u8,
                        u8,
                        u16,
                        u32,
                        [u32; 7],
                        [u8; 7],
                    ) = serde_json::from_value(v.clone()).unwrap();
                    let (s, g) = sc::reroll_seed(
                        seed,
                        nioh3_pc30001::equipment_rules::Grade::new(grade).unwrap(),
                        slot,
                        counter,
                        std::array::from_fn(|i| (ids[i], rolls[i])),
                    )
                    .unwrap();
                    json!([s, g.state()])
                }
                "stage_random_slots" => {
                    let (item, grade, pattern, seed, n): (u16, u8, u8, u32, usize) =
                        serde_json::from_value(v.clone()).unwrap();
                    let ctx = sc::ScrollContext::new(item, grade).unwrap();
                    let mut requests = vec![sc::SlotRequest::default(); n];
                    requests[0].bonus = pattern == 1;
                    ctx.mark_slot(&mut requests[1]);
                    let mut g = sc::Stream::new(seed);
                    let rows = r
                        .stage_random_slots(ctx, &requests, &mut g)
                        .unwrap()
                        .into_iter()
                        .map(|e| {
                            e.map_or((u32::MAX, 0, 0), |s| (u32::from(s.id), s.roll, s.category))
                        })
                        .collect::<Vec<_>>();
                    json!([rows, g.state()])
                }
                _ => unreachable!(),
            };
            assert_eq!(actual, case["native"], "{group} {v}");
            count += 1;
        }
    }
    eprintln!("B1 native comparisons: {count}");
    assert_eq!(count, 261);
}
fn command() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_nioh3-readonly-worker"));
    cmd.env_remove("NIOH3_PC30001_EXECUTABLE")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .args([
            "--dev-preview-only",
            "--game-file-version",
            "3.0.1.0",
            "--data-root",
            "data",
            "--contract-dir",
            "packages/contracts",
        ]);
    cmd
}
#[test]
fn missing_or_wrong_executable_refuses_startup() {
    for arg in [None, Some("Cargo.toml")] {
        let mut cmd = command();
        if let Some(path) = arg {
            cmd.args(["--pc30001-executable", path]);
        }
        let output = cmd.output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("RESOURCE_MISMATCH"));
    }
}
#[test]
fn installed_worker_protocol() {
    let Some(ref game) = pc30001_test_input::game() else {
        return;
    };
    let r = Resources::load(game).unwrap();
    check_proof(&r);
    for rev in [Revision::Original, Revision::Expanded] {
        let selectors = r
            .roster(rev)
            .iter()
            .map(|r| r[20])
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(selectors, [0, 1].into_iter().collect());
    }
    let mut proc = command()
        .arg("--pc30001-executable")
        .arg(game)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut request = |method: &str, params: Value| {
        write_frame(
            proc.stdin.as_mut().unwrap(),
            &json!({"id":"pc","protocol":1,"method":method,"params":params}),
        )
        .unwrap();
        read_frame(proc.stdout.as_mut().unwrap()).unwrap().unwrap()
    };
    let hs = request("handshake", json!({}))["result"].clone();
    assert_eq!(hs["capabilities"]["star_effect_filter"], true);
    let bad = request(
        "candidate.preview",
        json!({"playthrough":5,"revision":2,"seed":79225,"rarity":3,"level":200,"reroll_slot":6,"require_star_effect":true}),
    );
    assert_eq!(bad["error"]["code"], "INVALID_REQUEST", "{bad}");
    for (key, value) in [
        ("level", 0),
        ("level", 201),
        ("revision", 3),
        ("unknown", 1),
        ("record_type", 0xdd82),
    ] {
        let mut p = json!({"playthrough":5,"seed":42,"rarity":5,"level":200,"revision":2,"calamity_extra":true});
        p[key] = json!(value);
        let reply = request("candidate.preview", p);
        assert_eq!(reply["error"]["code"], "INVALID_REQUEST", "{key}: {reply}");
    }
    let star_query = |ng, rarity| {
        json!({
            "playthrough":ng,"rarity":rarity,"level":200,"require_star_effect":true,
            "primary_effect_ids":[],"required_secondary_ids":[],"required_secondary_id_groups":[],
            "grace_effect_id":null,"minimum_roll_percent_by_effect_id":[],
            "auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],
            "required_special_rule_keys":[],"required_special_rule_key_groups":[],
            "required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}
        })
    };
    for ng in [1, 2] {
        for rarity in [3, 5] {
            let query = star_query(ng, rarity);
            let preflight = request("search.feasibility", json!({"query":query}));
            assert_eq!(
                preflight["result"],
                json!({"checked":true,"feasible":true,"reason":null})
            );
            // NG1/NG2 suppress stage promotion but an enabled fresh reveal still
            // supplies a star. Exercise the exact witness via the wire protocol.
            let (seed, slot) = if rarity == 3 {
                (2, 2usize)
            } else {
                (1, 4usize)
            };
            let result = request(
                "candidate.preview",
                json!({
                    "playthrough":ng,"rarity":rarity,"seed":seed,"revision":2,"level":200
                }),
            );
            let transfer = &result["result"]["transfer"];
            let first = &result["result"]["candidate"]["first_clear"];
            assert_eq!(first["replacement_slot"], slot);
            assert_eq!(first["effects"][slot - 1]["effect_id"], 20781);
            assert_ne!(
                first["effects"][slot - 1]["metadata"].as_u64().unwrap() & 0x40000,
                0
            );
            assert_eq!(transfer["stage_one_effects"], transfer["effects"]);
            assert_ne!(first["effects"], transfer["effects"]);
        }
    }
    // Valid R4 rev 2 envelope with a Finishing Touches Grace outside the R5 pool
    // must report checked=true, feasible=false on preflight and keep the typed
    // MASTERPIECE_GRACE_UNSUPPORTED code on search.start.
    {
        let mut mp_invalid_pool = star_query(5, 4);
        mp_invalid_pool
            .as_object_mut()
            .unwrap()
            .remove("require_star_effect");
        mp_invalid_pool["calamity_extra"] = json!(true);
        mp_invalid_pool["revision"] = json!(2);
        mp_invalid_pool["masterpiece_grace_ids"] = json!([1]);
        let mp_preflight = request("search.feasibility", json!({"query":mp_invalid_pool}));
        assert_eq!(mp_preflight["result"]["checked"], true, "{mp_preflight}");
        assert_eq!(mp_preflight["result"]["feasible"], false, "{mp_preflight}");
        assert!(
            mp_preflight["result"]["reason"]
                .as_str()
                .is_some_and(|r| r.starts_with("MASTERPIECE_GRACE_UNSUPPORTED:")),
            "{mp_preflight}"
        );
        let mp_start = request(
            "search.start",
            json!({"query":mp_invalid_pool,"context_digest":hs["context"]["context_digest"],
            "result_count":1,"page_trials":65536,"job_trials":65536,"allow_cpu_fallback":true,"resume_token":null}),
        );
        assert_eq!(
            mp_start["error"]["code"], "MASTERPIECE_GRACE_UNSUPPORTED",
            "{mp_start}"
        );

        let mut mp_bad_rev = mp_invalid_pool.clone();
        mp_bad_rev["revision"] = json!(1);
        let mp_rev_start = request(
            "search.start",
            json!({"query":mp_bad_rev,"context_digest":hs["context"]["context_digest"],
            "result_count":1,"page_trials":65536,"job_trials":65536,"allow_cpu_fallback":true,"resume_token":null}),
        );
        assert_eq!(
            mp_rev_start["error"]["code"], "MASTERPIECE_GRACE_UNSUPPORTED",
            "{mp_rev_start}"
        );
    }
    // include_revision_prediction is valid only on R5.
    {
        let mut r4_rev_query = star_query(5, 4);
        r4_rev_query
            .as_object_mut()
            .unwrap()
            .remove("require_star_effect");
        r4_rev_query["calamity_extra"] = json!(true);
        r4_rev_query["revision"] = json!(2);
        r4_rev_query["include_revision_prediction"] = json!(true);
        let r4_rev_start = request(
            "search.start",
            json!({"query":r4_rev_query,"context_digest":hs["context"]["context_digest"],
            "result_count":1,"page_trials":65536,"job_trials":65536,"allow_cpu_fallback":true,"resume_token":null}),
        );
        assert_eq!(
            r4_rev_start["error"]["code"], "REVISION_PREDICTION_UNSUPPORTED",
            "{r4_rev_start}"
        );
    }
    for ng in [4, 5] {
        let response = request("search.feasibility", json!({"query":star_query(ng, 5)}));
        assert_eq!(
            response["result"],
            json!({"checked":true,"feasible":true,"reason":null})
        );
    }

    let guidance = [
        0x5a80, 0xe2e1, 0xa153, 0xcf2b, 0xba1c, 0x8bda, 0xc21e, 0xcb6e, 0x1fcf,
    ];
    let search_params = |query: &Value| {
        json!({"query":query,"context_digest":hs["context"]["context_digest"],
        "result_count":1,"page_trials":2048,"job_trials":2048,"allow_cpu_fallback":true,"resume_token":null})
    };
    for id in guidance {
        let mut query = star_query(5, 3);
        query.as_object_mut().unwrap().remove("require_star_effect");
        query["primary_effect_ids"] = json!([id]);
        let rejected = request("search.start", search_params(&query));
        assert_eq!(rejected["error"]["code"], "QUERY_INFEASIBLE", "{rejected}");
        query["primary_effect_ids"] = json!([]);
        for scope in ["primary", "secondary", "any"] {
            query["effect_occurrences"] =
                json!([{"scope":scope,"alternatives":[{"effect_id":id,"minimum_roll_percent":0}]}]);
            if scope == "primary" {
                let response = request("search.start", search_params(&query));
                assert_eq!(response["error"]["code"], "QUERY_INFEASIBLE", "{response}");
            } else {
                let response = request("search.feasibility", json!({"query":query}));
                assert_eq!(response["ok"], true, "{response}");
            }
        }
    }

    let mut call = |method: &str, params: Value| {
        let v = request(method, params);
        assert_eq!(v["ok"], true, "{method} {v}");
        v["result"].clone()
    };

    eprintln!("PC30001 capabilities {}", hs["capabilities"]);
    let ctx = &hs["context"];
    assert_eq!(ctx["game_file_version"], "3.0.1.0");
    assert_eq!(ctx["versioned_resource_dir"], "pc30001-installed-archive");
    let legacy = nioh3_worker::context::capture_resolved_context(
        "pc",
        Path::new("../../data"),
        nioh3_worker::GameFileVersion(2, 0, 2, 0),
        None,
    )
    .unwrap();
    assert_ne!(ctx["context_digest"], legacy.context_digest);
    assert_ne!(ctx["bundle_digest"], legacy.bundle_digest);
    let legacy_handshake = nioh3_worker::payload::handshake_result(
        hs["contract_digest"].as_str().unwrap(),
        &nioh3_worker::EngineContext::Production(Box::new(legacy)),
        nioh3_worker::capabilities::Capabilities {
            cuda_pivot_and_auxiliary: false,
            directcompute_pivot_and_auxiliary: false,
            directcompute_effect_filter: false,
            directcompute_probe: false,
            bulk_cpu_requires_opt_in: true,
        },
    );
    assert!(legacy_handshake["capabilities"]
        .get("star_effect_filter")
        .is_none());
    let lv = call(
        "recommended_level.resolve",
        json!({"displayed_level":r.scroll_math.displayed(200)}),
    );
    assert!(lv["canonical_internal_levels"]
        .as_array()
        .unwrap()
        .contains(&json!(200)));
    let mut secondary = Value::Null;
    let mut primary = vec![];
    let mut star_cases = 0;
    let mut finalizer_witness = None;
    let mut reroll_witness = None;
    let mut fallback_witness = None;
    for (item, category, extra) in [
        (0x1e82, 1, false),
        (0x516d, 2, false),
        (0xe604, 3, false),
        (0xdd82, 4, false),
        (0xd523, 5, false),
        (0xd523, 5, true),
    ] {
        for rarity in 3..=5 {
            for rev in [1, 2] {
                let seed = match (category, extra) {
                    (5, true) => 0x3001_3579,
                    (5, false) => 0x1001_3579,
                    _ => 0x13579,
                };
                let params = json!({"record_type":item,"playthrough":category,"calamity_extra":extra,"seed":0x13579,"rarity":rarity,"revision":rev,"level":200,"preservation_threshold":10000,"counter":3,"pity":255});

                let result = call("candidate.preview", params);
                let c = &result["candidate"];
                let revision = Revision::read(rev).unwrap();
                assert_eq!(c["seed"], seed);
                assert_eq!(
                    c["mode_mask"],
                    if category != 5 {
                        1
                    } else if extra {
                        4
                    } else {
                        2
                    }
                );
                assert_eq!(
                    c["initial_challenge_capacity"],
                    r.scroll_math.attempts(revision, seed)
                );
                let (mode, terrain) = r
                    .scroll_math
                    .mode_terrain(revision, sc::playthrough(item).unwrap(), seed)
                    .unwrap();
                assert_eq!(c["auxiliary"]["mode"], mode);
                assert_eq!(c["auxiliary"]["terrain"]["value"], terrain);
                assert_eq!(c["completion"]["attempt_preserved"], true);
                let t = r.painting_ticket(seed, 255).unwrap();
                assert_eq!(c["completion"]["painting"]["draw"], t.draw);
                assert_eq!(c["completion"]["painting"]["threshold"], t.threshold);
                assert!(!c["stage_one_effects"].as_array().unwrap().is_empty());
                assert_eq!(
                    c["stage_one_effects"],
                    result["transfer"]["stage_one_effects"]
                );
                assert!(!c["effects"].as_array().unwrap().is_empty());
                for displayed in 0x13579..0x13581 {
                    let sample_params = json!({"record_type":item,"playthrough":category,
                        "calamity_extra":extra,"seed":displayed,"rarity":rarity,"revision":rev,
                        "level":200,"counter":3,"pity":255});
                    let sampled = if displayed == 0x13579 {
                        &result["candidate"]
                    } else {
                        &call("candidate.preview", sample_params)["candidate"]
                    };
                    let has_star = |effect: &Value| {
                        let id = effect["effect_id"].as_u64().unwrap() as u32;
                        let metadata = effect["metadata"].as_u64().unwrap() as u32;
                        if matches!(id, 1 | u32::MAX) || metadata & 0x0002_0000 != 0 {
                            return false;
                        }
                        let row_bit = r.effect(id as u16).unwrap()[32] & 8 != 0;
                        assert_eq!(metadata & 0x0004_0000 != 0, row_bit, "{sampled}");
                        row_bit
                    };
                    let stage = sampled["stage_one_effects"].as_array().unwrap();
                    let final_effects = sampled["first_clear"]
                        .get("effects")
                        .unwrap_or(&sampled["effects"])
                        .as_array()
                        .unwrap();
                    let rerolls = sampled["completion"]["rerolls"].as_array().unwrap();
                    let starred_stage = stage.iter().filter(|effect| has_star(effect)).count();
                    let starred_final = final_effects
                        .iter()
                        .filter(|effect| has_star(effect))
                        .count();
                    if category < 3 && rarity != 4 {
                        assert_eq!(starred_stage, 0, "early NG stage cannot promote");
                        assert!(starred_final <= 1, "a reveal changes at most one slot");
                    }
                    if category >= 3 && starred_stage == 0 && fallback_witness.is_none() {
                        let row = r.rarity(rarity).unwrap();
                        let trials = u32::from_le_bytes(row[0x58..0x5c].try_into().unwrap());
                        let threshold = (f32::from_le_bytes(row[0xdc..0xe0].try_into().unwrap())
                            * 100.0) as u32;
                        let mut rng = sc::Stream::new(displayed);
                        if stage.iter().any(|effect| {
                            effect["metadata"].as_u64().unwrap() & 0x20000 != 0
                                || (rarity == 4 && effect["effect_id"] == 1)
                        }) {
                            rng.high_word();
                        }
                        if (0..trials).any(|_| {
                            ((rng.high_word() as f32 / 65536.0 * 10000.0) as u32) < threshold
                        }) {
                            fallback_witness =
                                Some((sampled["seed"].clone(), category, rarity, rev));
                        }
                    }
                    if rarity == 4 && (starred_stage == 0) != (starred_final == 0) {
                        finalizer_witness.get_or_insert((sampled["seed"].clone(), category, rev));
                    }
                    for replacement in rerolls {
                        let slot = replacement["slot"].as_u64().unwrap();
                        // Ordinary rerolls take the original physical input.
                        let old = &sampled["effects"][slot as usize - 1];
                        if has_star(old) != has_star(replacement) {
                            reroll_witness.get_or_insert((
                                sampled["seed"].clone(),
                                category,
                                rarity,
                                rev,
                                slot,
                            ));
                        }
                    }
                    star_cases += 1;
                }
                if category == 5 && extra && rev == 2 {
                    if rarity == 3 {
                        secondary = c["effects"][1]["effect_id"].clone();
                    }
                    primary.push(c["effects"][0]["effect_id"].clone());
                }
            }
        }
    }
    assert_eq!(star_cases, 288);
    eprintln!(
        "PC3 row-star projections: {star_cases} cases; R4 finalizer {:?}; reroll {:?}",
        finalizer_witness.expect("R4 final-only star"),
        reroll_witness.expect("reroll with different star")
    );
    if let Some(witness) = fallback_witness {
        eprintln!("PC3 stage promotion fallback: {witness:?}");
    } else {
        eprintln!("No promotion fallback in the fixed 288-case window");
    }
    assert_eq!(primary.len(), 3);
    assert!(primary.iter().all(Value::is_number) && secondary.is_number());
    let base = call(
        "search.catalog",
        json!({"playthrough":4,"rarity":5,"locale":"en-US"}),
    );
    let rules = base["special_rule_options"].as_array().unwrap();
    for id in [0x65d4, 0x24f0, 0x7ccc, 0x605b, 0x25d2, 0xdd62] {
        assert!(rules.iter().any(|rule| rule["key"] == id), "{id:04X}");
    }
    for id in [0xcad2, 0x7527, 0x8d1a, 0x5324, 0x9858, 0x2833] {
        assert!(!rules.iter().any(|rule| rule["key"] == id), "{id:04X}");
    }
    let terrains = base["terrain_options"].as_array().unwrap();
    assert_eq!(terrains.len(), 24);
    assert_eq!(
        terrains
            .iter()
            .find(|row| row["option_id"] == "terrain:2D")
            .unwrap()["name"],
        "The Crucible + Scorched"
    );
    for ng in [3, 4] {
        let catalog = call(
            "search.catalog",
            json!({"playthrough":ng,"rarity":4,"locale":"en-US"}),
        );
        let effects = catalog["ordinary_effects"].as_array().unwrap();
        for (older, newer) in [(0x190a, 0xecd8), (0x600f, 0x8b3c), (0xae5a, 0x3097)] {
            let older = effects
                .iter()
                .find(|row| row["effect_id"] == older)
                .unwrap();
            let newer = effects.iter().find(|row| row["effect_id"] == newer);
            assert_eq!(newer.is_some(), ng == 4);
            if let Some(newer) = newer {
                assert_eq!(newer["name"], older["name"]);
                assert_eq!(newer["journey_start"], 4);
            }
        }
    }
    let effects = base["ordinary_effects"].as_array().unwrap();
    for (id, tier, journey) in [
        (0x190a, 2, 1),
        (0xecd8, 4, 4),
        (0x600f, 1, 1),
        (0x8b3c, 4, 4),
    ] {
        let row = effects.iter().find(|row| row["effect_id"] == id).unwrap();
        assert_eq!(row["raw_rarity_tier"], tier);
        assert_eq!(row["journey_start"], journey);
        assert_eq!(row["display_tier"], "unknown");
        assert!(row["allowed_positions"]
            .as_array()
            .unwrap()
            .contains(&json!(2)));
    }
    let graces = base["grace_effects"].as_array().unwrap();
    assert_eq!(graces.len(), 20);
    for id in [0xedde, 0x29af] {
        assert!(graces.iter().any(|row| row["effect_id"] == id));
    }
    let cat = call(
        "search.catalog",
        json!({"playthrough":5,"calamity_extra":true,"rarity":5,"locale":"en-US"}),
    );
    assert_eq!(cat["grace_effects"].as_array().unwrap().len(), 24);
    let effects = cat["ordinary_effects"].as_array().unwrap();
    assert!(!effects.is_empty());
    for effect in effects {
        let id = effect["effect_id"].as_u64().unwrap();
        if guidance.contains(&id) {
            assert_eq!(effect["allowed_positions"], json!([2]));
        } else {
            assert!(!effect["allowed_positions"]
                .as_array()
                .unwrap()
                .contains(&json!(2)));
        }
    }
    for id in guidance {
        assert!(effects.iter().any(|row| row["effect_id"] == id));
    }
    let atago = cat["grace_roster"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["effect_id"] == 0xedde)
        .unwrap();
    assert_eq!(
        atago["profiles"],
        json!([{"record_type":0xdd82,"mode_mask":1,"rarity":5}])
    );
    let map = nioh3_data::pc30001_grace_map(&r, sc::CALAMITY, 5, 4)
        .unwrap()
        .unwrap();
    let cache = json!({"schema":"nioh3-grace-output-map-cache/v2","generation_context_digest":ctx["context_digest"],"game_version":"3.0.1.0","draw_index":1,"record_type":sc::CALAMITY,"mode_mask":4,"playthrough":"installed-mode-4","effect_slot":6,"rarity":5,"ranges":map.ranges.iter().map(|a|json!({"start":a.start,"end":a.end,"grace_id":a.effect_id})).collect::<Vec<_>>()});
    let registered = call("cache.register", json!({"cache_json":cache.to_string()}));
    for (rarity, natural) in [(5, true), (4, false), (3, false), (5, false)] {
        let ids = if natural {
            json!([])
        } else {
            json!([primary[rarity - 3]])
        };
        let q = json!({"playthrough":5,"calamity_extra":true,"revision":2,"rarity":rarity,"level":200,"primary_effect_ids":ids,"required_secondary_ids":[],"required_secondary_id_groups":[],"grace_effect_id":null,"minimum_roll_percent_by_effect_id":[],"auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],"required_special_rule_keys":[],"required_special_rule_key_groups":[],"required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}});
        let mut start = json!({"context_digest":ctx["context_digest"],"query":q,"result_count":1,"page_trials":65536,"job_trials":262144,"allow_cpu_fallback":!(hs["capabilities"]["cuda_pivot"]==true&&hs["capabilities"]["directcompute_pivot"]==true),"resume_token":null});
        if rarity == 5 {
            start["cache_id"] = registered["cache_id"].clone();
        }
        if rarity == 3 {
            let mut filtered = start.clone();
            filtered["query"]["primary_effect_ids"] = json!([]);
            filtered["query"]["required_secondary_ids"] = json!([secondary]);
            filtered["query"]["effect_occurrences"] = json!([{"scope":"secondary","alternatives":[{"effect_id":secondary,"minimum_roll_percent":0}]}]);
            filtered["result_count"] = json!(100);
            filtered["page_trials"] = json!(2048);
            filtered["job_trials"] = json!(2048);
            let mut seeds = vec![];
            for end in [2048, 4096, 4096] {
                let job = call("search.start", filtered.clone());
                let deadline = Instant::now() + Duration::from_secs(30);
                let view = loop {
                    let v = call("job.snapshot", json!({"job_id":job["job_id"]}));
                    if v["state"] == "completed" {
                        break v;
                    }
                    assert!(v["state"] != "failed" && Instant::now() < deadline, "{v}");
                    std::thread::sleep(Duration::from_millis(10));
                };
                assert_eq!(view["cursor"], end);
                let hits = view["candidates"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| {
                        assert_eq!(c["effects"][1]["effect_id"], secondary);
                        c["seed"].clone()
                    })
                    .collect::<Vec<_>>();
                if filtered["job_trials"] == 4096 {
                    assert!(!hits.is_empty());
                    assert_eq!(hits, seeds);
                } else {
                    seeds.extend(hits);
                    if end == 2048 {
                        filtered["resume_token"] = view["resume_token"].clone();
                    } else {
                        filtered["resume_token"] = Value::Null;
                        filtered["query"]["effect_occurrences"][0]["scope"] = json!("any");
                        filtered["query"]["required_secondary_ids"] = json!([]);
                        filtered["job_trials"] = json!(4096);
                        filtered["page_trials"] = json!(4096);
                    }
                }
            }
        }
        let job = call("search.start", start.clone());
        let key = json!({"job_id":job["job_id"]});
        let deadline = Instant::now() + Duration::from_secs(30);
        let done = loop {
            let view = call("job.snapshot", key.clone());
            if view["state"] == "completed" || view["state"] == "failed" {
                break view;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(done["state"], "completed", "{done}");
        let hit = &done["candidates"][0];
        assert!(hit.is_object(), "{done}");
        if !natural {
            assert_eq!(hit["effects"][0]["effect_id"], ids[0]);
        }
        assert_eq!(hit["mode_mask"], 4);
        assert_eq!(hit["revision"], 2);
        assert_eq!(hit["installable"], true);
        let seed = hit["seed"].as_u64().unwrap() as u32;
        let ctx = sc::ScrollContext::new(sc::CALAMITY, rarity as u8).unwrap();
        let mut stream = sc::Stream::new(seed & sc::DISPLAY_MASK);
        if rarity >= 4 {
            let pool = r
                .grace_pool(ctx.weight().unwrap(), 4, u32::MAX, false)
                .unwrap();
            let grace = sc::draw_weighted(&pool, &mut stream).unwrap();
            assert_eq!(hit["stage_one_effects"][rarity]["effect_id"], grace);
        }
        assert!(!hit["effects"].as_array().unwrap().is_empty());
        for e in hit["effects"].as_array().unwrap() {
            let id = e["effect_id"].as_u64().unwrap() as u16;
            let roll = e["roll_percent"].as_u64().unwrap() as u8;
            let normalized = r
                .normalize_slot(id, roll, ctx.grade.value_level(200), false, false)
                .unwrap();
            assert_eq!(e["value"], normalized.value);
            assert_eq!(e["prefix"], normalized.group);
        }
        let preview = call(
            "candidate.preview",
            json!({"playthrough":5,"seed":hit["seed"],"revision":2,"rarity":rarity,"level":200}),
        );
        assert_eq!(hit["effects"], preview["candidate"]["effects"]);
        let exported = call(
            "candidate.export",
            json!({"job_id":job["job_id"],"candidate_id":hit["candidate_id"]}),
        );
        assert_eq!(exported, preview["transfer"]);
        call("job.current", json!({}));
        call("job.cancel", key);
        if natural {
            start["resume_token"] = done["resume_token"].clone();
            let resumed = call("search.start", start);
            assert_eq!(resumed["start_cursor"], done["cursor"]);
            let key = json!({"job_id":resumed["job_id"]});
            loop {
                let view = call("job.snapshot", key.clone());
                if view["state"] == "completed" {
                    assert_ne!(view["candidates"][0]["seed"], hit["seed"]);
                    assert!(view["candidates"][0]["seed"].is_number());
                    break;
                }
                assert!(
                    view["state"] != "failed" && Instant::now() < deadline,
                    "{view}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
    call("shutdown", json!({}));
    assert!(proc.wait().unwrap().success());
}

#[test]
fn grace_groups_do_not_conflict_with_scroll_effects() {
    let Some(ref game) = pc30001_test_input::game() else {
        return;
    };
    let r = Resources::load(game).unwrap();
    let group = |row: &[u8; 216]| u16::from_le_bytes([row[2], row[3]]);
    let masks = |key| u64::from_le_bytes(r.group(key).unwrap()[84..92].try_into().unwrap());
    let mut graces = std::collections::BTreeSet::new();
    for item in [0x1e82, 0x516d, 0xe604, 0xdd82, sc::CALAMITY] {
        for grade in [4, 5] {
            let ctx = sc::ScrollContext::new(item, grade).unwrap();
            for &mask in if item == sc::CALAMITY {
                &[2, 4][..]
            } else {
                &[1][..]
            } {
                let pool = r
                    .grace_pool(ctx.weight().unwrap(), mask, u32::MAX, false)
                    .unwrap();
                assert_eq!(
                    pool.is_empty(),
                    grade == 5 && matches!(item, 0x1e82 | 0x516d),
                    "{item} {grade} {mask}"
                );
                for (id, _) in pool {
                    graces.insert(group(r.effect(id).unwrap()));
                }
            }
        }
    }
    assert!(!graces.is_empty());
    let mut rows = r
        .effect
        .rows()
        .iter()
        .skip(1)
        .filter(|row| row[28] & 64 != 0)
        .peekable();
    assert!(rows.peek().is_some());
    for row in rows {
        let key = group(row);
        for &prior in &graces {
            assert_ne!(prior, key);
            assert_eq!(masks(prior) & masks(key), 0, "{prior} vs {key}");
        }
    }
}

#[cfg(test)]
#[path = "../../../tools/pc30001_test_input.rs"]
mod pc30001_test_input;
