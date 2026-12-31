//! Offline benchmark over an immutable suite of installed queries and trial intervals.
use super::*;
use sha2::{Digest, Sha256};
use std::{fs, time::Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    Cpu,
    Legacy,
    Fused(pc3::Backend),
}

fn elapsed_ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hit_identity(hits: &mut [PivotMatch], cursor: u64) -> Value {
    hits.sort_unstable_by_key(|h| (h.trial, h.seed));
    let mut digest = Sha256::new();
    let ids = hits
        .iter()
        .map(|hit| {
            digest.update(hit.trial.to_le_bytes());
            digest.update(hit.seed.to_le_bytes());
            [hit.trial, u64::from(hit.seed)]
        })
        .collect::<Vec<_>>();
    json!({"sorted_hit_sha256":format!("{:x}", digest.finalize()),"next_cursor":cursor,
        "hits":hits.len(),"hit_ids":ids})
}

#[test]
fn bench_hit_identity_matches_python_contract() {
    let mut hits = [
        PivotMatch {
            trial: 110,
            seed: 0,
        },
        PivotMatch {
            trial: 11,
            seed: 42,
        },
    ];
    assert_eq!(
        hit_identity(&mut hits, 110),
        json!({
            "sorted_hit_sha256":"1e35231f47427cf6a35c21e2a5f5c10d2fb9eeac150020f66d6eefba7a83db25",
            "next_cursor":110, "hits":2, "hit_ids":[[11,42],[110,0]]
        })
    );
}

fn base_query(revision: u8, rarity: u8, extra: bool) -> Value {
    json!({
        "playthrough":5,"record_type":sc::CALAMITY,"revision":revision,"rarity":rarity,
        "calamity_extra":extra,"level":200,"primary_effect_ids":[],"required_secondary_ids":[],
        "required_secondary_id_groups":[],"grace_effect_id":null,"minimum_roll_percent_by_effect_id":[],
        "auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],
        "required_special_rule_keys":[],"required_special_rule_key_groups":[],"required_enemy_lookup_keys":[],
        "required_enemy_lookup_key_groups":[]}
    })
}

fn parse(pc: &Installed, value: &Value) -> Result<SearchQuery> {
    let mut q = SearchQuery::for_version(value, true).map_err(|e| format!("{e:?}"))?;
    pc.resolve(&mut q)?;
    Ok(q)
}

fn create_suite(pc: &Installed) -> Result<Value> {
    let mut cases = Vec::new();
    for (name, revision, rarity, extra, auxiliary) in [
        ("A", 2, 5, true, false),
        ("B", 2, 5, true, true),
        ("C", 2, 5, true, false),
        ("rev1-A", 1, 5, true, false),
        ("rev1-B", 1, 5, true, true),
        ("mask2-A", 2, 5, false, false),
        ("mask2-B", 2, 5, false, true),
        ("R4", 2, 4, true, true),
        ("dense", 2, 5, true, false),
    ] {
        let mut raw = base_query(revision, rarity, extra);
        let q = parse(pc, &raw)?;
        let (seed, witness, composition) = (0x13579..0x13679)
            .find_map(|seed| {
                let (witness, _, _, composition) =
                    pc.compose(&query_params(&q, seed), Some(1)).ok()?;
                let second = witness.effects.get(1)?;
                (second.roll_percent? >= 50).then_some((seed, witness, composition))
            })
            .ok_or("no high-roll witness")?;
        if name != "dense" {
            let ordinary = witness
                .effects
                .iter()
                .filter(|e| e.metadata & 0x20000 == 0 && e.effect_id != 1)
                .collect::<Vec<_>>();
            let grace = witness
                .effects
                .iter()
                .find(|e| e.metadata & 0x20000 != 0)
                .ok_or("no witness Grace")?;
            raw["grace_effect_id"] = json!(grace.effect_id);
            raw["primary_effect_ids"] = json!([ordinary[0].effect_id]);
            raw["required_secondary_id_groups"] =
                json!([[ordinary[1].effect_id], [ordinary[2].effect_id]]);
            raw["minimum_roll_percent_by_effect_id"] =
                json!([[ordinary[1].effect_id, ordinary[1].roll_percent]]);
        }
        if auxiliary {
            let terrain = &roster::terrains(&pc.r, sc::assembly_revision(revision)?)
                [composition.auxiliary.terrain.selected_row_index];
            raw["terrain_selection_ids"] = json!([roster::option_id(terrain)]);
            raw["auxiliary"]["required_terrain_effect_keys"] =
                json!(composition.auxiliary.terrain.display_effect_keys);
            raw["auxiliary"]["required_special_rule_key_groups"] = json!(composition
                .auxiliary
                .special_rules
                .keys
                .into_iter()
                .filter(|&key| key != 0)
                .take(1)
                .map(|key| [key])
                .collect::<Vec<_>>());
            raw["auxiliary"]["required_enemy_lookup_key_groups"] = json!(composition
                .auxiliary
                .enemy_groups
                .iter()
                .flat_map(|group| &group.entries)
                .take(1)
                .map(|e| [e.lookup_key])
                .collect::<Vec<_>>());
        }
        let q = parse(pc, &raw)?;
        let p = Profile::parse(&query_params(&q, 0))?;
        let pivot = compile(&pc.r, p, &q, pc.map(p), true)?;
        let anchor =
            window::rotated_trial(&pivot, seed).ok_or("witness omitted by Grace pivot")? - 1;
        if window::pivot_seed(&pivot, anchor + 1).map_err(|e| format!("{e:?}"))? != Some(seed) {
            return Err(format!("{name}: witness failed pivot roundtrip"));
        }
        let width = 16_384;
        let mut start = anchor.saturating_sub(width / 2);
        if name == "C" {
            start = (anchor + 1).min(pivot.family_size() - width);
            // Freeze a whole interval with zero exact hits before any timing.
            loop {
                let mut has_match = false;
                for trial in start + 1..=start + width {
                    if let Some(seed) =
                        window::pivot_seed(&pivot, trial).map_err(|e| format!("{e:?}"))?
                    {
                        if crate::jobs::accepts(&q, &pc.materialize(&q, seed, trial)?) {
                            has_match = true;
                            break;
                        }
                    }
                }
                if !has_match {
                    break;
                }
                start = start
                    .checked_add(width)
                    .filter(|&s| s + width <= pivot.family_size())
                    .ok_or("no frozen no-hit interval")?;
            }
        }
        cases.push(json!({"id":name,"query":raw,"reference_seed":seed,"reference_trial":anchor+1,
            "reference_effects":witness.effects.iter().map(payload::effect_json).collect::<Vec<_>>(),
            "start":start,"stop":(start+width).min(pivot.family_size())}));
    }
    Ok(json!({"schema":"nioh3-pc3-fused-bench-suite/v1","cases":cases}))
}

pub(crate) fn run(args: impl IntoIterator<Item = String>) -> Result<()> {
    let mut args = args.into_iter();
    let mut suite = None;
    let mut output = None;
    let mut warm = 7;
    let mut name = String::new();
    let mut create = false;
    while let Some(option) = args.next() {
        match option.as_str() {
            "--suite" => suite = args.next().map(PathBuf::from),
            "--output" => output = args.next().map(PathBuf::from),
            "--backend" => name = args.next().ok_or("missing --backend value")?,
            "--warm-runs" => {
                warm = args
                    .next()
                    .ok_or("missing --warm-runs value")?
                    .parse()
                    .map_err(|_| "invalid warm-runs")?
            }
            "--create-suite" => create = true,
            _ => return Err(format!("unknown option {option}")),
        }
    }
    let suite = suite.ok_or("--suite is required")?;
    if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
        return Err("NIOH3_PC30001_EXECUTABLE must specify the offline fixture".into());
    }
    let cold = Instant::now();
    let pc = Installed::load("pc3 benchmark")?;
    if !pc.has_fused_resources() {
        return Err("offline fixture archive identity is outside PC3 qualification".into());
    }
    if create {
        let value = create_suite(&pc)?;
        let body = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        use std::io::Write;
        return fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(suite)
            .and_then(|mut file| file.write_all(&body))
            .map_err(|e| e.to_string());
    }
    let output = output.ok_or("--output is required")?;
    let route = match name.as_str() {
        "cpu" => Route::Cpu,
        "legacy-cuda" | "legacy-directcompute" => Route::Legacy,
        "cuda" => Route::Fused(pc3::Backend::Cuda),
        "directcompute" => Route::Fused(pc3::Backend::DirectCompute),
        _ => return Err("invalid --backend".into()),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let device = match route {
        Route::Fused(backend) => {
            Some(pc3::Device::load(&root, None, backend).ok_or("forced v3 GPU is unavailable")?)
        }
        _ => None,
    };
    let legacy = if route == Route::Legacy {
        let expected = name.strip_prefix("legacy-").unwrap();
        if std::env::var("NIOH3_SEED_BACKEND").as_deref() != Ok(expected) {
            return Err(format!(
                "set NIOH3_SEED_BACKEND={expected} for the forced legacy baseline"
            ));
        }
        Some(SearchBackend::load(&root, None).ok_or("legacy GPU is unavailable")?)
    } else {
        None
    };
    let cold_ms = elapsed_ms(cold);
    let bytes = fs::read(suite).map_err(|e| e.to_string())?;
    let input: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let mut cases = Vec::new();
    for case in input["cases"].as_array().ok_or("missing suite cases")? {
        let id = case["id"].as_str().ok_or("missing case ID")?;
        let compile_start = Instant::now();
        let q = parse(&pc, &case["query"])?;
        let p = Profile::parse(&query_params(&q, 0))?;
        if p.ctx.item == sc::CALAMITY
            && p.ctx.grade.get() == 4
            && device
                .as_ref()
                .is_some_and(|gpu| !gpu.supports_calamity_path_reveal())
        {
            return Err("The selected fused GPU lacks Calamity Path reveal support".into());
        }
        let pivot = compile(&pc.r, p, &q, pc.map(p), true)?;
        let plan = plan::Plan::compile_for_device(
            &pc.r,
            p,
            &q,
            &pivot,
            pc.map(p),
            pc.masterpiece_map(p),
            device
                .as_ref()
                .is_none_or(|gpu| gpu.supports_full_projection()),
        )?;
        let window = device
            .as_ref()
            .map_or(4096, |gpu| gpu.backend().window_trials());
        let compile_ms = elapsed_ms(compile_start);
        let plan_hash = plan.identity();
        let start = case["start"].as_u64().ok_or("missing start")?;
        let stop = case["stop"].as_u64().ok_or("missing stop")?;
        if stop <= start || stop > pivot.family_size() {
            return Err(format!("invalid bounds for {id}"));
        }
        let mut samples = Vec::new();
        let mut identity = None;
        for _ in 0..=warm {
            let time = Instant::now();
            let mut cursor = start;
            let mut hits = Vec::new();
            let mut to_rust = 0;
            let mut native_calls = 0;
            let mut overflow = 0;
            let mut abi_return_bytes = 0;
            let mut materialize_ms = 0.0;
            let mut first = None;
            let mut twenty = None;
            while cursor < stop {
                let end = (cursor + window).min(stop);
                let raw = if let Some(device) = &device {
                    let mut capacity = window::MAX_HITS_PER_WINDOW;
                    loop {
                        native_calls += 1;
                        match device
                            .collect(plan.words(), cursor, end, capacity)
                            .map_err(|e| e.message)?
                        {
                            pc3::Page::Complete(hits, _) => {
                                abi_return_bytes += 80 + hits.len() * 8;
                                break hits;
                            }
                            pc3::Page::Overflow(info) => {
                                overflow += 1;
                                abi_return_bytes += 80;
                                // The whole window is replayed with the exact reported capacity.
                                capacity = info.total_hits as u32;
                            }
                        }
                    }
                } else if let Some(legacy) = &legacy {
                    let _policy = legacy
                        .pin_policy(ExecutionPolicy::StrictGpu)
                        .map_err(|e| format!("{e:?}"))?;
                    let _preimage =
                        legacy.pin_preimage_policy(crate::preimage::PreimagePolicy::StrictGpu);
                    let page = legacy
                        .collect_page(
                            &pivot,
                            &PageRequest::chunk(cursor, end - cursor, end - cursor, 4096),
                            &|| false,
                        )
                        .map_err(|e| format!("{e:?}"))?;
                    if page.next_cursor != end {
                        return Err(format!(
                            "{id}: legacy window was truncated: {:?}",
                            page.next_cursor
                        ));
                    }
                    native_calls += 1;
                    page.matches
                } else {
                    (cursor + 1..=end)
                        .map(|trial| {
                            window::pivot_seed(&pivot, trial)
                                .map(|seed| seed.map(|seed| PivotMatch { seed, trial }))
                        })
                        .collect::<std::result::Result<Vec<_>, _>>()
                        .map_err(|e| format!("{e:?}"))?
                        .into_iter()
                        .flatten()
                        .collect()
                };
                to_rust += raw.len();
                let materialize = Instant::now();
                for hit in raw {
                    if device.is_some()
                        && window::pivot_seed(&pivot, hit.trial).map_err(|e| format!("{e:?}"))?
                            != Some(hit.seed)
                    {
                        return Err(format!("{id}: unexpected pivot hit {hit:?}"));
                    }
                    if crate::jobs::accepts(&q, &pc.materialize(&q, hit.seed, hit.trial)?) {
                        hits.push(hit);
                        if hits.len() == 1 {
                            first = Some(elapsed_ms(time));
                        }
                        if hits.len() == 20 {
                            twenty = Some(elapsed_ms(time));
                        }
                    } else if device.is_some() {
                        return Err(format!("{id}: raw GPU predicate disagreement at {hit:?}"));
                    }
                }
                materialize_ms += elapsed_ms(materialize);
                cursor = end;
            }
            let ms = elapsed_ms(time);
            let current = hit_identity(&mut hits, cursor);
            if identity
                .as_ref()
                .is_some_and(|previous| previous != &current)
            {
                return Err(format!("{id}: benchmark repetitions disagree"));
            }
            identity = Some(current);
            samples.push(json!({"elapsed_ms":ms,"trials_per_second":(stop-start) as f64 * 1000.0 / ms,
                "first_hit_ms":first,"twentieth_hit_ms":twenty,"candidates_to_rust":to_rust,
                "native_calls":native_calls,"overflow_replays":overflow,"fused_abi_return_bytes":abi_return_bytes,
                "materialize_ms":materialize_ms}));
        }
        eprintln!("{name} {id}: {} hits", identity.as_ref().unwrap()["hits"]);
        cases.push(json!({"id":id,"start":start,"stop":stop,"plan_sha256":plan_hash,"compile_ms":compile_ms,
            "plan_flags":plan.words()[13],"identity":identity,"cold":samples[0],"warm":samples[1..]}));
    }
    let report = json!({"schema":"nioh3-pc3-fused-bench-run/v1","backend":name,
        "fixture_sha256":hash(&fs::read(&pc.path).map_err(|e| e.to_string())?),
        "archive_sha256":nioh3_pc30001::archive_digest(&pc.path)?,"suite_sha256":hash(&bytes),
        "startup_ms":cold_ms,"cases":cases});
    fs::write(
        output,
        serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
