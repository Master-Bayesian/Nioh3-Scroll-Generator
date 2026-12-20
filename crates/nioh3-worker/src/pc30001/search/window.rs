//! Only decided window prefixes can update the public job cursor.
use super::*;

const MAX_HITS_PER_WINDOW: u32 = 4096;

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
            Ok(pc3::Page::Overflow(info)) => Dispatched::Overflow(self, info),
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
        let initial_capacity = b.result_count.clamp(1, MAX_HITS_PER_WINDOW as usize) as u32;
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
            let mut capacity = Capacity::Initial(initial_capacity);
            let (window, raw, info) = loop {
                match selected.dispatch(device, plan, capacity.limit(), cancelled) {
                    Dispatched::Complete(window, hits, info) => {
                        capacity.validate_completion(&hits, &info)?;
                        break (window, hits, info);
                    }
                    Dispatched::Overflow(window, info) => {
                        (selected, capacity) = capacity.after_overflow(window, info)?;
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
