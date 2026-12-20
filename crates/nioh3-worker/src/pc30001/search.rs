//! CUDA and DirectCompute Natural invert the same 69069*x+1 and test the
//! displayed low 28 bits. Calamity flags are added only after enumeration.
//! R4Primary hardcodes Grace, one promotion trial and five source slots.
//! The effect-preimage DLL's fixed-draw PrimaryPivot uses only affine inversion
//! and explicit promotion intervals here. A promoted family admits both normal
//! and star lotteries, with exact shuffle and secondary rolls decided forward.
//! Never use the fused auxiliary path (512-row ceiling, old row layout and
//! one-word rules), or the fused effect mask (hardwired special-mode/finalizer
//! and no Calamity destination flag). Both would discard valid candidates.
//! The legacy EffectPreimage verifier also owns a PC2 EffectTableIndex.
use super::*;
use crate::{
    collector::*,
    effect_path::{self, PrimaryPivotFamily, U16Run},
    feasibility::{installed_star_supply, STAR_EFFECT_UNAVAILABLE},
    native_search::{
        ExecutionPolicy, NativeSearchError, PivotMatch, PivotWindow, R4PrimaryPivotSpec,
    },
    search_backend::{
        NativePivotQuery as Pivot, PageRequest, PrimaryPivotFamilySpec, SearchBackend,
    },
};
use crate::{
    direct_seed::{SeedBackendChoice, SeedBackendPreference},
    native_search::pc3,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

pub(crate) mod bench;
#[cfg(test)]
mod pc3_gpu_fused_differential;
mod plan;
mod window;

pub(crate) struct Factory {
    legacy: Option<Arc<SearchBackend>>,
    source: Arc<engine::Materializer>,
    root: PathBuf,
    cuda_override: Option<PathBuf>,
    preference: Option<SeedBackendPreference>,
    cuda: OnceLock<Option<Arc<pc3::Device>>>,
    directcompute: OnceLock<Option<Arc<pc3::Device>>>,
}

enum GpuRoute {
    Fused(Arc<pc3::Device>),
    Legacy(Arc<SearchBackend>),
    Unavailable,
}
fn candidate_backends(pref: SeedBackendPreference) -> &'static [pc3::Backend] {
    use pc3::Backend::{Cuda, DirectCompute};
    match pref {
        SeedBackendPreference::Auto => &[Cuda, DirectCompute],
        SeedBackendPreference::Cuda => &[Cuda],
        SeedBackendPreference::DirectCompute => &[DirectCompute],
    }
}

impl Factory {
    pub fn new(root: &Path, path: Option<&Path>, source: Arc<engine::Materializer>) -> Self {
        let preference = SeedBackendPreference::from_environment();
        Self {
            legacy: preference
                .and_then(|pref| SearchBackend::load_with_preference(root, path, pref))
                .map(Arc::new),
            source,
            root: root.to_owned(),
            cuda_override: path.map(Path::to_owned),
            preference,
            cuda: OnceLock::new(),
            directcompute: OnceLock::new(),
        }
    }

    fn gpu_route(
        &self,
        preference: SeedBackendPreference,
        pivot: &Pivot,
        needs_calamity_path_reveal: bool,
    ) -> GpuRoute {
        let mut legacy_choice = None;
        for &backend in candidate_backends(preference) {
            let cached = match backend {
                pc3::Backend::Cuda => &self.cuda,
                pc3::Backend::DirectCompute => &self.directcompute,
            };
            if let Some(device) = cached.get_or_init(|| {
                pc3::Device::load(&self.root, self.cuda_override.as_deref(), backend).map(Arc::new)
            }) {
                if !needs_calamity_path_reveal || device.supports_calamity_path_reveal() {
                    return GpuRoute::Fused(device.clone());
                }
            }
            if let Some(legacy) = &self.legacy {
                if matches!(pivot, Pivot::PrimaryPivot { .. }) && legacy.preimage().is_err() {
                    continue;
                }
                let selected = legacy_choice.get_or_insert_with(|| {
                    let caps = legacy.capabilities();
                    preference.select(
                        caps.cuda_seed_acceleration,
                        caps.directcompute_seed_acceleration,
                        ExecutionPolicy::StrictGpu,
                    )
                });
                if matches!(
                    (backend, *selected),
                    (pc3::Backend::Cuda, SeedBackendChoice::Cuda)
                        | (
                            pc3::Backend::DirectCompute,
                            SeedBackendChoice::DirectCompute
                        )
                ) {
                    return GpuRoute::Legacy(legacy.clone());
                }
            }
        }
        GpuRoute::Unavailable
    }
}
struct Scan {
    preference: SeedBackendPreference,
    backend: Option<Arc<SearchBackend>>,
    fused: Option<window::Fused>,
    continuation: Option<String>,
    pivot: Pivot,
    source: Arc<dyn CandidateSource>,
}
fn failed(e: impl std::fmt::Debug) -> CollectorError {
    CollectorError::new("SEARCH_FAILED", format!("{e:?}"))
}
fn star_supply(r: &Resources, p: Profile) -> Result<bool> {
    installed_star_supply(r, p.ctx, generation::promotion(r, p.ctx)?)
}

impl SearchFactory for Factory {
    fn feasibility(&self, q: &SearchQuery) -> Option<std::result::Result<(), String>> {
        if !q.require_star_effect {
            return None;
        }
        let pc = self.source.pc().ok()?;
        let p = Profile::parse(&query_params(q, 0)).ok()?;
        Some(if star_supply(&pc.r, p).ok()? {
            Ok(())
        } else {
            Err(STAR_EFFECT_UNAVAILABLE.into())
        })
    }

    fn collector(
        &self,
        q: &SearchQuery,
    ) -> std::result::Result<Arc<dyn SearchCollector>, CollectorError> {
        let pc = self.source.pc().map_err(failed)?;
        let p = Profile::parse(&query_params(q, 0)).map_err(failed)?;
        if q.require_star_effect && !star_supply(&pc.r, p).map_err(failed)? {
            return Err(CollectorError::new(
                "INVALID_REQUEST",
                STAR_EFFECT_UNAVAILABLE,
            ));
        }
        let preference = self.preference.ok_or_else(|| {
            CollectorError::new("INVALID_REQUEST", "Invalid NIOH3_SEED_BACKEND preference")
        })?;
        let qualified = pc.has_fused_resources();
        let pivot = compile(
            &pc.r,
            p,
            q,
            pc.map(p),
            qualified || self.legacy.as_ref().is_some_and(|b| b.preimage().is_ok()),
        )
        .map_err(failed)?;
        let (backend, fused, continuation) = if qualified {
            let plan = plan::Plan::compile(&pc.r, p, q, &pivot, pc.map(p)).map_err(failed)?;
            let continuation = Some(plan.identity());
            // Older fused devices can drop matching seeds before forward verification.
            let needs_calamity_path_reveal = p.ctx.item == sc::CALAMITY && p.ctx.grade.get() == 4;
            match self.gpu_route(preference, &pivot, needs_calamity_path_reveal) {
                GpuRoute::Fused(device) => (
                    None,
                    Some(window::Fused::new(device, plan, self.root.clone())),
                    continuation,
                ),
                GpuRoute::Legacy(backend) => (Some(backend), None, continuation),
                GpuRoute::Unavailable => (None, None, continuation),
            }
        } else {
            (self.legacy.clone(), None, None)
        };
        Ok(Arc::new(Scan {
            preference,
            backend,
            fused,
            continuation,
            pivot,
            source: self.source.clone(),
        }))
    }
}

fn lottery(r: &Resources, p: Profile, bonus: bool) -> Result<Vec<u32>> {
    let pool = r.candidates(
        p.ctx,
        sc::CandidateFilter {
            column: 59,
            old: None,
            prior_groups: &[],
            caps: &r.capacities(p.ctx.grade),
            slot: sc::CandidateSlot::Stage(sc::SlotRequest {
                bonus,
                special: false,
            }),
        },
    )?;
    if pool.is_empty() {
        if bonus {
            return lottery(r, p, false);
        }
        return Err("empty primary lottery".into());
    }
    let total = pool
        .iter()
        .try_fold(1u32, |sum, row| sum.checked_add(row.1))
        .ok_or("primary lottery weight overflow")?;
    let mut i = 0;
    let mut upper = pool[0].1;
    Ok((0..65536)
        .map(|v| {
            let ticket = index(v, total);
            while ticket > upper {
                i += 1;
                upper += pool[i].1;
            }
            u32::from(pool[i].0)
        })
        .collect())
}
pub(super) fn compile(
    r: &Resources,
    p: Profile,
    q: &SearchQuery,
    map: Option<&GraceMap>,
    preimage_available: bool,
) -> Result<Pivot> {
    let wanted = |id| {
        q.grace_effect_ids.contains(&id)
            || (q.grace_effect_ids.is_empty() && q.grace_effect_id == Some(id))
    };
    let values = (0..=u16::MAX)
        .filter(|v| {
            q.grace_effect_ids.is_empty() && q.grace_effect_id.is_none()
                || map
                    .and_then(|m| m.grace_id_for_first_u16(*v))
                    .is_some_and(wanted)
        })
        .collect::<Vec<_>>();
    if values.is_empty() {
        return Err("no matching Grace buckets".into());
    }
    let (trials, threshold) = generation::promotion(r, p.ctx)?;
    if !q.primary_effect_ids.is_empty() && trials == 1 && sc::playthrough(p.ctx.item)? >= 3 {
        let normal = lottery(r, p, false)?;
        let star = lottery(r, p, true)?;
        let cut = (0..65536)
            .find(|&v| index(v, 10000) >= threshold)
            .unwrap_or(65536);
        if q.rarity == 4 && map.is_some() && r.stage_count(p.ctx.grade)? == 5 {
            let bytes = |v: Vec<u32>| v.into_iter().flat_map(u32::to_le_bytes).collect();
            return Ok(Pivot::R4Primary {
                values,
                spec: R4PrimaryPivotSpec {
                    allowed_effect_ids: q.primary_effect_ids.clone(),
                    context_count: 1,
                    context_by_first_u16: vec![0; 65536],
                    normal_lookups: bytes(normal),
                    promoted_lookups: bytes(star),
                    promotion_success_lookup: (0..65536).map(|i| u8::from(i < cut)).collect(),
                    random7_lookup: (0..65536).map(|i| index(i, 7) as u8).collect(),
                },
            });
        }
        if preimage_available && values.len() == 65536 && (1..65536).contains(&cut) {
            let draw = 1 + u32::from(map.is_some());
            let mut families = vec![];
            for (promoted, lo, hi) in [(false, cut, 65535), (true, 0, cut - 1)] {
                let allowed = (0..=u16::MAX)
                    .filter(|&i| {
                        q.primary_effect_ids.contains(&normal[i as usize])
                            || promoted && q.primary_effect_ids.contains(&star[i as usize])
                    })
                    .fold(Vec::<U16Run>::new(), |mut runs, i| {
                        match runs.last_mut() {
                            Some(last) if last.end.checked_add(1) == Some(i) => last.end = i,
                            _ => runs.push(U16Run { start: i, end: i }),
                        }
                        runs
                    });
                if allowed.is_empty() {
                    continue;
                }
                let family = PrimaryPivotFamily {
                    promoted_states: if promoted { vec![Some(0)] } else { vec![None] },
                    pivot_draw_index: draw + 1 + 7 * u32::from(promoted),
                    pivot_allowed_u16: allowed,
                    promotion_draw_index: draw,
                    promotion_u16_runs: vec![U16Run {
                        start: lo as u16,
                        end: hi as u16,
                    }],
                };
                let plan = effect_path::primary_pivot_native_plan(&family)
                    .map_err(|e| format!("{e:?}"))?;
                families.push(PrimaryPivotFamilySpec {
                    values: plan.values,
                    descriptors: plan.descriptors,
                    params: plan.params,
                    promotion_u16_runs: family.promotion_u16_runs,
                });
            }
            if !families.is_empty()
                && families.iter().map(|f| f.values.len()).sum::<usize>() < 65536
            {
                return Ok(Pivot::PrimaryPivot {
                    families: Arc::new(families),
                });
            }
        }
    }
    Ok(Pivot::Natural { values })
}

impl Scan {
    fn cpu(
        &self,
        start: u64,
        end: u64,
        limit: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> std::result::Result<(Vec<PivotMatch>, u64), CollectorError> {
        let mut cursor = start;
        let mut hits = vec![];
        while cursor < end && hits.len() < limit && !cancelled() {
            cursor += 1;
            if let Some(seed) = window::pivot_seed(&self.pivot, cursor)? {
                hits.push(PivotMatch {
                    seed,
                    trial: cursor,
                });
            }
        }
        Ok((hits, cursor))
    }
}
impl SearchCollector for Scan {
    fn continuation_identity(&self) -> Option<&str> {
        self.continuation.as_deref()
    }

    fn native_unit_trials(&self) -> Option<u64> {
        Some(if self.fused.is_some() {
            pc3::WINDOW_TRIALS
        } else {
            65_536
        })
    }
    fn collect(
        &self,
        b: &BatchRequest<'_>,
        progress: &mut dyn FnMut(&IntersectionReport),
        cancelled: &dyn Fn() -> bool,
    ) -> std::result::Result<SearchBatch, CollectorError> {
        if let Some(fused) = &self.fused {
            return self.collect_fused(fused, b, progress, cancelled);
        }
        let size = self.pivot.family_size();
        let start = b.start_after_trial.min(size);
        let end = start.saturating_add(b.max_trials_per_batch).min(size);
        let mut cursor = start;
        let limit = b.result_count.max(4096);
        let allow_cpu_fallback =
            b.allow_cpu_fallback && self.preference != SeedBackendPreference::DirectCompute;
        let policy = ExecutionPolicy::from_allow_cpu_fallback(allow_cpu_fallback);
        let no_gpu = self.preference.select(false, false, policy);
        let mut matches = vec![];
        let mut report = IntersectionReport {
            start_after_trial: start,
            inspected_through_trial: start,
            family_size: size,
            fixed_seed_count: 0,
            stages: vec![],
            complete_match_count: 0,
            exhausted_family: start == size,
        };
        while cursor < end && matches.len() < b.result_count && !cancelled() {
            let chunk = (end - cursor).min(self.pivot.max_chunk_trials());
            let page = self
                .backend
                .as_ref()
                .ok_or(NativeSearchError::Unavailable)
                .and_then(|backend| {
                    let _pin = backend.pin_policy(policy)?;
                    let _preimage = backend.pin_preimage_policy(
                        crate::preimage::PreimagePolicy::from_allow_cpu_fallback(
                            allow_cpu_fallback,
                        ),
                    );
                    backend.collect_page(
                        &self.pivot,
                        &PageRequest::chunk(cursor, chunk, chunk, limit),
                        cancelled,
                    )
                });
            let (raw, next) = match page {
                Ok(page) => (page.matches, page.next_cursor),
                Err(
                    e @ (NativeSearchError::Unavailable
                    | NativeSearchError::CudaUnavailable { .. }
                    | NativeSearchError::DirectComputeUnavailable(_)
                    | NativeSearchError::PreimageUnavailable(_)),
                ) => match no_gpu {
                    SeedBackendChoice::CpuOptIn => {
                        self.cpu(cursor, cursor + chunk, limit, cancelled)?
                    }
                    SeedBackendChoice::RefusedCuda | SeedBackendChoice::RefusedDirectCompute => {
                        return Err(CollectorError::unavailable(format!("{no_gpu:?}: {e:?}")));
                    }
                    SeedBackendChoice::Cuda | SeedBackendChoice::DirectCompute => {
                        return Err(failed("GPU choice returned without capability"));
                    }
                },
                Err(e) => return Err(failed(e)),
            };
            if next <= cursor {
                if cancelled() {
                    break;
                }
                return Err(failed("pivot page made no progress"));
            }
            cursor = next;
            let mut interrupted = false;
            for hit in raw {
                if cancelled() {
                    cursor = hit.trial - 1;
                    interrupted = true;
                    break;
                }
                report.fixed_seed_count += 1;
                let verified = self
                    .source
                    .materialize(b.query, hit.seed, hit.trial, None)?;
                if crate::jobs::accepts(b.query, &verified) {
                    matches.push(hit);
                    if matches.len() == b.result_count {
                        cursor = hit.trial;
                        break;
                    }
                }
            }
            report.inspected_through_trial = cursor;
            report.complete_match_count = matches.len() as u64;
            report.exhausted_family = cursor == size;
            progress(&report);
            if interrupted {
                break;
            }
        }
        Ok(SearchBatch {
            matches,
            next_start_after_trial: Some(cursor),
            intersection_report: Some(report),
            streamed: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn raw_star(r: &Resources, effect: &CandidateEffect) -> bool {
        !matches!(effect.effect_id, 1 | u32::MAX)
            && effect.metadata & 0x0002_0000 == 0
            && r.effect(effect.effect_id as u16).unwrap()[32] & 8 != 0
    }

    #[test]
    fn installed_pivot_differential() {
        let Some(ref game) = crate::pc30001_test_input::game() else {
            return;
        };
        if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
            assert!(std::process::Command::new(std::env::current_exe().unwrap())
                .env("NIOH3_PC30001_EXECUTABLE", game)
                .args(["installed_pivot_differential", "--nocapture"])
                .status()
                .unwrap()
                .success());
            return;
        }
        let root = Path::new("../..");
        let source = Arc::new(engine::Materializer::with_resource_version(
            &root.join("data"),
            "test",
            Some(nioh3_data::PC30001_VERSION),
        ));
        let pc = source.pc().unwrap();
        let backend = SearchBackend::load(root, None).map(Arc::new);
        let available = backend.as_ref().is_some_and(|b| b.preimage().is_ok());
        let native_pivot = backend.as_ref().is_some_and(|b| {
            let caps = b.capabilities();
            caps.cuda_seed_acceleration || caps.directcompute_seed_acceleration
        });
        if !native_pivot {
            eprintln!("Skipped native Natural/R4Primary: no CUDA or DirectCompute seed backend");
        }
        let mut secondary_star = None;
        let mut rejected_before_first_star = None;
        for rarity in [4, 5, 3] {
            let mut q=SearchQuery::for_version(&json!({"playthrough":5,"calamity_extra":true,"revision":2,"rarity":rarity,"level":200,"primary_effect_ids":[],"required_secondary_ids":[],"required_secondary_id_groups":[],"grace_effect_id":null,"minimum_roll_percent_by_effect_id":[],"auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],"required_special_rule_keys":[],"required_special_rule_key_groups":[],"required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}}),true).unwrap();
            pc.resolve(&mut q).unwrap();
            let p = Profile::parse(&query_params(&q, 0)).unwrap();
            let sample = pc.compose(&query_params(&q, 0x13579), Some(1)).unwrap().0;
            if rarity == 3 {
                q.required_secondary_ids = vec![sample.effects[1].effect_id];
            } else if rarity == 4 {
                // Use a witness from the first fixed window so the R4 test exercises
                // a positive star with both a named primary and a selected Grace.
                let natural = Pivot::Natural {
                    values: (0..=u16::MAX).collect(),
                };
                let window = PivotWindow {
                    start_index: 0,
                    stop_index: 4096,
                    draw_index: 1,
                    low16_stride: natural.low16_stride(),
                };
                let witness = (1..=window.stop_index)
                    .map(|trial| {
                        SearchBackend::replay_pivot_seed(natural.values(), &window, trial).unwrap()
                    })
                    .filter(|seed| *seed <= sc::DISPLAY_MASK && *seed as u16 != 0)
                    .map(|seed| pc.compose(&query_params(&q, seed), Some(1)).unwrap().0)
                    .find(|candidate| {
                        candidate.effects.iter().any(|e| raw_star(&pc.r, e))
                            && candidate
                                .effects
                                .iter()
                                .any(|e| e.metadata & 0x0002_0000 != 0)
                    })
                    .expect("R4 positive star witness");
                q.primary_effect_ids = vec![witness.effects[0].effect_id];
                q.grace_effect_ids = vec![
                    witness
                        .effects
                        .iter()
                        .find(|effect| effect.metadata & 0x0002_0000 != 0)
                        .unwrap()
                        .effect_id,
                ];
                q.effect_occurrences.push(crate::query::EffectOccurrence {
                    scope: crate::query::OccurrenceScope::Primary,
                    alternatives: vec![crate::query::EffectAlternative {
                        effect_id: witness.effects[0].effect_id,
                        minimum_roll_percent: 0,
                    }],
                });
                eprintln!(
                    "R4 starred preset with selected Grace: {:08x}",
                    witness.seed
                );
            } else {
                q.primary_effect_ids = vec![sample.effects[0].effect_id];
            }
            let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
            if rarity == 5 {
                assert!(matches!(
                    compile(&pc.r, p, &q, pc.map(p), false).unwrap(),
                    Pivot::Natural { .. }
                ));
            }
            assert!(
                matches!(
                    (rarity, &pivot),
                    (4, Pivot::R4Primary { .. })
                        | (5, Pivot::PrimaryPivot { .. })
                        | (3, Pivot::Natural { .. })
                ),
                "rarity {rarity}"
            );
            let scan = Scan {
                preference: SeedBackendPreference::Auto,
                fused: None,
                continuation: None,
                backend: if (rarity == 5 && !available) || (rarity != 5 && !native_pivot) {
                    None
                } else {
                    backend.clone()
                },
                pivot,
                source: source.clone(),
            };
            let mut offsets = vec![0];
            if let Pivot::PrimaryPivot { families } = &scan.pivot {
                assert_eq!(families.len(), 2);
                offsets.push(families[0].pivot_state_count());
            }
            for offset in offsets {
                let end = offset + 4096;
                let window = PivotWindow {
                    start_index: 0,
                    stop_index: end,
                    draw_index: 1,
                    low16_stride: scan.pivot.low16_stride(),
                };
                let mut expected = vec![];
                let mut expected_starred = vec![];
                for trial in offset + 1..=end {
                    let seed = match &scan.pivot {
                        Pivot::PrimaryPivot { families } => {
                            crate::search_backend::replay_primary_pivot_seed(families, trial)
                                .unwrap()
                        }
                        Pivot::Natural { values } | Pivot::R4Primary { values, .. } => {
                            SearchBackend::replay_pivot_seed(values, &window, trial).unwrap()
                        }
                        _ => unreachable!(),
                    };
                    if seed > sc::DISPLAY_MASK || seed as u16 == 0 {
                        continue;
                    }
                    // A seed has exactly one promotion branch. Decide it from the forward
                    // RNG and rarity threshold, independently of the compiled intervals.
                    if rarity == 5 {
                        let mut rng = Stream::new(seed);
                        rng.high_word();
                        let promoted = index(rng.high_word(), 10000)
                            < generation::promotion(&pc.r, p.ctx).unwrap().1;
                        if promoted != (offset != 0) {
                            continue;
                        }
                    }
                    let c = pc.compose(&query_params(&q, seed), Some(trial)).unwrap().0;
                    if if rarity == 3 {
                        c.effects
                            .iter()
                            .any(|e| e.effect_id == q.required_secondary_ids[0])
                    } else {
                        c.effects[0].effect_id == q.primary_effect_ids[0]
                    } {
                        let hit = PivotMatch { seed, trial };
                        expected.push(hit);
                        let has_star = |e: &CandidateEffect| raw_star(&pc.r, e);
                        if c.effects.iter().any(has_star) {
                            expected_starred.push(hit);
                            if !has_star(&c.effects[0]) {
                                secondary_star.get_or_insert(seed);
                            }
                        }
                    }
                }
                let collect = |scan: &Scan, query: &SearchQuery, start, count| {
                    scan.collect(
                        &BatchRequest {
                            query,
                            level: 200,
                            result_count: count,
                            max_trials_per_batch: end - start,
                            start_after_trial: start,
                            allow_cpu_fallback: scan.backend.is_none(),
                        },
                        &mut |_| {},
                        &|| false,
                    )
                    .unwrap()
                };
                let batch = collect(&scan, &q, offset, if rarity == 3 { 100 } else { 4096 });
                eprintln!(
                    "rarity {rarity} native={} expected={} actual={}",
                    scan.backend.is_some(),
                    expected.len(),
                    batch.matches.len()
                );
                assert_eq!(batch.next_start_after_trial, Some(end));
                assert_eq!(batch.matches, expected);
                assert!(!expected.is_empty());
                if rarity == 3 {
                    let first = collect(&scan, &q, 0, 1);
                    let cursor = first.next_start_after_trial.unwrap();
                    assert_eq!(cursor, expected[0].trial);
                    let rest = collect(&scan, &q, cursor, 100);
                    assert_eq!(rest.next_start_after_trial, Some(end));
                    assert_eq!(rest.matches, expected[1..]);
                }
                let mut starred = q.clone();
                starred.require_star_effect = true;
                let cpu = Scan {
                    preference: SeedBackendPreference::Auto,
                    fused: None,
                    continuation: None,
                    backend: None,
                    pivot: compile(&pc.r, p, &starred, pc.map(p), true).unwrap(),
                    source: source.clone(),
                };
                let baseline_cpu = collect(&cpu, &q, offset, 4096);
                assert_eq!(baseline_cpu.matches, expected);
                let full = collect(&cpu, &starred, offset, 4096);
                if rarity == 4 {
                    assert!(!full.matches.is_empty(), "R4 with named primary and Grace");
                    let pivot_count = (offset + 1..=end)
                        .filter(|&trial| window::pivot_seed(&cpu.pivot, trial).unwrap().is_some())
                        .count() as u64;
                    assert_eq!(
                        full.intersection_report.as_ref().unwrap().fixed_seed_count,
                        pivot_count
                    );
                }
                assert_eq!(full.matches, expected_starred);
                assert_eq!(full.next_start_after_trial, Some(end));
                if scan.backend.is_some() {
                    let native = collect(&scan, &starred, offset, 4096);
                    assert_eq!(native.matches, full.matches);
                    assert_eq!(native.next_start_after_trial, full.next_start_after_trial);
                }
                if let Some(first_hit) = expected_starred.first() {
                    let first = collect(&cpu, &starred, offset, 1);
                    assert_eq!(first.matches, expected_starred[..1]);
                    assert_eq!(first.next_start_after_trial, Some(first_hit.trial));
                    assert_eq!(first.intersection_report.unwrap().complete_match_count, 1);
                    let rest = collect(&cpu, &starred, first_hit.trial, 4096);
                    assert_eq!(rest.matches, expected_starred[1..]);
                    assert_eq!(rest.next_start_after_trial, Some(end));
                    let unique = full
                        .matches
                        .iter()
                        .map(|hit| hit.seed)
                        .collect::<std::collections::BTreeSet<_>>();
                    assert_eq!(unique.len(), full.matches.len());
                    if expected[0].trial < first_hit.trial {
                        rejected_before_first_star
                            .get_or_insert((expected[0].seed, first_hit.seed));
                    }
                }
                eprintln!("PC3 star differential R{rarity}, offset {offset}: {} of {} accepted, native={}",
                    expected_starred.len(), expected.len(), scan.backend.is_some());
            }
        }
        eprintln!(
            "Unstarred primary with secondary star: {:08x}",
            secondary_star.unwrap()
        );
        eprintln!(
            "Rejected hit before first star: {:?}",
            rejected_before_first_star.unwrap()
        );
        if !available {
            eprintln!("Skipped native PrimaryPivot: installed effect-preimage backend unavailable");
        }
    }

    #[test]
    fn candidate_backends_prefers_cuda_on_auto() {
        use pc3::Backend::{Cuda, DirectCompute};
        assert_eq!(
            candidate_backends(SeedBackendPreference::Auto),
            &[Cuda, DirectCompute]
        );
        assert_eq!(candidate_backends(SeedBackendPreference::Cuda), &[Cuda]);
        assert_eq!(
            candidate_backends(SeedBackendPreference::DirectCompute),
            &[DirectCompute]
        );
    }
}
