//! Exact CPU replay of ordered GPU candidates.
//!
//! Composing one candidate dominates a dense search, so a block is replayed on
//! several threads. Decisions stay on the calling thread and in trial order:
//! the accepted prefix, the cursor and the first reported error are the ones a
//! sequential replay would produce.
use super::*;
use std::ops::ControlFlow;

const MAX_WORKERS: usize = 8;
const BLOCK_PER_WORKER: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Replay {
    /// Every candidate was decided.
    Complete,
    /// The caller stopped after deciding a candidate.
    Stopped,
    /// Cancelled before the candidate at this index was decided.
    Cancelled { next: usize },
}

/// Leave half of the processors to the game and the interface.
fn workers() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, MAX_WORKERS))
}

/// Replay `hits` with `check` and hand each result to `decide` in order.
/// `wanted` bounds the work past the last accepted candidate.
pub(super) fn replay<R: Send>(
    hits: &[PivotMatch],
    wanted: usize,
    cancelled: &dyn Fn() -> bool,
    check: &(dyn Fn(PivotMatch) -> std::result::Result<R, CollectorError> + Sync),
    decide: &mut dyn FnMut(PivotMatch, R) -> ControlFlow<()>,
) -> std::result::Result<Replay, CollectorError> {
    replay_with(workers(), hits, wanted, cancelled, check, decide)
}

fn replay_with<R: Send>(
    workers: usize,
    hits: &[PivotMatch],
    wanted: usize,
    cancelled: &dyn Fn() -> bool,
    check: &(dyn Fn(PivotMatch) -> std::result::Result<R, CollectorError> + Sync),
    decide: &mut dyn FnMut(PivotMatch, R) -> ControlFlow<()>,
) -> std::result::Result<Replay, CollectorError> {
    let block = wanted.clamp(workers, workers * BLOCK_PER_WORKER);
    let mut next = 0;
    for hits in hits.chunks(block) {
        if cancelled() {
            return Ok(Replay::Cancelled { next });
        }
        let share = hits.len().div_ceil(workers);
        let checked: Vec<_> = if share == hits.len() {
            hits.iter().map(|&hit| check(hit)).collect()
        } else {
            std::thread::scope(|scope| {
                let threads: Vec<_> = hits
                    .chunks(share)
                    .map(|part| {
                        scope.spawn(move || part.iter().map(|&hit| check(hit)).collect::<Vec<_>>())
                    })
                    .collect();
                threads
                    .into_iter()
                    .flat_map(|thread| {
                        thread
                            .join()
                            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                    })
                    .collect()
            })
        };
        for (&hit, result) in hits.iter().zip(checked) {
            if decide(hit, result?).is_break() {
                return Ok(Replay::Stopped);
            }
        }
        next += hits.len();
    }
    Ok(Replay::Complete)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn hits(count: u32) -> Vec<PivotMatch> {
        (1..=count)
            .map(|n| PivotMatch {
                seed: n,
                trial: u64::from(n) * 10,
            })
            .collect()
    }

    /// Accept every third seed and fail at `fault`.
    fn run(workers: usize, wanted: usize, fault: u32) -> (Vec<u32>, String) {
        let mut accepted = Vec::new();
        let outcome = replay_with(
            workers,
            &hits(200),
            wanted,
            &|| false,
            &|hit| {
                if hit.seed == fault {
                    return Err(failed(format!("fault {fault}")));
                }
                Ok(hit.seed % 3 == 0)
            },
            &mut |hit, accept| {
                if accept {
                    accepted.push(hit.seed);
                }
                if accepted.len() == wanted {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            },
        );
        (accepted, format!("{outcome:?}"))
    }

    #[test]
    fn parallel_replay_matches_the_sequential_prefix_and_first_error() {
        for wanted in [1, 7, 25, 1000] {
            for fault in [0, 1, 20, 76, 200] {
                let expected = run(1, wanted, fault);
                for workers in [2, 5, 8] {
                    assert_eq!(run(workers, wanted, fault), expected, "{wanted} {fault}");
                }
            }
        }
        assert_eq!(
            run(8, 7, 22).1,
            "Ok(Stopped)",
            "a later fault is not reached"
        );
        assert!(run(8, 8, 22).1.contains("fault 22"));
        assert_eq!(run(8, 1000, 0).0.len(), 66);
    }

    #[test]
    fn cancellation_names_the_first_undecided_candidate() {
        let decided = Cell::new(0);
        let outcome = replay_with(
            4,
            &hits(200),
            16,
            &|| decided.get() >= 32,
            &|hit| Ok(hit.seed),
            &mut |_, _| {
                decided.set(decided.get() + 1);
                ControlFlow::Continue(())
            },
        );
        assert_eq!(outcome, Ok(Replay::Cancelled { next: 32 }));
        assert_eq!(decided.get(), 32);
    }
}
