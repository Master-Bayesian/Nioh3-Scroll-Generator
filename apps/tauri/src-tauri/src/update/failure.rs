//! Why an update step stopped. The page shows the code and the log keeps the
//! step with it. Raw exception text, URLs and paths never leave this module.
use crate::storage;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    ReleaseList,
    Manifest,
    Download,
    Package,
    Install,
}

impl Step {
    const fn name(self) -> &'static str {
        match self {
            Self::ReleaseList => "release_list",
            Self::Manifest => "manifest",
            Self::Download => "download",
            Self::Package => "package",
            Self::Install => "install",
        }
    }

    /// An error without a listed code still names the kind of step it broke.
    const fn unexplained(self) -> &'static str {
        match self {
            Self::ReleaseList | Self::Manifest => "UPDATE_RESPONSE_INVALID",
            Self::Download => "UPDATE_FILE_FAILED",
            Self::Package => "UPDATE_PACKAGE_INVALID",
            Self::Install => "UPDATE_INSTALL_FAILED",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Evidence {
    None,
    Http(u16),
    Os(u32),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Failure {
    step: Step,
    code: String,
    evidence: Evidence,
}

impl Failure {
    pub(super) fn new(step: Step, code: &'static str) -> Self {
        Self {
            step,
            code: code.into(),
            evidence: Evidence::None,
        }
    }

    /// Classify a local or package error. Only listed codes are kept verbatim.
    pub(crate) fn local(step: Step, error: &str) -> Self {
        if let Some(code) = storage::safe_code(error).filter(|code| code.starts_with("UPDATE_")) {
            return Self {
                step,
                code: code.into(),
                evidence: Evidence::None,
            };
        }
        let Some(os) = os_error(error) else {
            return Self::new(step, step.unexplained());
        };
        let code = match os {
            5 | 32 | 33 => "UPDATE_FILE_DENIED",
            39 | 112 => "UPDATE_DISK_FULL",
            _ => "UPDATE_FILE_FAILED",
        };
        Self {
            step,
            code: code.into(),
            evidence: Evidence::Os(os),
        }
    }

    pub(super) fn network(step: Step, error: &reqwest::Error) -> Self {
        if let Some(status) = error.status() {
            return Self::status(step, status.as_u16());
        }
        Self::new(
            step,
            if error.is_timeout() {
                "UPDATE_NETWORK_TIMEOUT"
            } else if error.is_body() || error.is_decode() {
                "UPDATE_NETWORK_INTERRUPTED"
            } else {
                "UPDATE_NETWORK_UNREACHABLE"
            },
        )
    }

    /// GitHub answers 403 or 429 when one address asks its API too often.
    pub(super) fn status(step: Step, status: u16) -> Self {
        let limited = status == 429 || (status == 403 && step == Step::ReleaseList);
        Self {
            evidence: Evidence::Http(status),
            ..Self::new(
                step,
                if limited {
                    "UPDATE_RATE_LIMITED"
                } else {
                    "UPDATE_SERVER_REFUSED"
                },
            )
        }
    }

    /// Only a transport fault or a server-side fault can differ a moment later.
    pub(super) fn is_transient(&self) -> bool {
        matches!(
            self.code.as_str(),
            "UPDATE_NETWORK_TIMEOUT" | "UPDATE_NETWORK_INTERRUPTED" | "UPDATE_NETWORK_UNREACHABLE"
        ) || matches!(self.evidence, Evidence::Http(500..))
    }

    pub(crate) fn code(&self) -> &str {
        &self.code
    }

    /// `status=failed` ended the step. `status=deferred` was skipped.
    pub(crate) fn log_line(&self, skipped: bool) -> String {
        let status = if skipped { "deferred" } else { "failed" };
        let line = format!(
            "status={status} phase={} code={}",
            self.step.name(),
            self.code
        );
        match self.evidence {
            Evidence::None => line,
            Evidence::Http(status) => format!("{line} http_status={status}"),
            Evidence::Os(error) => format!("{line} os_error={error}"),
        }
    }
}

fn os_error(error: &str) -> Option<u32> {
    let (_, tail) = error.rsplit_once("(os error ")?;
    tail.split_once(')')?.0.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_errors_keep_listed_codes_and_drop_everything_else() {
        let code = |step, text| Failure::local(step, text).code().to_owned();
        assert_eq!(
            code(Step::Package, "UPDATE_HASH_MISMATCH"),
            "UPDATE_HASH_MISMATCH"
        );
        assert_eq!(
            code(Step::Package, "PACKAGE_PATH_INVALID"),
            "UPDATE_PACKAGE_INVALID"
        );
        assert_eq!(
            code(Step::Package, "UPDATE_PRIVATE_CANARY"),
            "UPDATE_PACKAGE_INVALID"
        );
        assert_eq!(
            code(Step::Install, "C:/Users/canary"),
            "UPDATE_INSTALL_FAILED"
        );
        assert_eq!(code(Step::Download, "x (os error 112)"), "UPDATE_DISK_FULL");
        let denied = Failure::local(Step::Download, "C:/Users/canary (os error 5)");
        assert_eq!(
            denied.log_line(false),
            "status=failed phase=download code=UPDATE_FILE_DENIED os_error=5"
        );
    }

    #[test]
    fn http_refusals_separate_rate_limits_from_other_answers() {
        let list = Failure::status(Step::ReleaseList, 403);
        assert_eq!(list.code(), "UPDATE_RATE_LIMITED");
        assert!(!list.is_transient());
        assert_eq!(
            Failure::status(Step::Download, 403).code(),
            "UPDATE_SERVER_REFUSED"
        );
        assert!(!Failure::status(Step::Manifest, 404).is_transient());
        assert!(Failure::status(Step::Manifest, 502).is_transient());
    }

    /// The log writer drops fields it does not know. Every step, code and
    /// piece of evidence must survive it or the feedback file loses the reason.
    #[test]
    fn every_failure_survives_the_log_projection() {
        let root = std::env::temp_dir().join(format!("nioh3-update-log-{}", uuid::Uuid::new_v4()));
        let steps = [
            Step::ReleaseList,
            Step::Manifest,
            Step::Download,
            Step::Package,
            Step::Install,
        ];
        let mut lines = Vec::new();
        for step in steps {
            for failure in [
                Failure::status(step, 429),
                Failure::status(step, 503),
                Failure::local(step, "x (os error 5)"),
                Failure::local(step, "x (os error 112)"),
                Failure::local(step, "x (os error 2)"),
                Failure::local(step, "unexplained"),
                Failure::new(step, "UPDATE_NETWORK_TIMEOUT"),
                Failure::new(step, "UPDATE_NETWORK_INTERRUPTED"),
                Failure::new(step, "UPDATE_NETWORK_UNREACHABLE"),
            ] {
                lines.push(failure.log_line(false));
                lines.push(failure.log_line(true));
            }
        }
        for line in &lines {
            storage::log(&root, "update", line);
        }
        let written = storage::support_log_tail(&root, 128_000);
        std::fs::remove_dir_all(&root).unwrap();
        for line in &lines {
            assert!(written.contains(line.as_str()), "{line}\n{written}");
        }
    }
}
