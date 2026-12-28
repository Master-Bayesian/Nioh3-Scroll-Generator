//! Only decided window prefixes can update the public job cursor.
use super::{Route as SearchRoute, *};
use crate::direct_seed::DirectSeed;
use crate::preimage::{PreimageAccelerator, DEFAULT_OUTPUT_CAPACITY, MAX_OUTPUT_CAPACITY};
use std::sync::Mutex;

pub(super) const MAX_HITS_PER_WINDOW: u32 = 4096;

pub(super) struct Fused {
    device: Arc<pc3::Device>,
    plan: plan::Plan,
    root: PathBuf,
    relaxed_query: Option<SearchQuery>,
    route: Mutex<Route>,
}

/// Owned by one compiled job. A failed or cancelled retry cannot switch the route.
enum LegacyFallback {
    DirectSeed(DirectSeed),
    Preimage(Arc<PreimageAccelerator>),
}

enum Route {
    Fused(WindowSize),
    DirectComputeLegacyFallback(LegacyFallback),
}

/// Start small for dense queries. A single R4 primary usually produces few
/// candidates. Give it the full window and split on unexpected overflow.
/// After a complete device read, aim for a half-full result buffer. Retain
/// this estimate across pages of the same job only. A split or cancellation
/// cannot advance the public cursor or change the next request by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowSize {
    Initial,
    Measured(u64),
}

impl WindowSize {
    const MIN: u64 = MAX_HITS_PER_WINDOW as u64;

    fn trials(self, pivot: &Pivot) -> u64 {
        match self {
            Self::Initial if single_r4_primary(pivot) => pc3::WINDOW_TRIALS,
            Self::Initial => Self::MIN,
            Self::Measured(width) => width,
        }
    }

    fn next(self, width: u64, hits: u64) -> Self {
        if width < Self::MIN {
            return self;
        }
        let target = Self::MIN / 2;
        let estimate = (width * target)
            .checked_div(hits)
            .unwrap_or(pc3::WINDOW_TRIALS);
        Self::Measured(estimate.clamp(Self::MIN, pc3::WINDOW_TRIALS))
    }
}

fn pivot_kind(pivot: &Pivot) -> &'static str {
    match pivot {
        Pivot::Natural { .. } => "natural",
        Pivot::R4Primary { .. } => "r4_primary",
        Pivot::PrimaryPivot { .. } => "primary_pivot",
        _ => "unsupported",
    }
}

impl Fused {
    pub(super) fn new(device: Arc<pc3::Device>, plan: plan::Plan, root: PathBuf) -> Self {
        Self {
            device,
            plan,
            root,
            relaxed_query: None,
            route: Mutex::new(Route::Fused(WindowSize::Initial)),
        }
    }

    pub(super) fn window_trials(&self) -> u64 {
        self.device.backend().window_trials()
    }

    pub(super) fn with_relaxed_query(mut self, relaxed_query: Option<SearchQuery>) -> Self {
        self.relaxed_query = relaxed_query;
        self
    }
}

#[derive(Clone, Copy)]
struct Selected {
    start: u64,
    end: u64,
}

enum Dispatched {
    Complete(Selected, Vec<PivotMatch>, pc3::PageInfo),
    Overflow(Selected, pc3::PageInfo),
    Cancelled,
    Failed(pc3::DispatchError),
}

/// An overflow can resize its current window once before it is complete.
enum Capacity {
    Initial(u32),
    Retry { hits: u32 },
}

impl Capacity {
    fn limit(&self) -> u32 {
        match *self {
            Self::Initial(limit) | Self::Retry { hits: limit } => limit,
        }
    }

    fn after_overflow(
        self,
        window: Selected,
        info: pc3::PageInfo,
    ) -> std::result::Result<(Selected, Self), CollectorError> {
        if info.total_hits <= u64::from(self.limit()) {
            return Err(failed("PC3 overflow count fits capacity"));
        }
        let Self::Initial(initial) = self else {
            return Err(failed("PC3 overflowed the same window twice"));
        };
        if info.total_hits <= u64::from(MAX_HITS_PER_WINDOW) {
            return Ok((
                window,
                Self::Retry {
                    hits: info.total_hits as u32,
                },
            ));
        }
        let width = window.end - window.start;
        if width <= 1 {
            return Err(failed("PC3 singleton overflow"));
        }
        Ok((
            Selected {
                start: window.start,
                end: window.start + width / 2,
            },
            Self::Initial(initial),
        ))
    }

    fn validate_completion(
        &self,
        hits: &[PivotMatch],
        info: &pc3::PageInfo,
    ) -> std::result::Result<(), CollectorError> {
        if info.total_hits > u64::from(self.limit()) || hits.len() as u64 != info.total_hits {
            return Err(failed(
                "PC3 completion count disagrees with capacity or returned hits",
            ));
        }
        if let Self::Retry { hits } = *self {
            if info.total_hits != u64::from(hits) {
                return Err(failed("PC3 completion count changed on retry"));
            }
        }
        Ok(())
    }
}

struct Decided {
    cursor: u64,
    fixed_seeds: u64,
    hits: Vec<PivotMatch>,
    /// The composed form of each hit, in order.
    verified: Vec<MaterializedCandidate>,
}

impl Selected {
    fn dispatch(
        self,
        device: &pc3::Device,
        plan: &plan::Plan,
        capacity: u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Dispatched {
        let page = device.collect(plan.words(), self.start, self.end, capacity);
        match page {
            Err(error) if error.evaluation_fault.is_some() => Dispatched::Failed(error),
            _ if cancelled() => Dispatched::Cancelled,
            Ok(pc3::Page::Complete(hits, info)) => Dispatched::Complete(self, hits, info),
            Ok(pc3::Page::Overflow(info)) => Dispatched::Overflow(self, info),
            Err(error) => Dispatched::Failed(error),
        }
    }
}

impl Decided {
    /// Commit one replayed candidate; stop at the last wanted acceptance.
    fn decide(
        &mut self,
        hit: PivotMatch,
        candidate: Option<MaterializedCandidate>,
        pending: usize,
    ) -> ControlFlow<()> {
        if let Some(candidate) = candidate {
            self.hits.push(hit);
            self.verified.push(candidate);
            if self.hits.len() == pending {
                self.cursor = hit.trial;
                return ControlFlow::Break(());
            }
        }
        ControlFlow::Continue(())
    }

    fn publish(
        self,
        cursor: &mut u64,
        hits: &mut Vec<PivotMatch>,
        verified: &mut Vec<MaterializedCandidate>,
        report: &mut IntersectionReport,
    ) {
        *cursor = self.cursor;
        report.inspected_through_trial = self.cursor;
        report.exhausted_family = self.cursor == report.family_size;
        report.fixed_seed_count += self.fixed_seeds;
        hits.extend(self.hits);
        verified.extend(self.verified);
        report.complete_match_count = hits.len() as u64;
    }
}

impl Scan {
    pub(super) fn collect_fused(
        &self,
        fused: &Fused,
        b: &BatchRequest<'_>,
        progress: &mut dyn FnMut(&IntersectionReport),
        cancelled: &dyn Fn() -> bool,
    ) -> std::result::Result<SearchBatch, CollectorError> {
        let size = self.pivot.family_size();
        let start = b.start_after_trial.min(size);
        let end = start.saturating_add(b.max_trials_per_batch).min(size);
        let mut cursor = start;
        let mut matches = Vec::new();
        let mut verified = Vec::new();
        let backend = match fused.device.backend() {
            pc3::Backend::Cuda => Backend::Cuda,
            pc3::Backend::DirectCompute => Backend::DirectCompute,
        };
        let mut report = IntersectionReport {
            start_after_trial: start,
            inspected_through_trial: start,
            family_size: size,
            fixed_seed_count: 0,
            stages: vec![],
            complete_match_count: 0,
            exhausted_family: start == size,
        };
        let mut route = fused.route.lock().map_err(failed)?;
        'collect: while cursor < end && matches.len() < b.result_count && !cancelled() {
            let budget = fused.window_trials();
            let width = match &*route {
                Route::Fused(size) => size.trials(&self.pivot).min(budget),
                Route::DirectComputeLegacyFallback(_) => budget,
            };
            let mut selected = Selected {
                start: cursor,
                end: (cursor + width).min(end),
            };
            let pending = b.result_count - matches.len();
            if let Route::DirectComputeLegacyFallback(legacy) = &*route {
                let Some((decided, _)) = self.collect_legacy_fallback(
                    legacy,
                    fused.device.requested_vendor(),
                    selected,
                    b.query,
                    pending,
                    cancelled,
                )?
                else {
                    break;
                };
                decided.publish(&mut cursor, &mut matches, &mut verified, &mut report);
                progress(&report);
                continue;
            }
            let mut capacity = Capacity::Initial(MAX_HITS_PER_WINDOW);
            let (window, raw, info) = loop {
                let started = Instant::now();
                let page =
                    selected.dispatch(&fused.device, &fused.plan, capacity.limit(), cancelled);
                self.measure(|search| {
                    search.backend = backend;
                    search.route = SearchRoute::Fused;
                    search.dispatches += 1;
                    search.device += started.elapsed();
                });
                match page {
                    Dispatched::Complete(window, hits, info) => {
                        capacity.validate_completion(&hits, &info)?;
                        break (window, hits, info);
                    }
                    Dispatched::Overflow(window, info) => {
                        (selected, capacity) = capacity.after_overflow(window, info)?;
                    }
                    Dispatched::Cancelled => break 'collect,
                    Dispatched::Failed(error) => {
                        let Some((legacy, decided)) = self.recover_evaluation_fault(
                            fused, selected, b.query, pending, error, cancelled,
                        )?
                        else {
                            break 'collect;
                        };
                        *route = Route::DirectComputeLegacyFallback(legacy);
                        decided.publish(&mut cursor, &mut matches, &mut verified, &mut report);
                        progress(&report);
                        continue 'collect;
                    }
                }
            };
            let mut decided = Decided {
                cursor: window.end,
                fixed_seeds: 0,
                hits: Vec::new(),
                verified: Vec::new(),
            };
            let started = Instant::now();
            let check = |hit: PivotMatch| {
                if pivot_seed(&self.pivot, hit.trial)? != Some(hit.seed) {
                    return Err(failed(format!(
                        "PC3 pivot replay mismatch at {}",
                        hit.trial
                    )));
                }
                let accepted = self.accept(b.query, hit)?;
                if accepted.is_none() {
                    if let Some(relaxed) = &fused.relaxed_query {
                        if self.accept(relaxed, hit)?.is_none() {
                            return Err(failed(format!(
                                "PC3 acceptance mismatch at {} (compiled superset)",
                                hit.trial
                            )));
                        }
                        return Ok(None);
                    }
                    return Err(failed(format!("PC3 acceptance mismatch at {}", hit.trial)));
                }
                Ok(accepted)
            };
            let replayed =
                verify::replay(&raw, pending, cancelled, &check, &mut |hit, candidate| {
                    decided.decide(hit, candidate, pending)
                })?;
            self.measure(|search| {
                search.trials += window.end - window.start;
                search.returned += raw.len() as u64;
                search.replay += started.elapsed();
            });
            if let verify::Replay::Cancelled { .. } = replayed {
                break;
            }
            decided.fixed_seeds = if decided.cursor == window.end
                && (fused.device.supports_full_projection()
                    || !matches!(self.pivot, Pivot::R4Primary { .. }))
            {
                info.natural_count
            } else {
                let mut count = 0;
                for trial in window.start + 1..=decided.cursor {
                    count += u64::from(pivot_seed(&self.pivot, trial)?.is_some());
                }
                count
            };
            if cancelled() {
                break;
            }
            if let Route::Fused(size) = &mut *route {
                *size = size.next(window.end - window.start, info.total_hits);
            }
            decided.publish(&mut cursor, &mut matches, &mut verified, &mut report);
            progress(&report);
        }
        Ok(SearchBatch {
            matches,
            verified,
            next_start_after_trial: Some(cursor),
            intersection_report: Some(report),
            streamed: false,
        })
    }

    fn recover_evaluation_fault(
        &self,
        fused: &Fused,
        window: Selected,
        query: &SearchQuery,
        pending: usize,
        error: pc3::DispatchError,
        cancelled: &dyn Fn() -> bool,
    ) -> std::result::Result<Option<(LegacyFallback, Decided)>, CollectorError> {
        let Some(fault) = error.evaluation_fault else {
            return Err(failed(error.message));
        };
        let requested_vendor = fused.device.requested_vendor();
        let kind = pivot_kind(&self.pivot);
        let mut receipt = json!({
            "event": "pc3_evaluation_fault",
            "backend": format!("{:?}", fused.device.backend()),
            "pivot_kind": kind,
            "requested_vendor_id": requested_vendor,
            "plan_digest": self.continuation,
            "window_start": window.start,
            "window_stop": window.end,
            "fault_trial": fault.trial,
            "fault_seed": null,
            "cpu_replay": "not_attempted",
            "recovery": "not_attempted",
            "native": fault.native_receipt(),
        });
        let attempt = (|| {
            if cancelled() {
                receipt["recovery"] = json!("cancelled");
                return Ok(None);
            }
            let Some(trial) = fault.trial else {
                return Err("INVALID_FAULT_TRIAL");
            };
            receipt["cpu_replay"] = json!("failed");
            let (seed, pivot_matches) =
                replay_pivot_trial(&self.pivot, trial).map_err(|_| "CPU_PIVOT_REPLAY_FAILED")?;
            receipt["fault_seed"] = json!(seed);
            if !pivot_matches {
                return Err("CPU_PIVOT_MISMATCH");
            }
            self.source
                .materialize(query, seed, trial, None)
                .map_err(|_| "CPU_WITNESS_MATERIALIZATION_FAILED")?;
            receipt["cpu_replay"] = json!("succeeded");
            if fused.device.backend() != pc3::Backend::DirectCompute {
                return Err("LEGACY_RECOVERY_INELIGIBLE");
            }
            let (legacy, recovery_label) = match &self.pivot {
                Pivot::Natural { .. } => {
                    if cancelled() {
                        receipt["recovery"] = json!("cancelled");
                        return Ok(None);
                    }
                    receipt["recovery"] = json!("legacy_directcompute_failed");
                    let ds = DirectSeed::load_for_vendor(&fused.root, requested_vendor)
                        .ok_or("LEGACY_DIRECTCOMPUTE_UNAVAILABLE")?;
                    (
                        LegacyFallback::DirectSeed(ds),
                        "directcompute_natural_fallback",
                    )
                }
                Pivot::R4Primary { .. } => {
                    if cancelled() {
                        receipt["recovery"] = json!("cancelled");
                        return Ok(None);
                    }
                    receipt["recovery"] = json!("legacy_directcompute_failed");
                    let ds = DirectSeed::load_for_vendor(&fused.root, requested_vendor)
                        .ok_or("LEGACY_DIRECTCOMPUTE_UNAVAILABLE")?;
                    (LegacyFallback::DirectSeed(ds), "directcompute_r4_fallback")
                }
                Pivot::PrimaryPivot { .. } => {
                    if cancelled() {
                        receipt["recovery"] = json!("cancelled");
                        return Ok(None);
                    }
                    receipt["recovery"] = json!("legacy_directcompute_failed");
                    let path = crate::capabilities::effect_preimage_path(&fused.root, None);
                    let preimage = PreimageAccelerator::load(&fused.root, Some(&path))
                        .map_err(|_| "LEGACY_DIRECTCOMPUTE_UNAVAILABLE")?;
                    if !preimage.available_for_vendor(requested_vendor) {
                        return Err("LEGACY_DIRECTCOMPUTE_UNAVAILABLE");
                    }
                    (
                        LegacyFallback::Preimage(Arc::new(preimage)),
                        "directcompute_primary_pivot_fallback",
                    )
                }
                _ => return Err("LEGACY_RECOVERY_INELIGIBLE"),
            };
            // Legacy recovery is DirectCompute-only. Bulk CPU opt-in and CUDA
            // availability cannot change the execution backend for this window.
            let decided = self
                .collect_legacy_fallback(
                    &legacy,
                    requested_vendor,
                    window,
                    query,
                    pending,
                    cancelled,
                )
                .map_err(|_| "LEGACY_DIRECTCOMPUTE_RETRY_FAILED")?;
            match decided {
                Some((decided, vendor_id)) => {
                    receipt["legacy_vendor_id"] = json!(vendor_id);
                    receipt["recovery"] = json!(recovery_label);
                    Ok(Some((legacy, decided)))
                }
                None => {
                    receipt["recovery"] = json!("cancelled");
                    Ok(None)
                }
            }
        })();
        if let Err(reason) = &attempt {
            receipt["detail"] = json!(reason);
        }
        eprintln!("{receipt}");
        attempt.map_err(|_| {
            CollectorError::new("SEARCH_FAILED", format!("{}; {receipt}", error.message))
        })
    }

    fn collect_legacy_fallback(
        &self,
        legacy: &LegacyFallback,
        requested_vendor: u32,
        window: Selected,
        query: &SearchQuery,
        pending: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> std::result::Result<Option<(Decided, u32)>, CollectorError> {
        match (legacy, &self.pivot) {
            (LegacyFallback::DirectSeed(ds), Pivot::Natural { values }) => {
                let (raw, vendor_id) = ds
                    .natural_with_vendor(
                        values,
                        PivotWindow {
                            start_index: window.start,
                            stop_index: window.end,
                            draw_index: 1,
                            low16_stride: self.pivot.low16_stride(),
                        },
                    )
                    .map_err(|error| {
                        failed(format!(
                            "legacy DirectCompute Natural window {}..{}: {error:?}",
                            window.start, window.end
                        ))
                    })?;
                self.validate_and_accept_legacy_hits(
                    "Natural",
                    raw,
                    vendor_id,
                    requested_vendor,
                    window,
                    query,
                    pending,
                    cancelled,
                )
            }
            (LegacyFallback::DirectSeed(ds), Pivot::R4Primary { values, spec }) => {
                let (raw, vendor_id) = ds
                    .r4_primary_with_vendor(
                        values,
                        spec,
                        PivotWindow {
                            start_index: window.start,
                            stop_index: window.end,
                            draw_index: 1,
                            low16_stride: self.pivot.low16_stride(),
                        },
                        (window.end - window.start) as usize,
                    )
                    .map_err(|error| {
                        failed(format!(
                            "legacy DirectCompute R4 window {}..{}: {error:?}",
                            window.start, window.end
                        ))
                    })?;
                self.validate_and_accept_legacy_hits(
                    "R4",
                    raw,
                    vendor_id,
                    requested_vendor,
                    window,
                    query,
                    pending,
                    cancelled,
                )
            }
            (LegacyFallback::Preimage(preimage), Pivot::PrimaryPivot { families }) => {
                let mut raw = Vec::new();
                let mut offset = 0u64;
                let mut last_vendor = 0u32;
                for family in families.iter() {
                    let family_size = family.pivot_state_count();
                    let family_start = offset;
                    let family_stop = offset + family_size;
                    offset = family_stop;
                    let local_start = window.start.max(family_start);
                    let local_stop = window.end.min(family_stop);
                    if local_start >= local_stop {
                        continue;
                    }
                    let span = local_stop - local_start;
                    let capacity = span
                        .div_ceil(8)
                        .clamp(DEFAULT_OUTPUT_CAPACITY as u64, MAX_OUTPUT_CAPACITY as u64)
                        as usize;
                    let (hits, vendor_id) = preimage
                        .collect_matches_with_vendor(
                            &family.values,
                            &family.descriptors,
                            &family.params,
                            local_start - family_start,
                            local_stop - family_start,
                            capacity,
                            requested_vendor,
                        )
                        .map_err(|error| {
                            failed(format!(
                                "legacy DirectCompute PrimaryPivot window {}..{}: {error}",
                                window.start, window.end
                            ))
                        })?;
                    if vendor_id == 0 || (requested_vendor != 0 && vendor_id != requested_vendor) {
                        return Err(failed(format!(
                            "legacy DirectCompute PrimaryPivot unexpected vendor 0x{vendor_id:04X}"
                        )));
                    }
                    last_vendor = vendor_id;
                    for (seed, local_trial) in hits {
                        raw.push(PivotMatch {
                            seed,
                            trial: family_start + local_trial + 1,
                        });
                    }
                }
                raw.sort_unstable_by_key(|hit| hit.trial);
                self.validate_and_accept_legacy_hits(
                    "PrimaryPivot",
                    raw,
                    last_vendor,
                    requested_vendor,
                    window,
                    query,
                    pending,
                    cancelled,
                )
            }
            _ => Err(failed(
                "legacy DirectCompute recovery backend does not match pivot family",
            )),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn validate_and_accept_legacy_hits(
        &self,
        label: &str,
        raw: Vec<PivotMatch>,
        vendor_id: u32,
        requested_vendor: u32,
        window: Selected,
        query: &SearchQuery,
        pending: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> std::result::Result<Option<(Decided, u32)>, CollectorError> {
        if window.end > window.start
            && (vendor_id == 0 || (requested_vendor != 0 && vendor_id != requested_vendor))
        {
            return Err(failed(format!(
                "legacy DirectCompute {label} unexpected vendor 0x{vendor_id:04X}"
            )));
        }
        let mut previous = window.start;
        for hit in &raw {
            if hit.trial <= previous
                || hit.trial > window.end
                || pivot_seed(&self.pivot, hit.trial)? != Some(hit.seed)
            {
                return Err(failed(format!(
                    "legacy DirectCompute {label} pivot mismatch at {}",
                    hit.trial
                )));
            }
            previous = hit.trial;
        }

        let mut decided = Decided {
            cursor: window.end,
            fixed_seeds: 0,
            hits: Vec::new(),
            verified: Vec::new(),
        };
        let started = Instant::now();
        let replayed = verify::replay(
            &raw,
            pending,
            cancelled,
            &|hit| self.accept(query, hit),
            &mut |hit, candidate| {
                decided.fixed_seeds += 1;
                decided.decide(hit, candidate, pending)
            },
        )?;
        self.measure(|search| {
            search.backend = Backend::DirectCompute;
            search.route = SearchRoute::Recovery;
            search.dispatches += 1;
            search.trials += window.end - window.start;
            search.returned += raw.len() as u64;
            search.replay += started.elapsed();
        });
        Ok(
            (!matches!(replayed, verify::Replay::Cancelled { .. }) && !cancelled())
                .then_some((decided, vendor_id)),
        )
    }
}

pub(super) fn pivot_seed(
    pivot: &Pivot,
    trial: u64,
) -> std::result::Result<Option<u32>, CollectorError> {
    let (seed, matches) = replay_pivot_trial(pivot, trial)?;
    Ok(matches.then_some(seed))
}

fn replay_pivot_trial(
    pivot: &Pivot,
    trial: u64,
) -> std::result::Result<(u32, bool), CollectorError> {
    let seed = match pivot {
        Pivot::PrimaryPivot { families } => {
            let seed = crate::search_backend::replay_primary_pivot_seed(families, trial)
                .map_err(failed)?;
            let mut local = trial - 1;
            let family = families
                .iter()
                .find(|f| {
                    if local < f.pivot_state_count() {
                        true
                    } else {
                        local -= f.pivot_state_count();
                        false
                    }
                })
                .ok_or_else(|| failed("invalid pivot family"))?;
            let mut rng = Stream::new(seed);
            let mut word = 0;
            for _ in 0..family.params.promotion_draw_index {
                word = rng.high_word();
            }
            if !family
                .promotion_u16_runs
                .iter()
                .any(|r| r.contains(word as u16))
            {
                return Ok((seed, false));
            }
            seed
        }
        Pivot::Natural { values } | Pivot::R4Primary { values, .. } => {
            SearchBackend::replay_pivot_seed(
                values,
                &PivotWindow {
                    start_index: trial - 1,
                    stop_index: trial,
                    draw_index: 1,
                    low16_stride: pivot.low16_stride(),
                },
                trial,
            )
            .map_err(failed)?
        }
        _ => return Err(failed("incompatible installed pivot")),
    };
    if seed > sc::DISPLAY_MASK || seed as u16 == 0 {
        return Ok((seed, false));
    }
    if let Pivot::R4Primary { spec, .. } = pivot {
        let mut rng = Stream::new(seed);
        let context = usize::from(spec.context_by_first_u16[rng.high_word() as usize]);
        let promoted = spec.promotion_success_lookup[rng.high_word() as usize] != 0;
        let mut bonus = false;
        if promoted {
            let mut order = [0, 1, 2, 3, 4, 5, 6];
            for i in 0..7 {
                order.swap(
                    i,
                    usize::from(spec.random7_lookup[rng.high_word() as usize]),
                );
            }
            bonus = order.into_iter().find(|&i| (1..5).contains(&i)) == Some(1);
        }
        let lookup = if bonus {
            &spec.promoted_lookups
        } else {
            &spec.normal_lookups
        };
        let id = long(lookup, (context * 65536 + rng.high_word() as usize) * 4);
        if !spec.allowed_effect_ids.contains(&id) {
            return Ok((seed, false));
        }
    }
    Ok((seed, true))
}

/// Invert the existing rotated Natural cursor for a known display seed.
pub(super) fn rotated_trial(pivot: &Pivot, seed: u32) -> Option<u64> {
    let values = pivot.values();
    let state = seed.wrapping_mul(69069).wrapping_add(1);
    // 0x7787 is the modular inverse of the Natural/R4 stride 0x9e37.
    let low = usize::from((state as u16).wrapping_mul(0x7787));
    let row = values.binary_search(&((state >> 16) as u16)).ok()?;
    let bucket = (row + values.len() - low % values.len()) % values.len();
    Some((low * values.len() + bucket) as u64 + 1)
}

#[cfg(test)]
#[path = "r4_recovery_tests.rs"]
mod r4_recovery_tests;

#[cfg(test)]
#[path = "r5_revision_tests.rs"]
mod r5_revision_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn page_info(total_hits: u64) -> pc3::PageInfo {
        let mut info = pc3::PageInfo::default();
        info.total_hits = total_hits;
        info
    }

    #[test]
    fn overflow_retries_identical_window_once_and_validates_count() {
        let window = Selected { start: 3, end: 30 };
        let (retry, capacity) = Capacity::Initial(1)
            .after_overflow(window, page_info(2))
            .unwrap();
        assert_eq!((retry.start, retry.end, capacity.limit()), (3, 30, 2));
        let hits = vec![
            PivotMatch { trial: 4, seed: 1 },
            PivotMatch { trial: 5, seed: 2 },
        ];
        assert!(capacity.validate_completion(&hits, &page_info(2)).is_ok());
        assert!(capacity
            .validate_completion(&hits[..1], &page_info(1))
            .is_err());
        assert!(capacity
            .validate_completion(&hits[..1], &page_info(2))
            .is_err());
        assert!(capacity.validate_completion(&hits, &page_info(3)).is_err());
        assert!(capacity.after_overflow(retry, page_info(3)).is_err());
    }

    #[test]
    fn sparse_windows_grow_and_dense_windows_do_not_repeat_oversized_probes() {
        let initial = WindowSize::Initial;
        let pivot = Pivot::Natural { values: vec![1] };
        let first = initial.trials(&pivot);
        assert_eq!(first, u64::from(MAX_HITS_PER_WINDOW));
        assert_eq!(initial.next(first, first).trials(&pivot), first);
        assert_eq!(initial.next(first - 1, 0), initial);
        let sparse = initial.next(first, 0);
        assert_eq!(sparse.trials(&pivot), pc3::WINDOW_TRIALS);
        assert_eq!(sparse.next(32, 0), sparse, "ignore a truncated page tail");
        let shrunk = sparse.next(16_384, 4_096);
        assert_eq!(shrunk.trials(&pivot), 8_192);
        assert_eq!(shrunk.next(8192, 2048), shrunk);
        assert_eq!(shrunk.next(4096, 4096).trials(&pivot), first);
    }

    #[test]
    fn sparse_estimates_obey_backend_dispatch_budgets() {
        let pivot = Pivot::Natural { values: vec![1] };
        let sparse = WindowSize::Initial.next(4096, 0).trials(&pivot);
        for (backend, expected) in [
            (pc3::Backend::Cuda, 262_144),
            (pc3::Backend::DirectCompute, 16_384),
        ] {
            assert_eq!(sparse.min(backend.window_trials()), expected);
        }
    }

    #[test]
    fn overflow_splits_only_initial_oversized_windows() {
        let window = Selected {
            start: 3,
            end: 16_387,
        };
        let (lower, capacity) = Capacity::Initial(8)
            .after_overflow(window, page_info(4097))
            .unwrap();
        assert_eq!((lower.start, lower.end, capacity.limit()), (3, 8195, 8));
        assert!(capacity.after_overflow(lower, page_info(8)).is_err());
        let singleton = Selected { start: 3, end: 4 };
        assert!(Capacity::Initial(8)
            .after_overflow(singleton, page_info(4097))
            .is_err());
    }
}
