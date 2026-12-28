use super::*;
use crate::query::{
    Availability, EffectAlternative, EffectOccurrence, EnemyOccurrenceItem, EnemyStateFilter,
    OccurrenceScope,
};
use nioh3_domain::enemy::Possession;

fn fixture() -> Option<(Installed, pc3::Device)> {
    let required = std::env::var_os("NIOH3_PC3_DIFF_COUNT").is_some();
    let backend = match SeedBackendPreference::from_environment() {
        Some(SeedBackendPreference::Cuda) => pc3::Backend::Cuda,
        Some(SeedBackendPreference::DirectCompute) => pc3::Backend::DirectCompute,
        _ if required => panic!("select a GPU with NIOH3_SEED_BACKEND for the differential run"),
        _ => return None,
    };
    let input = crate::pc30001_test_input::game();
    assert!(
        !required || input.is_some(),
        "a differential run requires the installed archive"
    );
    let game = input?;
    assert_eq!(
        std::env::var_os("NIOH3_PC30001_EXECUTABLE").as_deref(),
        Some(game.as_os_str()),
        "explicit read-only installed executable path required"
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let device = pc3::Device::load(&root, None, backend)
        .expect("forced PC3 device and v3 known-answer probe");
    let pc = Installed::load("pc3 differential").unwrap();
    assert!(pc.has_fused_resources());
    eprintln!("Forced device: {backend:?}");
    Some((pc, device))
}

fn query(pc: &Installed, revision: u8, rarity: u8, playthrough: u8, extra: bool) -> SearchQuery {
    let mut query = SearchQuery::for_version(&json!({
        "playthrough":playthrough,"calamity_extra":extra,"revision":revision,"rarity":rarity,"level":200,
        "primary_effect_ids":[],"required_secondary_ids":[],"required_secondary_id_groups":[],
        "grace_effect_id":null,"minimum_roll_percent_by_effect_id":[],
        "auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],
        "required_special_rule_keys":[],"required_special_rule_key_groups":[],"required_enemy_lookup_keys":[],
        "required_enemy_lookup_key_groups":[]}
    }), true).unwrap();
    pc.resolve(&mut query).unwrap();
    query
}

fn oracle(pc: &Installed, q: &SearchQuery, seed: u32) -> u32 {
    if seed == 0 || seed > sc::DISPLAY_MASK || seed as u16 == 0 {
        return 0;
    }
    let candidate = pc
        .materialize(q, seed, 1)
        .unwrap_or_else(|e| panic!("seed {seed:#x}: {e}"));
    u32::from(crate::jobs::accepts(q, &candidate))
}

fn check_seeds(pc: &Installed, device: &pc3::Device, q: &SearchQuery, seeds: &[u32], label: &str) {
    let p = Profile::parse(&query_params(q, 0)).unwrap();
    let pivot = compile(&pc.r, p, q, pc.map(p), true).unwrap();
    let plan = plan::Plan::compile(&pc.r, p, q, &pivot, pc.map(p)).unwrap();
    let mut positives = 0;
    for batch in seeds.chunks(1024) {
        let raw = device
            .filter(plan.words(), batch)
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        for (&seed, actual) in batch.iter().zip(raw) {
            let expected = oracle(pc, q, seed);
            assert_eq!(expected, actual, "{label}, seed {seed:#x}");
            positives += expected;
        }
    }
    eprintln!(
        "{label}: {} seeds, {positives} positives, 0 mismatches",
        seeds.len()
    );
}

fn check_plain_and_star(
    pc: &Installed,
    device: &pc3::Device,
    q: &SearchQuery,
    seeds: &[u32],
    label: &str,
) {
    let p = Profile::parse(&query_params(q, 0)).unwrap();
    let pivot = compile(&pc.r, p, q, pc.map(p), true).unwrap();
    let mut star = q.clone();
    star.require_star_effect = true;
    let queries = [q, &star];
    let plans =
        queries.map(|query| plan::Plan::compile(&pc.r, p, query, &pivot, pc.map(p)).unwrap());
    let mut positives = [0, 0];
    for batch in seeds.chunks(1024) {
        let actual = plans.each_ref().map(|plan| {
            device
                .filter(plan.words(), batch)
                .unwrap_or_else(|e| panic!("{label}: {e}"))
        });
        for (i, &seed) in batch.iter().enumerate() {
            let expected = if seed <= sc::DISPLAY_MASK && seed as u16 != 0 {
                let candidate = pc
                    .materialize(q, seed, 1)
                    .unwrap_or_else(|e| panic!("seed {seed:#x}: {e}"));
                queries.map(|query| u32::from(crate::jobs::accepts(query, &candidate)))
            } else {
                [0, 0]
            };
            for j in 0..2 {
                assert_eq!(
                    expected[j],
                    actual[j][i],
                    "{label}, star={}, seed {seed:#x}",
                    j == 1
                );
                positives[j] += expected[j];
            }
        }
    }
    eprintln!(
        "{label}: {} seeds with Star off and on, {} and {} positives, 0 mismatches",
        seeds.len(),
        positives[0],
        positives[1]
    );
}

fn check_window(
    pc: &Installed,
    device: &pc3::Device,
    q: &SearchQuery,
    pivot: &Pivot,
    start: u64,
    stop: u64,
) {
    let p = Profile::parse(&query_params(q, 0)).unwrap();
    let plan = plan::Plan::compile(&pc.r, p, q, pivot, pc.map(p)).unwrap();
    let end = stop.min(pivot.family_size());
    for first in (start..end).step_by(4096) {
        let last = (first + 4096).min(end);
        let expected = (first + 1..=last)
            .filter_map(|trial| {
                window::pivot_seed(pivot, trial)
                    .unwrap()
                    .filter(|&seed| oracle(pc, q, seed) == 1)
                    .map(|seed| PivotMatch { trial, seed })
            })
            .collect::<Vec<_>>();
        let pc3::Page::Complete(hits, info) =
            device.collect(plan.words(), first, last, 4096).unwrap()
        else {
            panic!("overflow in a full-capacity sweep");
        };
        assert_eq!(info.scanned_trials, last - first);
        assert_eq!(hits, expected, "raw sweep {first}..{last}");
    }
    eprintln!("raw sweep {start}..{end}: 0 mismatches");
}

#[test]
fn real_archive_raw_filter() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    let mut state = 0x4923_d487u32;
    let count = std::env::var("NIOH3_PC3_DIFF_COUNT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10_000);
    assert!(count > 0, "empty GPU differential sample");
    let seeds = [0, 0x10000, 0x0fff_ffff, 0x13579, 0x13578, 0x1000_0001]
        .into_iter()
        .chain((0..count).map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state & sc::DISPLAY_MASK
        }))
        .collect::<Vec<_>>();
    let mut witnessed_possession = false;
    for revision in [1, 2] {
        for (category, extra) in [(3, false), (5, false), (5, true)] {
            for rarity in [3, 4, 5] {
                // Only legacy fused devices need to leave the R4 upgrade to CPU replay.
                if !device.supports_full_projection()
                    && rarity == 4
                    && revision == 2
                    && pc
                        .map(
                            Profile::parse(&query_params(
                                &query(&pc, revision, rarity, category, extra),
                                0,
                            ))
                            .unwrap(),
                        )
                        .is_some()
                {
                    continue;
                }
                if category == 5 && rarity == 4 && !device.supports_calamity_path_reveal() {
                    continue;
                }
                let mut q = query(&pc, revision, rarity, category, extra);
                check_plain_and_star(
                    &pc,
                    &device,
                    &q,
                    &seeds,
                    &format!("rev={revision} category={category} extra={extra} rarity={rarity}"),
                );
                let seed = 0x13579;
                let (candidate, _, _, auxiliary) =
                    pc.compose(&query_params(&q, seed), Some(1)).unwrap();
                let effects = &candidate.effects;
                q.primary_effect_ids = vec![effects[0].effect_id];
                q.required_secondary_id_groups =
                    vec![vec![effects[1].effect_id], vec![effects[2].effect_id]];
                q.grouped_rolls = vec![(effects[1].effect_id, effects[1].roll_percent.unwrap())];
                q.grace_effect_ids = effects
                    .iter()
                    .filter(|e| e.metadata & 0x20000 != 0)
                    .map(|e| e.effect_id)
                    .collect();
                q.auxiliary.terrain_row_indices =
                    vec![auxiliary.auxiliary.terrain.selected_row_index as u32];
                q.auxiliary.required_terrain_effect_keys = auxiliary
                    .auxiliary
                    .terrain
                    .display_effect_keys
                    .iter()
                    .copied()
                    .map(u32::from)
                    .collect();
                q.auxiliary.required_special_rule_keys = auxiliary
                    .auxiliary
                    .special_rules
                    .keys
                    .into_iter()
                    .filter(|&key| key != 0)
                    .map(u32::from)
                    .collect();
                q.effect_occurrences = vec![EffectOccurrence {
                    scope: OccurrenceScope::Secondary,
                    alternatives: vec![EffectAlternative {
                        effect_id: effects[1].effect_id,
                        minimum_roll_percent: effects[1].roll_percent.unwrap(),
                    }],
                }];
                let occurrences = &auxiliary.enemy_states.unwrap()[0].occurrences;
                if let Some(enemy) = occurrences
                    .iter()
                    .find(|e| e.possessed == Possession::Yes)
                    .or_else(|| occurrences.first())
                {
                    witnessed_possession |= enemy.possessed == Possession::Yes;
                    q.enemy_occurrence_groups = vec![vec![EnemyOccurrenceItem {
                        lookup_keys: vec![enemy.lookup_key],
                        state: if enemy.possessed == Possession::Yes {
                            EnemyStateFilter::Possessed
                        } else {
                            EnemyStateFilter::Any
                        },
                        availability: Availability::Base,
                    }]];
                    q.auxiliary.required_enemy_lookup_keys = vec![u32::MAX];
                }
                assert_eq!(oracle(&pc, &q, seed), 1);
                if count >= 10_000 {
                    let p = Profile::parse(&query_params(&q, 0)).unwrap();
                    let sweep_pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
                    let start = u64::from(state) % (sweep_pivot.family_size() - 65_535);
                    check_window(&pc, &device, &q, &sweep_pivot, start, start + 65_536);
                }
                check_seeds(&pc, &device, &q, &seeds[..seeds.len().min(256)],
                    &format!("rev={revision} category={category} extra={extra} rarity={rarity} composed witness"));
            }
        }
    }
    if !witnessed_possession {
        let mut q = query(&pc, 2, 5, 5, true);
        let (seed, key) = seeds
            .iter()
            .copied()
            .filter(|&seed| seed != 0 && seed <= sc::DISPLAY_MASK && seed as u16 != 0)
            .find_map(|seed| {
                let (_, _, _, c) = pc.compose(&query_params(&q, seed), Some(1)).unwrap();
                c.enemy_states.unwrap()[0]
                    .occurrences
                    .iter()
                    .find(|e| e.possessed == Possession::Yes)
                    .map(|e| (seed, e.lookup_key))
            })
            .expect("a possessed Solo witness");
        q.enemy_occurrence_groups = vec![vec![EnemyOccurrenceItem {
            lookup_keys: vec![key],
            state: EnemyStateFilter::Possessed,
            availability: Availability::Base,
        }]];
        assert_eq!(oracle(&pc, &q, seed), 1);
        check_seeds(&pc, &device, &q, &[seed, seed ^ 1], "Solo possession");
    }
}

#[test]
fn raw_windows_overflow_and_terminal_flat() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    let q = query(&pc, 2, 5, 5, true);
    let p = Profile::parse(&query_params(&q, 0)).unwrap();
    let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
    let plan = plan::Plan::compile(&pc.r, p, &q, &pivot, pc.map(p)).unwrap();
    let end = pivot.family_size();
    for (start, stop) in [(0, 0), (0, 256), (end - 32, end), (end - 1, end)] {
        let expected = (start + 1..=stop)
            .filter_map(|trial| {
                window::pivot_seed(&pivot, trial)
                    .unwrap()
                    .filter(|&seed| oracle(&pc, &q, seed) == 1)
                    .map(|seed| (trial, seed))
            })
            .collect::<Vec<_>>();
        for capacity in [0, 1, expected.len() as u32] {
            match device.collect(plan.words(), start, stop, capacity).unwrap() {
                pc3::Page::Overflow(info) => {
                    assert!(expected.len() > capacity as usize);
                    assert_eq!(info.total_hits, expected.len() as u64);
                }
                pc3::Page::Complete(hits, info) => {
                    assert_eq!(info.scanned_trials, stop - start);
                    assert_eq!(
                        hits.iter().map(|h| (h.trial, h.seed)).collect::<Vec<_>>(),
                        expected
                    );
                }
            }
        }
    }
    eprintln!("Window boundaries, zero capacity and capacity one: 0 mismatches");
    let first = Stream::new(0x13579).high_word() as u16;
    let mut single = q;
    single.grace_effect_ids = vec![pc.map(p).unwrap().grace_id_for_first_u16(first).unwrap()];
    check_window(
        &pc,
        &device,
        &single,
        &Pivot::Natural {
            values: vec![first],
        },
        0,
        65_536,
    );
}

#[test]
fn wide_roster_boundaries_and_malformed_plan() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    let q = query(&pc, 1, 5, 5, true);
    let p = Profile::parse(&query_params(&q, 0)).unwrap();
    let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
    let plan = plan::Plan::compile(&pc.r, p, &q, &pivot, pc.map(p)).unwrap();
    let seeds = [0x13579, 0xffffff, 0x256789, 0x0fffffff];
    let expected = seeds.map(|seed| oracle(&pc, &q, seed));
    for target in [487, 512, 513, 550, 4096] {
        let mut words = plan.words().to_vec();
        for (section, width) in [(11, 8), (12, 1)] {
            let desc = 16 + section * 2;
            let offset = words[desc] as usize;
            let count = words[desc + 1] as usize;
            assert_eq!(count, 487);
            let last = offset + (count - 1) * width;
            let prefix = words[offset..last].to_vec();
            let tail = words[last..last + width].to_vec();
            words[desc] = words.len() as u32;
            words[desc + 1] = target;
            words.extend(prefix);
            for _ in count..target as usize {
                // A positive cost satisfies the host schema. Difficulty zero excludes the row.
                if section == 11 {
                    words.extend([
                        0,
                        1.0f32.to_bits(),
                        u32::from(u16::MAX),
                        u32::MAX,
                        0,
                        0,
                        0,
                        0,
                    ]);
                } else {
                    words.push(0);
                }
            }
            words.extend(tail);
        }
        words[1] = words.len() as u32;
        assert_eq!(
            device.filter(&words, &seeds).unwrap(),
            expected,
            "{target} enemy rows"
        );
        words[16 + 11 * 2] = u32::MAX;
        assert!(device
            .filter(&words, &seeds)
            .unwrap_err()
            .contains("status 2"));
    }
    eprintln!("487, 512, 513, 550, 4096 enemy rows and malformed offsets: 0 mismatches");
}

#[test]
fn conditional_coarse_device() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    let mut q = query(&pc, 2, 5, 5, true);
    let profile = Profile::parse(&query_params(&q, 0)).unwrap();
    let (a, b) = (44092, 19630);
    q.primary_effect_ids = vec![a, b];
    q.required_secondary_ids = vec![a];
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let factory = Factory::new(
        &root,
        None,
        Arc::new(engine::Materializer::with_resource_version(
            &root.join("data"),
            "test",
            Some(nioh3_data::PC30001_VERSION),
        )),
    );
    let compare = |query: &SearchQuery, from: u64, to: u64| {
        let pivot = compile(&pc.r, profile, query, pc.map(profile), true).unwrap();
        let scan = factory.collector(query).unwrap();
        let expected = (from + 1..=to)
            .filter_map(|trial| {
                let seed = window::pivot_seed(&pivot, trial).unwrap()?;
                (oracle(&pc, query, seed) == 1).then_some(PivotMatch { trial, seed })
            })
            .collect::<Vec<_>>();
        let mut req = BatchRequest {
            query,
            level: query.level,
            result_count: 1,
            max_trials_per_batch: to - from,
            start_after_trial: from,
            allow_cpu_fallback: false,
        };
        let cancelled = scan
            .collect(&req, &mut |_| panic!("published on cancellation"), &|| true)
            .unwrap();
        assert_eq!(cancelled.next_start_after_trial, Some(from));
        let mut actual = vec![];
        while req.start_after_trial < to {
            req.max_trials_per_batch = to - req.start_after_trial;
            let page = scan.collect(&req, &mut |_| {}, &|| false).unwrap();
            let next = page.next_start_after_trial.unwrap();
            assert!(next > req.start_after_trial && next <= to);
            actual.extend(page.matches);
            req.start_after_trial = next;
            req.result_count = 128;
        }
        assert_eq!(actual, expected);
    };
    // Both routes must evaluate the secondary after First Clear.
    let verify = |query: &SearchQuery, trial, primary, accepted| {
        let pivot = compile(&pc.r, profile, query, pc.map(profile), true).unwrap();
        let seed = window::pivot_seed(&pivot, trial).unwrap().unwrap();
        let relaxed = fused_superset_for_device(query, device.supports_full_projection()).unwrap();
        let row = pc.materialize(&relaxed, seed, trial).unwrap();
        assert_eq!(row.candidate.effects[0].effect_id, primary);
        assert!(crate::jobs::accepts(&relaxed, &row));
        assert_eq!(
            oracle(&pc, query, seed),
            accepted,
            "trial {trial}, seed {seed:#x}"
        );
        row
    };
    // Trial 26 initially has A, but the reveal replaces it. Trial 1560 keeps A.
    let replaced = verify(&q, 26, b, 0);
    assert_eq!(replaced.candidate.effects[2].effect_id, a);
    assert!(replaced
        .projected_effects
        .unwrap()
        .iter()
        .all(|e| e.effect_id != a));
    let retained = verify(&q, 1560, b, 1);
    assert!(retained
        .projected_effects
        .as_deref()
        .unwrap_or(&retained.candidate.effects)
        .iter()
        .skip(1)
        .any(|e| e.effect_id == a));
    compare(&q, 25, 30);
    compare(&q, 1559, 1564);
    let mut loser = q.clone();
    loser.required_secondary_ids.push(b);
    compare(&loser, 25, 30);
    compare(&loser, 1559, 1564);
    let mut explicit = q.clone();
    explicit.effect_occurrences = vec![EffectOccurrence {
        scope: OccurrenceScope::Secondary,
        alternatives: vec![EffectAlternative {
            effect_id: a,
            minimum_roll_percent: 0,
        }],
    }];
    compare(&explicit, 25, 30);
    compare(&explicit, 1559, 1564);
    q.grace_effect_id = pc.map(profile).unwrap().grace_id_for_first_u16(0);
    verify(&q, 4659, b, 0);
    verify(&q, 4682, a, 1);
    compare(&q, 4658, 4700);
    q.minimum_roll_percent_by_effect_id = vec![(a, 80), (b, 30)];
    compare(&q, 4658, 4700);
    eprintln!("conditional A={a} B={b}: B-only 4659, A-win 4682, B+replaced A 26, B+A 1560, pagination and cancellation verified");
    for ids in [vec![a], vec![a, a]] {
        q.primary_effect_ids = ids;
        q.minimum_roll_percent_by_effect_id.clear();
        assert!(fused_superset_for_device(&q, true).is_none());
        assert!(fused_superset_for_device(&q, false).is_some());
        assert!(factory.collector(&q).is_err());
    }
}

#[test]
fn public_collector_overflow_cancel_resume() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    let mut q = if device.supports_calamity_path_reveal() {
        // Expanded R4 with a Grace map must stay on masterpiece replay.
        query(&pc, 1, 4, 5, true)
    } else {
        query(&pc, 1, 4, 3, false)
    };
    let p = Profile::parse(&query_params(&q, 0)).unwrap();
    let natural = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
    // A dense R4 window still uses the qualified primary gate. Derive the
    // allowed IDs from forward composition across this fixed trial interval.
    q.primary_effect_ids = (1..=512)
        .filter_map(|trial| window::pivot_seed(&natural, trial).unwrap())
        .map(|seed| {
            let (candidate, ..) = pc.compose(&query_params(&q, seed), Some(1)).unwrap();
            candidate.effects[0].effect_id
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
    assert!(matches!(pivot, Pivot::R4Primary { .. }));
    let plan = plan::Plan::compile(&pc.r, p, &q, &pivot, pc.map(p)).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = Arc::new(engine::Materializer::with_resource_version(
        &root.join("data"),
        "test",
        Some(nioh3_data::PC30001_VERSION),
    ));
    let scan = Scan {
        telemetry: Default::default(),
        preference: SeedBackendPreference::from_environment().unwrap(),
        d3d11_mode: DirectComputeMode::Auto,
        backend: None,
        continuation: Some(plan.identity()),
        fused: Some(window::Fused::new(Arc::new(device), plan, root.clone())),
        pivot,
        source: source.clone(),
    };
    let mut request = BatchRequest {
        query: &q,
        level: q.level,
        result_count: 1,
        max_trials_per_batch: 512,
        start_after_trial: 0,
        allow_cpu_fallback: false,
    };
    let checks = std::cell::Cell::new(0);
    let cancelled = scan
        .collect(
            &request,
            &mut |_| panic!("cancelled dispatch published"),
            &|| {
                checks.set(checks.get() + 1);
                checks.get() > 1
            },
        )
        .unwrap();
    assert_eq!(cancelled.next_start_after_trial, Some(0));
    assert!(cancelled.matches.is_empty());
    let expected = (1..=512)
        .filter_map(|trial| {
            window::pivot_seed(&scan.pivot, trial)
                .unwrap()
                .filter(|&seed| oracle(&pc, &q, seed) == 1)
                .map(|seed| PivotMatch { trial, seed })
        })
        .collect::<Vec<_>>();
    let mut actual = Vec::new();
    let mut inspected = 0;
    while inspected < 512 {
        request.start_after_trial = inspected;
        request.max_trials_per_batch = 512 - inspected;
        let page = scan.collect(&request, &mut |_| {}, &|| false).unwrap();
        let next = page.next_start_after_trial.unwrap();
        assert!(next > inspected);
        assert!(page.matches.len() <= 1);
        if let Some(hit) = page.matches.first() {
            assert_eq!(next, hit.trial);
        }
        actual.extend(page.matches);
        inspected = next;
    }
    assert!(expected.len() > 1);
    assert_eq!(expected, actual);
    request.start_after_trial = 0;
    request.max_trials_per_batch = 512;
    let pinned = Factory::new(&root, None, source.clone());
    let pinned = pinned.collector(&q).unwrap();
    assert_eq!(pinned.continuation_identity(), scan.continuation_identity());

    if scan.preference == SeedBackendPreference::DirectCompute {
        let missing = root.join("bin/missing-test-cuda.dll");
        assert!(!missing.exists());
        let mut factory = Factory::new(&root, Some(&missing), source.clone());
        assert!(factory.legacy.is_none());
        let forced = factory.collector(&q).unwrap();
        factory.preference = Some(SeedBackendPreference::Auto);
        let auto = factory.collector(&q).unwrap();
        for collector in [forced, auto] {
            assert_eq!(
                collector.continuation_identity(),
                scan.continuation_identity()
            );
            assert_eq!(
                collector
                    .collect(&request, &mut |_| {}, &|| false)
                    .unwrap()
                    .matches,
                expected[..1]
            );
        }
    }

    let missing_root = root.join("bin/missing-test-pc3-root");
    assert!(!missing_root.exists());
    let mut factory = Factory::new(&missing_root, None, source.clone());
    request.allow_cpu_fallback = true;
    factory.preference = Some(SeedBackendPreference::DirectCompute);
    let forced = factory.collector(&q).unwrap();
    assert_eq!(forced.continuation_identity(), scan.continuation_identity());
    let error = forced
        .collect(&request, &mut |_| {}, &|| false)
        .unwrap_err();
    assert!(error.message.contains("RefusedDirectCompute"));

    factory.preference = Some(SeedBackendPreference::Auto);
    let auto = factory.collector(&q).unwrap();
    assert_eq!(auto.continuation_identity(), scan.continuation_identity());
    let cpu = auto.collect(&request, &mut |_| {}, &|| false).unwrap();
    assert_eq!(cpu.matches, expected[..1]);
    assert_eq!(cpu.next_start_after_trial, Some(expected[0].trial));
    eprintln!(
        "Capacity-one publication, cancellation and resume: {} ordered hits, 0 mismatches",
        actual.len()
    );
}

#[test]
fn random_positive_and_negative_windows() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    let mut rng = 0xbc54_99b3u32;
    for revision in [1, 2] {
        for extra in [false, true] {
            let base = query(&pc, revision, 5, 5, extra);
            let mut positives = 0;
            for i in 0..128 {
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                let mut witness = rng & sc::DISPLAY_MASK;
                if witness as u16 == 0 {
                    witness |= 1;
                }
                let (candidate, _, _, auxiliary) =
                    pc.compose(&query_params(&base, witness), Some(1)).unwrap();
                let mut q = base.clone();
                q.primary_effect_ids = vec![candidate.effects[0].effect_id];
                q.required_secondary_id_groups = vec![vec![candidate.effects[1].effect_id]];
                q.grouped_rolls = vec![(
                    candidate.effects[1].effect_id,
                    candidate.effects[1].roll_percent.unwrap(),
                )];
                q.grace_effect_ids = candidate
                    .effects
                    .iter()
                    .filter(|e| e.metadata & 0x20000 != 0)
                    .map(|e| e.effect_id)
                    .collect();
                q.auxiliary.required_special_rule_keys = auxiliary
                    .auxiliary
                    .special_rules
                    .keys
                    .iter()
                    .filter(|&&key| key != 0)
                    .map(|&key| u32::from(key))
                    .collect();
                let state = auxiliary.enemy_states.unwrap();
                let occurrences = &state[0].occurrences;
                if let Some(enemy) = occurrences
                    .iter()
                    .find(|e| e.possessed == Possession::Yes)
                    .or_else(|| occurrences.first())
                {
                    q.enemy_occurrence_groups = vec![vec![EnemyOccurrenceItem {
                        lookup_keys: vec![enemy.lookup_key],
                        state: if enemy.possessed == Possession::Yes {
                            EnemyStateFilter::Possessed
                        } else {
                            EnemyStateFilter::Any
                        },
                        availability: Availability::Base,
                    }]];
                }
                let p = Profile::parse(&query_params(&q, 0)).unwrap();
                let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
                let anchor = window::rotated_trial(&pivot, witness).unwrap();
                let start = anchor.saturating_sub(8);
                let stop = (anchor + 8).min(pivot.family_size());
                for negative in [false, true] {
                    if negative {
                        q.initial_challenge_counts =
                            vec![if auxiliary.initial_challenge_capacity == 1 {
                                2
                            } else {
                                1
                            }];
                    }
                    let plan = plan::Plan::compile(&pc.r, p, &q, &pivot, pc.map(p)).unwrap();
                    let expected = (start + 1..=stop)
                        .filter_map(|trial| {
                            window::pivot_seed(&pivot, trial)
                                .unwrap()
                                .filter(|&seed| oracle(&pc, &q, seed) == 1)
                                .map(|seed| PivotMatch { trial, seed })
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(expected.iter().any(|hit| hit.seed == witness), !negative);
                    let pc3::Page::Complete(raw, _) =
                        device.collect(plan.words(), start, stop, 16).unwrap()
                    else {
                        panic!("unexpected overflow");
                    };
                    assert_eq!(
                        raw, expected,
                        "revision {revision}, Calamity Extra {extra}, witness {i}"
                    );
                    positives += usize::from(!negative);
                }
            }
            eprintln!("revision {revision}, Calamity Extra {extra}: {positives} positive witness windows and {positives} negative controls, 0 mismatches");
        }
    }
}

#[test]
fn full_projection_r4_rev2_r5_revision_and_masterpiece_parity() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    assert!(
        device.supports_full_projection(),
        "expected PC3_FEATURE_FULL_PROJECTION"
    );
    let mut state = 0x7123_c5a9u32;
    let seeds: Vec<u32> = [0x13579, 0x13578]
        .into_iter()
        .chain((0..4096).map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state & sc::DISPLAY_MASK
        }))
        .collect();
    assert!(seeds.iter().any(|v| v & 1 == 0));

    // 1. R4 rev 2 with Grace map (Unfinished Masterpiece + TemporaryFill) — plain, star, grace, and masterpiece_grace_ids!
    for (category, extra) in [(3, false), (5, false), (5, true)] {
        let mut q = query(&pc, 2, 4, category, extra);
        check_plain_and_star(
            &pc,
            &device,
            &q,
            &seeds,
            &format!("full_proj R4 rev2 cat={category} extra={extra}"),
        );
        let p = Profile::parse(&query_params(&q, 0)).unwrap();
        if let Some(cur_map) = pc.map(p) {
            q.grace_effect_ids = vec![cur_map.ranges[0].effect_id];
            check_seeds(
                &pc,
                &device,
                &q,
                &seeds,
                &format!("full_proj R4 rev2 grace cat={category} extra={extra}"),
            );
        }
        if let Some(mp_map) = pc.masterpiece_map(p) {
            q.grace_effect_ids.clear();
            q.masterpiece_grace_ids = vec![mp_map.ranges[0].effect_id];
            check_seeds(
                &pc,
                &device,
                &q,
                &seeds,
                &format!("full_proj R4 rev2 mp_grace cat={category} extra={extra}"),
            );
            // Combined current grace + masterpiece grace!
            if let Some(cur_map) = pc.map(p) {
                q.grace_effect_ids = vec![cur_map.ranges[0].effect_id];
                check_seeds(
                    &pc,
                    &device,
                    &q,
                    &seeds,
                    &format!("full_proj R4 rev2 cur+mp_grace cat={category} extra={extra}"),
                );
            }
        }
    }

    // 2. R3 with masterpiece_grace_ids and ID-1 occurrence!
    {
        let mut q = query(&pc, 2, 3, 5, true);
        let p = Profile::parse(&query_params(&q, 0)).unwrap();
        if let Some(mp_map) = pc.masterpiece_map(p) {
            q.masterpiece_grace_ids = vec![mp_map.ranges[0].effect_id];
            check_seeds(&pc, &device, &q, &seeds, "full_proj R3 mp_grace");
        }
        let mut q_id1 = query(&pc, 2, 3, 5, true);
        q_id1.effect_occurrences = vec![EffectOccurrence {
            scope: OccurrenceScope::Any,
            alternatives: vec![EffectAlternative {
                effect_id: 1,
                minimum_roll_percent: 0,
            }],
        }];
        check_seeds(&pc, &device, &q_id1, &seeds, "full_proj R3 ID-1 occurrence");
    }

    // 3. R5 Revision (include_revision_prediction = true) with star + secondary + roll!
    for (category, extra) in [(3, false), (5, false), (5, true)] {
        let mut q = query(&pc, 2, 5, category, extra);
        q.include_revision_prediction = true;
        check_plain_and_star(
            &pc,
            &device,
            &q,
            &seeds,
            &format!("full_proj R5 revision cat={category} extra={extra}"),
        );
        // A mapped Grace moves to the last slot. Unmapped scrolls paint there instead.
        let mat = pc.materialize(&q, 0x13579, 1).unwrap();
        let proj = mat.projected_effects.as_ref().unwrap();
        let painted_idx = mat.payload["revision_prediction"]["painting_slot"]
            .as_u64()
            .unwrap() as usize
            - 1;
        q.required_secondary_ids = vec![proj[painted_idx].effect_id];
        q.minimum_roll_percent_by_effect_id = vec![(
            proj[painted_idx].effect_id,
            proj[painted_idx].roll_percent.unwrap_or(0),
        )];
        assert_eq!(oracle(&pc, &q, 0x13579), 1, "painted roll witness");
        check_seeds(
            &pc,
            &device,
            &q,
            &seeds,
            &format!("full_proj R5 revision secondary+roll cat={category} extra={extra}"),
        );
    }
}

/// Require both valid rejections and hits. Testing only generated seeds, or
/// comparing two empty result lists, cannot establish projection or resume.
#[test]
fn projected_ordered_prefix_and_resume() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    assert!(device.supports_full_projection());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = Arc::new(engine::Materializer::with_resource_version(
        &root.join("data"),
        "PC3 ordered projection",
        Some(nioh3_data::PC30101_VERSION),
    ));
    let device = Arc::new(device);
    const END: u64 = 32_768;
    for grade in [3, 4, 5] {
        let mut q = query(&pc, 2, grade, 5, true);
        let p = Profile::parse(&query_params(&q, 0)).unwrap();
        if grade == 5 {
            q.include_revision_prediction = true;
            q.require_star_effect = true;
        } else {
            q.masterpiece_grace_ids = pc
                .masterpiece_map(p)
                .unwrap()
                .ranges
                .iter()
                .map(|r| r.effect_id)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
        }
        pc.resolve(&mut q).unwrap();
        let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
        let plan = plan::Plan::compile(&pc.r, p, &q, &pivot, pc.map(p)).unwrap();
        let mut expected = Vec::new();
        let mut rejected = 0;
        for trial in 1..=END {
            let Some(seed) = window::pivot_seed(&pivot, trial).unwrap() else {
                continue;
            };
            let mat = pc.materialize(&q, seed, trial).unwrap();
            if !crate::jobs::accepts(&q, &mat) {
                rejected += 1;
                continue;
            }
            if grade == 4 {
                assert_eq!(mat.payload["search_stage"], "finishing_touches");
                assert!(mat.candidate.effects.iter().any(|e| e.effect_id == 1));
                assert!(mat
                    .projected_effects
                    .as_ref()
                    .unwrap()
                    .iter()
                    .all(|e| e.effect_id != 1));
            } else if grade == 5 {
                assert_eq!(mat.payload["search_stage"], "revision");
            } else {
                assert!(mat.payload["masterpiece_grace_id"].is_number());
            }
            expected.push(PivotMatch { trial, seed });
        }
        assert!(
            expected.len() >= 2 && rejected > 0,
            "R{grade} had {} hits and {rejected} rejections",
            expected.len()
        );
        let scan = Scan {
            telemetry: Default::default(),
            preference: SeedBackendPreference::from_environment().unwrap(),
            d3d11_mode: DirectComputeMode::Auto,
            backend: None,
            continuation: Some(plan.identity()),
            fused: Some(window::Fused::new(device.clone(), plan, root.clone())),
            pivot,
            source: source.clone(),
        };
        let mut request = BatchRequest {
            query: &q,
            level: q.level,
            result_count: 1,
            max_trials_per_batch: END,
            start_after_trial: 0,
            allow_cpu_fallback: false,
        };
        let first = scan.collect(&request, &mut |_| {}, &|| false).unwrap();
        assert_eq!(first.matches, expected[..1]);
        assert_eq!(first.next_start_after_trial, Some(expected[0].trial));
        request.start_after_trial = expected[0].trial;
        request.max_trials_per_batch = END - request.start_after_trial;
        request.result_count = expected.len();
        let rest = scan.collect(&request, &mut |_| {}, &|| false).unwrap();
        assert_eq!(rest.matches, expected[1..], "R{grade} ordered resume");
        assert_eq!(rest.next_start_after_trial, Some(END));
        assert_eq!(
            rest.intersection_report.unwrap().inspected_through_trial,
            END
        );
        eprintln!("R{grade} ordered projection: {} hits, {rejected} valid misses, first cursor {}, final cursor {END}",expected.len(),expected[0].trial);
    }
}

/// Reproduce the non-primary variation of issue 72 without a single large
/// natural dispatch. Include nonzero starts so every subrange uses its own
/// first seed but preserves global trial numbers.
#[test]
fn r4_natural_dispatch_budget_preserves_valid_prefixes() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    let mut q = query(&pc, 2, 4, 3, false);
    q.auxiliary.required_special_rule_key_groups = vec![vec![6191, 3272, 20893]];
    let profile = Profile::parse(&query_params(&q, 0)).unwrap();
    let pivot = compile(&pc.r, profile, &q, pc.map(profile), true).unwrap();
    assert!(matches!(pivot, Pivot::Natural { .. }));
    let plan = plan::Plan::compile(&pc.r, profile, &q, &pivot, pc.map(profile)).unwrap();
    let mut positives = 0;
    for (start, width) in [(0, 4096), (4096, 8192), (12288, 16384)] {
        let end = start + width;
        let expected = (start + 1..=end)
            .filter_map(|trial| {
                let seed = window::pivot_seed(&pivot, trial).unwrap()?;
                (oracle(&pc, &q, seed) == 1).then_some(PivotMatch { trial, seed })
            })
            .collect::<Vec<_>>();
        let start_time = std::time::Instant::now();
        let pc3::Page::Complete(hits, info) =
            device.collect(plan.words(), start, end, 4096).unwrap()
        else {
            panic!("unexpected overflow in bounded R4 frame");
        };
        assert_eq!(info.scanned_trials, width);
        assert_eq!(hits, expected);
        positives += hits.len();
        eprintln!(
            "R4 natural {start}..{end}: {} hits in {:?}, 0 mismatches",
            hits.len(),
            start_time.elapsed()
        );
    }
    assert!(positives > 0);
}

#[test]
fn r4_sparse_dispatch_partitions_match_cpu_counts_and_order() {
    let Some((pc, device)) = fixture() else {
        return;
    };
    if !device.supports_full_projection() {
        return;
    }
    let mut q = query(&pc, 2, 4, 3, false);
    q.primary_effect_ids = vec![9192];
    q.minimum_roll_percent_by_effect_id = vec![(9192, 0)];
    q.auxiliary.required_special_rule_key_groups = vec![vec![6191, 3272, 20893]];
    let profile = Profile::parse(&query_params(&q, 0)).unwrap();
    let pivot = compile(&pc.r, profile, &q, pc.map(profile), true).unwrap();
    assert!(matches!(pivot, Pivot::R4Primary { .. }));
    let plan = plan::Plan::compile(&pc.r, profile, &q, &pivot, pc.map(profile)).unwrap();
    const END: u64 = 262_144;
    let mut valid = 0;
    let expected = (1..=END)
        .filter_map(|trial| {
            let seed = window::pivot_seed(&pivot, trial).unwrap()?;
            valid += 1;
            (oracle(&pc, &q, seed) == 1).then_some(PivotMatch { trial, seed })
        })
        .collect::<Vec<_>>();
    assert!(!expected.is_empty() && expected.len() < 25);
    let measure = std::env::var_os("NIOH3_PC3_TIMINGS").is_some();
    let mut widths = if measure {
        vec![4096, 16384, 32768, 65536, 131072, 262144, 0]
    } else {
        vec![16384, END]
    };
    for round in 0..if measure { 6 } else { 1 } {
        for &width in &widths {
            let clock = std::time::Instant::now();
            let mut start = 0;
            let mut actual = Vec::new();
            let mut fixed = 0;
            while start < END {
                let stop = if width == 0 && start == 0 {
                    4096
                } else if width == 0 {
                    END
                } else {
                    (start + width).min(END)
                };
                let pc3::Page::Complete(hits, info) =
                    device.collect(plan.words(), start, stop, 4096).unwrap()
                else {
                    panic!("unexpected sparse overflow")
                };
                fixed += info.natural_count;
                actual.extend(hits);
                start = stop;
            }
            let us = clock.elapsed().as_micros();
            assert_eq!(fixed, valid, "R4 pivot count at width {width}");
            assert_eq!(actual, expected, "R4 hit order at width {width}");
            eprintln!(
                "sparse round={round} width={width} valid={fixed} hits={} dispatch_us={us}",
                actual.len()
            );
        }
        widths.reverse();
    }
}
