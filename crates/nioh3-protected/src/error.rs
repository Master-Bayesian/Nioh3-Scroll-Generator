//! The protected wire error shape and its one code.
//!
//! `protected_worker.py` answers every failure as
//! `{'code': getattr(error, 'code', 'OPERATION_REJECTED'), 'message': str(error)}`.
//! Only the shipped `CoreError` family carries a `.code`; every `ValueError`,
//! `RuntimeError` and adapter exception is reported as `OPERATION_REJECTED` with
//! its text, including the protocol tokens, which live *inside* the message
//! (`INVALID_REQUEST: ...`, `HANDSHAKE_REQUIRED`, `ROLE_MISMATCH`,
//! `INVALID_RESULT: ...`). This type keeps that exact behaviour so the Rust host
//! cannot invent a finer wire code than the shipped one.

use std::fmt;

/// Whether an error carries the shipped `CoreError` code or the default.
///
/// `code == None` means the raised Python exception had no `.code` attribute,
/// so the two shipped handlers pick their own default: the inline handler
/// answers `OPERATION_REJECTED`, while a failed protected job answers
/// `OPERATION_FAILED` (`protected_jobs.py`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostError {
    pub code: Option<&'static str>,
    pub message: String,
}

impl HostError {
    /// A `ValueError`/`RuntimeError`-shaped failure with no shipped code.
    pub fn rejected(message: impl Into<String>) -> Self {
        Self {
            code: None,
            message: message.into(),
        }
    }

    /// A shipped `CoreError`-coded failure (`core_services.CoreErrorCode`).
    pub fn coded(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code: Some(code),
            message: message.into(),
        }
    }

    /// The code the inline handler answers with.
    pub fn inline_code(&self) -> &'static str {
        self.code.unwrap_or("OPERATION_REJECTED")
    }

    /// The code a failed protected job answers with.
    pub fn job_code(&self) -> &'static str {
        self.code.unwrap_or("OPERATION_FAILED")
    }

    /// The contract-validation refusal, verbatim from `protected_worker.py`.
    pub fn invalid_request() -> Self {
        Self::rejected("INVALID_REQUEST: protected contract validation failed")
    }

    /// A result the response contract refuses, verbatim from `protected_worker.py`.
    pub fn invalid_result() -> Self {
        Self::rejected(
            "INVALID_RESULT: operation output does not match the protected contract; \
             query the operation receipt before retrying a write",
        )
    }

    pub fn handshake_required() -> Self {
        Self::rejected("HANDSHAKE_REQUIRED")
    }

    pub fn role_mismatch() -> Self {
        Self::rejected("ROLE_MISMATCH")
    }

    /// A refused save adapter error, reported with its own message.
    pub fn from_save(error: nioh3_save::SaveReadError) -> Self {
        if let nioh3_save::SaveReadError::ShuraJadeGain(gain) = error {
            return Self::coded(gain.code(), gain.to_string());
        }
        if let nioh3_save::SaveReadError::BackupRequired = error {
            return Self::coded("SAVE_BACKUP_REQUIRED", error.to_string());
        }
        if let nioh3_save::SaveReadError::ActiveReference = error {
            return Self::coded("SAVE_ACTIVE_REFERENCE", error.to_string());
        }
        if let nioh3_save::SaveReadError::LoadoutWrite(loadout) = error {
            return Self::coded(loadout.code(), loadout.code());
        }
        Self::rejected(error.to_string())
    }

    /// Use a closed cause for every player-resource process admission and reopen.
    pub fn from_player_runtime(error: nioh3_runtime::RuntimeError) -> Self {
        let reason = nioh3_runtime::player_resources::PlayerResourceError::from_runtime(error);
        Self::coded(reason.code(), reason.to_string())
    }

    /// A refused runtime adapter error, reported with its own message.
    ///
    /// Promote typed Jade gain and Player Resource rejections; other runtime
    /// failures keep the legacy code.
    pub fn from_runtime(error: nioh3_runtime::RuntimeError) -> Self {
        if let nioh3_runtime::RuntimeError::ShuraJadeGain(gain) = error {
            return Self::coded(gain.code(), gain.to_string());
        }
        if let nioh3_runtime::RuntimeError::PlayerResource(resource) = error {
            return Self::coded(resource.code(), resource.to_string());
        }
        Self::rejected(error.to_string())
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for HostError {}
