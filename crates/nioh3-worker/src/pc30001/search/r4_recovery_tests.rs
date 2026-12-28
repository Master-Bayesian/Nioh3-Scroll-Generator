use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const PRIVATE_PATH: &str = "C:/private/test-save.bin";
const FAULT_TRIAL: u64 = 3860;
const FAULT_SEED: u32 = 0x0a7c58fb;
const EXPECTED_CURSOR: u64 = 2_033_290;
const EXPECTED_SEEDS: [u32; 25] = [
    101669115, 256788769, 150292769, 89143623, 171585882, 197275994, 67309990, 144902585,
    158534073, 161868293, 54258181, 91415064, 79419947, 174971435, 23712318, 229626430, 47759972,
    66894455, 24818314, 86553226, 3048188, 56591100, 252674812, 114457359, 1991496,
];

struct Fixture {
    root: PathBuf,
    source: Arc<engine::Materializer>,
    query: SearchQuery,
    backend: pc3::Backend,
}

impl Fixture {
    fn load() -> Option<Self> {
        let backend = match SeedBackendPreference::from_environment()? {
            SeedBackendPreference::Cuda => pc3::Backend::Cuda,
            SeedBackendPreference::DirectCompute => pc3::Backend::DirectCompute,
            SeedBackendPreference::Auto => return None,
        };
        // This test can use a copied parameter archive and a placeholder PE.
        // It exercises the qualified plan without requiring a live install.
        std::env::var_os("NIOH3_PC30001_EXECUTABLE")?;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = Arc::new(engine::Materializer::with_resource_version(
            &root.join("data"),
            "issue 72",
            Some(nioh3_data::PC30002_VERSION),
        ));
        let mut query = SearchQuery::for_version(
            &json!({
                "playthrough": 3,
                "level": 200,
                "rarity": 4,
                "enemy_variant": "solo",
                "primary_effect_ids": [9192],
                "minimum_roll_percent_by_effect_id": [[9192, 0]],
                "auxiliary": {"required_special_rule_key_groups": [[6191, 3272, 20893]]}
            }),
            true,
        )
        .unwrap();
        source.resolve_query(&mut query).unwrap();
        Some(Self {
            root,
            source,
            query,
            backend,
        })
    }

    fn scan(&self, query: &SearchQuery, device: Option<pc3::Device>) -> Scan {
        let pc = self.source.pc().unwrap();
        let profile = Profile::parse(&query_params(query, 0)).unwrap();
        let pivot = compile(&pc.r, profile, query, pc.map(profile), true).unwrap();
        let plan = plan::Plan::compile(&pc.r, profile, query, &pivot, pc.map(profile)).unwrap();
        Scan {
            telemetry: Default::default(),
            preference: SeedBackendPreference::Auto,
            d3d11_mode: DirectComputeMode::Auto,
            backend: None,
            continuation: Some(plan.identity()),
            fused: device.map(|device| Fused::new(Arc::new(device), plan, self.root.clone())),
            pivot,
            source: self.source.clone(),
        }
    }

    fn device(&self) -> pc3::Device {
        pc3::Device::load(&self.root, None, self.backend).expect("requested PC3 GPU")
    }

    fn request<'a>(&self, query: &'a SearchQuery, start: u64, trials: u64) -> BatchRequest<'a> {
        BatchRequest {
            query,
            level: query.level,
            result_count: 25,
            max_trials_per_batch: trials,
            start_after_trial: start,
            allow_cpu_fallback: false,
        }
    }
}

fn run_pages(scan: &Scan, mut request: BatchRequest<'_>) -> (Vec<PivotMatch>, u64) {
    let mut hits = Vec::new();
    let stop = request.start_after_trial + request.max_trials_per_batch;
    while request.result_count > 0 && request.start_after_trial < stop {
        let start = request.start_after_trial;
        request.max_trials_per_batch = (stop - start).min(scan.native_unit_trials().unwrap());
        let batch = scan.collect(&request, &mut |_| {}, &|| false).unwrap();
        let cursor = batch.next_start_after_trial.unwrap();
        assert!(cursor > start);
        request.start_after_trial = cursor;
        request.result_count -= batch.matches.len();
        hits.extend(batch.matches);
    }
    (hits, request.start_after_trial)
}

#[test]
fn issue72_exact_ordered_parity() {
    let Some(fixture) = Fixture::load() else {
        return;
    };
    let q = &fixture.query;
    let strict = fixture.request(q, 0, 100_000_000);
    let healthy = fixture.scan(q, Some(fixture.device()));
    let expected = run_pages(&healthy, strict.clone());
    assert_eq!(
        expected.0.iter().map(|hit| hit.seed).collect::<Vec<_>>(),
        EXPECTED_SEEDS
    );
    assert_eq!(expected.1, EXPECTED_CURSOR);

    let cpu = fixture.scan(q, None);
    assert!(cpu.collect(&strict, &mut |_| {}, &|| false).is_err());
    let mut opted_in = strict.clone();
    opted_in.allow_cpu_fallback = true;
    assert_eq!(run_pages(&cpu, opted_in), expected);

    let fused_calls = Arc::new(AtomicUsize::new(0));
    let mut device = fixture.device();
    let calls = fused_calls.clone();
    let backend = fixture.backend;
    device.override_collect(Box::new(move |start, stop| {
        assert_eq!(calls.fetch_add(1, Ordering::Relaxed), 0);
        assert_eq!((start, stop), (0, backend.window_trials()));
        Some((5, backend as u32, FAULT_TRIAL))
    }));
    let recovered = fixture.scan(q, Some(device));
    assert_eq!(
        pivot_seed(&recovered.pivot, FAULT_TRIAL).unwrap(),
        Some(FAULT_SEED)
    );
    assert_eq!(
        recovered.continuation_identity(),
        healthy.continuation_identity()
    );
    if backend == pc3::Backend::DirectCompute {
        assert_eq!(run_pages(&recovered, strict), expected);
    } else {
        let error = expect_failed(&recovered, &strict);
        assert!(error.contains("\"detail\":\"LEGACY_RECOVERY_INELIGIBLE\""));
    }
    assert_eq!(fused_calls.load(Ordering::Relaxed), 1);
    eprintln!("Issue #72 {backend:?}: 25 ordered seeds, cursor {EXPECTED_CURSOR}");
}

fn expect_failed(scan: &Scan, request: &BatchRequest<'_>) -> String {
    let error = scan
        .collect(request, &mut |_| panic!("failed window published"), &|| {
            false
        })
        .unwrap_err();
    assert_eq!(error.code, "SEARCH_FAILED");
    assert!(matches!(
        *scan.fused.as_ref().unwrap().route.lock().unwrap(),
        Route::Fused(_)
    ));
    error.message
}

struct FaultingSource {
    source: Arc<engine::Materializer>,
    fail_witness: bool,
}

impl CandidateSource for FaultingSource {
    fn materialize(
        &self,
        query: &SearchQuery,
        seed: u32,
        trial: u64,
        grace: Option<&GraceMap>,
    ) -> std::result::Result<MaterializedCandidate, CollectorError> {
        if (trial == FAULT_TRIAL) == self.fail_witness {
            return Err(failed(format!(
                "injected materialization error at {PRIVATE_PATH}"
            )));
        }
        self.source.materialize(query, seed, trial, grace)
    }
}

#[test]
fn issue72_failed_replay_leaves_resume_boundary_uncommitted() {
    let Some(fixture) = Fixture::load().filter(|f| f.backend == pc3::Backend::DirectCompute) else {
        return;
    };
    let start = FAULT_TRIAL - 1;
    let q = &fixture.query;
    for fail_witness in [true, false] {
        let mut device = fixture.device();
        device.override_collect(Box::new(|lo, hi| {
            (lo < FAULT_TRIAL && FAULT_TRIAL <= hi).then_some((
                5,
                pc3::Backend::DirectCompute as u32,
                FAULT_TRIAL,
            ))
        }));
        let mut scan = fixture.scan(q, Some(device));
        scan.source = Arc::new(FaultingSource {
            source: fixture.source.clone(),
            fail_witness,
        });
        let prefix = scan
            .collect(&fixture.request(q, 0, start), &mut |_| {}, &|| false)
            .unwrap();
        assert_eq!(prefix.next_start_after_trial, Some(start));
        assert!(prefix.matches.is_empty());

        // If the CPU witness succeeds, the real legacy export returns its
        // pivot candidates. Fail the exact replay of a later pivot candidate.
        let request = fixture.request(q, start, pc3::WINDOW_TRIALS);
        let error = expect_failed(&scan, &request);
        assert!(error.contains("\"fault_trial\":3860"));
        assert!(error.contains(&format!("\"fault_seed\":{FAULT_SEED}")));
        assert!(error.contains("\"window_start\":3859"));
        assert!(!error.contains(PRIVATE_PATH));
        assert!(!error.contains("injected materialization error"));
        if fail_witness {
            assert!(error.contains("\"detail\":\"CPU_WITNESS_MATERIALIZATION_FAILED\""));
            assert!(error.contains("\"cpu_replay\":\"failed\""));
            assert!(error.contains("\"recovery\":\"not_attempted\""));
        } else {
            assert!(error.contains("\"detail\":\"LEGACY_DIRECTCOMPUTE_RETRY_FAILED\""));
            assert!(error.contains("\"cpu_replay\":\"succeeded\""));
            assert!(error.contains("\"recovery\":\"legacy_directcompute_failed\""));
        }
    }
}

#[test]
fn issue72_other_status_invalid_trial_and_non_r4_fail_closed() {
    let Some(fixture) = Fixture::load().filter(|f| f.backend == pc3::Backend::DirectCompute) else {
        return;
    };
    let q = &fixture.query;
    for (status, backend, trial) in [
        (4, fixture.backend as u32, FAULT_TRIAL),
        (5, fixture.backend as u32, pc3::WINDOW_TRIALS + 1),
        (5, pc3::Backend::Cuda as u32, FAULT_TRIAL),
    ] {
        let mut device = fixture.device();
        device.override_collect(Box::new(move |_, _| Some((status, backend, trial))));
        let scan = fixture.scan(q, Some(device));
        let error = expect_failed(&scan, &fixture.request(q, 0, pc3::WINDOW_TRIALS));
        assert!(error.contains(&format!("collect status {status}")));
        if status == 5 {
            assert!(error.contains("\"detail\":\"INVALID_FAULT_TRIAL\""));
        } else {
            assert!(!error.contains("\"recovery\""));
        }
    }

    let mut device = fixture.device();
    device.override_collect(Box::new(|_, _| {
        Some((5, pc3::Backend::DirectCompute as u32, 736))
    }));
    let scan = fixture.scan(q, Some(device));
    let error = expect_failed(&scan, &fixture.request(q, 0, pc3::WINDOW_TRIALS));
    assert!(error.contains(&format!("\"fault_seed\":{}", 0xe17858fbu32)));
    assert!(error.contains("\"detail\":\"CPU_PIVOT_MISMATCH\""));

    let mut natural = q.clone();
    natural.primary_effect_ids.clear();
    natural.minimum_roll_percent_by_effect_id.clear();
    let natural_pivot_trial = (1..=pc3::WINDOW_TRIALS)
        .find(|&t| {
            let pc = fixture.source.pc().unwrap();
            let profile = Profile::parse(&query_params(&natural, 0)).unwrap();
            let pivot = compile(&pc.r, profile, &natural, pc.map(profile), true).unwrap();
            pivot_seed(&pivot, t).unwrap().is_some()
        })
        .expect("natural pivot witness trial");
    let mut device = fixture.device();
    device.override_collect(Box::new(move |lo, hi| {
        (lo < natural_pivot_trial && natural_pivot_trial <= hi).then_some((
            5,
            pc3::Backend::DirectCompute as u32,
            natural_pivot_trial,
        ))
    }));
    let scan = fixture.scan(&natural, Some(device));
    assert!(matches!(scan.pivot, Pivot::Natural { .. }));
    let healthy_natural = fixture.scan(&natural, Some(fixture.device()));
    let natural_req = BatchRequest {
        query: &natural,
        level: natural.level,
        result_count: 10,
        max_trials_per_batch: pc3::WINDOW_TRIALS * 2,
        start_after_trial: 0,
        allow_cpu_fallback: false,
    };
    let expected_natural = run_pages(&healthy_natural, natural_req.clone());
    let recovered_natural = run_pages(&scan, natural_req.clone());
    assert_eq!(recovered_natural, expected_natural);
    assert!(matches!(
        *scan.fused.as_ref().unwrap().route.lock().unwrap(),
        Route::DirectComputeLegacyFallback(LegacyFallback::DirectSeed(_))
    ));
    let mut cpu_req = natural_req;
    cpu_req.allow_cpu_fallback = true;
    assert_eq!(
        run_pages(&fixture.scan(&natural, None), cpu_req),
        expected_natural
    );
}

#[test]
fn natural_and_primary_pivot_recovery_and_fail_closed() {
    let Some(fixture) = Fixture::load().filter(|f| f.backend == pc3::Backend::DirectCompute) else {
        return;
    };
    // 1. Natural retry failure fails closed without CPU fallback even when opted in.
    let mut natural = fixture.query.clone();
    natural.primary_effect_ids.clear();
    natural.minimum_roll_percent_by_effect_id.clear();
    let natural_trial = {
        let pc = fixture.source.pc().unwrap();
        let profile = Profile::parse(&query_params(&natural, 0)).unwrap();
        let pivot = compile(&pc.r, profile, &natural, pc.map(profile), true).unwrap();
        (1..=pc3::WINDOW_TRIALS)
            .find(|&t| pivot_seed(&pivot, t).unwrap().is_some())
            .expect("natural witness")
    };
    let mut bad_natural_dev = fixture.device();
    bad_natural_dev.override_requested_vendor(u32::MAX);
    bad_natural_dev.override_collect(Box::new(move |_, _| {
        Some((5, pc3::Backend::DirectCompute as u32, natural_trial))
    }));
    let bad_natural_scan = fixture.scan(&natural, Some(bad_natural_dev));
    for allow_cpu_fallback in [false, true] {
        let req = BatchRequest {
            query: &natural,
            level: natural.level,
            result_count: 10,
            max_trials_per_batch: pc3::WINDOW_TRIALS,
            start_after_trial: 0,
            allow_cpu_fallback,
        };
        let err = expect_failed(&bad_natural_scan, &req);
        assert!(err.contains("\"pivot_kind\":\"natural\""));
        assert!(err.contains("\"cpu_replay\":\"succeeded\""));
        assert!(err.contains("\"detail\":\"LEGACY_DIRECTCOMPUTE_RETRY_FAILED\""));
    }

    // 2. R5 PrimaryPivot fault recovery (including family-crossing window check!).
    let mut r5 = SearchQuery::for_version(
        &json!({
            "playthrough": 5,
            "calamity_extra": true,
            "revision": 2,
            "rarity": 5,
            "level": 200,
            "primary_effect_ids": [],
            "required_secondary_ids": [],
            "required_secondary_id_groups": [],
            "grace_effect_id": null,
            "minimum_roll_percent_by_effect_id": [],
            "auxiliary": {}
        }),
        true,
    )
    .unwrap();
    fixture.source.resolve_query(&mut r5).unwrap();
    let sample = fixture
        .source
        .pc()
        .unwrap()
        .compose(&query_params(&r5, 0x13579), Some(1))
        .unwrap()
        .0;
    r5.primary_effect_ids = vec![sample.effects[0].effect_id];
    let pc = fixture.source.pc().unwrap();
    let profile = Profile::parse(&query_params(&r5, 0)).unwrap();
    let r5_pivot = compile(&pc.r, profile, &r5, pc.map(profile), true).unwrap();
    let family0_size = match &r5_pivot {
        Pivot::PrimaryPivot { families } => {
            assert!(families.len() >= 2, "expected two R5 promotion families");
            families[0].pivot_state_count()
        }
        other => panic!("expected R5 PrimaryPivot, got {other:?}"),
    };
    let start_crossing = family0_size.saturating_sub(WindowSize::MIN / 2);
    let stop_crossing = start_crossing + WindowSize::MIN;
    let r5_witness = (start_crossing + 1..=stop_crossing)
        .find(|&t| pivot_seed(&r5_pivot, t).unwrap().is_some())
        .expect("R5 PrimaryPivot witness across family boundary");
    let r5_req = BatchRequest {
        query: &r5,
        level: r5.level,
        result_count: 50,
        max_trials_per_batch: pc3::WINDOW_TRIALS * 2,
        start_after_trial: start_crossing,
        allow_cpu_fallback: false,
    };
    let healthy_r5 = fixture.scan(&r5, Some(fixture.device()));
    let expected_r5 = run_pages(&healthy_r5, r5_req.clone());
    assert!(
        !expected_r5.0.is_empty(),
        "expected R5 hits near family edge"
    );

    let mut r5_dev = fixture.device();
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_ref = calls.clone();
    r5_dev.override_collect(Box::new(move |lo, hi| {
        if lo < r5_witness && r5_witness <= hi {
            assert_eq!(calls_ref.fetch_add(1, Ordering::Relaxed), 0);
            Some((5, pc3::Backend::DirectCompute as u32, r5_witness))
        } else {
            None
        }
    }));
    let recovered_r5 = fixture.scan(&r5, Some(r5_dev));
    let actual_r5 = run_pages(&recovered_r5, r5_req.clone());
    assert_eq!(actual_r5, expected_r5);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(matches!(
        *recovered_r5.fused.as_ref().unwrap().route.lock().unwrap(),
        Route::DirectComputeLegacyFallback(LegacyFallback::Preimage(_))
    ));
    let mut r5_cpu_req = r5_req.clone();
    r5_cpu_req.allow_cpu_fallback = true;
    assert_eq!(run_pages(&fixture.scan(&r5, None), r5_cpu_req), expected_r5);

    // 3. R5 PrimaryPivot unavailable preimage vendor fails closed without CPU fallback.
    let mut bad_r5_dev = fixture.device();
    bad_r5_dev.override_requested_vendor(u32::MAX);
    bad_r5_dev.override_collect(Box::new(move |_, _| {
        Some((5, pc3::Backend::DirectCompute as u32, r5_witness))
    }));
    let bad_r5_scan = fixture.scan(&r5, Some(bad_r5_dev));
    for allow_cpu_fallback in [false, true] {
        let mut req = r5_req.clone();
        req.allow_cpu_fallback = allow_cpu_fallback;
        let err = expect_failed(&bad_r5_scan, &req);
        assert!(err.contains("\"pivot_kind\":\"primary_pivot\""));
        assert!(err.contains("\"cpu_replay\":\"succeeded\""));
        assert!(err.contains("\"detail\":\"LEGACY_DIRECTCOMPUTE_UNAVAILABLE\""));
    }
    eprintln!(
        "R5 PrimaryPivot recovery verified: {} hits across family boundary {family0_size}",
        expected_r5.0.len()
    );
}

#[test]
fn d3d11_legacy_mode_effective_preference_and_fail_closed() {
    assert_eq!(
        effective_backend_preference(SeedBackendPreference::Auto, DirectComputeMode::Legacy),
        Ok(SeedBackendPreference::DirectCompute)
    );
    assert_eq!(
        effective_backend_preference(
            SeedBackendPreference::DirectCompute,
            DirectComputeMode::Legacy
        ),
        Ok(SeedBackendPreference::DirectCompute)
    );
    assert!(
        effective_backend_preference(SeedBackendPreference::Cuda, DirectComputeMode::Legacy)
            .is_err()
    );
    assert_eq!(
        effective_backend_preference(SeedBackendPreference::Auto, DirectComputeMode::Auto),
        Ok(SeedBackendPreference::Auto)
    );
    assert_eq!(
        effective_backend_preference(SeedBackendPreference::Cuda, DirectComputeMode::Auto),
        Ok(SeedBackendPreference::Cuda)
    );

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = Arc::new(engine::Materializer::with_resource_version(
        &root.join("data"),
        "legacy diagnostic",
        Some(nioh3_data::PC30002_VERSION),
    ));
    let query = SearchQuery::for_version(
        &json!({
            "playthrough": 3,
            "level": 200,
            "rarity": 4,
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
        }),
        true,
    )
    .unwrap();
    let request = BatchRequest {
        query: &query,
        level: query.level,
        result_count: 1,
        max_trials_per_batch: 64,
        start_after_trial: 0,
        allow_cpu_fallback: true,
    };

    // Legacy mode under Auto with unavailable backend must fail closed even with allow_cpu_fallback=true.
    let auto_unavailable = Scan {
        telemetry: Default::default(),
        preference: SeedBackendPreference::Auto,
        d3d11_mode: DirectComputeMode::Legacy,
        backend: None,
        fused: None,
        continuation: Some("legacy-auto-unavailable".into()),
        pivot: Pivot::Natural { values: vec![0] },
        source: source.clone(),
    };
    let err = auto_unavailable
        .collect(&request, &mut |_| panic!("CPU fallback ran"), &|| false)
        .unwrap_err();
    assert_eq!(err.code, "SEARCH_BACKEND_UNAVAILABLE");
    assert!(
        err.message.contains("RefusedDirectCompute"),
        "unexpected error: {err:?}"
    );

    // Legacy mode with explicit CUDA preference must fail closed with INVALID_REQUEST.
    let cuda_conflict = Scan {
        telemetry: Default::default(),
        preference: SeedBackendPreference::Cuda,
        d3d11_mode: DirectComputeMode::Legacy,
        backend: None,
        fused: None,
        continuation: Some("legacy-cuda-conflict".into()),
        pivot: Pivot::Natural { values: vec![0] },
        source,
    };
    let cuda_err = cuda_conflict
        .collect(&request, &mut |_| panic!("CUDA conflict ran"), &|| false)
        .unwrap_err();
    assert_eq!(cuda_err.code, "INVALID_REQUEST");
    assert!(cuda_err.message.contains("NIOH3_D3D11_MODE=legacy"));

    // Verify incompatible explicit backend string "cpu" is rejected by SeedBackendPreference.
    assert_eq!(SeedBackendPreference::parse("cpu"), None);
    assert_eq!(
        SeedBackendPreference::parse("auto"),
        Some(SeedBackendPreference::Auto)
    );
    assert_eq!(
        SeedBackendPreference::parse("cuda"),
        Some(SeedBackendPreference::Cuda)
    );
    assert_eq!(
        SeedBackendPreference::parse("directcompute"),
        Some(SeedBackendPreference::DirectCompute)
    );
}

#[test]
fn d3d11_legacy_mode_routes_directly_without_fused_or_cpu_fallback() {
    let Some(fixture) = Fixture::load().filter(|f| f.backend == pc3::Backend::DirectCompute) else {
        return;
    };
    let factory = Factory {
        legacy: SearchBackend::load_with_preference(
            &fixture.root,
            None,
            SeedBackendPreference::DirectCompute,
        )
        .map(Arc::new),
        source: fixture.source.clone(),
        root: fixture.root.clone(),
        cuda_override: None,
        preference: Some(SeedBackendPreference::DirectCompute),
        d3d11_mode: Some(DirectComputeMode::Legacy),
        cuda: OnceLock::new(),
        directcompute: OnceLock::new(),
    };
    let pc = fixture.source.pc().unwrap();
    let profile = Profile::parse(&query_params(&fixture.query, 0)).unwrap();
    let pivot = compile(&pc.r, profile, &fixture.query, pc.map(profile), true).unwrap();
    assert!(single_r4_primary(&pivot));
    assert!(matches!(
        factory.gpu_route(
            SeedBackendPreference::DirectCompute,
            DirectComputeMode::Auto,
            &pivot,
            false,
            true
        ),
        GpuRoute::Legacy(_)
    ));
    let natural = Pivot::Natural { values: vec![1] };
    assert!(matches!(
        factory.gpu_route(
            SeedBackendPreference::DirectCompute,
            DirectComputeMode::Auto,
            &natural,
            false,
            true
        ),
        GpuRoute::Fused(_)
    ));
    // Explicit DirectCompute + Legacy pins legacy DirectCompute.
    assert!(matches!(
        factory.gpu_route(
            SeedBackendPreference::DirectCompute,
            DirectComputeMode::Legacy,
            &pivot,
            false,
            true,
        ),
        GpuRoute::Legacy(_)
    ));
    // Auto + Legacy pins legacy DirectCompute without selecting CUDA or fused.
    assert!(matches!(
        factory.gpu_route(
            SeedBackendPreference::Auto,
            DirectComputeMode::Legacy,
            &pivot,
            false,
            true,
        ),
        GpuRoute::Legacy(_)
    ));
    // CUDA + Legacy is refused.
    assert!(matches!(
        factory.gpu_route(
            SeedBackendPreference::Cuda,
            DirectComputeMode::Legacy,
            &pivot,
            false,
            true,
        ),
        GpuRoute::Unavailable
    ));
    // Unavailable legacy DirectCompute under Auto + Legacy fails closed.
    let no_legacy = Factory {
        legacy: None,
        source: fixture.source.clone(),
        root: fixture.root.clone(),
        cuda_override: None,
        preference: Some(SeedBackendPreference::Auto),
        d3d11_mode: Some(DirectComputeMode::Legacy),
        cuda: OnceLock::new(),
        directcompute: OnceLock::new(),
    };
    assert!(matches!(
        no_legacy.gpu_route(
            SeedBackendPreference::DirectCompute,
            DirectComputeMode::Legacy,
            &pivot,
            false,
            true,
        ),
        GpuRoute::Unavailable
    ));
    assert!(matches!(
        no_legacy.gpu_route(
            SeedBackendPreference::Auto,
            DirectComputeMode::Legacy,
            &pivot,
            false,
            true,
        ),
        GpuRoute::Unavailable
    ));
    assert!(matches!(
        no_legacy.gpu_route(
            SeedBackendPreference::DirectCompute,
            DirectComputeMode::Auto,
            &pivot,
            false,
            true
        ),
        GpuRoute::Fused(_)
    ));
    // Unavailable DirectCompute (vendor = u32::MAX) with allow_cpu_fallback=true fails closed.
    assert!(
        crate::direct_seed::DirectSeed::load_for_vendor(&fixture.root, u32::MAX)
            .is_some_and(|ds| !ds.available())
            || crate::direct_seed::DirectSeed::load_for_vendor(&fixture.root, u32::MAX).is_none()
    );
    let mut bad_dev = fixture.device();
    bad_dev.override_requested_vendor(u32::MAX);
    bad_dev.override_collect(Box::new(|_, _| {
        Some((5, pc3::Backend::DirectCompute as u32, FAULT_TRIAL))
    }));
    let mut bad_scan = fixture.scan(&fixture.query, Some(bad_dev));
    let mut bad_req = fixture.request(&fixture.query, 0, pc3::WINDOW_TRIALS);
    bad_req.allow_cpu_fallback = true;
    let err = expect_failed(&bad_scan, &bad_req);
    assert!(err.contains("\"detail\":\"LEGACY_DIRECTCOMPUTE_RETRY_FAILED\""));
    bad_scan.d3d11_mode = DirectComputeMode::Legacy;
    bad_scan.preference = SeedBackendPreference::Auto;
    let legacy_fused_err = bad_scan
        .collect(&bad_req, &mut |_| panic!("fused ran under legacy"), &|| {
            false
        })
        .unwrap_err();
    assert_eq!(legacy_fused_err.code, "SEARCH_BACKEND_UNAVAILABLE");
    assert!(legacy_fused_err.message.contains("NIOH3_D3D11_MODE=legacy"));
}

#[test]
fn issue72_native_retry_failure_does_not_switch_backend() {
    let Some(fixture) = Fixture::load().filter(|f| f.backend == pc3::Backend::DirectCompute) else {
        return;
    };
    let mut device = fixture.device();
    // Keep the fused ABI fault injected but let the shipped legacy export
    // reject the adapter request itself.
    device.override_requested_vendor(u32::MAX);
    device.override_collect(Box::new(|_, _| {
        Some((5, pc3::Backend::DirectCompute as u32, FAULT_TRIAL))
    }));
    let q = &fixture.query;
    let scan = fixture.scan(q, Some(device));
    let mut request = fixture.request(q, 0, pc3::WINDOW_TRIALS);
    for allow_cpu_fallback in [false, true] {
        request.allow_cpu_fallback = allow_cpu_fallback;
        let error = expect_failed(&scan, &request);
        assert!(error.contains("\"cpu_replay\":\"succeeded\""));
        assert!(error.contains("\"recovery\":\"legacy_directcompute_failed\""));
        assert!(error.contains("\"detail\":\"LEGACY_DIRECTCOMPUTE_RETRY_FAILED\""));
    }
}
