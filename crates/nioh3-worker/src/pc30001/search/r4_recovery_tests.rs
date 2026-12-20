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
            preference: SeedBackendPreference::Auto,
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
        assert_eq!((start, stop), (0, pc3::WINDOW_TRIALS));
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
        Route::Fused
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
            return Err(failed(format!("injected materialization error at {PRIVATE_PATH}")));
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
    let mut device = fixture.device();
    device.override_collect(Box::new(|_, _| {
        Some((5, pc3::Backend::DirectCompute as u32, FAULT_TRIAL))
    }));
    let scan = fixture.scan(&natural, Some(device));
    let error = expect_failed(&scan, &fixture.request(&natural, 0, pc3::WINDOW_TRIALS));
    assert!(error.contains(&format!("\"fault_seed\":{FAULT_SEED}")));
    assert!(error.contains("\"cpu_replay\":\"succeeded\""));
    assert!(error.contains("\"detail\":\"LEGACY_RECOVERY_INELIGIBLE\""));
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
