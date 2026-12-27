use super::*;
use crate::query::{
    Availability, EffectAlternative, EffectOccurrence, EnemyOccurrenceItem, EnemyStateFilter,
    OccurrenceScope,
};
use nioh3_domain::enemy::Possession;

fn fixture() -> Option<(Installed, pc3::Device)> {
    let backend = match SeedBackendPreference::from_environment() {
        Some(SeedBackendPreference::Cuda) => pc3::Backend::Cuda,
        Some(SeedBackendPreference::DirectCompute) => pc3::Backend::DirectCompute,
        _ => return None,
    };
    let game = crate::pc30001_test_input::game()?;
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
    let seeds = [0, 0x10000, 0x0fff_ffff, 0x13579, 0x1000_0001]
        .into_iter()
        .chain((0..count).map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state & sc::DISPLAY_MASK) | 1
        }))
        .collect::<Vec<_>>();
    let mut witnessed_possession = false;
    for revision in [1, 2] {
        for (category, extra) in [(3, false), (5, false), (5, true)] {
            for rarity in [3, 4, 5] {
                // Expanded (rev 2) R4 with a Grace map routes away from the fused shader
                // because Unfinished Masterpiece (ID 1) is replayed in Rust on the safe pivot.
                if rarity == 4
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
    let Some((pc, _device)) = fixture() else {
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
    // Unrestricted PrimaryPivot trial 26 wins B with A in a secondary.
    let verify = |query: &SearchQuery, trial, primary, accepted| {
        let pivot = compile(&pc.r, profile, query, pc.map(profile), true).unwrap();
        let seed = window::pivot_seed(&pivot, trial).unwrap().unwrap();
        let row = pc
            .materialize(&fused_superset(query).unwrap(), seed, trial)
            .unwrap();
        assert_eq!(row.candidate.effects[0].effect_id, primary);
        assert!(crate::jobs::accepts(&fused_superset(query).unwrap(), &row));
        assert_eq!(oracle(&pc, query, seed), accepted);
    };
    verify(&q, 26, b, 1);
    let mut loser = q.clone();
    loser.required_secondary_ids.push(b);
    compare(&loser, 25, 30);
    let mut explicit = q.clone();
    explicit.effect_occurrences = vec![EffectOccurrence {
        scope: OccurrenceScope::Secondary,
        alternatives: vec![EffectAlternative {
            effect_id: a,
            minimum_roll_percent: 0,
        }],
    }];
    compare(&explicit, 25, 30);
    q.grace_effect_id = pc.map(profile).unwrap().grace_id_for_first_u16(0);
    verify(&q, 4659, b, 0);
    verify(&q, 4682, a, 1);
    compare(&q, 4658, 4700);
    q.minimum_roll_percent_by_effect_id = vec![(a, 80), (b, 30)];
    compare(&q, 4658, 4700);
    eprintln!("conditional A={a} B={b}: B-only 4659, A-win 4682, B+A 26, pagination and cancellation verified");
    for ids in [vec![a], vec![a, a]] {
        q.primary_effect_ids = ids;
        q.minimum_roll_percent_by_effect_id.clear();
        assert!(fused_superset(&q).is_none());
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
                let witness = (rng & sc::DISPLAY_MASK) | 1;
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
    assert!(device.supports_full_projection(), "expected PC3_FEATURE_FULL_PROJECTION");
    let mut state = 0x7123_c5a9u32;
    let seeds: Vec<u32> = (0..4096)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state & sc::DISPLAY_MASK) | 1
        })
        .collect();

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
        // Pick a witness effect from the painted 7th slot of seed 0x13579 and require it!
        let mat = pc.materialize(&q, 0x13579, 1).unwrap();
        let proj = mat.projected_effects.as_ref().unwrap();
        let painted_idx = proj.len() - 2; // slot right before Grace
        q.required_secondary_ids = vec![proj[painted_idx].effect_id];
        q.minimum_roll_percent_by_effect_id = vec![(
            proj[painted_idx].effect_id,
            proj[painted_idx].roll_percent.unwrap_or(0),
        )];
        check_seeds(
            &pc,
            &device,
            &q,
            &seeds,
            &format!("full_proj R5 revision secondary+roll cat={category} extra={extra}"),
        );
    }
}
