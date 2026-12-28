//! CUDA and DirectCompute Natural invert the same 69069*x+1 and test the
//! displayed low 28 bits. Calamity flags are added only after enumeration.
//! R4Primary hardcodes Grace, one promotion trial and five source slots.
//! The effect-preimage DLL's fixed-draw PrimaryPivot uses only affine inversion
//! and explicit promotion intervals here. A promoted family admits both normal
//! and star lotteries, with exact shuffle and secondary rolls decided forward.
//! Legacy PC2 masks do not express the PC3 roster or reveal semantics.
//! Only a verified PC3 plan with the corresponding capability may filter
//! projections on device. Replay every published match with the same query.
use super::*;
use crate::{
    collector::*,
    effect_path::{self, PrimaryPivotFamily, U16Run},
    feasibility::validate_pc30001_query_feasibility,
    native_search::{
        ExecutionPolicy, NativeSearchError, PivotMatch, PivotWindow, R4PrimaryPivotSpec,
    },
    search_backend::{
        NativePivotQuery as Pivot, PageRequest, PrimaryPivotFamilySpec, SearchBackend,
    },
};
use crate::{
    direct_seed::{DirectComputeMode, SeedBackendChoice, SeedBackendPreference},
    native_search::pc3,
    telemetry::{Backend, Route, SearchTelemetry},
};
use std::{
    ops::ControlFlow,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::Instant,
};

pub(crate) mod bench;
#[cfg(test)]
mod pc3_gpu_fused_differential;
mod plan;
mod verify;
mod window;

pub(crate) struct Factory {
    legacy: Option<Arc<SearchBackend>>,
    source: Arc<engine::Materializer>,
    root: PathBuf,
    cuda_override: Option<PathBuf>,
    preference: Option<SeedBackendPreference>,
    d3d11_mode: Option<DirectComputeMode>,
    cuda: OnceLock<Option<Arc<pc3::Device>>>,
    directcompute: OnceLock<Option<Arc<pc3::Device>>>,
}

enum GpuRoute {
    Fused(Arc<pc3::Device>),
    Legacy(Arc<SearchBackend>),
    Unavailable,
}
fn single_r4_primary(pivot: &Pivot) -> bool {
    matches!(pivot, Pivot::R4Primary { spec, .. } if spec.allowed_effect_ids.len() == 1)
}

fn candidate_backends(pref: SeedBackendPreference) -> &'static [pc3::Backend] {
    use pc3::Backend::{Cuda, DirectCompute};
    match pref {
        SeedBackendPreference::Auto => &[Cuda, DirectCompute],
        SeedBackendPreference::Cuda => &[Cuda],
        SeedBackendPreference::DirectCompute => &[DirectCompute],
    }
}

fn effective_backend_preference(
    preference: SeedBackendPreference,
    d3d11_mode: DirectComputeMode,
) -> std::result::Result<SeedBackendPreference, &'static str> {
    match (d3d11_mode, preference) {
        (DirectComputeMode::Legacy, SeedBackendPreference::Cuda) => {
            Err("NIOH3_D3D11_MODE=legacy cannot be combined with NIOH3_SEED_BACKEND=cuda")
        }
        (
            DirectComputeMode::Legacy,
            SeedBackendPreference::Auto | SeedBackendPreference::DirectCompute,
        ) => Ok(SeedBackendPreference::DirectCompute),
        (DirectComputeMode::Auto, pref) => Ok(pref),
    }
}

impl Factory {
    pub fn new(root: &Path, path: Option<&Path>, source: Arc<engine::Materializer>) -> Self {
        let preference = SeedBackendPreference::from_environment();
        let d3d11_mode = DirectComputeMode::from_environment();
        let legacy_preference = match (preference, d3d11_mode) {
            (Some(pref), Some(mode)) => effective_backend_preference(pref, mode).ok(),
            _ => None,
        };
        Self {
            legacy: legacy_preference
                .and_then(|pref| SearchBackend::load_with_preference(root, path, pref))
                .map(Arc::new),
            source,
            root: root.to_owned(),
            cuda_override: path.map(Path::to_owned),
            preference,
            d3d11_mode,
            cuda: OnceLock::new(),
            directcompute: OnceLock::new(),
        }
    }

    fn gpu_route(
        &self,
        preference: SeedBackendPreference,
        d3d11_mode: DirectComputeMode,
        pivot: &Pivot,
        needs_calamity_path_reveal: bool,
        allow_legacy_fused: bool,
    ) -> GpuRoute {
        let Ok(effective_preference) = effective_backend_preference(preference, d3d11_mode) else {
            return GpuRoute::Unavailable;
        };
        let mut legacy_choice = None;
        let mut legacy_for = |backend| {
            let legacy = self.legacy.as_ref()?;
            if matches!(pivot, Pivot::PrimaryPivot { .. })
                && !legacy.preimage().is_ok_and(|p| p.available())
            {
                return None;
            }
            let selected = legacy_choice.get_or_insert_with(|| {
                let caps = legacy.capabilities();
                effective_preference.select(
                    caps.cuda_seed_acceleration,
                    caps.directcompute_seed_acceleration,
                    ExecutionPolicy::StrictGpu,
                )
            });
            matches!(
                (backend, *selected),
                (pc3::Backend::Cuda, SeedBackendChoice::Cuda)
                    | (
                        pc3::Backend::DirectCompute,
                        SeedBackendChoice::DirectCompute
                    )
            )
            .then(|| GpuRoute::Legacy(legacy.clone()))
        };
        for &backend in candidate_backends(effective_preference) {
            // A single R4 primary has a small pivot output. The dedicated
            // DirectCompute kernel plus exact replay was faster on both tested
            // vendors. Keep the fused route when that kernel is unavailable.
            if backend == pc3::Backend::DirectCompute && single_r4_primary(pivot) {
                if let Some(route) = legacy_for(backend) {
                    return route;
                }
            }
            let allow_fused_for_backend = !(backend == pc3::Backend::DirectCompute
                && d3d11_mode == DirectComputeMode::Legacy);
            if allow_fused_for_backend {
                let cached = match backend {
                    pc3::Backend::Cuda => &self.cuda,
                    pc3::Backend::DirectCompute => &self.directcompute,
                };
                if let Some(device) = cached.get_or_init(|| {
                    pc3::Device::load(&self.root, self.cuda_override.as_deref(), backend)
                        .map(Arc::new)
                }) {
                    if (allow_legacy_fused || device.supports_full_projection())
                        && (!needs_calamity_path_reveal || device.supports_calamity_path_reveal())
                    {
                        return GpuRoute::Fused(device.clone());
                    }
                }
            }
            if let Some(route) = legacy_for(backend) {
                return route;
            }
        }
        GpuRoute::Unavailable
    }
}
struct Scan {
    preference: SeedBackendPreference,
    d3d11_mode: DirectComputeMode,
    backend: Option<Arc<SearchBackend>>,
    fused: Option<window::Fused>,
    continuation: Option<String>,
    pivot: Pivot,
    source: Arc<dyn CandidateSource>,
    telemetry: Mutex<SearchTelemetry>,
}
fn failed(e: impl std::fmt::Debug) -> CollectorError {
    CollectorError::new("SEARCH_FAILED", format!("{e:?}"))
}

impl SearchFactory for Factory {
    fn feasibility(&self, q: &SearchQuery) -> Option<std::result::Result<(), String>> {
        let pc = self.source.pc().ok()?;
        let p = Profile::parse(&query_params(q, 0)).ok()?;
        let promotion = generation::promotion(&pc.r, p.ctx).ok()?;
        Some(validate_pc30001_query_feasibility(
            &pc.r,
            p.ctx,
            p.revision,
            pc.map(p).is_some(),
            p.mask,
            promotion,
            q,
        ))
    }

    fn collector(
        &self,
        q: &SearchQuery,
    ) -> std::result::Result<Arc<dyn SearchCollector>, CollectorError> {
        let pc = self.source.pc().map_err(failed)?;
        let p = Profile::parse(&query_params(q, 0)).map_err(failed)?;
        let promotion = generation::promotion(&pc.r, p.ctx).map_err(failed)?;
        if let Err(reason) = validate_pc30001_query_feasibility(
            &pc.r,
            p.ctx,
            p.revision,
            pc.map(p).is_some(),
            p.mask,
            promotion,
            q,
        ) {
            let code = if reason == crate::feasibility::STAR_EFFECT_UNAVAILABLE {
                crate::feasibility::STAR_EFFECT_UNAVAILABLE
            } else {
                crate::feasibility::QUERY_INFEASIBLE
            };
            return Err(CollectorError::new(code, reason));
        }
        let preference = self.preference.ok_or_else(|| {
            CollectorError::new("INVALID_REQUEST", "Invalid NIOH3_SEED_BACKEND preference")
        })?;
        let d3d11_mode = self.d3d11_mode.ok_or_else(|| {
            CollectorError::new("INVALID_REQUEST", "Invalid NIOH3_D3D11_MODE preference")
        })?;
        let effective_preference = effective_backend_preference(preference, d3d11_mode)
            .map_err(|msg| CollectorError::new("INVALID_REQUEST", msg))?;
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
            // Older fused shaders do not model Unfinished Masterpiece (ID 1) on R4 rev 2,
            // future Grace targets, or R3 queries sensitive to ID 1 presence/absence.
            let legacy_needs_mp_replay = needs_masterpiece_replay(p, q, pc.map(p));
            let needs_calamity_path_reveal = p.ctx.item == sc::CALAMITY && p.ctx.grade.get() == 4;
            match self.gpu_route(
                preference,
                d3d11_mode,
                &pivot,
                needs_calamity_path_reveal,
                !legacy_needs_mp_replay,
            ) {
                GpuRoute::Fused(device) => {
                    let full_projection = device.supports_full_projection();
                    let relaxed_query = fused_superset_for_device(q, full_projection);
                    let plan_query = relaxed_query.as_ref().unwrap_or(q);
                    let plan = plan::Plan::compile_for_device(
                        &pc.r,
                        p,
                        plan_query,
                        &pivot,
                        pc.map(p),
                        pc.masterpiece_map(p),
                        full_projection,
                    )
                    .map_err(failed)?;
                    let continuation = Some(continuation_identity_for_query(
                        plan.identity(),
                        p,
                        q,
                        !full_projection && legacy_needs_mp_replay,
                    ));
                    (
                        None,
                        Some(
                            window::Fused::new(device, plan, self.root.clone())
                                .with_relaxed_query(relaxed_query),
                        ),
                        continuation,
                    )
                }
                route => {
                    let relaxed_query = fused_superset_for_device(q, true);
                    let plan_query = relaxed_query.as_ref().unwrap_or(q);
                    let plan = plan::Plan::compile_for_device(
                        &pc.r,
                        p,
                        plan_query,
                        &pivot,
                        pc.map(p),
                        pc.masterpiece_map(p),
                        true,
                    )
                    .map_err(failed)?;
                    let continuation = Some(continuation_identity_for_query(
                        plan.identity(),
                        p,
                        q,
                        false,
                    ));
                    match route {
                        GpuRoute::Legacy(backend) => (Some(backend), None, continuation),
                        GpuRoute::Unavailable => (None, None, continuation),
                        GpuRoute::Fused(_) => unreachable!(),
                    }
                }
            }
        } else {
            (self.legacy.clone(), None, None)
        };
        Ok(Arc::new(Scan {
            preference: effective_preference,
            d3d11_mode,
            backend,
            fused,
            continuation,
            pivot,
            source: self.source.clone(),
            telemetry: Mutex::default(),
        }))
    }
}

fn query_references_effect(q: &SearchQuery, id: u32) -> bool {
    q.primary_effect_ids.contains(&id)
        || q.required_secondary_ids.contains(&id)
        || q.required_secondary_id_groups
            .iter()
            .any(|g| g.contains(&id))
        || q.effect_occurrences
            .iter()
            .any(|occ| occ.alternatives.iter().any(|alt| alt.effect_id == id))
}

fn has_reveal_sensitive_constraint(q: &SearchQuery) -> bool {
    !q.required_secondary_ids.is_empty()
        || !q.required_secondary_id_groups.is_empty()
        || q.require_star_effect
        || !q.grouped_rolls.is_empty()
        || q.effect_occurrences
            .iter()
            .any(|occ| occ.scope != crate::query::OccurrenceScope::Primary)
        || q.minimum_roll_percent_by_effect_id
            .iter()
            .any(|(id, min)| *min > 0 && !q.primary_effect_ids.contains(id))
}

/// The device has no winner-dependent coarse predicate. Replay the same
/// superset on CPU before discarding hits rejected by the original query.
#[cfg(test)]
fn fused_superset(q: &SearchQuery) -> Option<SearchQuery> {
    fused_superset_for_device(q, false)
}

fn fused_superset_for_device(q: &SearchQuery, full_projection: bool) -> Option<SearchQuery> {
    // Legacy fused R3/R5 shaders see only original slots. Full-projection shaders
    // evaluate FirstClear reveal, R5 Revision painting, and Finishing Touches on GPU.
    if !full_projection && matches!(q.rarity, 3 | 5) && has_reveal_sensitive_constraint(q) {
        return Some(relaxed_reveal_query(q));
    }
    if !q
        .required_secondary_ids
        .iter()
        .any(|&id| crate::feasibility::is_conditional_secondary(q, id))
    {
        return None;
    }
    let mut superset = q.clone();
    superset
        .required_secondary_ids
        .retain(|&id| !crate::feasibility::is_conditional_secondary(q, id));
    Some(superset)
}

fn relaxed_reveal_query(q: &SearchQuery) -> SearchQuery {
    let mut relaxed = q.clone();
    relaxed.include_revision_prediction = false;
    relaxed.require_star_effect = false;
    relaxed.required_secondary_ids.clear();
    relaxed.required_secondary_id_groups.clear();
    relaxed.grouped_rolls.clear();
    relaxed
        .effect_occurrences
        .retain(|occ| occ.scope == crate::query::OccurrenceScope::Primary);
    relaxed
        .minimum_roll_percent_by_effect_id
        .retain(|(id, _)| relaxed.primary_effect_ids.contains(id));
    relaxed
}

fn needs_masterpiece_replay(p: Profile, q: &SearchQuery, map: Option<&GraceMap>) -> bool {
    let replaces_grace = q.rarity == 4 && p.revision == Revision::Expanded && map.is_some();
    replaces_grace
        || !q.masterpiece_grace_ids.is_empty()
        || (q.rarity == 3 && query_references_effect(q, 1))
}

fn continuation_identity_for_query(
    base: String,
    p: Profile,
    q: &SearchQuery,
    needs_masterpiece_replay: bool,
) -> String {
    let has_conditional = q
        .required_secondary_ids
        .iter()
        .any(|&id| crate::feasibility::is_conditional_secondary(q, id));
    let uses_projection = matches!(q.rarity, 3 | 5) || !q.masterpiece_grace_ids.is_empty();
    if !needs_masterpiece_replay
        && !uses_projection
        && !q.include_revision_prediction
        && !has_conditional
    {
        return base;
    }
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(base.as_bytes());
    if uses_projection {
        hash.update(b"fresh-clear-and-finishing-v1");
    }
    hash.update([
        0xFF,
        p.revision_number(),
        q.rarity,
        u8::from(needs_masterpiece_replay),
        u8::from(q.include_revision_prediction),
        u8::from(has_conditional),
    ]);
    hash.update(q.digest.as_bytes());
    let mut ids = q.masterpiece_grace_ids.clone();
    ids.sort_unstable();
    hash.update((ids.len() as u32).to_le_bytes());
    for id in ids {
        hash.update(id.to_le_bytes());
    }
    format!("{:x}", hash.finalize())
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
    // Finishing Touches restarts the masked seed. Its first-word ranges
    // also work for R3, where the original first draw decides promotion.
    let finished = if q.masterpiece_grace_ids.is_empty() {
        None
    } else {
        nioh3_data::pc30001_grace_map(r, p.ctx.item, p.ctx.grade.get() + 1, p.mask)?
    };
    let unrestricted = q.grace_effect_ids.is_empty()
        && q.grace_effect_id.is_none()
        && q.masterpiece_grace_ids.is_empty();
    let values = (0..=u16::MAX)
        .filter(|v| {
            unrestricted
                || map
                    .and_then(|m| m.grace_id_for_first_u16(*v))
                    .is_some_and(wanted)
                || finished
                    .as_ref()
                    .and_then(|m| m.grace_id_for_first_u16(*v))
                    .is_some_and(|id| q.masterpiece_grace_ids.contains(&id))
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
    fn measure(&self, update: impl FnOnce(&mut SearchTelemetry)) {
        update(&mut self.telemetry.lock().unwrap_or_else(|e| e.into_inner()));
    }

    /// Compose one device candidate and keep it when the query accepts it.
    fn accept(
        &self,
        query: &SearchQuery,
        hit: PivotMatch,
    ) -> std::result::Result<Option<MaterializedCandidate>, CollectorError> {
        let candidate = self.source.materialize(query, hit.seed, hit.trial, None)?;
        Ok(crate::jobs::accepts(query, &candidate).then_some(candidate))
    }

    /// The legacy backend resolves its adapter per call; report the same choice.
    fn pivot_backend(&self, preference: SeedBackendPreference) -> Backend {
        let caps = self.backend.as_ref().map(|backend| backend.capabilities());
        match preference.select(
            caps.as_ref().is_some_and(|c| c.cuda_seed_acceleration),
            caps.as_ref()
                .is_some_and(|c| c.directcompute_seed_acceleration),
            ExecutionPolicy::StrictGpu,
        ) {
            SeedBackendChoice::Cuda => Backend::Cuda,
            SeedBackendChoice::DirectCompute => Backend::DirectCompute,
            SeedBackendChoice::CpuOptIn
            | SeedBackendChoice::RefusedCuda
            | SeedBackendChoice::RefusedDirectCompute => Backend::Cpu,
        }
    }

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

    fn telemetry(&self) -> Option<SearchTelemetry> {
        Some(*self.telemetry.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn native_unit_trials(&self) -> Option<u64> {
        Some(if let Some(fused) = &self.fused {
            fused.window_trials()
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
        let effective_preference = effective_backend_preference(self.preference, self.d3d11_mode)
            .map_err(|msg| CollectorError::new("INVALID_REQUEST", msg))?;
        if let Some(fused) = &self.fused {
            if self.d3d11_mode == DirectComputeMode::Legacy {
                return Err(CollectorError::unavailable(
                    "NIOH3_D3D11_MODE=legacy cannot execute fused GPU search",
                ));
            }
            return self.collect_fused(fused, b, progress, cancelled);
        }
        let size = self.pivot.family_size();
        let start = b.start_after_trial.min(size);
        let end = start.saturating_add(b.max_trials_per_batch).min(size);
        let mut cursor = start;
        let limit = b.result_count.max(4096);
        let allow_cpu_fallback = b.allow_cpu_fallback
            && effective_preference != SeedBackendPreference::DirectCompute
            && self.d3d11_mode != DirectComputeMode::Legacy;
        let policy = ExecutionPolicy::from_allow_cpu_fallback(allow_cpu_fallback);
        let no_gpu = effective_preference.select(false, false, policy);
        let mut matches = vec![];
        let mut verified = vec![];
        let mut backend = self.pivot_backend(effective_preference);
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
            let started = Instant::now();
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
                        backend = Backend::Cpu;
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
            self.measure(|search| {
                search.backend = backend;
                search.route = Route::Pivot;
                search.dispatches += 1;
                search.trials += next.saturating_sub(cursor);
                search.returned += raw.len() as u64;
                search.device += started.elapsed();
            });
            if next <= cursor {
                if cancelled() {
                    break;
                }
                return Err(failed("pivot page made no progress"));
            }
            cursor = next;
            let started = Instant::now();
            let replayed = verify::replay(
                &raw,
                b.result_count - matches.len(),
                cancelled,
                &|hit| self.accept(b.query, hit),
                &mut |hit, candidate| {
                    report.fixed_seed_count += 1;
                    if let Some(candidate) = candidate {
                        matches.push(hit);
                        verified.push(candidate);
                        if matches.len() == b.result_count {
                            cursor = hit.trial;
                            return ControlFlow::Break(());
                        }
                    }
                    ControlFlow::Continue(())
                },
            )?;
            self.measure(|search| search.replay += started.elapsed());
            let interrupted = if let verify::Replay::Cancelled { next } = replayed {
                cursor = raw[next].trial - 1;
                true
            } else {
                false
            };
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
            verified,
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
                telemetry: Default::default(),
                preference: SeedBackendPreference::Auto,
                d3d11_mode: DirectComputeMode::Auto,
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
                    let profile = Profile::parse(&query_params(&q, seed)).unwrap();
                    let composition = roster::compose(&pc.r, profile).unwrap();
                    let generation = generation::Generation {
                        r: &pc.r,
                        p: profile,
                        mode: composition.auxiliary.mode,
                    };
                    let stage = generation.stage(pc.map(profile)).unwrap();
                    let effects = generation.finalize(&stage).unwrap();
                    // A matching R4 primary can carry a masterpiece instead of the selected Grace.
                    if !q.grace_effect_ids.is_empty()
                        && !effects.iter().any(|e| {
                            e.metadata & 0x0002_0000 != 0
                                && q.grace_effect_ids.contains(&e.effect_id)
                        })
                    {
                        continue;
                    }
                    if if rarity == 3 {
                        effects
                            .iter()
                            .any(|e| e.effect_id == q.required_secondary_ids[0])
                    } else {
                        effects[0].effect_id == q.primary_effect_ids[0]
                    } {
                        let hit = PivotMatch { seed, trial };
                        expected.push(hit);
                        let has_star = |e: &CandidateEffect| raw_star(&pc.r, e);
                        if effects.iter().any(has_star) {
                            expected_starred.push(hit);
                            if !has_star(&effects[0]) {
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
                    telemetry: Default::default(),
                    preference: SeedBackendPreference::Auto,
                    d3d11_mode: DirectComputeMode::Auto,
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
    fn masterpiece_routing_and_continuation_guards() {
        let rev2_r4 = Profile {
            ctx: ScrollContext::new(sc::CALAMITY, 4.try_into().unwrap()).unwrap(),
            revision: Revision::Expanded,
            category: 5,
            mask: 4,
            level: 200,
            seed: 1,
        };
        let q = SearchQuery::for_version(
            &json!({
                "playthrough":5, "calamity_extra":true, "revision":2, "rarity":4, "level":200,
                "primary_effect_ids":[], "required_secondary_ids":[], "required_secondary_id_groups":[],
                "grace_effect_id":null, "masterpiece_grace_ids":[20120],
                "minimum_roll_percent_by_effect_id":[],
                "auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],
                    "required_special_rule_keys":[],"required_special_rule_key_groups":[],
                    "required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}
            }),
            true,
        )
        .unwrap();
        let mut q_other = q.clone();
        q_other.masterpiece_grace_ids = vec![61162];
        let mut q_mixed = q.clone();
        q_mixed.grace_effect_ids = vec![32462];
        let id_a = continuation_identity_for_query("base".into(), rev2_r4, &q, true);
        let id_b = continuation_identity_for_query("base".into(), rev2_r4, &q_other, true);
        let id_mixed = continuation_identity_for_query("base".into(), rev2_r4, &q_mixed, true);
        assert_ne!(
            id_a, id_b,
            "future Grace IDs must partition continuation cursors"
        );
        assert_eq!(
            id_a, id_mixed,
            "same future Grace list with same base plan keeps identity"
        );

        // R3 queries referencing ID 1 must bypass the unconditional fused R3 shader.
        let r3 = Profile {
            ctx: ScrollContext::new(sc::CALAMITY, 3.try_into().unwrap()).unwrap(),
            revision: Revision::Expanded,
            category: 5,
            mask: 4,
            level: 200,
            seed: 1,
        };
        let mut q_r3 = q.clone();
        q_r3.rarity = 3;
        q_r3.masterpiece_grace_ids.clear();
        assert!(!needs_masterpiece_replay(r3, &q_r3, None));
        q_r3.required_secondary_ids = vec![1];
        assert!(needs_masterpiece_replay(r3, &q_r3, None));

        // Unsupported revision 1 R4 masterpiece request fails with typed domain code.
        let err = SearchQuery::for_version(
            &json!({
                "playthrough":5, "calamity_extra":true, "revision":1, "rarity":4, "level":200,
                "primary_effect_ids":[], "required_secondary_ids":[], "required_secondary_id_groups":[],
                "grace_effect_id":null, "masterpiece_grace_ids":[20120],
                "minimum_roll_percent_by_effect_id":[],
                "auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],
                    "required_special_rule_keys":[],"required_special_rule_key_groups":[],
                    "required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}
            }),
            true,
        )
        .unwrap_err();
        assert_eq!(err.code, "MASTERPIECE_GRACE_UNSUPPORTED");
    }

    fn check_r3_masterpieces(pc: &Installed, mut raw: Value) {
        raw["rarity"] = json!(3);
        // Gozu Tenno is an R5 Grace. Finishing an R3 scroll only reaches R4.
        let err = pc
            .resolve(&mut SearchQuery::for_version(&raw, true).unwrap())
            .unwrap_err();
        assert!(err.starts_with("MASTERPIECE_GRACE_UNSUPPORTED:"), "{err}");
        raw["masterpiece_grace_ids"] = json!([52840, 61162]);
        for revision in [1, 2] {
            raw["revision"] = json!(revision);
            let mut q = SearchQuery::for_version(&raw, true).unwrap();
            pc.resolve(&mut q).unwrap();
            let p = Profile::parse(&query_params(&q, 0)).unwrap();
            let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
            // Gate values 998 and 999 on draw 14 (ordinary) and 21 (shuffle).
            for (seed, grace) in [
                (805317065, Some(61162)),
                (805317807, None),
                (805311075, Some(52840)),
                (805435327, None),
            ] {
                let m = pc.materialize(&q, seed, 1).unwrap();
                let effects = &m.candidate.effects;
                assert_eq!(effects.len(), 4 + usize::from(grace.is_some()));
                assert_eq!(effects.get(4).map(|e| e.effect_id), grace.map(|_| 1));
                assert_eq!(m.payload["masterpiece_grace_id"], json!(grace));
                assert_eq!(crate::jobs::accepts(&q, &m), grace.is_some());
                if let Some(id) = grace {
                    let word = Stream::new(seed & sc::DISPLAY_MASK).high_word() as u16;
                    assert!(pivot.values().contains(&word));
                    let mut other = q.clone();
                    other.masterpiece_grace_ids.retain(|&v| v != id);
                    assert!(!crate::jobs::accepts(&other, &m));
                }
            }
        }
    }

    #[test]
    fn installed_masterpiece_graces() {
        let Some(game) = crate::pc30001_test_input::game() else {
            return;
        };
        if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
            assert!(std::process::Command::new(std::env::current_exe().unwrap())
                .env("NIOH3_PC30001_EXECUTABLE", game)
                .arg("installed_masterpiece_graces")
                .status()
                .unwrap()
                .success());
            return;
        }
        let pc = Installed::load("masterpiece test").unwrap();
        let mut raw = json!({
            "playthrough":5, "calamity_extra":true, "revision":2, "rarity":4, "level":200,
            "primary_effect_ids":[], "required_secondary_ids":[], "required_secondary_id_groups":[],
            "grace_effect_id":null, "masterpiece_grace_ids":[20120],
            "minimum_roll_percent_by_effect_id":[],
            "auxiliary":{"required_terrain_effect_keys":[],"required_terrain_effect_key_groups":[],
                "required_special_rule_keys":[],"required_special_rule_key_groups":[],
                "required_enemy_lookup_keys":[],"required_enemy_lookup_key_groups":[]}
        });
        check_r3_masterpieces(&pc, raw.clone());
        let mut q = SearchQuery::for_version(&raw, true).unwrap();
        pc.resolve(&mut q).unwrap();
        let p = Profile::parse(&query_params(&q, 0)).unwrap();
        assert!(needs_masterpiece_replay(p, &q, pc.map(p)));
        let pivot = compile(&pc.r, p, &q, pc.map(p), true).unwrap();
        assert_eq!(pivot.values().first(), Some(&59711));
        assert_eq!(pivot.values().last(), Some(&62623));
        // Without and with the shuffle, 998 succeeds and 999 fails.
        for (seed, hit) in [
            (805324277, true),
            (805306538, false),
            (805332271, true),
            (805318977, false),
        ] {
            let (_, data, transfer, _) = pc.compose(&query_params(&q, seed), None).unwrap();
            assert_eq!(data["stage_one_effects"][4]["effect_id"] == 1, hit);
            assert_eq!(data["stage_one_effects"], transfer["stage_one_effects"]);
            assert_eq!(
                data["effects"].as_array().unwrap().len(),
                if hit { 6 } else { 5 }
            );
            assert_eq!(data.get("masterpiece_upgrade").is_some(), hit);
        }
        let replay = |q: &SearchQuery, seed| pc.materialize(q, seed, 1).unwrap();
        // No swaps. The first clear shows ID 1. After Finishing Touches
        // and Revision, compare all seven slots AND preserved tail_1/metadata/prefix.
        let (_, preview, transfer, _) = pc.compose(&query_params(&q, 1070826639), None).unwrap();
        let result = replay(&q, 1070826639);
        assert!(crate::jobs::accepts(&q, &result));
        assert_eq!(preview["effects"], result.payload["effects"]);
        assert_eq!(preview["effects"][1]["effect_id"], 35802);
        assert_eq!(preview["effects"][1]["tail_1"], 1);
        assert_eq!(preview["effects"][4]["effect_id"], 1);
        assert_eq!(preview["effects"][2]["roll_percent"], 81);
        assert_eq!(preview["effects"][5]["effect_id"], 52762);
        assert_eq!(preview["effects"][5]["roll_percent"], 97);
        assert_eq!(transfer["stage_one_effects"].as_array().unwrap().len(), 5);
        assert_eq!(transfer["stage_one_effects"][1]["tail_1"], 1);
        let mut filtered = q.clone();
        filtered.required_secondary_ids = vec![52762];
        assert!(crate::jobs::accepts(
            &filtered,
            &replay(&filtered, 1070826639)
        ));
        filtered.required_secondary_ids = vec![42813];
        assert!(!crate::jobs::accepts(
            &filtered,
            &replay(&filtered, 1070826639)
        ));
        assert_eq!(transfer["stage_one_effects"][4]["effect_id"], 1);
        assert!(transfer.get("masterpiece_upgrade").is_none());
        let upgraded = &preview["masterpiece_upgrade"];
        assert_eq!(upgraded, &result.payload["masterpiece_upgrade"]);
        assert_eq!(upgraded["finishing_attempts"], 2);
        assert_eq!(upgraded["painting_attempts"], 1);
        assert_eq!(upgraded["painting_slot"], 6);
        let expected = [
            (46611, 95, 150),
            (35802, 94, 0),
            (64974, 92, 99),
            (40610, 91, 99),
            (52762, 97, 68),
            (42813, 95, 408),
            (20120, 0, 0),
        ];
        assert_eq!(
            upgraded["effects"].as_array().unwrap().len(),
            expected.len()
        );
        for (index, (id, roll, value)) in expected.into_iter().enumerate() {
            let e = &upgraded["effects"][index];
            assert_eq!(e["slot"], index + 1);
            assert_eq!(e["effect_id"], id);
            assert_eq!(e["roll_percent"], roll);
            assert_eq!(e["value"], value);
            if index < 4 {
                // Blocker #1 regression guard: preserve group, flags, and tail_0/tail_1
                // including Calamity slot 2's SPECIAL_POOL_TAIL_BIT.
                assert_eq!(e["prefix"], preview["effects"][index]["prefix"]);
                assert_eq!(e["tail_0"], preview["effects"][index]["tail_0"]);
                assert_eq!(e["tail_1"], preview["effects"][index]["tail_1"]);
                assert_eq!(
                    e["metadata"].as_u64().unwrap() & !0xFF,
                    preview["effects"][index]["metadata"].as_u64().unwrap() & !0xFF
                );
            }
        }
        assert_ne!(
            upgraded["effects"][1]["tail_1"].as_u64().unwrap()
                & u64::from(sc::SPECIAL_POOL_TAIL_BIT),
            0,
            "Calamity slot 2 SPECIAL_POOL_TAIL_BIT must survive Finishing Touches upgrade"
        );
        // Cross-check DreamNya's pre-Issue-#73 (tail_1=0) 1070826639 fixture so we confirm
        // exact agreement with PR #75's Finishing Touches + Revision math when slot 2 lacks tail_1.
        {
            let p_1070 = Profile::parse(&query_params(&q, 1070826639)).unwrap();
            let comp_1070 = roster::compose(&pc.r, p_1070).unwrap();
            let gen_1070 = generation::Generation {
                r: &pc.r,
                p: p_1070,
                mode: comp_1070.auxiliary.mode,
            };
            let mut stage_no_tail = gen_1070.stage(pc.map(p_1070)).unwrap();
            stage_no_tail[1].tail_1 = 0;
            let cleared_no_tail = gen_1070.finalize(&stage_no_tail).unwrap();
            let upgraded_no_tail = gen_1070
                .upgraded_effects(&cleared_no_tail, 20120, 2)
                .unwrap()
                .payload();
            let pr75_expected = [
                (46611, 95, 150),
                (20781, 97, 0),
                (64974, 92, 99),
                (40610, 91, 99),
                (45955, 93, 57),
                (56096, 96, 58),
                (20120, 0, 0),
            ];
            for (index, (id, roll, value)) in pr75_expected.into_iter().enumerate() {
                let e = &upgraded_no_tail["effects"][index];
                assert_eq!(e["effect_id"], id, "pre-#73 slot {index}");
                assert_eq!(e["roll_percent"], roll, "pre-#73 slot {index}");
                assert_eq!(e["value"], value, "pre-#73 slot {index}");
            }
        }
        let delayed = replay(&q, 805324277);
        let later = &delayed.payload["masterpiece_upgrade"];
        assert_eq!(later["finishing_attempts"], 5);
        assert_eq!(later["painting_attempts"], 4);
        assert_eq!(later["effects"][5]["effect_id"], 55135);

        let yes = replay(&q, 957651848);
        let no = replay(&q, 805363025); // same R5 bucket, missed the R4 gate
        let other = replay(&q, 805324277); // ID 1 but a different future Grace
        let restarted_high_word = Stream::new(957651848 & sc::DISPLAY_MASK).high_word() as u16;
        assert_eq!(restarted_high_word, 60654);
        assert_eq!(yes.payload["masterpiece_grace_id"], 20120);
        assert_eq!(yes.candidate.effects[4].effect_id, 1);
        assert!(crate::jobs::accepts(&q, &yes));
        assert!(no.payload.get("masterpiece_upgrade").is_none());
        assert!(!crate::jobs::accepts(&q, &no));
        assert!(!crate::jobs::accepts(&q, &other));
        q.grace_effect_ids = vec![32462];
        assert!(crate::jobs::accepts(&q, &yes));
        assert!(crate::jobs::accepts(&q, &no));
        q.masterpiece_grace_ids.clear();
        assert!(!crate::jobs::accepts(&q, &yes));

        // Verify strict GPU refusal when no legacy backend is loaded for routed R4 rev 2.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = Arc::new(engine::Materializer::with_resource_version(
            &root.join("data"),
            "test",
            Some(nioh3_data::PC30001_VERSION),
        ));
        let strict_scan = Scan {
            telemetry: Default::default(),
            preference: SeedBackendPreference::Cuda,
            d3d11_mode: DirectComputeMode::Auto,
            backend: None,
            fused: None,
            continuation: Some("test-cont".into()),
            pivot: Pivot::Natural {
                values: vec![60654],
            },
            source,
        };
        let strict_err = strict_scan
            .collect(
                &BatchRequest {
                    query: &q,
                    level: 200,
                    result_count: 1,
                    max_trials_per_batch: 16,
                    start_after_trial: 0,
                    allow_cpu_fallback: false,
                },
                &mut |_| {},
                &|| false,
            )
            .unwrap_err();
        assert_eq!(strict_err.code, "SEARCH_BACKEND_UNAVAILABLE");

        // Opt-in CPU fallback matches direct replay on the routed pivot.
        let mut cpu_q = q.clone();
        cpu_q.grace_effect_ids.clear();
        cpu_q.masterpiece_grace_ids = vec![20120];
        let masked_957 = 957651848 & sc::DISPLAY_MASK;
        let anchor = window::rotated_trial(&strict_scan.pivot, masked_957).unwrap();
        let cpu_batch = strict_scan
            .collect(
                &BatchRequest {
                    query: &cpu_q,
                    level: 200,
                    result_count: 1,
                    max_trials_per_batch: 1,
                    start_after_trial: anchor - 1,
                    allow_cpu_fallback: true,
                },
                &mut |_| {},
                &|| false,
            )
            .unwrap();
        assert_eq!(
            cpu_batch.matches.iter().map(|h| h.seed).collect::<Vec<_>>(),
            vec![masked_957]
        );

        raw["calamity_extra"] = json!(false);
        let err = pc
            .resolve(&mut SearchQuery::for_version(&raw, true).unwrap())
            .unwrap_err();
        assert!(err.starts_with("MASTERPIECE_GRACE_UNSUPPORTED:"), "{err}");
        raw["revision"] = json!(1);
        let err = SearchQuery::for_version(&raw, true).unwrap_err();
        assert_eq!(err.code, "MASTERPIECE_GRACE_UNSUPPORTED");
        q.revision = 1;
        let old = replay(&q, 957651848);
        assert_eq!(old.candidate.effects[4].effect_id, 32462);
        assert!(old.payload.get("masterpiece_grace_id").is_none());
    }

    #[test]
    fn installed_pc30001_feasibility_preflight() {
        let Some(game) = crate::pc30001_test_input::game() else {
            return;
        };
        if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
            assert!(std::process::Command::new(std::env::current_exe().unwrap())
                .env("NIOH3_PC30001_EXECUTABLE", game)
                .arg("installed_pc30001_feasibility_preflight")
                .arg("--nocapture")
                .status()
                .unwrap()
                .success());
            return;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = Arc::new(engine::Materializer::with_resource_version(
            &root.join("data"),
            "test",
            Some(nioh3_data::PC30001_VERSION),
        ));
        let pc = source.pc().unwrap();
        let factory = Factory::new(&root, None, source.clone());
        let make_query = |overrides: Value| {
            let mut raw = json!({
                "playthrough": 5, "calamity_extra": true, "revision": 2, "rarity": 4, "level": 200,
                "primary_effect_ids": [], "required_secondary_ids": [], "required_secondary_id_groups": [],
                "grace_effect_id": null, "minimum_roll_percent_by_effect_id": [],
                "auxiliary": {
                    "required_terrain_effect_keys": [], "required_terrain_effect_key_groups": [],
                    "required_special_rule_keys": [], "required_special_rule_key_groups": [],
                    "required_enemy_lookup_keys": [], "required_enemy_lookup_key_groups": []
                }
            });
            for (k, v) in overrides.as_object().unwrap() {
                raw[k] = v.clone();
            }
            let mut q = SearchQuery::for_version(&raw, true).unwrap();
            pc.resolve(&mut q).unwrap();
            q
        };

        // 1. Every PR #75 Masterpiece seed (including Calamity slot 2) must pass preflight.
        for (seed, revision) in [(1070826639, 2), (957651848, 2), (805324277, 2)] {
            let mut q = make_query(json!({ "revision": revision, "rarity": 4 }));
            let m = pc.materialize(&q, seed, 1).unwrap();
            let ordinary: Vec<u32> = m
                .candidate
                .effects
                .iter()
                .filter(|e| e.metadata & 0x20000 == 0 && e.effect_id != 1)
                .map(|e| e.effect_id)
                .collect();
            q.primary_effect_ids = vec![ordinary[0]];
            q.required_secondary_ids = ordinary[1..].to_vec();
            q.masterpiece_grace_ids = vec![20120];
            assert_eq!(
                factory.feasibility(&q),
                Some(Ok(())),
                "PR #75 seed {seed} ({ordinary:04X?}) must be feasible"
            );
        }

        // 2. Sweep real generated scrolls across NG1-4, Calamity, Calamity-Extra, Rev 1/2, R3/R4/R5.
        let mut checked_real = 0usize;
        for (playthrough, calamity_extra) in [
            (1, false),
            (2, false),
            (3, false),
            (4, false),
            (5, false),
            (5, true),
        ] {
            for revision in [1, 2] {
                for rarity in [3, 4, 5] {
                    for seed in [0x13579u32, 0x2468au32, 0x10203u32] {
                        let mut q = make_query(json!({
                            "playthrough": playthrough,
                            "calamity_extra": calamity_extra,
                            "revision": revision,
                            "rarity": rarity,
                        }));
                        let m = pc.materialize(&q, seed, 1).unwrap();
                        let ordinary: Vec<u32> = m
                            .projected_effects
                            .as_deref()
                            .unwrap_or(&m.candidate.effects)
                            .iter()
                            .filter(|e| e.metadata & 0x20000 == 0 && e.effect_id != 1)
                            .map(|e| e.effect_id)
                            .collect();
                        let grace = m
                            .candidate
                            .effects
                            .iter()
                            .find(|e| e.metadata & 0x20000 != 0)
                            .map(|e| e.effect_id);
                        q.primary_effect_ids = vec![ordinary[0]];
                        q.required_secondary_ids = ordinary[1..].to_vec();
                        if let Some(g) = grace {
                            q.grace_effect_ids = vec![g];
                            q.grace_effect_id = Some(g);
                        }
                        if let Some(res) =
                            m.payload["auxiliary"]["special_rules"]["keys"].as_array()
                        {
                            let keys: Vec<u32> = res
                                .iter()
                                .filter_map(|v| v.as_u64().map(|n| n as u32))
                                .filter(|&k| k != 0)
                                .collect();
                            q.auxiliary.required_special_rule_keys = keys;
                        }
                        assert_eq!(
                            factory.feasibility(&q),
                            Some(Ok(())),
                            "real scroll ng={playthrough} extra={calamity_extra} rev={revision} r={rarity} seed={seed:x} ordinary={ordinary:04X?}"
                        );
                        checked_real += 1;
                    }
                }
            }
        }
        eprintln!("Verified {checked_real} real generated PC 3.0.2.0 scrolls pass preflight");

        // 3. Find a real clashing pair + a non-clashing alternative in Calamity R5.
        let r5_q = make_query(json!({ "rarity": 5 }));
        let p5 = Profile::parse(&query_params(&r5_q, 0)).unwrap();
        let pool5 =
            pc.r.candidates(
                p5.ctx,
                sc::CandidateFilter {
                    column: 59,
                    old: None,
                    prior_groups: &[],
                    caps: &pc.r.capacities(p5.ctx.grade),
                    slot: sc::CandidateSlot::Stage(sc::SlotRequest {
                        bonus: false,
                        special: false,
                    }),
                },
            )
            .unwrap();
        let conflicts = |a: u16, b: u16| {
            let ga = word(pc.r.effect(a).unwrap(), 2);
            let gb = word(pc.r.effect(b).unwrap(), 2);
            if ga == gb {
                return true;
            }
            let pa = pc.r.group(ga).unwrap();
            let pb = pc.r.group(gb).unwrap();
            [84, 88].iter().any(|&k| long(pa, k) & long(pb, k) != 0)
        };
        let mut clash_pair = None;
        'find_clash: for i in 0..pool5.len() {
            for j in (i + 1)..pool5.len() {
                if conflicts(pool5[i].0, pool5[j].0) {
                    clash_pair = Some((pool5[i].0, pool5[j].0));
                    break 'find_clash;
                }
            }
        }
        let (left, right) = clash_pair.expect("PC 3.0.2.0 R5 pool has conflicting effects");
        let alt = pool5
            .iter()
            .map(|&(id, _)| id)
            .find(|&id| id != left && id != right && !conflicts(left, id))
            .expect("non-clashing alternative");

        // Clashing pair rejected (with !require_star_effect!) naming both hex IDs.
        let clash_q = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "required_secondary_ids": [right],
        }));
        assert!(!clash_q.require_star_effect);
        let err = factory.feasibility(&clash_q).unwrap().unwrap_err();
        let expected_left = format!("0x{left:04X}");
        let expected_right = format!("0x{right:04X}");
        assert!(
            err.contains("belong to native conflict groups and cannot coexist")
                && err.contains(&expected_left)
                && err.contains(&expected_right),
            "unexpected conflict error: {err}"
        );

        // Factory::collector must fail fast with QUERY_INFEASIBLE on the infeasible query.
        let collector_err = factory
            .collector(&clash_q)
            .err()
            .expect("collector must reject infeasible query");
        assert_eq!(collector_err.code, "QUERY_INFEASIBLE");
        assert!(
            collector_err.message.contains(&expected_left)
                && collector_err.message.contains(&expected_right)
        );

        // OR-group with one clashing and one non-clashing alternative must be accepted.
        let or_q = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "required_secondary_id_groups": [[right, alt]],
        }));
        assert_eq!(factory.feasibility(&or_q), Some(Ok(())));

        // 4. Category capacity overflow rejected (pick cap+1 mutually non-conflicting effects in one category).
        let caps5 = pc.r.capacities(p5.ctx.grade);
        let mut by_cat: BTreeMap<usize, Vec<u16>> = BTreeMap::new();
        for &(id, _) in &pool5 {
            let g = word(pc.r.effect(id).unwrap(), 2);
            let cat = usize::from(word(pc.r.group(g).unwrap(), 36));
            by_cat.entry(cat).or_default().push(id);
        }
        let mut cat_overflow = None;
        for (cat, ids) in &by_cat {
            let cap = usize::from(caps5[*cat]);
            if cap == 0 || cap >= 4 || ids.len() <= cap {
                continue;
            }
            let mut picked: Vec<u16> = Vec::new();
            for &id in ids {
                if picked.iter().all(|&p| !conflicts(p, id)) {
                    picked.push(id);
                    if picked.len() == cap + 1 {
                        cat_overflow = Some((cat, cap, picked));
                        break;
                    }
                }
            }
            if cat_overflow.is_some() {
                break;
            }
        }
        let (cat, cap, picked) =
            cat_overflow.expect("PC 3.0.2.0 R5 pool has a category with cap < 4");
        {
            let overflow_q = make_query(json!({
                "rarity": 5,
                "primary_effect_ids": [picked[0]],
                "required_secondary_ids": picked[1..],
            }));
            let err = factory.feasibility(&overflow_q).unwrap().unwrap_err();
            assert!(
                err.contains("share native category") && err.contains(&format!("at most {cap}")),
                "cat 0x{cat:02X} overflow error: {err}"
            );
        }

        // 5. Ordinary slot budget overflow rejected (R3 holds 4 ordinary max; R4 rev 2 with no Grace
        // allows 5 via R5 fill, while R4 rev 2 with fixed Grace or R4 rev 1 rejects 5).
        let caps4 =
            pc.r.capacities(ScrollContext::new(sc::CALAMITY, 4).unwrap().grade);
        let mut distinct: Vec<u16> = Vec::new();
        let mut used_cats = [0u8; 32];
        for &(id, _) in &pool5 {
            let g = word(pc.r.effect(id).unwrap(), 2);
            let cat = usize::from(word(pc.r.group(g).unwrap(), 36));
            if used_cats[cat] < caps4[cat]
                && used_cats[cat] < caps5[cat]
                && distinct.iter().all(|&p| !conflicts(p, id))
            {
                distinct.push(id);
                used_cats[cat] += 1;
                if distinct.len() == 5 {
                    break;
                }
            }
        }
        assert_eq!(distinct.len(), 5, "must find 5 mutually compatible effects");
        let slot_overflow = make_query(json!({
            "rarity": 3,
            "primary_effect_ids": [distinct[0]],
            "required_secondary_ids": distinct[1..5],
        }));
        let err = factory.feasibility(&slot_overflow).unwrap().unwrap_err();
        assert!(
            err.contains("ordinary secondary slots"),
            "unexpected slot overflow: {err}"
        );

        // H1: Calamity slot 2 is always special (Path-only). Five mutually compatible
        // non-special effects must be rejected on BOTH Calamity R5 (unpinned & pinned)
        // and Calamity R4 rev 2 (3 non-special stage + 1 non-special R5 fill = 4 max).
        let special_pool =
            pc.r.candidates(
                p5.ctx,
                sc::CandidateFilter {
                    column: 59,
                    old: None,
                    prior_groups: &[],
                    caps: &caps5,
                    slot: sc::CandidateSlot::Stage(sc::SlotRequest {
                        bonus: false,
                        special: true,
                    }),
                },
            )
            .unwrap();
        let non_special: std::collections::BTreeSet<u16> =
            pool5.iter().map(|&(id, _)| id).collect();
        let special_only: Vec<u16> = special_pool
            .iter()
            .map(|&(id, _)| id)
            .filter(|id| !non_special.contains(id))
            .take(2)
            .collect();
        assert_eq!(
            special_only.len(),
            2,
            "Calamity R5 must have at least 2 special-only effects"
        );
        let path_id = special_only[0];
        let compat_four_plus_path: Vec<u16> = {
            let mut picked = Vec::new();
            let mut used = [0u8; 32];
            let pg = word(pc.r.effect(path_id).unwrap(), 2);
            let pcat = usize::from(word(pc.r.group(pg).unwrap(), 36));
            used[pcat] += 1;
            for &(id, _) in &pool5 {
                let g = word(pc.r.effect(id).unwrap(), 2);
                let cat = usize::from(word(pc.r.group(g).unwrap(), 36));
                if !conflicts(id, path_id)
                    && used[cat] < caps4[cat]
                    && used[cat] < caps5[cat]
                    && picked.iter().all(|&p| !conflicts(p, id))
                {
                    picked.push(id);
                    used[cat] += 1;
                    if picked.len() == 4 {
                        break;
                    }
                }
            }
            picked
        };
        assert_eq!(
            compat_four_plus_path.len(),
            4,
            "must find 4 non-special effects compatible with Path"
        );

        let r5_five_non_special_unpinned = make_query(json!({
            "rarity": 5,
            "required_secondary_ids": distinct,
        }));
        let err = factory
            .feasibility(&r5_five_non_special_unpinned)
            .unwrap()
            .unwrap_err();
        assert!(
            err.contains("Calamity reserves slot 2"),
            "unexpected R5 unpinned error: {err}"
        );

        let r5_five_non_special_pinned = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [distinct[0]],
            "required_secondary_ids": distinct[1..5],
        }));
        let err = factory
            .feasibility(&r5_five_non_special_pinned)
            .unwrap()
            .unwrap_err();
        assert!(
            err.contains("Calamity reserves slot 2"),
            "unexpected R5 pinned error: {err}"
        );

        let r5_four_plus_path = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [compat_four_plus_path[0]],
            "required_secondary_ids": [compat_four_plus_path[1], compat_four_plus_path[2], compat_four_plus_path[3], path_id],
        }));
        assert_eq!(factory.feasibility(&r5_four_plus_path), Some(Ok(())));

        let r5_or_path = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [compat_four_plus_path[0]],
            "required_secondary_ids": [compat_four_plus_path[1], compat_four_plus_path[2], compat_four_plus_path[3]],
            "required_secondary_id_groups": [[distinct[4], path_id]],
        }));
        assert_eq!(factory.feasibility(&r5_or_path), Some(Ok(())));

        let r4_five_rev2_non_special = make_query(json!({
            "rarity": 4,
            "revision": 2,
            "primary_effect_ids": [distinct[0]],
            "required_secondary_ids": distinct[1..5],
        }));
        let err = factory
            .feasibility(&r4_five_rev2_non_special)
            .unwrap()
            .unwrap_err();
        assert!(
            err.contains("Calamity reserves slot 2"),
            "unexpected R4 rev 2 non-special error: {err}"
        );

        let r4_four_plus_path = make_query(json!({
            "rarity": 4,
            "revision": 2,
            "primary_effect_ids": [compat_four_plus_path[0]],
            "required_secondary_ids": [compat_four_plus_path[1], compat_four_plus_path[2], compat_four_plus_path[3], path_id],
        }));
        assert_eq!(factory.feasibility(&r4_four_plus_path), Some(Ok(())));

        let r4_five_rev1 = make_query(json!({
            "rarity": 4,
            "revision": 1,
            "primary_effect_ids": [distinct[0]],
            "required_secondary_ids": distinct[1..5],
        }));
        assert!(factory
            .feasibility(&r4_five_rev1)
            .unwrap()
            .unwrap_err()
            .contains("ordinary secondary slots"));
        let r4_five_fixed_grace = make_query(json!({
            "rarity": 4,
            "revision": 2,
            "primary_effect_ids": [distinct[0]],
            "required_secondary_ids": distinct[1..5],
            "grace_effect_id": 32462,
            "grace_effect_ids": [32462],
        }));
        assert!(factory
            .feasibility(&r4_five_fixed_grace)
            .unwrap()
            .unwrap_err()
            .contains("ordinary secondary slots"));

        // M1: primary A + separate secondary [A] must be rejected; primary A + [A, B]
        // must accept iff B is compatible with A (never letting primary satisfy secondary).
        let occ_same = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "required_secondary_ids": [left],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
                {"scope": "secondary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
            ],
        }));
        assert!(
            factory.feasibility(&occ_same).unwrap().is_err(),
            "primary A + secondary A must be rejected"
        );
        let collector_same = factory
            .collector(&occ_same)
            .err()
            .expect("collector must reject duplicate slot");
        assert_eq!(collector_same.code, "QUERY_INFEASIBLE");

        let coarse_same = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "required_secondary_ids": [left],
        }));
        assert!(
            factory.feasibility(&coarse_same).unwrap().is_err(),
            "coarse primary A + secondary A must be rejected"
        );

        let occ_or_compat = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "required_secondary_id_groups": [[left, alt]],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
                {"scope": "secondary", "alternatives": [
                    {"effect_id": left, "minimum_roll_percent": 0},
                    {"effect_id": alt, "minimum_roll_percent": 0},
                ]},
            ],
        }));
        assert_eq!(
            factory.feasibility(&occ_or_compat),
            Some(Ok(())),
            "B branch must succeed when compatible"
        );

        let occ_or_incompat = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "required_secondary_id_groups": [[left, right]],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
                {"scope": "secondary", "alternatives": [
                    {"effect_id": left, "minimum_roll_percent": 0},
                    {"effect_id": right, "minimum_roll_percent": 0},
                ]},
            ],
        }));
        assert!(
            factory.feasibility(&occ_or_incompat).unwrap().is_err(),
            "B branch must fail when incompatible"
        );

        // M1 round-2: conditional coarse required_secondary_ids per winning primary,
        // overlapping coarse/explicit requirements, and multiple primary occurrences.
        let both_cross_conflict = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left, right],
            "required_secondary_ids": [left, right],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [
                    {"effect_id": left, "minimum_roll_percent": 0},
                    {"effect_id": right, "minimum_roll_percent": 0},
                ]},
            ],
        }));
        let err = factory
            .feasibility(&both_cross_conflict)
            .unwrap()
            .unwrap_err();
        assert!(
            err.contains("belong to native conflict groups and cannot coexist")
                && err.contains(&expected_left)
                && err.contains(&expected_right),
            "both checked conflicting primary alternatives must be rejected with conflict reason: {err}"
        );
        let collector_cross = factory
            .collector(&both_cross_conflict)
            .err()
            .expect("collector must reject conflicting conditional secondaries");
        assert_eq!(collector_cross.code, "QUERY_INFEASIBLE");

        let one_cross_viable = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left, right],
            "required_secondary_ids": [left],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [
                    {"effect_id": left, "minimum_roll_percent": 0},
                    {"effect_id": right, "minimum_roll_percent": 0},
                ]},
            ],
        }));
        assert_eq!(
            factory.feasibility(&one_cross_viable),
            Some(Ok(())),
            "winning primary A drops A from effective_required_secondary_ids and must be admitted"
        );

        let coarse_matches_primary_occ = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "required_secondary_ids": [left],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
            ],
        }));
        assert_eq!(
            factory.feasibility(&coarse_matches_primary_occ),
            Some(Ok(())),
            "coarse secondary equal to winning primary is satisfied by effective_required_secondary_ids"
        );

        // Overlapping coarse [C] + explicit Secondary([C]) must consume only ONE slot
        // (verified under tight Calamity R5 5-slot budget: primary + 3 non-special + Path).
        let overlap_single_slot = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [compat_four_plus_path[0]],
            "required_secondary_ids": [compat_four_plus_path[1]],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [{"effect_id": compat_four_plus_path[0], "minimum_roll_percent": 0}]},
                {"scope": "secondary", "alternatives": [{"effect_id": compat_four_plus_path[1], "minimum_roll_percent": 0}]},
                {"scope": "secondary", "alternatives": [{"effect_id": compat_four_plus_path[2], "minimum_roll_percent": 0}]},
                {"scope": "secondary", "alternatives": [{"effect_id": compat_four_plus_path[3], "minimum_roll_percent": 0}]},
                {"scope": "secondary", "alternatives": [{"effect_id": path_id, "minimum_roll_percent": 0}]},
            ],
        }));
        assert_eq!(
            factory.feasibility(&overlap_single_slot),
            Some(Ok(())),
            "coarse secondary covered by explicit Secondary([C]) must not allocate a second slot"
        );

        // Overlapping coarse [C] + two distinct explicit Secondary([C]) occurrences must still fail.
        let overlap_duplicate_occ = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [distinct[0]],
            "required_secondary_ids": [distinct[1]],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [{"effect_id": distinct[0], "minimum_roll_percent": 0}]},
                {"scope": "secondary", "alternatives": [{"effect_id": distinct[1], "minimum_roll_percent": 0}]},
                {"scope": "secondary", "alternatives": [{"effect_id": distinct[1], "minimum_roll_percent": 0}]},
            ],
        }));
        assert!(
            factory.feasibility(&overlap_duplicate_occ).unwrap().is_err(),
            "two distinct explicit Secondary([C]) occurrences must still be rejected even with coarse [C]"
        );

        // Two identical Primary occurrences cannot share the single primary slot.
        let double_primary_occ = make_query(json!({
            "rarity": 5,
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
                {"scope": "primary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
            ],
        }));
        let err = factory
            .feasibility(&double_primary_occ)
            .unwrap()
            .unwrap_err();
        assert!(
            err.contains("multiple primary slots"),
            "two Primary occurrences must be rejected as structural infeasibility: {err}"
        );
        let collector_double = factory
            .collector(&double_primary_occ)
            .err()
            .expect("collector must reject multiple primary occurrences");
        assert_eq!(collector_double.code, "QUERY_INFEASIBLE");

        // Any occurrence cannot reuse slot 0 once an explicit Primary occurrence consumed it,
        // whereas without an explicit Primary occurrence it may match the coarse primary once.
        let primary_and_any_same = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
                {"scope": "any", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
            ],
        }));
        assert!(
            factory.feasibility(&primary_and_any_same).unwrap().is_err(),
            "explicit Primary([A]) + Any([A]) must be rejected because slot 0 is already consumed"
        );
        let coarse_primary_and_any_same = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "effect_occurrences": [
                {"scope": "any", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
            ],
        }));
        assert_eq!(
            factory.feasibility(&coarse_primary_and_any_same),
            Some(Ok(())),
            "coarse primary A + single Any([A]) (no Primary occurrence) may match slot 0"
        );
        let coarse_primary_and_two_any_same = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "effect_occurrences": [
                {"scope": "any", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
                {"scope": "any", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
            ],
        }));
        assert!(
            factory.feasibility(&coarse_primary_and_two_any_same).unwrap().is_err(),
            "coarse primary A + two Any([A]) occurrences must be rejected because slot 0 can be consumed once"
        );

        // Coarse required_secondary_id_groups still enforced alongside effect_occurrences.
        let occ_plus_clashing_coarse_group = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left],
            "required_secondary_id_groups": [[right]],
            "effect_occurrences": [
                {"scope": "primary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
            ],
        }));
        let err = factory
            .feasibility(&occ_plus_clashing_coarse_group)
            .unwrap()
            .unwrap_err();
        assert!(
            err.contains("belong to native conflict groups and cannot coexist")
                && err.contains(&expected_left)
                && err.contains(&expected_right),
            "coarse OR group clashing with primary must be rejected alongside effect_occurrences: {err}"
        );

        // V1 Item C: Multi-primary cross-primary winner coarse queries (no occurrences).
        // [A, B] + [A] must be feasible even when A and B conflict (branch A wins primary).
        let multi_primary_cross = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left, right],
            "required_secondary_ids": [left],
        }));
        assert_eq!(
            factory.feasibility(&multi_primary_cross),
            Some(Ok(())),
            "multi-primary [A, B] + [A] must admit the winning-primary-A branch"
        );
        // [A, B] + [A, B] with conflicting A and B must still be rejected (loser is required).
        let multi_primary_both = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left, right],
            "required_secondary_ids": [left, right],
        }));
        assert!(
            factory.feasibility(&multi_primary_both).unwrap().is_err(),
            "multi-primary [A, B] + [A, B] requires the losing ID and must fail when incompatible"
        );
        // Duplicate primary alternatives [A, A] + [A] have only one distinct primary and stay rejected.
        let dup_single_primary = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left, left],
            "required_secondary_ids": [left],
        }));
        assert!(
            factory.feasibility(&dup_single_primary).unwrap().is_err(),
            "duplicate single-distinct primary [A, A] + [A] must remain rejected"
        );
        // Explicit Secondary([A]) with multi-primary [A, B] stays rejected on the A-winner branch
        // unless B wins primary and A is secondary (which conflicts here -> rejected).
        let multi_primary_explicit_sec = make_query(json!({
            "rarity": 5,
            "primary_effect_ids": [left, right],
            "effect_occurrences": [
                {"scope": "secondary", "alternatives": [{"effect_id": left, "minimum_roll_percent": 0}]},
            ],
        }));
        assert!(
            factory
                .feasibility(&multi_primary_explicit_sec)
                .unwrap()
                .is_err(),
            "explicit Secondary(A) with conflicting primary B must stay rejected"
        );

        // 6. Calamity slot-2 special-only overflow (2 distinct special-only effects) rejected.
        {
            let sp_q = make_query(json!({
                "rarity": 5,
                "required_secondary_ids": special_only,
            }));
            let err = factory.feasibility(&sp_q).unwrap().unwrap_err();
            assert!(
                err.contains("Calamity slot 2") || err.contains("conflict groups"),
                "unexpected special slot error: {err}"
            );
        }

        // 7. Active special rule conflict pair rejected & >3 distinct special rules rejected.
        let rules = pc.r.rules_expanded.rows();
        let avail =
            |r: &[u8; 28]| word(r, 16) > 0 && r[24] & 1 != 0 && (r[24] & 14 == 0 || r[24] & 8 != 0);
        let mut rule_clash = None;
        'find_rule: for i in 0..rules.len() {
            if !avail(&rules[i]) || word(&rules[i], 8) == 0 {
                continue;
            }
            for j in (i + 1)..rules.len() {
                if !avail(&rules[j])
                    || word(&rules[j], 8) == 0
                    || word(&rules[i], 8) == word(&rules[j], 8)
                {
                    continue;
                }
                let gi = [word(&rules[i], 20), word(&rules[i], 22)];
                let gj = [word(&rules[j], 20), word(&rules[j], 22)];
                if gi.iter().any(|&g| {
                    g != 0
                        && gj.contains(&g)
                        && pc.r.scroll_math.rule_conflict_active(Revision::Expanded, g)
                }) {
                    rule_clash = Some((word(&rules[i], 8), word(&rules[j], 8)));
                    break 'find_rule;
                }
            }
        }
        let (ra, rb) =
            rule_clash.expect("PC 3.0.2.0 expanded rules must have an active conflict pair");
        {
            let rq = make_query(json!({
                "rarity": 5,
                "auxiliary": {
                    "required_terrain_effect_keys": [], "required_terrain_effect_key_groups": [],
                    "required_special_rule_keys": [], "required_special_rule_key_groups": [[ra], [rb]],
                    "required_enemy_lookup_keys": [], "required_enemy_lookup_key_groups": []
                }
            }));
            let err = factory.feasibility(&rq).unwrap().unwrap_err();
            assert!(
                err.contains("belong to native rule conflict groups and cannot coexist"),
                "unexpected rule conflict error: {err}"
            );
        }
        let four_rules: Vec<u16> = rules
            .iter()
            .filter(|r| avail(r) && word(*r, 8) != 0)
            .map(|r| word(r, 8))
            .take(4)
            .collect();
        assert_eq!(
            four_rules.len(),
            4,
            "must have at least 4 available special rules"
        );
        {
            let rq4 = make_query(json!({
                "rarity": 5,
                "auxiliary": {
                    "required_terrain_effect_keys": [], "required_terrain_effect_key_groups": [],
                    "required_special_rule_keys": four_rules, "required_special_rule_key_groups": [],
                    "required_enemy_lookup_keys": [], "required_enemy_lookup_key_groups": []
                }
            }));
            let err = factory.feasibility(&rq4).unwrap().unwrap_err();
            assert!(
                err.contains("at most 3") || err.contains("conflict groups"),
                "unexpected 4-rule error: {err}"
            );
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

    #[test]
    fn cross_primary_conditional_helper_and_continuation_identity() {
        let mk = |raw: Value| SearchQuery::for_version(&raw, true).unwrap();
        let base = |primaries: Value, secondaries: Value, occs: Value| {
            json!({
                "playthrough": 5, "calamity_extra": true, "revision": 2, "rarity": 5, "level": 200,
                "primary_effect_ids": primaries,
                "required_secondary_ids": secondaries,
                "required_secondary_id_groups": [],
                "effect_occurrences": occs,
                "grace_effect_id": null,
                "minimum_roll_percent_by_effect_id": [],
                "auxiliary": {
                    "required_terrain_effect_keys": [], "required_terrain_effect_key_groups": [],
                    "required_special_rule_keys": [], "required_special_rule_key_groups": [],
                    "required_enemy_lookup_keys": [], "required_enemy_lookup_key_groups": []
                }
            })
        };
        let pinned = mk(base(json!([100]), json!([100]), json!([])));
        assert!(!crate::feasibility::is_conditional_secondary(&pinned, 100));

        let dup_pinned = mk(base(json!([100, 100]), json!([100]), json!([])));
        assert!(!crate::feasibility::is_conditional_secondary(
            &dup_pinned,
            100
        ));

        let multi = mk(base(json!([100, 200]), json!([100, 300]), json!([])));
        assert!(crate::feasibility::is_conditional_secondary(&multi, 100));
        assert!(!crate::feasibility::is_conditional_secondary(&multi, 300));

        let with_occ = mk(base(
            json!([100]),
            json!([100]),
            json!([{"scope": "primary", "alternatives": [{"effect_id": 100, "minimum_roll_percent": 0}]}]),
        ));
        assert!(crate::feasibility::is_conditional_secondary(&with_occ, 100));

        let mut strict = multi.clone();
        strict.primary_effect_ids.push(100);
        strict.required_secondary_id_groups = vec![vec![400, 500]];
        strict.require_star_effect = true;
        strict.initial_challenge_counts = vec![2];
        strict.minimum_roll_percent_by_effect_id = vec![(100, 80), (200, 50), (300, 25)];
        strict.auxiliary.required_special_rule_keys = vec![12];
        strict.effect_occurrences = with_occ.effect_occurrences.clone();
        let relaxed = fused_superset(&strict).expect("reveal-sensitive secondary");
        assert!(relaxed.required_secondary_ids.is_empty());
        assert!(relaxed.required_secondary_id_groups.is_empty());
        assert!(!relaxed.require_star_effect);
        assert_eq!(relaxed.primary_effect_ids, strict.primary_effect_ids);
        assert_eq!(
            relaxed.minimum_roll_percent_by_effect_id,
            [(100, 80), (200, 50)]
        );
        assert_eq!(
            relaxed.initial_challenge_counts,
            strict.initial_challenge_counts
        );
        assert_eq!(relaxed.auxiliary, strict.auxiliary);
        assert_eq!(relaxed.effect_occurrences, strict.effect_occurrences);
        strict.include_revision_prediction = true;
        assert_eq!(fused_superset(&strict), Some(relaxed));
        assert!(fused_superset(&dup_pinned).is_some());
        let mut r4 = multi.clone();
        r4.rarity = 4;
        assert_eq!(fused_superset(&r4).unwrap().required_secondary_ids, [300]);
        let profile = Profile::parse(&query_params(&multi, 0)).unwrap();
        let id_multi = continuation_identity_for_query("base".into(), profile, &multi, false);
        let id_pinned = continuation_identity_for_query("base".into(), profile, &pinned, false);
        assert_ne!(
            id_multi, id_pinned,
            "conditional query must invalidate pre-fix continuation identity"
        );
        assert_ne!(id_pinned, "base", "pre-reveal cursors cannot be resumed");
    }

    #[test]
    fn installed_cross_primary_materialize_accepts_winner_and_enforces_roll() {
        let Some(game) = crate::pc30001_test_input::game() else {
            return;
        };
        if std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_none() {
            assert!(std::process::Command::new(std::env::current_exe().unwrap())
                .env("NIOH3_PC30001_EXECUTABLE", game)
                .args([
                    "installed_cross_primary_materialize_accepts_winner_and_enforces_roll",
                    "--nocapture"
                ])
                .status()
                .unwrap()
                .success());
            return;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = Arc::new(engine::Materializer::with_resource_version(
            &root.join("data"),
            "cross primary materialize",
            Some(nioh3_data::PC30002_VERSION),
        ));
        let pc = source.pc().unwrap();
        let seed = 0x13579u32;
        let base_q = SearchQuery::for_version(&json!({
            "playthrough": 5, "calamity_extra": true, "revision": 2, "rarity": 5, "level": 200,
            "primary_effect_ids": [], "required_secondary_ids": [], "required_secondary_id_groups": [],
            "grace_effect_id": null, "minimum_roll_percent_by_effect_id": [],
            "auxiliary": {
                "required_terrain_effect_keys": [], "required_terrain_effect_key_groups": [],
                "required_special_rule_keys": [], "required_special_rule_key_groups": [],
                "required_enemy_lookup_keys": [], "required_enemy_lookup_key_groups": []
            }
        }), true).unwrap();
        let (cand, _, _, _) = pc.compose(&query_params(&base_q, seed), Some(1)).unwrap();
        let ordinary: Vec<_> = cand
            .effects
            .iter()
            .filter(|e| e.metadata & 0x20000 == 0 && e.effect_id != 1)
            .collect();
        let a = ordinary[0].effect_id;
        let a_roll = ordinary[0].roll_percent.unwrap_or(0);
        let b = ordinary[1].effect_id;
        let mut alt = b;
        for row in pc.r.effect.rows() {
            let id = u32::from(word(row, 0));
            if id != 0 && id != a && id != b && ordinary.iter().all(|e| e.effect_id != id) {
                alt = id;
                break;
            }
        }
        let mk_q = |primaries: Vec<u32>, secondaries: Vec<u32>, min_rolls: Vec<(u32, u32)>| {
            let mut q = base_q.clone();
            q.primary_effect_ids = primaries;
            q.required_secondary_ids = secondaries;
            q.minimum_roll_percent_by_effect_id = min_rolls;
            q
        };

        // [A, alt] + [A]: winner is A -> accepted!
        let q_win = mk_q(vec![a, alt], vec![a], vec![]);
        let mat_win = pc.materialize(&q_win, seed, 1).unwrap();
        assert!(crate::jobs::accepts(&q_win, &mat_win));

        // [A, alt] + [A] with roll above A's roll -> rejected!
        if a_roll < 100 {
            let q_low_roll = mk_q(vec![a, alt], vec![a], vec![(a, a_roll + 1)]);
            let mat_low = pc.materialize(&q_low_roll, seed, 1).unwrap();
            assert!(!crate::jobs::accepts(&q_low_roll, &mat_low));
        }

        // [B, A] + [A]: winner is A -> accepted; [alt, B] + [A]: A is secondary at slot 1 -> accepted!
        let q_sec = mk_q(vec![alt, b], vec![a], vec![]);
        let mat_sec = pc.materialize(&q_sec, seed, 1).unwrap();
        assert!(!crate::jobs::accepts(&q_sec, &mat_sec));

        // [alt, A] + [B]: A wins primary, B is secondary -> accepted!
        let q_ba = mk_q(vec![alt, a], vec![b], vec![]);
        let mat_ba = pc.materialize(&q_ba, seed, 1).unwrap();
        assert!(crate::jobs::accepts(&q_ba, &mat_ba));

        // [alt, B] + [alt] where winner is A (neither alt nor B) -> rejected!
        let q_miss = mk_q(vec![alt, b], vec![alt], vec![]);
        let mat_miss = pc.materialize(&q_miss, seed, 1).unwrap();
        assert!(!crate::jobs::accepts(&q_miss, &mat_miss));

        // [A, alt] + [A, alt]: loser alt missing -> rejected!
        let q_loser = mk_q(vec![a, alt], vec![a, alt], vec![]);
        let mat_loser = pc.materialize(&q_loser, seed, 1).unwrap();
        assert!(!crate::jobs::accepts(&q_loser, &mat_loser));
    }
}
