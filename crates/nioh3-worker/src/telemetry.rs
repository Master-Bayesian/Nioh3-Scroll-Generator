//! Where one search job spent its time, for the desktop log.
//!
//! The record holds closed names and counters only. The host accepts exactly
//! this shape and drops every other line a worker prints.
use std::time::Duration;

pub const MARKER: &str = "NIOH3_SEARCH_V1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backend {
    #[default]
    None,
    Cuda,
    DirectCompute,
    Cpu,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    None,
    /// The GPU evaluates the whole query.
    Fused,
    /// The GPU finds pivots and the CPU evaluates the rest.
    Pivot,
    /// Pivot search after a fused evaluation fault.
    Recovery,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchTelemetry {
    pub backend: Backend,
    pub route: Route,
    pub dispatches: u64,
    pub trials: u64,
    /// Candidates the device returned for exact replay.
    pub returned: u64,
    pub device: Duration,
    pub replay: Duration,
}

impl SearchTelemetry {
    pub fn line(&self, elapsed: Duration) -> String {
        let backend = match self.backend {
            Backend::None => "none",
            Backend::Cuda => "cuda",
            Backend::DirectCompute => "directcompute",
            Backend::Cpu => "cpu",
        };
        let route = match self.route {
            Route::None => "none",
            Route::Fused => "fused",
            Route::Pivot => "pivot",
            Route::Recovery => "recovery",
        };
        format!(
            "{MARKER} {backend} {route} {} {} {} {} {} {}",
            self.dispatches,
            self.trials,
            self.returned,
            self.device.as_millis(),
            self.replay.as_millis(),
            elapsed.as_millis()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_is_closed_and_fits_the_host_line_limit() {
        let mut search = SearchTelemetry::default();
        assert_eq!(
            search.line(Duration::from_millis(9)),
            "NIOH3_SEARCH_V1 none none 0 0 0 0 0 9"
        );
        search.backend = Backend::DirectCompute;
        search.route = Route::Recovery;
        search.trials = 1 << 40;
        search.returned = u32::MAX.into();
        search.dispatches = u32::MAX.into();
        search.device = Duration::from_secs(86_400 * 30);
        search.replay = search.device;
        assert!(search.line(search.device).len() < 127);
    }
}
