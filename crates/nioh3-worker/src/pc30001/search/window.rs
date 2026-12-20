//! Only decided window prefixes can update the public job cursor.
use super::*;

struct Selected {
    start: u64,
    end: u64,
}

enum Dispatched {
    Complete(Selected, Vec<PivotMatch>, pc3::PageInfo),
    Overflow(Selected),
    Cancelled,
    Failed(pc3::DispatchError),
}

struct Decided {
    cursor: u64,
    fixed_seeds: u64,
    hits: Vec<PivotMatch>,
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
        if cancelled() {
            return Dispatched::Cancelled;
        }
        match page {
            Ok(pc3::Page::Complete(hits, info)) => Dispatched::Complete(self, hits, info),
            Ok(pc3::Page::Overflow(info)) => {
                debug_assert!(info.total_hits > u64::from(capacity));
                Dispatched::Overflow(self)
            }
            Err(error) => Dispatched::Failed(error),
        }
    }
}

impl Decided {
    fn publish(
        self,
        cursor: &mut u64,
        hits: &mut Vec<PivotMatch>,
        report: &mut IntersectionReport,
    ) {
        *cursor = self.cursor;
        report.inspected_through_trial = self.cursor;
        report.exhausted_family = self.cursor == report.family_size;
        report.fixed_seed_count += self.fixed_seeds;
        hits.extend(self.hits);
        report.complete_match_count = hits.len() as u64;
    }
}

impl Scan {
    pub(super) fn collect_fused(
        &self,
        device: &pc3::Device,
        plan: &plan::Plan,
        b: &BatchRequest<'_>,
        progress: &mut dyn FnMut(&IntersectionReport),
        cancelled: &dyn Fn() -> bool,
    ) -> std::result::Result<SearchBatch, CollectorError> {
        let size = self.pivot.family_size();
        let start = b.start_after_trial.min(size);
        let end = start.saturating_add(b.max_trials_per_batch).min(size);
        let mut cursor = start;
        let capacity = b.result_count.clamp(1, 4096) as u32;
        let mut matches = Vec::new();
        let mut report = IntersectionReport {
            start_after_trial: start,
            inspected_through_trial: start,
            family_size: size,
            fixed_seed_count: 0,
            stages: vec![],
            complete_match_count: 0,
            exhausted_family: start == size,
        };
        'collect: while cursor < end && matches.len() < b.result_count && !cancelled() {
            let mut selected = Selected {
                start: cursor,
                end: (cursor + pc3::WINDOW_TRIALS).min(end),
            };
            let (window, raw, info) = loop {
                match selected.dispatch(device, plan, capacity, cancelled) {
                    Dispatched::Complete(window, hits, info) => break (window, hits, info),
                    Dispatched::Overflow(window) => {
                        // Discard every hit from overflow and decide the lower half first.
                        let width = window.end - window.start;
                        if width <= 1 {
                            return Err(failed("PC3 singleton overflow"));
                        }
                        selected = Selected {
                            start: window.start,
                            end: window.start + width / 2,
                        };
                    }
                    Dispatched::Cancelled => break 'collect,
                    Dispatched::Failed(error) => {
                        if let Some(trial) = error.fault_trial {
                            if let Some(seed) = pivot_seed(&self.pivot, trial)? {
                                if let Err(cpu_error) =
                                    self.source.materialize(b.query, seed, trial, None)
                                {
                                    return Err(failed(format!(
                                        "{}; CPU replay at trial {trial}, seed {seed:#x}: {}",
                                        error.message, cpu_error.message
                                    )));
                                }
                            }
                        }
                        return Err(failed(error.message));
                    }
                }
            };
            let pending = b.result_count - matches.len();
            let mut decided = Decided {
                cursor: window.end,
                fixed_seeds: 0,
                hits: Vec::new(),
            };
            for hit in raw {
                if cancelled() {
                    break 'collect;
                }
                if pivot_seed(&self.pivot, hit.trial)? != Some(hit.seed) {
                    return Err(failed(format!(
                        "PC3 pivot replay mismatch at {}",
                        hit.trial
                    )));
                }
                let verified = self
                    .source
                    .materialize(b.query, hit.seed, hit.trial, None)?;
                if !crate::jobs::accepts(b.query, &verified) {
                    return Err(failed(format!("PC3 acceptance mismatch at {}", hit.trial)));
                }
                decided.hits.push(hit);
                if decided.hits.len() == pending {
                    decided.cursor = hit.trial;
                    break;
                }
            }
            decided.fixed_seeds =
                if decided.cursor == window.end && !matches!(self.pivot, Pivot::R4Primary { .. }) {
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
            decided.publish(&mut cursor, &mut matches, &mut report);
            progress(&report);
        }
        Ok(SearchBatch {
            matches,
            next_start_after_trial: Some(cursor),
            intersection_report: Some(report),
            streamed: false,
        })
    }
}

pub(super) fn pivot_seed(
    pivot: &Pivot,
    trial: u64,
) -> std::result::Result<Option<u32>, CollectorError> {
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
                return Ok(None);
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
        return Ok(None);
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
            return Ok(None);
        }
    }
    Ok(Some(seed))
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
