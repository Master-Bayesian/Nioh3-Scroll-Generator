//! Optional offline measurements. This feature is disabled in both Studio workers.
use super::*;
use std::cell::RefCell;

pub type Trace = Vec<[u64; 8]>;
const LIMIT: usize = 1_000_000;
thread_local! {
    static RECORDING: RefCell<Option<Trace>> = const { RefCell::new(None) };
}

pub(super) fn observe(stats: Stats) {
    RECORDING.with_borrow_mut(|entries| {
        if let Some(steps) = entries {
            if steps.len() < LIMIT {
                steps.push(stats.0.map(u64::from));
            }
        }
    });
}

pub fn capture(pool: &Pool) -> Result<(Report, Trace)> {
    RECORDING.replace(Some(Vec::new()));
    let result = solve(pool);
    let trace = RECORDING.take().ok_or(Error::Incomplete)?;
    let report = result?;
    if trace.len() as u64 != report.evaluated {
        return Err(Error::Budget);
    }
    Ok((report, trace))
}

pub fn score(values: [u64; 8]) -> (u32, u64) {
    // Public replay inputs are u64 even though admitted search states fit in u32.
    let factor = Stats::factor_from(|i| (values[i] as f64 / 1000.0) as f32);
    (
        factor.to_bits(),
        ((1000.0 + values[0] as f64) / f64::from(factor)).to_bits(),
    )
}
