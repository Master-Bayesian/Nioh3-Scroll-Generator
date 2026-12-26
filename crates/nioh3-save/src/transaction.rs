//! Guarded save-transaction lifecycle: plan, commit, discard, backup, restore.
//!
//! Mirrors the shipped Python transaction semantics in
//! `nioh3_scroll_editor/savegame.py` and `save_application.py`:
//!
//! - a write is prepared against a **quiescent** generation (two identical
//!   fingerprints of the main, backup and system files),
//! - the exact quiet generation is copied to a backup directory *before* any
//!   write,
//! - the commit replaces the main file durably, then reads the installed bytes
//!   back and verifies the expected digest,
//! - a failed or unprovable commit rolls the checkpoint back and records the
//!   uncertain outcome in a journal, so a retry never replays silently,
//! - an operation identifier is written once; reusing it is refused.
//!
//! This module never touches a user save or the game. Callers pass explicit
//! fixture paths; the tests drive it only against task-local temporary copies.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::SaveReadError;
use crate::save::sha256_hex;
use crate::transform::{InstallRequest, PlannedWrite, SaveTransformHost, SlotEdit};

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;

/// The shipped quiescence window, in milliseconds.
///
/// Mirrors `savegame.SAVE_QUIESCENCE_SECONDS = 0.20`: the main, backup and
/// system files must be byte-identical across this span before a write is
/// allowed to proceed. It is a timing window, not an instantaneous snapshot:
/// a game that is writing save files stays caught only because the two
/// fingerprint passes are separated by this interval.
pub const SAVE_QUIESCENCE_MILLIS: u64 = 200;

/// Which file of a save generation is being described.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveRole {
    Main,
    GameBackup,
    System,
}

impl SaveRole {
    /// Stable label used in journals and error messages.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Main => "main_save",
            Self::GameBackup => "game_backup",
            Self::System => "system_save",
        }
    }
}

/// One file of a save generation, with the identity needed to detect drift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFingerprint {
    pub role: SaveRole,
    pub path: PathBuf,
    pub exists: bool,
    pub length: u64,
    pub modified_nanos: u128,
    pub sha256: String,
}

/// The files a scroll write must keep quiescent.
///
/// Mirrors `savegame.related_save_paths`: the selected `SAVEDATA.BIN`, its
/// sibling `BACKUP.BIN`, and the account's system save.
pub fn related_save_paths(save_path: &Path) -> Vec<(SaveRole, PathBuf)> {
    let parent = save_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let account = parent.parent().map(Path::to_path_buf).unwrap_or_default();
    vec![
        (SaveRole::Main, save_path.to_path_buf()),
        (SaveRole::GameBackup, parent.join("BACKUP.BIN")),
        (
            SaveRole::System,
            account.join("SYSTEMSAVEDATA00").join("SAVEDATA.BIN"),
        ),
    ]
}

/// Read bound for the account system save. A transaction only fingerprints,
/// backs up and restores it, never decodes it, so it is bounded loosely: game
/// updates grow it (235384 bytes before, 235896 after the 2026-09 update).
pub(crate) const SYSTEM_COMPANION_MAX_BYTES: u64 = 0x10_0000;

fn maximum_save_bytes(role: SaveRole) -> u64 {
    match role {
        SaveRole::Main | SaveRole::GameBackup => crate::crypto::USER_CONTAINER_BYTES as u64,
        SaveRole::System => SYSTEM_COMPANION_MAX_BYTES,
    }
}

pub(crate) fn validate_save_length(
    role: SaveRole,
    path: &Path,
    length: u64,
) -> Result<usize, SaveReadError> {
    let maximum = maximum_save_bytes(role);
    if length > maximum {
        return Err(SaveReadError::InvalidTransform {
            message: format!(
                "{} at {} has {length} bytes, exceeding the maximum {maximum} bytes; \
                 select or restore a supported save generation, then retry",
                role.label(),
                path.display(),
            ),
        });
    }
    // Both format maxima fit usize on every supported target.
    Ok(length as usize)
}

/// One read boundary for opaque transaction data and encrypted save containers.
/// Exact encrypted lengths remain the codec's responsibility; this layer also
/// serves short raw transaction fixtures. State is allocated only after both
/// actual and recorded lengths pass the role's format maximum.
fn consume_save_bytes<T>(
    role: SaveRole,
    path: &Path,
    reader: impl std::io::Read,
    length: u64,
    expected_length: Option<u64>,
    initialize: impl FnOnce(usize) -> T,
    mut consume: impl FnMut(&mut T, &[u8]),
) -> Result<T, SaveReadError> {
    use std::io::Read;

    let capacity = validate_save_length(role, path, length)?;
    if let Some(expected) = expected_length {
        validate_save_length(role, path, expected)?;
        if length != expected {
            return Err(SaveReadError::IntegrityMismatch {
                path: path.display().to_string(),
                expected: expected.to_string(),
                actual: length.to_string(),
            });
        }
    }
    let mut state = initialize(capacity);
    let mut reader = reader.take(length + 1);
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(SaveReadError::Io {
                    path: path.display().to_string(),
                    message: error.to_string(),
                });
            }
        };
        total += count as u64;
        if total > length {
            return Err(SaveReadError::SaveChanged {
                path: path.display().to_string(),
            });
        }
        consume(&mut state, &buffer[..count]);
    }
    if total != length {
        return Err(SaveReadError::SaveChanged {
            path: path.display().to_string(),
        });
    }
    Ok(state)
}

/// Read bytes needed by a transform, checkpoint or restore. The same opened
/// file supplies metadata and content; no unsupported file can size the Vec.
pub(crate) fn read_save_bytes(
    role: SaveRole,
    path: &Path,
    expected_length: Option<u64>,
) -> Result<Vec<u8>, SaveReadError> {
    let io_error = |error: std::io::Error| SaveReadError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    };
    let file = fs::File::open(path).map_err(io_error)?;
    let metadata = file.metadata().map_err(io_error)?;
    consume_save_bytes(
        role,
        path,
        file,
        metadata.len(),
        expected_length,
        Vec::with_capacity,
        |bytes, chunk| bytes.extend_from_slice(chunk),
    )
}

fn fingerprint(role: SaveRole, path: &Path) -> Result<FileFingerprint, SaveReadError> {
    use sha2::{Digest, Sha256};

    match fs::File::open(path) {
        Ok(file) => {
            let metadata = file.metadata().map_err(|error| SaveReadError::Io {
                path: path.display().to_string(),
                message: error.to_string(),
            })?;
            let digest = consume_save_bytes(
                role,
                path,
                file,
                metadata.len(),
                None,
                |_| Sha256::new(),
                |digest, chunk| digest.update(chunk),
            )?;
            let modified_nanos = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            Ok(FileFingerprint {
                role,
                path: path.to_path_buf(),
                exists: true,
                length: metadata.len(),
                modified_nanos,
                sha256: format!("{:x}", digest.finalize()),
            })
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(FileFingerprint {
            role,
            path: path.to_path_buf(),
            exists: false,
            length: 0,
            modified_nanos: 0,
            sha256: String::new(),
        }),
        Err(error) => Err(SaveReadError::Io {
            path: path.display().to_string(),
            message: error.to_string(),
        }),
    }
}
/// Fingerprint the whole generation once.
pub fn capture_related_fingerprints(
    save_path: &Path,
) -> Result<Vec<FileFingerprint>, SaveReadError> {
    related_save_paths(save_path)
        .into_iter()
        .map(|(role, path)| fingerprint(role, &path))
        .collect()
}

/// A prepared, not yet committed write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavePlan {
    pub plan_id: String,
    /// Backup directory this plan will create (or must read, for a restore).
    pub backup_id: String,
    pub kind: PlanKind,
    pub save_path: PathBuf,
    pub source_sha256: String,
    /// Account identity the plan was prepared against.
    #[serde(default)]
    pub account_id: String,
    /// Character slot the plan was prepared against.
    #[serde(default)]
    pub save_slot: String,
    /// Required for every main write. Only a restore can omit the product.
    #[serde(default)]
    pub product: Option<ProductPlanData>,
    /// Authenticated identity of the selected restore source bundle.
    ///
    /// This is deliberately separate from the checkpoint created from the
    /// target generation during commit.
    #[serde(default)]
    pub restore_source: Option<crate::backup::RestoreSourceIdentity>,
    pub command: PlanCommand,
    pub baseline: Vec<FileFingerprint>,
}

/// The product operation a plan must replay at commit time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum ProductPlanData {
    Edit {
        edits: Vec<SlotEdit>,
    },
    Delete {
        slots: Vec<usize>,
    },
    Install {
        request: InstallRequest,
    },
    InstallMany {
        requests: Vec<InstallRequest>,
    },
    EquipmentBatch {
        review: crate::character::equipment_batch::FrozenReview,
    },
    /// Protection-only operation replayed against the reviewed save.
    EquipmentUnlock {
        options: crate::character::equipment_unlock::UnlockOptions,
    },
    /// Currency and owned-equipment edits of the character block.
    Character {
        edits: Vec<crate::character::CharacterEdit>,
    },
    ShuraJade {
        edit: crate::shura_jade::Edit,
    },
    /// Module A atomic Shrine Battle Preparation preset write + item locks.
    LoadoutPresetWrite {
        plan: crate::loadout::LoadoutPresetWritePlan,
    },
    /// Only an in-memory review has the installed slot/style and skill tables.
    /// A serialized plan cannot authorize an equip replay.
    #[serde(skip_deserializing)]
    LoadoutActiveEquip {
        plan: crate::loadout::LoadoutEquipWritePlan,
    },
    /// The donor comes from the native picker. Never deserialize a replacement
    /// container from a stored plan or persist the donor in the plan directory.
    #[serde(skip)]
    Resign {
        source: Vec<u8>,
        game: crate::UserLayout,
    },
}

impl ProductPlanData {
    fn validate_for(&self, kind: PlanKind) -> Result<(), SaveReadError> {
        let expected = match self {
            Self::Delete { .. } => PlanKind::Delete,
            Self::Install { .. } | Self::InstallMany { .. } => PlanKind::Install,
            Self::Edit { .. }
            | Self::EquipmentBatch { .. }
            | Self::EquipmentUnlock { .. }
            | Self::Character { .. }
            | Self::ShuraJade { .. }
            | Self::LoadoutPresetWrite { .. }
            | Self::Resign { .. } => PlanKind::Edit,
            Self::LoadoutActiveEquip { plan } => {
                plan.validate_frozen()
                    .map_err(SaveReadError::LoadoutWrite)?;
                PlanKind::Edit
            }
        };
        if kind != expected {
            return Err(SaveReadError::TamperedRecord {
                kind: "plan",
                message: "the product transform does not match the plan kind".to_string(),
            });
        }
        Ok(())
    }
}

/// The product operation a plan represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanKind {
    Edit,
    Delete,
    Install,
    Restore,
}

impl PlanKind {
    /// Stable label used in receipts.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Edit => "edit",
            Self::Delete => "delete",
            Self::Install => "install",
            Self::Restore => "restore",
        }
    }
}

/// What the commit must do to the main file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanCommand {
    /// Legacy wire shape. Product writes must leave this placeholder empty.
    WriteMain { bytes: Vec<u8> },
    /// Restore the main file from a recorded backup directory.
    RestoreFromBackup { backup_id: String },
}

/// Injected transaction faults for the fault gate.
///
/// Counters live behind an `Arc`, so a helper can arm one fault set and share it
/// with the host it drives. Every trigger fires once.
#[derive(Debug, Clone, Default)]
pub struct TransactionFaults {
    inner: Arc<FaultCounters>,
}

#[derive(Debug, Default)]
struct FaultCounters {
    fail_after_checkpoint: AtomicU32,
    fail_after_receipt: AtomicU32,
    fail_after_stage: AtomicU32,
    fail_after_replace: AtomicU32,
    fail_after_readback: AtomicU32,
    fail_receipt_create: AtomicU32,
    fail_receipt_write: AtomicU32,
    fail_receipt_flush: AtomicU32,
    fail_receipt_replace: AtomicU32,
    fail_restore_role_replace: AtomicU32,
    fail_restore_predispatch: AtomicU32,
}

/// One injectable commit stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultPoint {
    AfterCheckpoint,
    AfterReceipt,
    AfterStage,
    AfterReplace,
    AfterReadback,
    ReceiptCreate,
    ReceiptWrite,
    ReceiptFlush,
    ReceiptReplace,
    RestoreRoleReplace,
    RestorePredispatch,
}

impl FaultPoint {
    /// Every injectable stage, in commit order.
    pub const ALL: [Self; 11] = [
        Self::AfterCheckpoint,
        Self::AfterReceipt,
        Self::AfterStage,
        Self::AfterReplace,
        Self::AfterReadback,
        Self::ReceiptCreate,
        Self::ReceiptWrite,
        Self::ReceiptFlush,
        Self::ReceiptReplace,
        Self::RestoreRoleReplace,
        Self::RestorePredispatch,
    ];

    /// Stable label used by the fault gate's markers.
    pub const fn label(self) -> &'static str {
        match self {
            Self::AfterCheckpoint => "after-checkpoint",
            Self::AfterReceipt => "after-receipt",
            Self::AfterStage => "after-stage",
            Self::AfterReplace => "after-replace",
            Self::AfterReadback => "after-readback",
            Self::ReceiptCreate => "receipt-create",
            Self::ReceiptWrite => "receipt-write",
            Self::ReceiptFlush => "receipt-flush",
            Self::ReceiptReplace => "receipt-replace",
            Self::RestoreRoleReplace => "restore-role-replace",
            Self::RestorePredispatch => "restore-predispatch",
        }
    }
}

impl TransactionFaults {
    /// Arm one point to fail exactly once.
    pub fn arm(&self, point: FaultPoint) {
        self.counter(point).store(1, Ordering::SeqCst);
    }

    fn counter(&self, point: FaultPoint) -> &AtomicU32 {
        match point {
            FaultPoint::AfterCheckpoint => &self.inner.fail_after_checkpoint,
            FaultPoint::AfterReceipt => &self.inner.fail_after_receipt,
            FaultPoint::AfterStage => &self.inner.fail_after_stage,
            FaultPoint::AfterReplace => &self.inner.fail_after_replace,
            FaultPoint::AfterReadback => &self.inner.fail_after_readback,
            FaultPoint::ReceiptCreate => &self.inner.fail_receipt_create,
            FaultPoint::ReceiptWrite => &self.inner.fail_receipt_write,
            FaultPoint::ReceiptFlush => &self.inner.fail_receipt_flush,
            FaultPoint::ReceiptReplace => &self.inner.fail_receipt_replace,
            FaultPoint::RestoreRoleReplace => &self.inner.fail_restore_role_replace,
            FaultPoint::RestorePredispatch => &self.inner.fail_restore_predispatch,
        }
    }

    /// Whether this armed point fires now, consuming exactly one arming.
    fn should_fire(&self, point: FaultPoint) -> bool {
        self.counter(point).swap(0, Ordering::SeqCst) != 0
    }
}

/// What one recorded operation did to its target.
///
/// `Pending` and `Uncertain` own the target until the bytes or the user settle
/// them; every other state is terminal. An unknown word in a stored record fails
/// to parse, so it can never read as a known state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptOutcome {
    Pending,
    Committed,
    Uncertain,
    NotCommitted,
    Discarded,
    Acknowledged,
}

impl ReceiptOutcome {
    pub const ALL: [Self; 6] = [
        Self::Pending,
        Self::Committed,
        Self::Uncertain,
        Self::NotCommitted,
        Self::Discarded,
        Self::Acknowledged,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Committed => "committed",
            Self::Uncertain => "uncertain",
            Self::NotCommitted => "not_committed",
            Self::Discarded => "discarded",
            Self::Acknowledged => "acknowledged",
        }
    }

    /// The word a reader reports for an interrupted operation.
    pub const fn reconciled_label(self) -> &'static str {
        match self {
            Self::Pending => "unknown",
            Self::Committed
            | Self::Uncertain
            | Self::NotCommitted
            | Self::Discarded
            | Self::Acknowledged => self.label(),
        }
    }

    pub const fn is_unresolved(self) -> bool {
        match self {
            Self::Pending | Self::Uncertain => true,
            Self::Committed | Self::NotCommitted | Self::Discarded | Self::Acknowledged => false,
        }
    }

    /// The one transition table for the core ledger. `None` is no record yet.
    pub const fn may_follow(self, previous: Option<Self>) -> bool {
        match (previous, self) {
            (None | Some(Self::Pending), Self::Pending) => true,
            (Some(Self::Pending), Self::Uncertain) => true,
            (
                Some(Self::Pending | Self::Uncertain),
                Self::Committed | Self::NotCommitted | Self::Acknowledged,
            ) => true,
            (None | Some(_), _) => false,
        }
    }
}

impl std::fmt::Display for ReceiptOutcome {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.label())
    }
}

/// The record of one commit attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationReceipt {
    pub operation_id: String,
    pub kind: String,
    pub outcome: ReceiptOutcome,
    /// The intended output remains useful for recovery, even without an install.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_sha256: Option<String>,
    /// Only a proven committed generation has an installed digest.
    pub installed_sha256: Option<String>,
    pub backup_id: Option<String>,
    pub message: Option<String>,
}

const SETTLED_FROM_BYTES: &str = "Settled from the bytes on disk after an interrupted process";
const ROLLBACK_FAILURE: &str = "rollback also failed:";

impl OperationReceipt {
    /// Informational evidence, including after restart. Other messages may
    /// describe actionable recovery faults and must remain warnings.
    pub fn settlement_proof(&self) -> Option<&str> {
        if !matches!(
            self.outcome,
            ReceiptOutcome::Committed | ReceiptOutcome::NotCommitted
        ) {
            return None;
        }
        self.message
            .as_deref()
            .filter(|text| text.starts_with(SETTLED_FROM_BYTES))
    }
}

/// Keep a failed staging or rename distinct from a failed readback. A matching
/// target digest alone cannot prove that this process installed the file.
enum InstallFailure {
    BeforeRename(SaveReadError),
    ReplacementUnverified(SaveReadError),
    AfterRename(SaveReadError),
}

struct WrittenCheckpoint {
    id: String,
    manifest: crate::backup::BackupManifest,
}

/// Where the target stands after a commit failed past its durable intent.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FailedCommitTarget {
    /// This commit's bytes replaced the target and the checkpoint is back.
    Restored,
    /// A checkpoint, ownership or readback failure prevents proof of recovery.
    RecoveryFailed { rollback_error: String },
    /// The target still holds the pre-commit checkpoint.
    Untouched,
    /// A dispatched replacement may have displaced a foreign generation.
    ReplacementUnverified,
    /// The target is neither provably this commit's nor the checkpoint.
    Unproven,
}

impl FailedCommitTarget {
    /// The outcome, message and bytes an unresolved reader can test the target
    /// against: a kept generation names this commit's digest so settling can
    /// prove it, and a restored or untouched target owns nothing of this commit.
    fn record(&self, error: &str, owned_sha256: &str) -> (ReceiptOutcome, String, Option<String>) {
        match self {
            Self::Restored => (
                ReceiptOutcome::Uncertain,
                format!("{error}; checkpoint restored"),
                None,
            ),
            Self::RecoveryFailed { rollback_error } => (
                ReceiptOutcome::Uncertain,
                format!("{error}; {ROLLBACK_FAILURE} {rollback_error}"),
                Some(owned_sha256.to_string()),
            ),
            Self::Untouched => (
                ReceiptOutcome::NotCommitted,
                format!(
                    "{error}; no restore was performed: the target still holds its \
                     pre-commit checkpoint"
                ),
                None,
            ),
            Self::ReplacementUnverified => (
                ReceiptOutcome::Uncertain,
                error.to_string(),
                Some(owned_sha256.to_string()),
            ),
            Self::Unproven => (
                ReceiptOutcome::Uncertain,
                format!(
                    "{error}; rollback skipped: the file on disk is not provably this \
                     commit's bytes, so it was left untouched and no restore was performed"
                ),
                Some(owned_sha256.to_string()),
            ),
        }
    }
}

/// A main write always has a reviewed transform and a plaintext identity.
struct PreparedBytes {
    container: Vec<u8>,
    plaintext_sha256: String,
}

fn missing_product() -> SaveReadError {
    SaveReadError::TamperedRecord {
        kind: "plan",
        message: "WriteMain requires a product transform".to_string(),
    }
}

/// The new checkpoint holding target generation B for rollback.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RollbackCheckpointId(String);

/// One role in the rollback checkpoint, including a previously missing role.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RollbackRoleIdentity {
    role: SaveRole,
    target: PathBuf,
    existed: bool,
    length: u64,
    sha256: String,
    checkpoint_file: Option<PathBuf>,
}

/// Typed rollback state, never interchangeable with the selected source A.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RestoreRollbackCheckpoint {
    id: RollbackCheckpointId,
    roles: Vec<RollbackRoleIdentity>,
}

/// A stage is owned only after exclusive creation. A successful rename ends
/// ownership of the sibling name, even if a later readback fails.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StageState {
    Staged,
    Renamed,
}

/// One outstanding replacement per operation. This companion of the pending
/// receipt survives a crash between ReplaceFileW and displaced-byte verification.
/// A role and sibling name identify the recovery file without storing user paths.
#[derive(Debug, Serialize, Deserialize)]
struct ReplacementIntent {
    role: SaveRole,
    displaced_backup: String,
    expected_prior_sha256: Option<String>,
    staged_sha256: String,
}

impl ReplacementIntent {
    fn warning(&self) -> String {
        format!(
            "Unverified save replacement. Inspect {} beside the {} file before acknowledging recovery",
            self.displaced_backup, self.role.label()
        )
    }
}

#[cfg(all(test, windows))]
type BeforePublication = Box<dyn FnMut(&Path, &Path)>;

#[cfg(all(test, windows))]
thread_local! {
    static BEFORE_PUBLICATION: std::cell::RefCell<Option<BeforePublication>> = const { std::cell::RefCell::new(None) };
}

struct SaveStage {
    #[cfg(windows)]
    identity: fs::File,
    role: SaveRole,
    target: PathBuf,
    path: PathBuf,
    size: u64,
    sha256: String,
    state: StageState,
}

impl SaveStage {
    fn create(
        role: SaveRole,
        target: &Path,
        operation_id: &str,
        purpose: &'static str,
        bytes: &[u8],
        sha256: &str,
    ) -> Result<Self, SaveReadError> {
        let name = file_name(target)?;
        let path = target.with_file_name(format!(
            "{name}.scroll-generator-{purpose}-{operation_id}.tmp"
        ));
        let io_error = |error: std::io::Error| SaveReadError::Io {
            path: path.display().to_string(),
            message: error.to_string(),
        };
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.read(true).share_mode(0);
        }
        let handle = options.open(&path).map_err(io_error)?;
        #[cfg(windows)]
        let identity = windows_files::pin_stage(&path, &handle).map_err(io_error)?;
        let stage = Self {
            #[cfg(windows)]
            identity,
            role,
            target: target.to_path_buf(),
            path,
            size: bytes.len() as u64,
            sha256: sha256.to_owned(),
            state: StageState::Staged,
        };
        flush_bytes(handle, &stage.path, bytes)?;
        Ok(stage)
    }

    fn replace_if(
        &mut self,
        recovery: &Path,
        expected_prior: Option<&str>,
        check_owner: impl FnOnce() -> Result<(), SaveReadError>,
    ) -> Result<(), SaveReadError> {
        read_verified_bytes(self.role, &self.path, self.size, &self.sha256)?;
        #[cfg(not(windows))]
        {
            let _ = (recovery, expected_prior);
            check_owner()?;
            replace_durable(&self.path, &self.target)?;
            self.state = StageState::Renamed;
            Ok(())
        }
        #[cfg(windows)]
        {
            let intent = ReplacementIntent {
                role: self.role,
                displaced_backup: format!(".scroll-generator-displaced-{}.bak", entropy_id()),
                expected_prior_sha256: expected_prior.map(str::to_owned),
                staged_sha256: self.sha256.clone(),
            };
            let displaced = self.target.with_file_name(&intent.displaced_backup);
            let io_error = |error: std::io::Error| SaveReadError::Io {
                path: recovery.display().to_string(),
                message: error.to_string(),
            };
            let metadata = serde_json::to_vec(&intent).map_err(|error| io_error(error.into()))?;
            let marker = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(recovery)
                .map_err(io_error)?;
            flush_bytes(marker, recovery, &metadata)?;

            let ready = check_owner().and_then(|()| {
                #[cfg(test)]
                BEFORE_PUBLICATION.with_borrow_mut(|hook| {
                    if let Some(hook) = hook {
                        hook(&self.target, &self.path);
                    }
                });
                self.verify_stage_at(&self.path)?;
                if displaced.try_exists().map_err(io_error)?
                    || (expected_prior.is_none() && self.target.try_exists().map_err(io_error)?)
                {
                    return Err(SaveReadError::SaveChanged {
                        path: self.target.display().to_string(),
                    });
                }
                Ok(())
            });
            if let Err(error) = ready {
                fs::remove_file(recovery).map_err(io_error)?;
                return Err(error);
            }
            // Once dispatched, even an API error can leave the original at
            // the backup name. A surviving marker always fences byte settlement.
            let uncertain = |error: SaveReadError| SaveReadError::CommitUncertain {
                message: format!("{}. {error}", intent.warning()),
            };
            if let Some(prior) = expected_prior {
                windows_files::replace(&self.target, &self.path, &displaced)
                    .map_err(|error| uncertain(io_error(error)))?;
                self.state = StageState::Renamed;
                // Hold the actual displaced object exclusively from the first
                // byte through deletion. Never unlink a name after a hash check.
                let (handle, actual) =
                    Self::open_and_hash(self.role, &displaced, true).map_err(uncertain)?;
                if !actual.eq_ignore_ascii_case(prior) {
                    return Err(SaveReadError::CommitUncertain {
                        message: format!(
                            "External save preserved in {} beside the {} file (SHA-256 {actual}, expected {prior}). Review both generations before acknowledging recovery",
                            intent.displaced_backup, self.role.label()
                        ),
                    });
                }
                self.verify_stage_at(&self.target).map_err(uncertain)?;
                windows_files::delete_on_close(&handle)
                    .map_err(|error| uncertain(io_error(error)))?;
                drop(handle);
            } else {
                replace_durable(&self.path, &self.target).map_err(uncertain)?;
                self.state = StageState::Renamed;
                self.verify_stage_at(&self.target).map_err(uncertain)?;
            }
            fs::remove_file(recovery).map_err(|error| uncertain(io_error(error)))
        }
    }

    #[cfg(windows)]
    fn open_and_hash(
        role: SaveRole,
        path: &Path,
        delete: bool,
    ) -> Result<(fs::File, String), SaveReadError> {
        use sha2::{Digest, Sha256};
        let io_error = |error: std::io::Error| SaveReadError::Io {
            path: path.display().to_string(),
            message: error.to_string(),
        };
        let handle = windows_files::open_for_verification(path, delete).map_err(io_error)?;
        let length = handle.metadata().map_err(io_error)?.len();
        let hash = consume_save_bytes(
            role,
            path,
            &handle,
            length,
            None,
            |_| Sha256::new(),
            |hash, bytes| hash.update(bytes),
        )?;
        Ok((handle, format!("{:x}", hash.finalize())))
    }

    #[cfg(windows)]
    fn verify_stage_at(&self, path: &Path) -> Result<(), SaveReadError> {
        let (handle, actual) = Self::open_and_hash(self.role, path, false)?;
        if !windows_files::same_file(&self.identity, &handle).map_err(|error| {
            SaveReadError::Io {
                path: path.display().to_string(),
                message: error.to_string(),
            }
        })? {
            return Err(SaveReadError::SaveChanged {
                path: path.display().to_string(),
            });
        }
        if !actual.eq_ignore_ascii_case(&self.sha256) {
            return Err(SaveReadError::IntegrityMismatch {
                path: path.display().to_string(),
                expected: self.sha256.clone(),
                actual,
            });
        }
        Ok(())
    }
}

impl Drop for SaveStage {
    fn drop(&mut self) {
        if self.state != StageState::Staged {
            return;
        }
        #[cfg(windows)]
        {
            // A new object at our former stage name belongs to another writer.
            let Ok(file) = windows_files::open_for_verification(&self.path, true) else {
                return;
            };
            if matches!(windows_files::same_file(&self.identity, &file), Ok(true)) {
                let _ = windows_files::delete_on_close(&file);
            }
        }
        #[cfg(not(windows))]
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn read_verified_bytes(
    role: SaveRole,
    path: &Path,
    size: u64,
    expected_sha256: &str,
) -> Result<Vec<u8>, SaveReadError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| SaveReadError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    if !metadata.is_file() {
        return Err(SaveReadError::TamperedRecord {
            kind: "save file",
            message: format!("{} is not a regular file", path.display()),
        });
    }
    let bytes = read_save_bytes(role, path, Some(size))?;
    let actual = sha256_hex(&bytes);
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        return Err(SaveReadError::IntegrityMismatch {
            path: path.display().to_string(),
            expected: expected_sha256.to_owned(),
            actual,
        });
    }
    Ok(bytes)
}

struct RestoreJournalStatus<'a> {
    state: &'a str,
    installed_sha256: Option<&'a str>,
    committed: &'a [SaveRole],
    /// Roles whose replacement was dispatched but whose realized state is not
    /// yet recorded. A crash after the rename leaves the durable journal naming
    /// these roles, so a restart can classify them by re-reading the bytes.
    pending: &'a [SaveRole],
    rollback_errors: &'a [String],
}

/// The files a requested operation can mutate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteScope {
    MainOnly,
    AllRelated,
}

/// The shipped host has one write lane. Keep the final fence check and the
/// intent/target side effects in that same in-process responsibility domain.
static COMMIT_SERIALIZER: Mutex<()> = Mutex::new(());

#[cfg(windows)]
mod windows_files {
    use std::ffi::c_void;
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;

    const FILE_DISPOSITION_INFO: i32 = 4;
    const FILE_ID_INFO: i32 = 18;
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const DELETE: u32 = 0x0001_0000;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    const REPLACEFILE_IGNORE_MERGE_ERRORS: u32 = 2;
    const REPLACEFILE_IGNORE_ACL_ERRORS: u32 = 4;

    #[repr(C)]
    struct Disposition {
        delete_file: u8,
    }

    #[repr(C)]
    #[derive(Default, PartialEq, Eq)]
    struct FileId {
        volume_serial_number: u64,
        file_id: [u8; 16],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetFileInformationByHandle(
            handle: *mut c_void,
            class: i32,
            data: *const c_void,
            size: u32,
        ) -> i32;
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            data: *mut c_void,
            size: u32,
        ) -> i32;
        fn ReplaceFileW(
            target: *const u16,
            stage: *const u16,
            backup: *const u16,
            flags: u32,
            exclude: *const c_void,
            reserved: *const c_void,
        ) -> i32;
    }

    fn checked(result: i32) -> io::Result<()> {
        if result == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub(super) fn delete_on_close(file: &File) -> io::Result<()> {
        let disposition = Disposition { delete_file: 1 };
        // SAFETY: the open handle has DELETE access. FileDispositionInfo is
        // a single Win32 BOOLEAN and the input lives through the call.
        checked(unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FILE_DISPOSITION_INFO,
                std::ptr::from_ref(&disposition).cast(),
                std::mem::size_of::<Disposition>() as u32,
            )
        })
    }

    pub(super) fn open_lock(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .access_mode(GENERIC_WRITE | DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(0)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(path)
    }

    pub(super) fn is_regular(metadata: &std::fs::Metadata) -> bool {
        metadata.is_file() && metadata.file_attributes() & ATTRIBUTE_REPARSE_POINT == 0
    }

    fn identity(file: &File) -> io::Result<FileId> {
        let mut id = FileId::default();
        // SAFETY: FILE_ID_INFO consists of a volume serial and a 128-bit ID.
        // The handle and the precisely sized writable buffer outlive the call.
        checked(unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FILE_ID_INFO,
                std::ptr::from_mut(&mut id).cast(),
                std::mem::size_of::<FileId>() as u32,
            )
        })?;
        Ok(id)
    }

    pub(super) fn same_file(left: &File, right: &File) -> io::Result<bool> {
        Ok(identity(left)? == identity(right)?)
    }

    // ReplaceFileW must open the stage without sharing data access. Keep an
    // attribute-only handle alive across publication so its file ID cannot be
    // recycled, then compare it with the opened destination on readback.
    pub(super) fn pin_stage(path: &Path, created: &File) -> io::Result<File> {
        let pin = OpenOptions::new()
            .read(true)
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(path)?;
        if !same_file(created, &pin)? {
            return Err(io::Error::other(
                "The staged save changed identity during creation",
            ));
        }
        Ok(pin)
    }

    pub(super) fn open_for_verification(path: &Path, delete: bool) -> io::Result<File> {
        let access = if delete {
            GENERIC_READ | DELETE
        } else {
            GENERIC_READ
        };
        let handle = OpenOptions::new()
            .read(true)
            .access_mode(access)
            .share_mode(0)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(path)?;
        if !is_regular(&handle.metadata()?) {
            return Err(io::Error::other("Expected a regular save file"));
        }
        Ok(handle)
    }

    pub(super) fn replace(target: &Path, stage: &Path, backup: &Path) -> io::Result<()> {
        fn wide(path: &Path) -> io::Result<Vec<u16>> {
            let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
            if name.contains(&0) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "NUL in save path",
                ));
            }
            name.push(0);
            Ok(name)
        }
        let target = wide(target)?;
        let stage = wide(stage)?;
        let backup = wide(backup)?;
        // SAFETY: all three NUL-terminated UTF-16 buffers remain live. Both
        // reserved arguments are null. Never retry a failed replace by rename.
        checked(unsafe {
            ReplaceFileW(
                target.as_ptr(),
                stage.as_ptr(),
                backup.as_ptr(),
                REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS,
                std::ptr::null(),
                std::ptr::null(),
            )
        })
    }
}

/// Cooperating hosts may use different state roots. Lock at the save itself,
/// without opening any game file for writing. The OS releases the handle on
/// process death. External writers still require a final generation check.
fn lock_save_directory(save_path: &Path) -> Result<fs::File, SaveReadError> {
    let directory = save_path
        .parent()
        .ok_or_else(|| SaveReadError::SaveChanged {
            path: save_path.display().to_string(),
        })?;
    let refused = |error: std::io::Error| {
        let advice = if matches!(
            error.kind(),
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::WouldBlock
        ) || (cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33 | 303)))
        {
            "Save directory lock is busy or inaccessible. Close the other writer or check folder permissions and retry"
        } else {
            "Could not acquire the exclusive save directory lock"
        };
        SaveReadError::Io {
            path: directory.display().to_string(),
            message: format!("{advice}: {error}"),
        }
    };
    let lock_path = directory.join(".scroll-generator.lock");
    if fs::symlink_metadata(&lock_path).is_ok_and(|meta| !meta.is_file()) {
        return Err(SaveReadError::TamperedRecord {
            kind: "save directory lock",
            message: "Inspect .scroll-generator.lock before retrying. A regular file is required"
                .to_string(),
        });
    }
    #[cfg(windows)]
    {
        let handle = windows_files::open_lock(&lock_path).map_err(refused)?;
        let metadata = handle.metadata().map_err(refused)?;
        if !windows_files::is_regular(&metadata) || metadata.len() != 0 {
            return Err(SaveReadError::TamperedRecord {
                kind: "save directory lock",
                message: "Unexpected .scroll-generator.lock preserved. Inspect and move the file before retrying".to_string(),
            });
        }
        windows_files::delete_on_close(&handle).map_err(refused)?;
        Ok(handle)
    }
    #[cfg(not(windows))]
    {
        // Lock the directory inode itself. Unlinking a separate lock file on
        // Unix can split contenders between the old inode and a new one.
        let handle = fs::File::open(directory).map_err(refused)?;
        handle.try_lock().map_err(|error| refused(error.into()))?;
        Ok(handle)
    }
}

/// One role of an unresolved operation, compared with the bytes on disk.
///
/// `state` is `A_source` when the target holds the generation this operation
/// installs, `B_checkpoint` when it still holds the pre-operation generation the
/// checkpoint recorded, `external_C` when it holds neither, `missing` when the
/// role has no file, and `unknown` when the operation did not record enough
/// identity to decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetRoleState {
    pub role: String,
    pub target_path: String,
    pub state: RoleGeneration,
    pub current_sha256: Option<String>,
    pub source_sha256: Option<String>,
    pub checkpoint_sha256: Option<String>,
    pub replacement_started: bool,
}

/// Which generation one role's file holds, against the operation's own records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoleGeneration {
    #[serde(rename = "A_source")]
    Source,
    #[serde(rename = "B_checkpoint")]
    Checkpoint,
    #[serde(rename = "external_C")]
    External,
    #[serde(rename = "missing")]
    Missing,
    #[serde(rename = "unknown")]
    Unknown,
}

impl RoleGeneration {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Source => "A_source",
            Self::Checkpoint => "B_checkpoint",
            Self::External => "external_C",
            Self::Missing => "missing",
            Self::Unknown => "unknown",
        }
    }
}

/// An unresolved operation that fences one save from a new write plan.
///
/// `target_identified` is `false` when the operation's checkpoint bundle and
/// restore journal could not tie it to an account/slot or to a target path; such
/// an operation is treated as possibly owning the queried save, because an
/// unidentifiable claim must never be answered by allowing a second write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetFence {
    pub operation_id: String,
    pub kind: String,
    pub outcome: ReceiptOutcome,
    pub backup_id: Option<String>,
    pub account_id: Option<u64>,
    pub save_slot_index: Option<u8>,
    pub target_identified: bool,
    pub roles: Vec<TargetRoleState>,
}

impl TargetFence {
    /// The compact per-role classification carried in a refusal message.
    pub fn role_summary(&self) -> String {
        self.roles
            .iter()
            .map(|role| format!("{}={}", role.role, role.state.label()))
            .collect::<Vec<String>>()
            .join(", ")
    }
}

/// The lowercase SHA-256 of one file, or `None` when it does not exist.
pub(crate) fn read_digest_if_present(
    role: SaveRole,
    path: &Path,
) -> Result<Option<String>, SaveReadError> {
    let observed = fingerprint(role, path)?;
    Ok(observed.exists.then_some(observed.sha256))
}
fn path_identity(path: &Path) -> String {
    fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase()
}

fn paths_overlap(left: &[PathBuf], right: &[PathBuf]) -> bool {
    let right = right
        .iter()
        .map(|path| path_identity(path))
        .collect::<Vec<_>>();
    left.iter()
        .map(|path| path_identity(path))
        .any(|path| right.contains(&path))
}

/// Classify one role by the bytes on disk against the operation's two generations.
fn classify_role_state(
    current: Option<&str>,
    source: Option<&str>,
    checkpoint: Option<&str>,
) -> RoleGeneration {
    let Some(current) = current else {
        return RoleGeneration::Missing;
    };
    let equals = |digest: &str| digest.eq_ignore_ascii_case(current);
    if source.is_some_and(equals) {
        return RoleGeneration::Source;
    }
    if checkpoint.is_some_and(equals) {
        return RoleGeneration::Checkpoint;
    }
    if source.is_none() && checkpoint.is_none() {
        return RoleGeneration::Unknown;
    }
    RoleGeneration::External
}

/// A guarded save-transaction host rooted at one state directory.
pub struct SaveTransactionHost {
    state_root: PathBuf,
    backup_root: PathBuf,
    quiescence_interval: Duration,
    faults: TransactionFaults,
    crash_hook: CrashHook,
}

impl SaveTransactionHost {
    /// Create a host whose backups and journals live under `state_root`.
    pub fn new(state_root: &Path) -> Self {
        Self {
            state_root: state_root.to_path_buf(),
            backup_root: state_root.join("backups"),
            quiescence_interval: Duration::from_millis(SAVE_QUIESCENCE_MILLIS),
            faults: TransactionFaults::default(),
            crash_hook: CrashHook::None,
        }
    }

    /// Create a host with a caller-supplied fault set for the fault gate.
    pub fn with_faults(state_root: &Path, faults: TransactionFaults) -> Self {
        Self {
            state_root: state_root.to_path_buf(),
            backup_root: state_root.join("backups"),
            quiescence_interval: Duration::ZERO,
            faults,
            crash_hook: CrashHook::None,
        }
    }

    /// Arm a deterministic process cut for the crash harness.
    ///
    /// The shipped default is [`CrashHook::None`]; this is the only way to ask a
    /// host to terminate inside the restore loop instead of recovering.
    pub fn with_crash_hook(mut self, hook: CrashHook) -> Self {
        self.crash_hook = hook;
        self
    }

    /// Keep this host's journals private but read and write backup bundles in a
    /// different root.
    ///
    /// The protected host's canonical backup root is
    /// `<state_root>/backups` — the same public directory the shipped host
    /// keeps, so bundles a user already has are discovered and restored in
    /// place. The transaction's own plans and receipts stay under the private
    /// root so they cannot collide with the protected ledger.
    pub fn with_backup_root(mut self, backup_root: PathBuf) -> Self {
        self.backup_root = backup_root;
        self
    }

    /// The fault set this host consults.
    pub fn faults(&self) -> &TransactionFaults {
        &self.faults
    }

    /// Disable the quiescence delay.
    ///
    /// The delay is skipped, never the comparison: the two fingerprint passes
    /// still have to agree. The fault gate uses this to stay fast.
    pub fn without_quiescence_delay(mut self) -> Self {
        self.quiescence_interval = Duration::ZERO;
        self
    }

    /// The active quiescence window.
    pub const fn quiescence_interval(&self) -> Duration {
        self.quiescence_interval
    }

    /// Require a different quiet window than the shipped default.
    ///
    /// The window has one source of truth in the shipped tool
    /// (`SAVE_QUIESCENCE_SECONDS`); a caller may widen it (a deterministic
    /// external-writer probe) or shrink it to zero, but the two-pass comparison
    /// is not optional.
    pub fn with_quiescence_interval(mut self, interval: Duration) -> Self {
        self.quiescence_interval = interval;
        self
    }

    fn receipt_dir(&self) -> PathBuf {
        self.state_root.join("v2-operations")
    }

    fn replacement_path(&self, operation_id: &str) -> PathBuf {
        self.receipt_dir()
            .join(format!("{operation_id}.replacement"))
    }

    /// An outstanding marker is proof that the replacement was never fully
    /// verified. Reading the target alone cannot settle a displaced generation.
    fn replacement_intent(
        &self,
        operation_id: &str,
    ) -> Result<Option<ReplacementIntent>, SaveReadError> {
        let path = self.replacement_path(operation_id);
        let file = match fs::File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(SaveReadError::Io {
                    path: path.display().to_string(),
                    message: error.to_string(),
                })
            }
        };
        let invalid = || SaveReadError::TamperedRecord {
            kind: "save replacement",
            message: "Invalid replacement record. Inspect the displaced backup".to_string(),
        };
        use std::io::Read;
        let mut bytes = Vec::new();
        file.take(1025)
            .read_to_end(&mut bytes)
            .map_err(|error| SaveReadError::Io {
                path: path.display().to_string(),
                message: error.to_string(),
            })?;
        if bytes.len() > 1024 {
            return Err(invalid());
        }
        let intent: ReplacementIntent = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        if !intent
            .displaced_backup
            .strip_prefix(".scroll-generator-displaced-")
            .and_then(|name| name.strip_suffix(".bak"))
            .is_some_and(is_operation_id)
            || !is_sha256(&intent.staged_sha256)
            || intent
                .expected_prior_sha256
                .as_deref()
                .is_some_and(|digest| !is_sha256(digest))
        {
            return Err(invalid());
        }
        Ok(Some(intent))
    }

    fn plan_dir(&self) -> PathBuf {
        self.state_root.join("v2-plans")
    }

    /// The backup directory a plan or restore will use.
    pub fn backup_dir(&self, backup_id: &str) -> PathBuf {
        self.backup_root.join(backup_id)
    }

    /// The root that holds backup bundles for this host.
    pub fn backup_root(&self) -> &Path {
        &self.backup_root
    }

    /// Read one recorded receipt, if the operation id exists.
    pub fn receipt(&self, operation_id: &str) -> Result<Option<OperationReceipt>, SaveReadError> {
        let path = self.receipt_dir().join(format!("{operation_id}.json"));
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<OperationReceipt>(&text)
                .map(|mut receipt| {
                    // Older ledgers put the pending candidate in installed_sha256,
                    // including after source proof or acknowledgement.
                    if receipt.outcome != ReceiptOutcome::Committed {
                        let legacy = receipt.installed_sha256.take();
                        if receipt.candidate_sha256.is_none() {
                            receipt.candidate_sha256 = legacy;
                        }
                    }
                    Some(receipt)
                })
                .map_err(|error| SaveReadError::Io {
                    path: path.display().to_string(),
                    message: error.to_string(),
                }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(SaveReadError::Io {
                path: path.display().to_string(),
                message: error.to_string(),
            }),
        }
    }

    /// Read every recorded receipt, newest name order, validating each one.
    ///
    /// Mirrors `SaveApplication.operations`: a receipt that fails validation is
    /// skipped rather than returned, so an untrusted ledger file cannot surface
    /// as an operation.
    pub fn operations(&self) -> Result<Vec<OperationReceipt>, SaveReadError> {
        let names = self.receipt_operation_ids()?;
        let mut receipts = Vec::with_capacity(names.len());
        for name in names {
            if let Ok(Some(receipt)) = self.receipt(&name) {
                if validate_receipt(&receipt).is_ok() {
                    receipts.push(receipt);
                }
            }
        }
        Ok(receipts)
    }

    fn receipt_operation_ids(&self) -> Result<Vec<String>, SaveReadError> {
        let directory = self.receipt_dir();
        if !directory.is_dir() {
            return Ok(Vec::new());
        }
        let mut names: Vec<String> = Vec::new();
        for entry in fs::read_dir(&directory).map_err(|error| SaveReadError::Io {
            path: directory.display().to_string(),
            message: error.to_string(),
        })? {
            let entry = entry.map_err(|error| SaveReadError::Io {
                path: directory.display().to_string(),
                message: error.to_string(),
            })?;
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(stem) = name.strip_suffix(".json") {
                if is_operation_id(stem) {
                    names.push(stem.to_string());
                }
            }
        }
        names.sort();
        names.reverse();
        Ok(names)
    }

    /// Read the operation ledger for a write-safety decision.
    ///
    /// The user-facing list deliberately skips malformed records. A safety
    /// fence cannot reuse that policy: a valid operation filename whose bytes
    /// are unreadable or invalid is an unknown claim, so the next write must
    /// fail closed instead of treating it as absent.
    fn authoritative_receipts(&self) -> Result<Vec<OperationReceipt>, SaveReadError> {
        let names = self.receipt_operation_ids()?;
        let mut receipts = Vec::with_capacity(names.len());
        for name in names {
            let receipt = self.receipt(&name)?.ok_or_else(|| SaveReadError::Io {
                path: self
                    .receipt_dir()
                    .join(format!("{name}.json"))
                    .display()
                    .to_string(),
                message: "authoritative operation record disappeared while it was read".to_string(),
            })?;
            validate_receipt(&receipt)?;
            receipts.push(receipt);
        }
        Ok(receipts)
    }

    /// Reconcile a receipt whose outcome could not be proven.
    ///
    /// Mirrors `SaveApplication.operation`: a receipt still marked `pending`
    /// means a previous process ended before recording the outcome, so it is
    /// reported as `unknown` with the same warning and never replayed.
    pub fn reconcile(&self, operation_id: &str) -> Result<Option<OperationReceipt>, SaveReadError> {
        let Some(mut receipt) = self.receipt(operation_id)? else {
            return Ok(None);
        };
        validate_receipt(&receipt)?;
        if receipt.outcome == ReceiptOutcome::Pending {
            if let Some(intent) = self.replacement_intent(operation_id)? {
                receipt.message = Some(intent.warning());
                return Ok(Some(receipt));
            }
            receipt.message = Some(
                "Previous process ended before recording the outcome; inspect backups and \
                 the current save before further writes"
                    .to_string(),
            );
        }
        Ok(Some(receipt))
    }

    /// Settle one unresolved operation on `save_path` from the bytes on disk.
    ///
    /// An interrupted process leaves a `pending` or `uncertain` receipt that
    /// fences every later write to its save. The current bytes can still prove
    /// the outcome: a write whose target holds exactly the bytes it prepared
    /// committed, and one whose target holds its pre-write generation (the
    /// reviewed source or its checkpoint) never landed; a restore is proven only
    /// when every role agrees. Without proof the receipt stays unresolved,
    /// unless `acknowledge` records that the user reviewed the save and accepts
    /// its current contents. That is terminal for this operation only and keeps
    /// the receipt's original evidence. `None` means there is no core receipt.
    pub fn settle_unresolved(
        &self,
        operation_id: &str,
        save_path: &Path,
        reviewed_source_sha256: Option<&str>,
        acknowledge: bool,
    ) -> Result<Option<OperationReceipt>, SaveReadError> {
        // No commit may be in flight while its receipt is being settled.
        let _commit_guard = COMMIT_SERIALIZER.lock().map_err(|_| SaveReadError::Io {
            path: self.state_root.display().to_string(),
            message: "the save commit serializer is poisoned".to_string(),
        })?;
        let _directory_lock = lock_save_directory(save_path)?;
        let Some(mut receipt) = self.receipt(operation_id)? else {
            return Ok(None);
        };
        validate_receipt(&receipt)?;
        if !receipt.outcome.is_unresolved() {
            return Ok(Some(receipt));
        }
        let requested = [save_path.to_path_buf()];
        let Some(fence) = self.classify_unresolved_operation(&receipt, &requested)? else {
            // Provably about another save: it does not fence this one.
            return Ok(Some(receipt));
        };
        let current = read_digest_if_present(SaveRole::Main, save_path)?;
        let same = |digest: Option<&str>| matches!((digest, current.as_deref()), (Some(left), Some(right)) if left.eq_ignore_ascii_case(right));
        let replacement = self.replacement_intent(operation_id)?;
        let proof = if let Some(intent) = &replacement {
            if receipt.message.is_none() {
                receipt.message = Some(intent.warning());
            }
            None
        } else if receipt.kind == PlanKind::Restore.label() {
            if !fence.roles.is_empty()
                && fence
                    .roles
                    .iter()
                    .all(|role| role.state == RoleGeneration::Source)
            {
                Some(ReceiptOutcome::Committed)
            } else if !fence.roles.is_empty()
                && fence
                    .roles
                    .iter()
                    .all(|role| role.state == RoleGeneration::Checkpoint)
            {
                Some(ReceiptOutcome::NotCommitted)
            } else {
                None
            }
        } else {
            let checkpoint = fence
                .roles
                .iter()
                .find(|role| role.role == SaveRole::Main.label())
                .and_then(|role| role.checkpoint_sha256.as_deref());
            if same(receipt.candidate_sha256.as_deref()) {
                Some(ReceiptOutcome::Committed)
            } else if same(reviewed_source_sha256.or(checkpoint)) {
                // A mutable manifest must not override the reviewed preimage.
                Some(ReceiptOutcome::NotCommitted)
            } else {
                None
            }
        };
        let evidence = format!(
            "current save {}; roles: {}",
            current.as_deref().unwrap_or("missing"),
            fence.role_summary()
        );
        match proof {
            Some(outcome) => {
                // A proven output does not repair an unusable checkpoint.
                // Preserve the original recovery fault across settlement.
                if receipt
                    .message
                    .as_deref()
                    .is_none_or(|message| !message.contains(ROLLBACK_FAILURE))
                {
                    receipt.message = Some(format!(
                        "{SETTLED_FROM_BYTES}: the save holds this operation's {} generation ({evidence})",
                        if outcome == ReceiptOutcome::Committed {
                            "output"
                        } else {
                            "pre-write"
                        }
                    ));
                }
                receipt.installed_sha256 = if outcome == ReceiptOutcome::Committed {
                    current
                } else {
                    None
                };
                receipt.outcome = outcome;
            }
            None if acknowledge => {
                let mut message = format!(
                    "The outcome could not be proven from the bytes on disk ({evidence}); the \
                     user reviewed the save and accepted its current contents"
                );
                if let Some(intent) = replacement {
                    let preserved = receipt
                        .message
                        .as_deref()
                        .filter(|text| text.contains(&intent.displaced_backup));
                    message.push_str(". ");
                    message.push_str(preserved.unwrap_or(&intent.displaced_backup));
                }
                receipt.message = Some(message);
                receipt.outcome = ReceiptOutcome::Acknowledged;
            }
            None => return Ok(Some(receipt)),
        }
        self.write_receipt(&receipt)?;
        Ok(Some(receipt))
    }

    /// Record that the outer ledger durably holds this operation's commit.
    ///
    /// A commit whose two terminal core writes failed leaves its `pending` intent
    /// behind while the outer ledger says the bytes landed. The game may rewrite
    /// the save afterwards, so the bytes cannot prove it later; the outer record
    /// can, and it releases the fence. Anything but `pending` is left alone.
    pub fn record_outer_commit(
        &self,
        operation_id: &str,
    ) -> Result<Option<OperationReceipt>, SaveReadError> {
        let _commit_guard = COMMIT_SERIALIZER.lock().map_err(|_| SaveReadError::Io {
            path: self.state_root.display().to_string(),
            message: "the save commit serializer is poisoned".to_string(),
        })?;
        let Some(mut receipt) = self.receipt(operation_id)? else {
            return Ok(None);
        };
        validate_receipt(&receipt)?;
        if receipt.outcome != ReceiptOutcome::Pending
            || self.replacement_intent(operation_id)?.is_some()
        {
            return Ok(Some(receipt));
        }
        receipt.installed_sha256 = receipt.candidate_sha256.clone();
        receipt.outcome = ReceiptOutcome::Committed;
        receipt.message = Some(
            "The commit landed but its core record could not be written; settled from the \
             durable outer record"
                .to_string(),
        );
        self.write_receipt(&receipt)?;
        Ok(Some(receipt))
    }

    /// Every unresolved operation that may have written `save_path`.
    ///
    /// A `pending` or `uncertain` receipt means an earlier process claimed a
    /// write and never recorded a terminal outcome. The receipt alone does not
    /// name the save, so the operation's restore journal (when it has one) and
    /// its checkpoint bundle are re-read: they tie the operation to one
    /// account/slot and classify each role against the bytes on disk.
    pub fn unresolved_target_operations(
        &self,
        save_path: &Path,
    ) -> Result<Vec<TargetFence>, SaveReadError> {
        self.unresolved_target_operations_for_scope(save_path, WriteScope::MainOnly)
    }

    fn unresolved_target_operations_for_scope(
        &self,
        save_path: &Path,
        scope: WriteScope,
    ) -> Result<Vec<TargetFence>, SaveReadError> {
        let requested_paths = match scope {
            WriteScope::MainOnly => vec![save_path.to_path_buf()],
            WriteScope::AllRelated => related_save_paths(save_path)
                .into_iter()
                .map(|(_, path)| path)
                .collect(),
        };
        let mut fences = Vec::new();
        for receipt in self.authoritative_receipts()? {
            if !receipt.outcome.is_unresolved() {
                continue;
            }
            if let Some(fence) = self.classify_unresolved_operation(&receipt, &requested_paths)? {
                fences.push(fence);
            }
        }
        Ok(fences)
    }

    /// The one unresolved operation that fences `save_path`, if any.
    pub fn unresolved_target_operation(
        &self,
        save_path: &Path,
    ) -> Result<Option<TargetFence>, SaveReadError> {
        Ok(self
            .unresolved_target_operations(save_path)?
            .into_iter()
            .next())
    }

    fn unresolved_target_operation_for_scope(
        &self,
        save_path: &Path,
        scope: WriteScope,
    ) -> Result<Option<TargetFence>, SaveReadError> {
        Ok(self
            .unresolved_target_operations_for_scope(save_path, scope)?
            .into_iter()
            .next())
    }

    /// Classify one unresolved receipt against the queried save.
    ///
    /// `None` means the operation is provably about a different target, so it
    /// cannot fence this save. An operation whose target cannot be identified at
    /// all is returned with `target_identified = false`, because an unknown
    /// claim must never be answered by allowing a second write.
    fn classify_unresolved_operation(
        &self,
        receipt: &OperationReceipt,
        requested_paths: &[PathBuf],
    ) -> Result<Option<TargetFence>, SaveReadError> {
        let journal = self.restore_journal_for_operation(&receipt.operation_id)?;
        let receipt_manifest = match receipt.backup_id.as_deref() {
            Some(backup_id) if is_safe_component(backup_id) => {
                self.read_manifest_if_present(backup_id)?
            }
            _ => None,
        };
        let mut roles: Vec<TargetRoleState> = Vec::new();
        let mut operation_account = None;
        let mut operation_slot = None;
        let mut write_paths: Vec<PathBuf> = Vec::new();

        if let Some(journal) = journal.as_ref() {
            operation_account = journal.get("steam_account_id").and_then(Value::as_u64);
            operation_slot = journal
                .get("save_slot_index")
                .and_then(Value::as_u64)
                .map(|value| value as u8);
            for entry in journal
                .get("role_results")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(target_path) = entry.get("target_path").and_then(Value::as_str) else {
                    continue;
                };
                write_paths.push(PathBuf::from(target_path));
                roles.push(TargetRoleState {
                    role: entry
                        .get("role")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_string(),
                    target_path: target_path.to_string(),
                    state: RoleGeneration::Unknown,
                    current_sha256: None,
                    source_sha256: entry
                        .get("source_sha256")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    checkpoint_sha256: entry
                        .get("target_before_sha256")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    replacement_started: entry
                        .get("replacement_started")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                });
            }
        } else if receipt.kind == PlanKind::Restore.label() {
            // A restore receipt's `backup_id` is source A, never checkpoint B.
            // If the journal is unavailable, join A to the separately discovered
            // pre-restore checkpoint rather than relabelling A as the target's
            // former generation.
            let checkpoint =
                self.restore_checkpoint_manifest_for_operation(&receipt.operation_id)?;
            if let Some(checkpoint) = checkpoint.as_ref() {
                operation_account = Some(checkpoint.steam_account_id);
                operation_slot = Some(checkpoint.save_slot_index);
                for file in &checkpoint.backup_files {
                    if file.source_path.is_empty() {
                        continue;
                    }
                    let source_sha256 = receipt_manifest.as_ref().and_then(|source| {
                        source
                            .backup_files
                            .iter()
                            .find(|entry| entry.source_role == file.source_role)
                            .map(|entry| entry.sha256.to_ascii_lowercase())
                    });
                    // A role the readable source bundle does not hold was never a
                    // restore target; it keeps the checkpoint generation.
                    if receipt_manifest.is_some() && source_sha256.is_none() {
                        continue;
                    }
                    write_paths.push(PathBuf::from(&file.source_path));
                    roles.push(TargetRoleState {
                        role: file.source_role.clone(),
                        target_path: file.source_path.clone(),
                        state: RoleGeneration::Unknown,
                        current_sha256: None,
                        source_sha256,
                        checkpoint_sha256: Some(file.sha256.to_ascii_lowercase()),
                        replacement_started: false,
                    });
                }
            }
        } else if let Some(manifest) = receipt_manifest.as_ref() {
            operation_account = Some(manifest.steam_account_id);
            operation_slot = Some(manifest.save_slot_index);
            for file in &manifest.backup_files {
                if file.source_path.is_empty() {
                    continue;
                }
                let is_main = file.source_role == SaveRole::Main.label();
                if is_main {
                    write_paths.push(PathBuf::from(&file.source_path));
                }
                roles.push(TargetRoleState {
                    role: file.source_role.clone(),
                    target_path: file.source_path.clone(),
                    state: RoleGeneration::Unknown,
                    current_sha256: None,
                    // A write installs only the main save, so only that role has
                    // a source generation distinct from its checkpoint.
                    source_sha256: is_main.then(|| receipt.candidate_sha256.clone()).flatten(),
                    checkpoint_sha256: Some(file.sha256.to_ascii_lowercase()),
                    replacement_started: false,
                });
            }
        }

        let matches_target = paths_overlap(&write_paths, requested_paths);
        let identified =
            operation_account.is_some() && operation_slot.is_some() && !write_paths.is_empty();
        if identified && !matches_target {
            return Ok(None);
        }

        for role in roles.iter_mut() {
            let save_role =
                SaveRole::from_label(&role.role).ok_or_else(|| SaveReadError::TamperedRecord {
                    kind: "restore journal",
                    message: format!("unknown save role {}", role.role),
                })?;
            let current = read_digest_if_present(save_role, Path::new(&role.target_path))?;
            role.state = classify_role_state(
                current.as_deref(),
                role.source_sha256.as_deref(),
                role.checkpoint_sha256.as_deref(),
            );
            role.current_sha256 = current;
        }
        Ok(Some(TargetFence {
            operation_id: receipt.operation_id.clone(),
            kind: receipt.kind.clone(),
            outcome: receipt.outcome,
            backup_id: receipt.backup_id.clone(),
            account_id: operation_account,
            save_slot_index: operation_slot,
            target_identified: identified,
            roles,
        }))
    }

    /// The restore journal one unresolved operation wrote, if it wrote one.
    ///
    /// The checkpoint directory is named `<timestamp>-<operation_id>`, so the
    /// bundle root is scanned once and each journal must name this operation
    /// before it is trusted.
    fn restore_journal_for_operation(
        &self,
        operation_id: &str,
    ) -> Result<Option<Value>, SaveReadError> {
        let root = &self.backup_root;
        if !root.is_dir() {
            return Ok(None);
        }
        let entries = fs::read_dir(root).map_err(|error| SaveReadError::Io {
            path: root.display().to_string(),
            message: error.to_string(),
        })?;
        for entry in entries {
            let entry = entry.map_err(|error| SaveReadError::Io {
                path: root.display().to_string(),
                message: error.to_string(),
            })?;
            let path = entry.path().join("restore-journal.json");
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(journal) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if journal.get("operation_id").and_then(Value::as_str) == Some(operation_id) {
                return Ok(Some(journal));
            }
        }
        Ok(None)
    }

    /// Read one checkpoint bundle's manifest when it is present and readable.
    fn read_manifest_if_present(
        &self,
        backup_id: &str,
    ) -> Result<Option<crate::backup::BackupManifest>, SaveReadError> {
        let path = self.backup_dir(backup_id).join("backup-manifest.json");
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Ok(None),
        };
        Ok(serde_json::from_str::<crate::backup::BackupManifest>(&text).ok())
    }

    /// Find the rollback checkpoint B for one restore operation.
    fn restore_checkpoint_manifest_for_operation(
        &self,
        operation_id: &str,
    ) -> Result<Option<crate::backup::BackupManifest>, SaveReadError> {
        if !self.backup_root.is_dir() {
            return Ok(None);
        }
        let suffix = format!("-{operation_id}");
        let mut found = None;
        for entry in fs::read_dir(&self.backup_root).map_err(|error| SaveReadError::Io {
            path: self.backup_root.display().to_string(),
            message: error.to_string(),
        })? {
            let entry = entry.map_err(|error| SaveReadError::Io {
                path: self.backup_root.display().to_string(),
                message: error.to_string(),
            })?;
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(&suffix) {
                continue;
            }
            let path = entry.path().join("backup-manifest.json");
            let text = fs::read_to_string(&path).map_err(|error| SaveReadError::Io {
                path: path.display().to_string(),
                message: error.to_string(),
            })?;
            let manifest: crate::backup::BackupManifest =
                serde_json::from_str(&text).map_err(|error| SaveReadError::TamperedRecord {
                    kind: "restore checkpoint manifest",
                    message: error.to_string(),
                })?;
            if manifest.operation_id != operation_id || manifest.action != "pre-restore-checkpoint"
            {
                continue;
            }
            if found.is_some() {
                return Err(SaveReadError::TamperedRecord {
                    kind: "restore checkpoint manifest",
                    message: format!(
                        "operation {operation_id} has more than one rollback checkpoint"
                    ),
                });
            }
            found = Some(manifest);
        }
        Ok(found)
    }

    /// Refuse a new plan while the same save owns an unresolved operation.
    fn require_no_unresolved_operation(
        &self,
        save_path: &Path,
        scope: WriteScope,
    ) -> Result<(), SaveReadError> {
        let Some(fence) = self.unresolved_target_operation_for_scope(save_path, scope)? else {
            return Ok(());
        };
        let detail = if fence.target_identified {
            format!("roles: {}", fence.role_summary())
        } else {
            format!(
                "its target could not be identified, so it is treated as possibly owning this \
                 save; roles: {}",
                fence.role_summary()
            )
        };
        Err(SaveReadError::UnresolvedTargetOperation {
            operation_id: fence.operation_id,
            outcome: fence.outcome.label().to_string(),
            detail,
        })
    }

    /// Persist a prepared plan so a later process can commit it by id.
    pub fn store_plan(&self, plan: &SavePlan) -> Result<(), SaveReadError> {
        self.validate_plan(plan)?;
        if matches!(
            &plan.product,
            Some(ProductPlanData::LoadoutActiveEquip { .. } | ProductPlanData::Resign { .. })
        ) {
            return Err(SaveReadError::TamperedRecord {
                kind: "plan",
                message: "direct equip and re-signing require an in-memory review".to_string(),
            });
        }
        let directory = self.plan_dir();
        fs::create_dir_all(&directory).map_err(|error| SaveReadError::Io {
            path: directory.display().to_string(),
            message: error.to_string(),
        })?;
        let text = serde_json::to_string(plan).map_err(|error| SaveReadError::Io {
            path: plan.plan_id.clone(),
            message: error.to_string(),
        })?;
        let path = directory.join(format!("{}.json", plan.plan_id));
        write_durable(&path, text.as_bytes())
    }

    /// Load a plan previously stored with [`Self::store_plan`].
    pub fn load_plan(&self, plan_id: &str) -> Result<SavePlan, SaveReadError> {
        self.load_plan_untrusted(plan_id)
    }

    /// Prepare a restore or sample a quiescent generation for the example's
    /// read-only timing probe. A bare WriteMain can neither be stored nor
    /// committed. Product writers must use [`Self::plan_product`].
    ///
    /// `expected_source_sha256` is the digest the caller observed when it built
    /// the command; a mismatch means the save moved on and the plan is refused.
    pub fn plan(
        &self,
        kind: PlanKind,
        save_path: &Path,
        expected_source_sha256: &str,
        command: PlanCommand,
    ) -> Result<SavePlan, SaveReadError> {
        // A restarted process must not stack a second write on a save whose
        // earlier operation never reached a terminal outcome.
        let scope = match &command {
            PlanCommand::RestoreFromBackup { .. } => WriteScope::AllRelated,
            PlanCommand::WriteMain { .. } => WriteScope::MainOnly,
        };
        self.require_no_unresolved_operation(save_path, scope)?;
        let baseline = self.require_quiescent(save_path)?;
        let main = baseline
            .iter()
            .find(|entry| entry.role == SaveRole::Main)
            .ok_or(SaveReadError::SaveChanged {
                path: save_path.display().to_string(),
            })?;
        if !main.exists {
            return Err(SaveReadError::SaveChanged {
                path: save_path.display().to_string(),
            });
        }
        if !main.sha256.eq_ignore_ascii_case(expected_source_sha256) {
            return Err(SaveReadError::IntegrityMismatch {
                path: save_path.display().to_string(),
                expected: expected_source_sha256.to_ascii_lowercase(),
                actual: main.sha256.clone(),
            });
        }
        let restore_source = match &command {
            PlanCommand::RestoreFromBackup { backup_id } => Some(
                crate::backup::authenticate_restore_source(
                    &self.backup_root,
                    backup_id,
                    save_path,
                )?
                .identity,
            ),
            PlanCommand::WriteMain { .. } => None,
        };
        let (account_id, save_slot) = restore_source
            .as_ref()
            .map(|source| {
                (
                    source.account_id.to_string(),
                    source.save_slot_index.to_string(),
                )
            })
            .unwrap_or_default();
        Ok(SavePlan {
            plan_id: entropy_id(),
            backup_id: match &command {
                PlanCommand::RestoreFromBackup { backup_id } => backup_id.clone(),
                PlanCommand::WriteMain { .. } => String::new(),
            },
            kind,
            save_path: save_path.to_path_buf(),
            source_sha256: main.sha256.clone(),
            account_id,
            save_slot,
            product: None,
            restore_source,
            command,
            baseline,
        })
    }

    /// Prepare a product operation against a quiescent generation.
    ///
    /// The returned plan carries the validated account/slot identity and the
    /// product operation itself, so the commit can rebuild the exact bytes from
    /// the live save instead of trusting bytes stored on disk.
    pub fn plan_product(
        &self,
        kind: PlanKind,
        save_path: &Path,
        expected_source_sha256: &str,
        product: ProductPlanData,
    ) -> Result<SavePlan, SaveReadError> {
        product.validate_for(kind)?;
        // A restarted process must not stack a second write on a save whose
        // earlier operation never reached a terminal outcome.
        self.require_no_unresolved_operation(save_path, WriteScope::MainOnly)?;
        let baseline = self.require_quiescent(save_path)?;
        let main = baseline
            .iter()
            .find(|entry| entry.role == SaveRole::Main)
            .ok_or(SaveReadError::SaveChanged {
                path: save_path.display().to_string(),
            })?;
        if !main.exists {
            return Err(SaveReadError::SaveChanged {
                path: save_path.display().to_string(),
            });
        }
        if !main.sha256.eq_ignore_ascii_case(expected_source_sha256) {
            return Err(SaveReadError::IntegrityMismatch {
                path: save_path.display().to_string(),
                expected: expected_source_sha256.to_ascii_lowercase(),
                actual: main.sha256.clone(),
            });
        }
        let account_id = crate::paths::account_id_from_save_path(save_path)?;
        let save_slot = crate::paths::save_slot_index_from_path(save_path)?;
        Ok(SavePlan {
            plan_id: entropy_id(),
            backup_id: String::new(),
            kind,
            save_path: save_path.to_path_buf(),
            source_sha256: main.sha256.clone(),
            account_id: account_id.to_string(),
            save_slot: save_slot.to_string(),
            product: Some(product),
            restore_source: None,
            command: PlanCommand::WriteMain { bytes: Vec::new() },
            baseline,
        })
    }

    /// Prepare an edit of existing occupied slots.
    pub fn plan_edit(
        &self,
        save_path: &Path,
        expected_source_sha256: &str,
        edits: Vec<SlotEdit>,
    ) -> Result<SavePlan, SaveReadError> {
        self.plan_product(
            PlanKind::Edit,
            save_path,
            expected_source_sha256,
            ProductPlanData::Edit { edits },
        )
    }

    /// Prepare currency and owned-equipment edits.
    pub fn plan_character_edit(
        &self,
        save_path: &Path,
        expected_source_sha256: &str,
        edits: Vec<crate::character::CharacterEdit>,
    ) -> Result<SavePlan, SaveReadError> {
        self.plan_product(
            PlanKind::Edit,
            save_path,
            expected_source_sha256,
            ProductPlanData::Character { edits },
        )
    }

    /// Prepare a Blood Jade or cumulative boon field edit on the named generation.
    pub fn plan_shura_jade(
        &self,
        save_path: &Path,
        expected_source_sha256: &str,
        edit: crate::shura_jade::Edit,
    ) -> Result<SavePlan, SaveReadError> {
        self.plan_product(
            PlanKind::Edit,
            save_path,
            expected_source_sha256,
            ProductPlanData::ShuraJade { edit },
        )
    }

    /// Prepare an atomic Shrine Battle Preparation preset write (`PlanKind::Edit`).
    pub fn plan_loadout_preset(
        &self,
        save_path: &Path,
        expected_source_sha256: &str,
        plan: crate::loadout::LoadoutPresetWritePlan,
    ) -> Result<SavePlan, SaveReadError> {
        self.plan_product(
            PlanKind::Edit,
            save_path,
            expected_source_sha256,
            ProductPlanData::LoadoutPresetWrite { plan },
        )
    }

    /// Prepare an atomic Module B Scope 1 direct active equip (`PlanKind::Edit`).
    pub fn plan_loadout_equip(
        &self,
        save_path: &Path,
        expected_source_sha256: &str,
        plan: crate::loadout::LoadoutEquipWritePlan,
    ) -> Result<SavePlan, SaveReadError> {
        self.plan_product(
            PlanKind::Edit,
            save_path,
            expected_source_sha256,
            ProductPlanData::LoadoutActiveEquip { plan },
        )
    }

    /// Prepare an in-place delete of occupied slots.
    pub fn plan_delete(
        &self,
        save_path: &Path,
        expected_source_sha256: &str,
        slots: Vec<usize>,
    ) -> Result<SavePlan, SaveReadError> {
        self.plan_product(
            PlanKind::Delete,
            save_path,
            expected_source_sha256,
            ProductPlanData::Delete { slots },
        )
    }

    /// Prepare one candidate install.
    pub fn plan_install(
        &self,
        save_path: &Path,
        expected_source_sha256: &str,
        request: InstallRequest,
    ) -> Result<SavePlan, SaveReadError> {
        self.plan_product(
            PlanKind::Install,
            save_path,
            expected_source_sha256,
            ProductPlanData::Install { request },
        )
    }

    /// Prepare a batch candidate install.
    pub fn plan_install_many(
        &self,
        save_path: &Path,
        expected_source_sha256: &str,
        requests: Vec<InstallRequest>,
    ) -> Result<SavePlan, SaveReadError> {
        self.plan_product(
            PlanKind::Install,
            save_path,
            expected_source_sha256,
            ProductPlanData::InstallMany { requests },
        )
    }

    /// Drop a plan so it can never be committed.
    pub fn discard(&self, plan: SavePlan) -> OperationReceipt {
        // The persisted plan is removed, so a later commit by id fails closed.
        let _ = fs::remove_file(self.plan_dir().join(format!("{}.json", plan.plan_id)));
        OperationReceipt {
            operation_id: plan.plan_id,
            kind: plan.kind.label().to_string(),
            outcome: ReceiptOutcome::Discarded,
            candidate_sha256: None,
            installed_sha256: None,
            backup_id: None,
            message: None,
        }
    }

    /// Commit a plan: quiescence, backup, durable replace, readback, receipt.
    pub fn commit(&self, plan: &SavePlan) -> Result<OperationReceipt, SaveReadError> {
        let _commit_guard = COMMIT_SERIALIZER.lock().map_err(|_| SaveReadError::Io {
            path: self.state_root.display().to_string(),
            message: "the save commit serializer is poisoned".to_string(),
        })?;
        self.validate_plan(plan)?;
        self.require_plan_identity(plan)?;
        let _directory_lock = lock_save_directory(&plan.save_path)?;
        if self.receipt(&plan.plan_id)?.is_some() {
            return Err(SaveReadError::UnknownIdentifier {
                kind: "already-committed operation",
                value: plan.plan_id.clone(),
            });
        }
        let scope = match &plan.command {
            PlanCommand::RestoreFromBackup { .. } => WriteScope::AllRelated,
            PlanCommand::WriteMain { .. } => WriteScope::MainOnly,
        };
        // Plans can outlive the process that prepared them. Recheck the
        // authoritative ledger at the final side-effect boundary while the
        // process-wide write lane is held, before checkpoint, intent or target
        // bytes are written.
        self.require_no_unresolved_operation(&plan.save_path, scope)?;
        if plan.kind == PlanKind::Restore {
            return self.commit_restore(plan);
        }
        // The generation must not have moved since preparation.
        let stage = std::time::Instant::now();
        self.require_generation_unchanged(&plan.save_path, &plan.baseline)?;
        timing("quiescent-baseline", stage);
        let stage = std::time::Instant::now();
        let main = plan
            .baseline
            .iter()
            .find(|entry| entry.role == SaveRole::Main)
            .ok_or_else(|| SaveReadError::SaveChanged {
                path: plan.save_path.display().to_string(),
            })?;
        let checkpoint = self.write_backup(&plan.plan_id, plan.kind.label(), &plan.baseline)?;
        let backup_id = checkpoint.id.clone();
        timing("checkpoint", stage);
        if self.faults.should_fire(FaultPoint::AfterCheckpoint) {
            return Err(SaveReadError::InjectedFault {
                stage: FaultPoint::AfterCheckpoint.label().to_string(),
            });
        }
        let stage = std::time::Instant::now();
        let prepared = self.expected_bytes_for_commit(plan)?;
        timing("prepare-bytes", stage);
        let expected = prepared.container;
        // The digest of the bytes this commit will own once the replace lands.
        let owned_sha256 = sha256_hex(&expected);
        let stage = std::time::Instant::now();
        self.write_receipt(&OperationReceipt {
            operation_id: plan.plan_id.clone(),
            kind: plan.kind.label().to_string(),
            outcome: ReceiptOutcome::Pending,
            candidate_sha256: Some(owned_sha256.clone()),
            installed_sha256: None,
            backup_id: Some(backup_id.clone()),
            message: None,
        })?;
        timing("durable-intent", stage);
        if self.faults.should_fire(FaultPoint::AfterReceipt) {
            return Err(SaveReadError::InjectedFault {
                stage: FaultPoint::AfterReceipt.label().to_string(),
            });
        }
        let stage = std::time::Instant::now();
        let installed = self
            .install(plan, &checkpoint, main, &expected, &owned_sha256)
            .map_err(|error| {
                if matches!(error, SaveReadError::CommitUncertain { .. }) {
                    InstallFailure::ReplacementUnverified(error)
                } else {
                    InstallFailure::BeforeRename(error)
                }
            })
            .and_then(|()| {
                self.verify_installed(
                    &plan.save_path,
                    expected.len() as u64,
                    &owned_sha256,
                    &prepared.plaintext_sha256,
                )
                .map_err(InstallFailure::AfterRename)
            });
        timing("install+readback", stage);
        match installed {
            Ok(installed) => {
                // The bytes on disk are now the owning generation: the business
                // commit has already happened. Persisting the terminal record is
                // a separate concern, so a receipt failure must never be turned
                // into a replayable not-committed result.
                let receipt = OperationReceipt {
                    operation_id: plan.plan_id.clone(),
                    kind: plan.kind.label().to_string(),
                    outcome: ReceiptOutcome::Committed,
                    candidate_sha256: Some(owned_sha256),
                    installed_sha256: Some(installed),
                    backup_id: Some(backup_id),
                    message: None,
                };
                match self.write_receipt(&receipt) {
                    Ok(()) => Ok(receipt),
                    Err(write_error) => {
                        Err(self.commit_record_failure(plan, &receipt, write_error))
                    }
                }
            }
            Err(failure) => {
                let error = match &failure {
                    InstallFailure::BeforeRename(error)
                    | InstallFailure::ReplacementUnverified(error)
                    | InstallFailure::AfterRename(error) => error,
                };
                // A fault injected after the staged write exists but before the
                // replacement is a known, non-mutating outcome: the durable
                // receipt stays `pending` rather than being resolved to
                // `not_committed`, so a later reader can tell the operation was
                // interrupted at a named stage.
                if matches!(error, SaveReadError::InjectedFault { stage } if stage == FaultPoint::AfterStage.label())
                {
                    let receipt = OperationReceipt {
                        operation_id: plan.plan_id.clone(),
                        kind: plan.kind.label().to_string(),
                        outcome: ReceiptOutcome::Pending,
                        candidate_sha256: Some(owned_sha256.clone()),
                        installed_sha256: None,
                        backup_id: Some(backup_id.clone()),
                        message: Some(error.to_string()),
                    };
                    self.write_receipt(&receipt)?;
                    return Err(error.clone());
                }
                let target =
                    self.recover_install(&failure, main, &backup_id, &owned_sha256, &plan.plan_id);
                let (outcome, message, candidate_sha256) =
                    target.record(&error.to_string(), &owned_sha256);
                // The journal must not claim a success the commit never reached,
                // and an unresolved receipt keeps the digest of the bytes this
                // commit prepared so a later reconciler can still prove the file
                // holds neither this commit's output nor its checkpoint instead
                // of rounding the operation to `unknown`.
                let receipt = OperationReceipt {
                    operation_id: plan.plan_id.clone(),
                    kind: plan.kind.label().to_string(),
                    outcome,
                    candidate_sha256,
                    installed_sha256: None,
                    backup_id: Some(backup_id),
                    message: Some(message),
                };
                self.write_receipt(&receipt)?;
                if outcome == ReceiptOutcome::Uncertain {
                    Err(SaveReadError::CommitUncertain {
                        message: receipt.message.clone().unwrap_or_default(),
                    })
                } else {
                    Err(error.clone())
                }
            }
        }
    }

    /// Build the error for a target commit whose terminal record did not land.
    ///
    /// The bytes are already committed, so this is never a retryable
    /// not-committed result: the plan is consumed, the same operation id must
    /// not be written again, and the caller is told the commit landed while the
    /// record did not.
    fn commit_record_failure(
        &self,
        plan: &SavePlan,
        receipt: &OperationReceipt,
        write_error: SaveReadError,
    ) -> SaveReadError {
        // The target bytes are already committed, so this is never a retryable
        // not-committed result: the plan is consumed and the caller is told the
        // write landed while its record did not.
        //
        // Every receipt stage leaves the old, valid intent untouched, so the
        // realized outcome is still recoverable while that record is this
        // operation's own pending intent: rewrite the terminal record over the
        // stale intent and a later reader sees the authoritative committed
        // state. The failed stage already consumed its one arming and is never
        // re-consulted here, so this rewrite can only land the authoritative
        // outcome; it can never let a retry write the target a second time. A
        // genuine I/O error simply fails again, which still leaves the old
        // pending intent as the durable record.
        let recoverable = self
            .receipt(&plan.plan_id)
            .ok()
            .flatten()
            .map(|existing| existing.outcome == ReceiptOutcome::Pending)
            .unwrap_or(true);
        let recovered = recoverable && self.write_receipt(receipt).is_ok();
        self.consume_committed_plan(plan);
        let warning = if recovered {
            write_error.to_string()
        } else {
            format!(
                "{write_error}; the pending intent is still the only durable record for this operation"
            )
        };
        SaveReadError::CommitCompletedWithWarning {
            operation_id: plan.plan_id.clone(),
            warning,
        }
    }

    /// Remove a committed operation's stored plan so it cannot be replayed.
    fn consume_committed_plan(&self, plan: &SavePlan) {
        let _ = fs::remove_file(self.plan_dir().join(format!("{}.json", plan.plan_id)));
    }

    /// Commit one authenticated three-role restore transaction.
    fn commit_restore(&self, plan: &SavePlan) -> Result<OperationReceipt, SaveReadError> {
        let source_identity =
            plan.restore_source
                .as_ref()
                .ok_or_else(|| SaveReadError::TamperedRecord {
                    kind: "restore plan",
                    message: "the plan has no authenticated restore source".to_string(),
                })?;
        self.require_generation_unchanged(&plan.save_path, &plan.baseline)?;
        // Re-read and authenticate the complete source immediately before any
        // checkpoint or target mutation. The returned bytes are the only bytes
        // used by this commit, closing a prepare/commit source-swap race.
        let source = crate::backup::reauthenticate_restore_source(
            &self.backup_root,
            source_identity,
            &plan.save_path,
        )?;
        let checkpoint = self.write_restore_checkpoint(plan, &source.identity)?;
        if self.faults.should_fire(FaultPoint::AfterCheckpoint) {
            let error = SaveReadError::InjectedFault {
                stage: FaultPoint::AfterCheckpoint.label().to_string(),
            };
            let _ = self.record_restore_failure(
                &checkpoint,
                plan,
                &source.identity,
                &error.to_string(),
                RestoreJournalStatus {
                    state: "rolled_back",
                    installed_sha256: None,
                    committed: &[],
                    pending: &[],
                    rollback_errors: &[],
                },
            );
            return Err(error);
        }

        let main_source = source
            .files
            .iter()
            .find(|file| file.identity.role == SaveRole::Main)
            .ok_or_else(|| SaveReadError::TamperedRecord {
                kind: "restore source",
                message: "the authenticated source has no main role".to_string(),
            })?;
        self.write_receipt(&OperationReceipt {
            operation_id: plan.plan_id.clone(),
            kind: plan.kind.label().to_string(),
            outcome: ReceiptOutcome::Pending,
            candidate_sha256: Some(main_source.identity.sha256.clone()),
            installed_sha256: None,
            backup_id: Some(source.identity.backup_id.clone()),
            message: None,
        })?;
        if self.faults.should_fire(FaultPoint::AfterReceipt) {
            let error = SaveReadError::InjectedFault {
                stage: FaultPoint::AfterReceipt.label().to_string(),
            };
            return self.finish_restore_failure(plan, &source.identity, &checkpoint, &[], error);
        }

        let mut staged = match self.stage_restore_roles(plan, &source) {
            Ok(staged) => staged,
            Err(error) => {
                return self.finish_restore_failure(plan, &source.identity, &checkpoint, &[], error)
            }
        };
        if self.faults.should_fire(FaultPoint::AfterStage) {
            let error = SaveReadError::InjectedFault {
                stage: FaultPoint::AfterStage.label().to_string(),
            };
            return self.finish_restore_failure(plan, &source.identity, &checkpoint, &[], error);
        }

        let mut committed = Vec::with_capacity(staged.len());
        for staged_role in &mut staged {
            if let Err(error) =
                self.require_restore_owned_generation(plan, &source.identity, &committed)
            {
                return self.finish_restore_failure(
                    plan,
                    &source.identity,
                    &checkpoint,
                    &committed,
                    error,
                );
            }
            let pending = [staged_role.role];
            // Arm the durable role marker before the rename so a crash between
            // the dispatch and the completion record is discoverable on restart.
            if let Err(error) = self.record_restore_progress(
                &checkpoint,
                plan,
                &source.identity,
                &committed,
                &pending,
            ) {
                return self.finish_restore_failure(
                    plan,
                    &source.identity,
                    &checkpoint,
                    &committed,
                    error,
                );
            }
            if self.faults.should_fire(FaultPoint::RestoreRoleReplace) {
                // The marker is durable and the replacement is about to run, so
                // a crash-cut here must be refused by the child harness rather
                // than allowed an ordinary in-process rollback.
                return Err(SaveReadError::InjectedFault {
                    stage: format!(
                        "{}:{}",
                        FaultPoint::RestoreRoleReplace.label(),
                        staged_role.role.label()
                    ),
                });
            }
            // A deterministic crash cut, armed only by a test harness. It runs
            // after the durable intent for this role and before the rename, so
            // the journal names the role while its bytes are still the old
            // generation. There is no shipped behavior here: the default hook
            // returns immediately.
            if self.crash_hook == CrashHook::Exit(RestoreCut::BeforeReplace(staged_role.role)) {
                let cut = RestoreCut::BeforeReplace(staged_role.role);
                drop(staged);
                crash_now(&cut);
            }
            let prior = plan
                .baseline
                .iter()
                .find(|entry| entry.role == staged_role.role && entry.exists)
                .map(|entry| entry.sha256.as_str());
            if let Err(error) =
                staged_role.replace_if(&self.replacement_path(&plan.plan_id), prior, || {
                    self.require_restore_owned_generation(plan, &source.identity, &committed)
                })
            {
                return self.finish_restore_failure(
                    plan,
                    &source.identity,
                    &checkpoint,
                    &committed,
                    error,
                );
            }
            // The rename landed but the completion record has not been written
            // yet. A cut here leaves one role at A and the rest at B, which is
            // exactly the mix a restart must classify per role.
            if self.crash_hook == CrashHook::Exit(RestoreCut::AfterReplace(staged_role.role)) {
                crash_now(&RestoreCut::AfterReplace(staged_role.role));
            }
            committed.push(staged_role.role);
            if let Err(error) =
                self.record_restore_progress(&checkpoint, plan, &source.identity, &committed, &[])
            {
                return self.finish_restore_failure(
                    plan,
                    &source.identity,
                    &checkpoint,
                    &committed,
                    error,
                );
            }
            if let Err(error) =
                self.require_restore_owned_generation(plan, &source.identity, &committed)
            {
                return self.finish_restore_failure(
                    plan,
                    &source.identity,
                    &checkpoint,
                    &committed,
                    error,
                );
            }
        }

        if self.faults.should_fire(FaultPoint::AfterReplace) {
            let error = SaveReadError::InjectedFault {
                stage: FaultPoint::AfterReplace.label().to_string(),
            };
            return self.finish_restore_failure(
                plan,
                &source.identity,
                &checkpoint,
                &committed,
                error,
            );
        }
        self.require_restore_owned_generation(plan, &source.identity, &committed)?;
        if self.faults.should_fire(FaultPoint::AfterReadback) {
            let error = SaveReadError::InjectedFault {
                stage: FaultPoint::AfterReadback.label().to_string(),
            };
            return self.finish_restore_failure(
                plan,
                &source.identity,
                &checkpoint,
                &committed,
                error,
            );
        }

        let message = self.complete_restore_checkpoint(
            &checkpoint,
            plan,
            &source.identity,
            &main_source.identity.sha256,
        );
        let receipt = OperationReceipt {
            operation_id: plan.plan_id.clone(),
            kind: plan.kind.label().to_string(),
            outcome: ReceiptOutcome::Committed,
            candidate_sha256: Some(main_source.identity.sha256.clone()),
            installed_sha256: Some(main_source.identity.sha256.clone()),
            backup_id: Some(source.identity.backup_id.clone()),
            message,
        };
        match self.write_receipt(&receipt) {
            Ok(()) => Ok(receipt),
            Err(write_error) => Err(self.commit_record_failure(plan, &receipt, write_error)),
        }
    }

    fn stage_restore_roles(
        &self,
        plan: &SavePlan,
        source: &crate::backup::AuthenticatedRestoreSource,
    ) -> Result<Vec<SaveStage>, SaveReadError> {
        let targets = related_save_paths(&plan.save_path);
        let mut staged = Vec::with_capacity(source.files.len());
        for role in [SaveRole::System, SaveRole::GameBackup, SaveRole::Main] {
            // A role the bundle does not hold keeps its current bytes.
            let Some(source_file) = source.files.iter().find(|file| file.identity.role == role)
            else {
                continue;
            };
            let target = targets
                .iter()
                .find(|(target_role, _)| *target_role == role)
                .map(|(_, path)| path.clone())
                .ok_or_else(|| SaveReadError::SaveChanged {
                    path: plan.save_path.display().to_string(),
                })?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| SaveReadError::Io {
                    path: parent.display().to_string(),
                    message: error.to_string(),
                })?;
            }
            staged.push(SaveStage::create(
                role,
                &target,
                &plan.plan_id,
                "restore",
                &source_file.bytes,
                &source_file.identity.sha256,
            )?);
        }
        Ok(staged)
    }

    fn finish_restore_failure(
        &self,
        plan: &SavePlan,
        source: &crate::backup::RestoreSourceIdentity,
        checkpoint: &RestoreRollbackCheckpoint,
        committed: &[SaveRole],
        error: SaveReadError,
    ) -> Result<OperationReceipt, SaveReadError> {
        // A dispatched replacement with unverified displacement owns the
        // recovery marker. Do not overwrite it by dispatching another role.
        let rollback = if matches!(&error, SaveReadError::CommitUncertain { .. }) {
            Err(SaveReadError::CommitUncertain {
                message: "Automatic rollback suspended pending replacement review".to_string(),
            })
        } else if committed.is_empty() {
            Ok(())
        } else {
            self.rollback_restore_roles(plan, source, checkpoint, committed)
        };
        let (journal_state, outcome, rollback_errors) = match &rollback {
            Ok(()) => ("rolled_back", ReceiptOutcome::NotCommitted, Vec::new()),
            Err(rollback_error) => (
                "recovery_required",
                ReceiptOutcome::Uncertain,
                vec![rollback_error.to_string()],
            ),
        };
        let _ = self.record_restore_failure(
            checkpoint,
            plan,
            source,
            &error.to_string(),
            RestoreJournalStatus {
                state: journal_state,
                installed_sha256: None,
                committed,
                pending: &[],
                rollback_errors: &rollback_errors,
            },
        );
        let message = match rollback {
            Ok(()) => format!("{error}; pre-restore checkpoint restored"),
            Err(rollback_error) => format!("{error}; {ROLLBACK_FAILURE} {rollback_error}"),
        };
        let receipt = OperationReceipt {
            operation_id: plan.plan_id.clone(),
            kind: plan.kind.label().to_string(),
            outcome,
            candidate_sha256: source
                .files
                .iter()
                .find(|entry| entry.role == SaveRole::Main)
                .map(|entry| entry.sha256.clone()),
            installed_sha256: None,
            backup_id: Some(source.backup_id.clone()),
            message: Some(message.clone()),
        };
        self.write_receipt(&receipt)?;
        if outcome == ReceiptOutcome::Uncertain {
            Err(SaveReadError::CommitUncertain { message })
        } else {
            Err(error)
        }
    }

    fn require_restore_owned_generation(
        &self,
        plan: &SavePlan,
        source: &crate::backup::RestoreSourceIdentity,
        committed: &[SaveRole],
    ) -> Result<(), SaveReadError> {
        let current = capture_related_fingerprints(&plan.save_path)?;
        for observed in current {
            if committed.contains(&observed.role) {
                let expected = source
                    .files
                    .iter()
                    .find(|file| file.role == observed.role)
                    .ok_or_else(|| SaveReadError::TamperedRecord {
                        kind: "restore source",
                        message: format!("missing role {}", observed.role.label()),
                    })?;
                if !observed.exists
                    || observed.length != expected.size
                    || observed.sha256 != expected.sha256
                {
                    return Err(SaveReadError::SaveChanged {
                        path: observed.path.display().to_string(),
                    });
                }
            } else {
                let expected = plan
                    .baseline
                    .iter()
                    .find(|entry| entry.role == observed.role)
                    .ok_or_else(|| SaveReadError::TamperedRecord {
                        kind: "restore plan",
                        message: format!("baseline missing role {}", observed.role.label()),
                    })?;
                if observed.exists != expected.exists
                    || observed.length != expected.length
                    || observed.sha256 != expected.sha256
                {
                    return Err(SaveReadError::SaveChanged {
                        path: observed.path.display().to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    fn rollback_restore_roles(
        &self,
        plan: &SavePlan,
        source: &crate::backup::RestoreSourceIdentity,
        checkpoint: &RestoreRollbackCheckpoint,
        committed: &[SaveRole],
    ) -> Result<(), SaveReadError> {
        let mut remaining = committed.to_vec();
        self.require_restore_owned_generation(plan, source, &remaining)?;
        for role in committed.iter().rev() {
            let saved = checkpoint
                .roles
                .iter()
                .find(|entry| entry.role == *role)
                .ok_or_else(|| SaveReadError::TamperedRecord {
                    kind: "restore checkpoint",
                    message: format!("checkpoint missing role {}", role.label()),
                })?;
            let prior = source
                .files
                .iter()
                .find(|entry| entry.role == *role)
                .ok_or_else(|| SaveReadError::TamperedRecord {
                    kind: "restore source",
                    message: format!("missing role {}", role.label()),
                })?;
            if saved.existed {
                let checkpoint_file = saved.checkpoint_file.as_ref().ok_or_else(|| {
                    SaveReadError::TamperedRecord {
                        kind: "restore checkpoint",
                        message: format!("checkpoint has no bytes for role {}", role.label()),
                    }
                })?;
                let bytes =
                    read_verified_bytes(*role, checkpoint_file, saved.length, &saved.sha256)?;
                let mut staged = SaveStage::create(
                    *role,
                    &saved.target,
                    &plan.plan_id,
                    "rollback",
                    &bytes,
                    &saved.sha256,
                )?;
                staged.replace_if(
                    &self.replacement_path(&plan.plan_id),
                    Some(&prior.sha256),
                    || self.require_restore_owned_generation(plan, source, &remaining),
                )?;
                read_verified_bytes(*role, &saved.target, saved.length, &saved.sha256)?;
            } else if saved.target.exists() {
                self.require_restore_owned_generation(plan, source, &remaining)?;
                let io_error = |error: std::io::Error| SaveReadError::Io {
                    path: saved.target.display().to_string(),
                    message: error.to_string(),
                };
                #[cfg(windows)]
                {
                    // A role absent before restore has no replacement stage.
                    // Only remove the same opened object whose bytes we own.
                    let (handle, digest) = SaveStage::open_and_hash(*role, &saved.target, true)?;
                    if !digest.eq_ignore_ascii_case(&prior.sha256) {
                        return Err(SaveReadError::SaveChanged {
                            path: saved.target.display().to_string(),
                        });
                    }
                    windows_files::delete_on_close(&handle).map_err(io_error)?;
                }
                #[cfg(not(windows))]
                fs::remove_file(&saved.target).map_err(io_error)?;
            }
            remaining.retain(|remaining_role| remaining_role != role);
            self.require_restore_owned_generation(plan, source, &remaining)?;
        }
        Ok(())
    }

    /// Commit a plan loaded from disk by id.
    ///
    /// This is the cross-process entry point: the plan file is untrusted input
    /// and is validated before anything is replayed.
    pub fn commit_by_id(&self, plan_id: &str) -> Result<OperationReceipt, SaveReadError> {
        if let Some(receipt) = self.receipt(plan_id)? {
            return Ok(receipt);
        }
        let plan = self.load_plan_untrusted(plan_id)?;
        self.commit(&plan)
    }

    /// Load a stored plan and validate every identity field.
    pub fn load_plan_untrusted(&self, plan_id: &str) -> Result<SavePlan, SaveReadError> {
        if !is_operation_id(plan_id) {
            return Err(SaveReadError::TamperedRecord {
                kind: "plan",
                message: format!("operation id {plan_id:?} is not 32 lowercase hex characters"),
            });
        }
        let path = self.plan_dir().join(format!("{plan_id}.json"));
        let text = fs::read_to_string(&path).map_err(|_| SaveReadError::UnknownIdentifier {
            kind: "plan",
            value: plan_id.to_string(),
        })?;
        let plan: SavePlan =
            serde_json::from_str(&text).map_err(|error| SaveReadError::TamperedRecord {
                kind: "plan",
                message: error.to_string(),
            })?;
        if plan.plan_id != plan_id {
            return Err(SaveReadError::TamperedRecord {
                kind: "plan",
                message: "the stored plan id does not match its file name".to_string(),
            });
        }
        self.validate_plan(&plan)?;
        Ok(plan)
    }

    /// Validate a plan as untrusted input before any write.
    fn validate_plan(&self, plan: &SavePlan) -> Result<(), SaveReadError> {
        if !is_operation_id(&plan.plan_id) {
            return Err(SaveReadError::TamperedRecord {
                kind: "plan",
                message: format!(
                    "operation id {:?} is not 32 lowercase hex characters",
                    plan.plan_id
                ),
            });
        }
        if !is_sha256(&plan.source_sha256) {
            return Err(SaveReadError::TamperedRecord {
                kind: "plan",
                message: "source_sha256 is not a 64-character hex digest".to_string(),
            });
        }
        let main = plan
            .baseline
            .iter()
            .find(|entry| entry.role == SaveRole::Main)
            .ok_or_else(|| SaveReadError::TamperedRecord {
                kind: "plan",
                message: "the baseline has no main-save entry".to_string(),
            })?;
        if !main.exists || !main.sha256.eq_ignore_ascii_case(&plan.source_sha256) {
            return Err(SaveReadError::TamperedRecord {
                kind: "plan",
                message: "the baseline main digest does not match source_sha256".to_string(),
            });
        }
        if !plan.backup_id.is_empty() && !is_safe_component(&plan.backup_id) {
            return Err(SaveReadError::TamperedRecord {
                kind: "plan",
                message: "backup_id escapes the managed backups root".to_string(),
            });
        }
        match plan.kind {
            PlanKind::Restore => {
                if plan.product.is_some() {
                    return Err(SaveReadError::TamperedRecord {
                        kind: "restore plan",
                        message: "a restore plan cannot carry a product transform".to_string(),
                    });
                }
                let source =
                    plan.restore_source
                        .as_ref()
                        .ok_or_else(|| SaveReadError::TamperedRecord {
                            kind: "restore plan",
                            message: "the restore source identity is missing".to_string(),
                        })?;
                let command_backup_id = match &plan.command {
                    PlanCommand::RestoreFromBackup { backup_id } => backup_id,
                    PlanCommand::WriteMain { .. } => {
                        return Err(SaveReadError::TamperedRecord {
                            kind: "restore plan",
                            message: "a restore plan has a write-main command".to_string(),
                        })
                    }
                };
                if plan.backup_id != source.backup_id || plan.backup_id != *command_backup_id {
                    return Err(SaveReadError::TamperedRecord {
                        kind: "restore plan",
                        message: "the selected source identities disagree".to_string(),
                    });
                }
                // The main save is always restored; a live checkpoint holds only
                // that role, an offline bundle all three.
                for role in [SaveRole::Main, SaveRole::GameBackup, SaveRole::System] {
                    let count = source.files.iter().filter(|file| file.role == role).count();
                    if count > 1 || (role == SaveRole::Main && count != 1) {
                        return Err(SaveReadError::TamperedRecord {
                            kind: "restore plan",
                            message: format!(
                                "the source identity does not contain exactly one {} role",
                                role.label()
                            ),
                        });
                    }
                }
            }
            PlanKind::Edit | PlanKind::Delete | PlanKind::Install => {
                if !matches!(&plan.command, PlanCommand::WriteMain { bytes } if bytes.is_empty()) {
                    return Err(SaveReadError::TamperedRecord {
                        kind: "plan",
                        message: "a product write requires an empty WriteMain placeholder"
                            .to_string(),
                    });
                }
                let product = plan.product.as_ref().ok_or_else(missing_product)?;
                product.validate_for(plan.kind)?;
                if plan.restore_source.is_some() || !plan.backup_id.is_empty() {
                    return Err(SaveReadError::TamperedRecord {
                        kind: "plan",
                        message: "a non-restore plan carries restore-only identity".to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Validate that a plan targets this account and slot, and revalidate the
    /// account/slot binding recorded for it.
    fn require_plan_identity(&self, plan: &SavePlan) -> Result<(), SaveReadError> {
        // A rewritten path may no longer even carry a numeric account directory,
        // so surface that as a target mismatch rather than a bare path error.
        let target_mismatch = |message: String| SaveReadError::PlanTargetMismatch {
            expected: format!(
                "account {} slot {} from the prepared plan",
                plan.account_id, plan.save_slot
            ),
            actual: message,
        };
        let account_id =
            crate::paths::account_id_from_save_path(&plan.save_path).map_err(|_| {
                target_mismatch(format!(
                    "a path with no usable account identity: {}",
                    plan.save_path.display()
                ))
            })?;
        let save_slot = crate::paths::save_slot_index_from_path(&plan.save_path).map_err(|_| {
            target_mismatch(format!(
                "a path with no usable slot identity: {}",
                plan.save_path.display()
            ))
        })?;
        if plan.product.is_some() || plan.kind == PlanKind::Restore {
            // The plan records the account and slot it was prepared against. A
            // rewritten `save_path` changes the identity derived from the path,
            // so this refuses the plan before any filesystem gate runs and names
            // which binding broke.
            if let Ok(recorded_account) = plan.account_id.parse::<u64>() {
                if recorded_account != account_id {
                    return Err(SaveReadError::PlanTargetMismatch {
                        expected: format!("account {recorded_account}"),
                        actual: format!("account {account_id} at {}", plan.save_path.display()),
                    });
                }
            }
            if let Ok(recorded_slot) = plan.save_slot.parse::<u8>() {
                if recorded_slot != save_slot {
                    return Err(SaveReadError::PlanTargetMismatch {
                        expected: format!("slot {recorded_slot}"),
                        actual: format!("slot {save_slot} at {}", plan.save_path.display()),
                    });
                }
            }
            if plan.account_id != account_id.to_string() {
                return Err(SaveReadError::TamperedRecord {
                    kind: "plan",
                    message: format!(
                        "plan account {} does not match the save path account {account_id}",
                        plan.account_id
                    ),
                });
            }
            if plan.save_slot != save_slot.to_string() {
                return Err(SaveReadError::TamperedRecord {
                    kind: "plan",
                    message: format!(
                        "plan slot {} does not match the save path slot {save_slot}",
                        plan.save_slot
                    ),
                });
            }
        }
        Ok(())
    }

    /// The exact bytes this commit must install.
    fn expected_bytes_for_commit(&self, plan: &SavePlan) -> Result<PreparedBytes, SaveReadError> {
        let product = plan.product.as_ref().ok_or_else(missing_product)?;
        let host = SaveTransformHost::register(&plan.save_path)?;
        let planned: PlannedWrite = match product {
            ProductPlanData::Edit { edits } => host.edit(edits)?,
            ProductPlanData::Delete { slots } => host.delete(slots)?,
            ProductPlanData::Install { request } => host.install(request)?,
            ProductPlanData::InstallMany { requests } => host.install_many(requests)?,
            ProductPlanData::Character { edits } => host.edit_character(edits)?,
            ProductPlanData::EquipmentBatch { review } => host.equipment_batch(review)?,
            ProductPlanData::EquipmentUnlock { options } => host.unlock_equipment(*options)?,
            ProductPlanData::ShuraJade { edit } => host.edit_shura_jade(*edit)?,
            ProductPlanData::LoadoutPresetWrite { plan } => host.write_loadout_preset(plan)?,
            ProductPlanData::LoadoutActiveEquip { plan } => host.apply_loadout_equip(plan)?,
            ProductPlanData::Resign { source, game } => {
                let resigned = crate::resign::resign_for_layout(source, host.account_id(), *game)?;
                let verified = crate::DecryptedSave::from_container(&resigned.container)?;
                return Ok(PreparedBytes {
                    container: resigned.container,
                    plaintext_sha256: verified.sha256(),
                });
            }
        };
        let container = crate::crypto::encrypt_container(&planned.plaintext)?;
        Ok(PreparedBytes {
            container,
            plaintext_sha256: planned.plaintext_sha256,
        })
    }

    fn install(
        &self,
        plan: &SavePlan,
        checkpoint: &WrittenCheckpoint,
        main: &FileFingerprint,
        expected: &[u8],
        owned_sha256: &str,
    ) -> Result<(), SaveReadError> {
        let stage = std::time::Instant::now();
        let mut staged = SaveStage::create(
            SaveRole::Main,
            &plan.save_path,
            &plan.plan_id,
            "install",
            expected,
            owned_sha256,
        )?;
        timing("stage-write", stage);
        if self.faults.should_fire(FaultPoint::AfterStage) {
            return Err(SaveReadError::InjectedFault {
                stage: FaultPoint::AfterStage.label().to_string(),
            });
        }
        // Re-open every persisted role, including companions, against the
        // reviewed manifest. Neither a successful flush nor a buffer hash is
        // evidence that a usable checkpoint exists on disk.
        let stage = std::time::Instant::now();
        crate::backup::verify_checkpoint(&self.backup_root, &checkpoint.id, &checkpoint.manifest)?;
        self.require_generation_unchanged(&plan.save_path, &plan.baseline)?;
        timing("revalidate", stage);
        let stage = std::time::Instant::now();
        staged.replace_if(
            &self.replacement_path(&plan.plan_id),
            Some(&main.sha256),
            || {
                // The full second sample reads companions after main. Sample main
                // last again, after reading back the stage, at the rename boundary.
                if fingerprint(SaveRole::Main, &plan.save_path)? != *main {
                    return Err(SaveReadError::SaveChanged {
                        path: plan.save_path.display().to_string(),
                    });
                }
                Ok(())
            },
        )?;
        timing("replace", stage);
        Ok(())
    }

    fn verify_installed(
        &self,
        save_path: &Path,
        size: u64,
        owned_sha256: &str,
        prepared_plaintext_sha256: &str,
    ) -> Result<String, SaveReadError> {
        if self.faults.should_fire(FaultPoint::AfterReplace) {
            return Err(SaveReadError::InjectedFault {
                stage: FaultPoint::AfterReplace.label().to_string(),
            });
        }
        let stage = std::time::Instant::now();
        let readback = read_verified_bytes(SaveRole::Main, save_path, size, owned_sha256)?;
        let installed = crate::DecryptedSave::from_container(&readback)?;
        let installed_sha256 = installed.sha256();
        if !installed_sha256.eq_ignore_ascii_case(prepared_plaintext_sha256) {
            return Err(SaveReadError::IntegrityMismatch {
                path: save_path.display().to_string(),
                expected: prepared_plaintext_sha256.to_owned(),
                actual: installed_sha256,
            });
        }
        timing("readback", stage);
        if self.faults.should_fire(FaultPoint::AfterReadback) {
            return Err(SaveReadError::InjectedFault {
                stage: FaultPoint::AfterReadback.label().to_string(),
            });
        }
        Ok(owned_sha256.to_owned())
    }

    fn recover_install(
        &self,
        failure: &InstallFailure,
        main: &FileFingerprint,
        backup_id: &str,
        owned_sha256: &str,
        operation_id: &str,
    ) -> FailedCommitTarget {
        if matches!(failure, InstallFailure::ReplacementUnverified(_)) {
            return FailedCommitTarget::ReplacementUnverified;
        }
        let failed = |error: SaveReadError| FailedCommitTarget::RecoveryFailed {
            rollback_error: format!(
                "{error} (reviewed main: {} bytes, SHA-256 {})",
                main.length, main.sha256
            ),
        };
        if matches!(failure, InstallFailure::AfterRename(_))
            && replaced_by_this_commit(&main.path, owned_sha256)
        {
            return match self.rollback(main, backup_id, owned_sha256, operation_id) {
                Ok(()) => FailedCommitTarget::Restored,
                Err(error) => failed(error),
            };
        }
        match self.target_matches_checkpoint(main, backup_id) {
            Ok(true) => FailedCommitTarget::Untouched,
            Ok(false) => FailedCommitTarget::Unproven,
            Err(error) => failed(error),
        }
    }

    fn verified_main_checkpoint(
        &self,
        main: &FileFingerprint,
        backup_id: &str,
    ) -> Result<Vec<u8>, SaveReadError> {
        let path = self
            .backup_dir(backup_id)
            .join(crate::backup::role_backup_file(SaveRole::Main));
        read_verified_bytes(SaveRole::Main, &path, main.length, &main.sha256)
    }

    /// The immutable reviewed fingerprint authenticates the checkpoint, the
    /// rollback stage and the final installed preimage independently.
    fn rollback(
        &self,
        main: &FileFingerprint,
        backup_id: &str,
        expected_current_sha256: &str,
        operation_id: &str,
    ) -> Result<(), SaveReadError> {
        let bytes = self.verified_main_checkpoint(main, backup_id)?;
        let mut staged = SaveStage::create(
            SaveRole::Main,
            &main.path,
            backup_id,
            "rollback",
            &bytes,
            &main.sha256,
        )?;
        staged.replace_if(
            &self.replacement_path(operation_id),
            Some(expected_current_sha256),
            || {
                if !replaced_by_this_commit(&main.path, expected_current_sha256) {
                    return Err(SaveReadError::SaveChanged {
                        path: main.path.display().to_string(),
                    });
                }
                Ok(())
            },
        )?;
        read_verified_bytes(SaveRole::Main, &main.path, main.length, &main.sha256)?;
        Ok(())
    }

    /// Equal disk files alone cannot prove an unchanged generation.
    fn target_matches_checkpoint(
        &self,
        main: &FileFingerprint,
        backup_id: &str,
    ) -> Result<bool, SaveReadError> {
        self.verified_main_checkpoint(main, backup_id)?;
        let current = fingerprint(SaveRole::Main, &main.path)?;
        Ok(current.exists
            && current.length == main.length
            && current.sha256.eq_ignore_ascii_case(&main.sha256))
    }

    fn require_quiescent(&self, save_path: &Path) -> Result<Vec<FileFingerprint>, SaveReadError> {
        let first = capture_related_fingerprints(save_path)?;
        if !self.quiescence_interval.is_zero() {
            std::thread::sleep(self.quiescence_interval);
        }
        let second = capture_related_fingerprints(save_path)?;
        if first != second {
            return Err(SaveReadError::SaveChanged {
                path: save_path.display().to_string(),
            });
        }
        Ok(second)
    }

    /// Re-capture the generation across a fresh window and require it to match
    /// the recorded baseline.
    ///
    /// The shipped `commit_encrypted_main_save` refuses a commit whose related
    /// files moved between preparation and the replacement, because an earlier
    /// quiescence check is not a compare-and-swap. The window is applied here
    /// too, so a writer that starts during the window is still caught.
    fn require_generation_unchanged(
        &self,
        save_path: &Path,
        expected: &[FileFingerprint],
    ) -> Result<(), SaveReadError> {
        let current = self.require_quiescent(save_path)?;
        if current != expected {
            return Err(SaveReadError::SaveChanged {
                path: save_path.display().to_string(),
            });
        }
        Ok(())
    }

    /// Record the pre-restore generation as the shipped automatic checkpoint.
    ///
    /// Mirrors `savegame.py`'s restore path: a new bundle holding the bytes this
    /// commit is about to replace, plus the journal that names the selected
    /// backup as its source. The bundle's `action` is the shipped marker the UI
    /// reads to present a restore as undoable.
    fn write_restore_checkpoint(
        &self,
        plan: &SavePlan,
        source: &crate::backup::RestoreSourceIdentity,
    ) -> Result<RestoreRollbackCheckpoint, SaveReadError> {
        let written = self.write_backup(&plan.plan_id, "pre-restore-checkpoint", &plan.baseline)?;
        crate::backup::verify_checkpoint(&self.backup_root, &written.id, &written.manifest)?;
        let checkpoint_id = RollbackCheckpointId(written.id);
        let checkpoint_directory = self.backup_dir(&checkpoint_id.0);
        let roles = plan
            .baseline
            .iter()
            .map(|entry| RollbackRoleIdentity {
                role: entry.role,
                target: entry.path.clone(),
                existed: entry.exists,
                length: entry.length,
                sha256: entry.sha256.clone(),
                checkpoint_file: entry.exists.then(|| {
                    checkpoint_directory.join(crate::backup::role_backup_file(entry.role))
                }),
            })
            .collect();
        let checkpoint = RestoreRollbackCheckpoint {
            id: checkpoint_id,
            roles,
        };
        self.write_restore_journal_value(
            &checkpoint.id,
            &self.restore_journal(
                &checkpoint,
                plan,
                source,
                RestoreJournalStatus {
                    state: "prepared",
                    installed_sha256: None,
                    committed: &[],
                    pending: &[],
                    rollback_errors: &[],
                },
            ),
        )?;
        Ok(checkpoint)
    }

    /// Mark a restore checkpoint committed.
    ///
    /// The save bytes are already restored by the time this runs, so a
    /// diagnostics failure is reported as a warning on a committed receipt
    /// instead of failing an operation that really did land.
    fn complete_restore_checkpoint(
        &self,
        checkpoint: &RestoreRollbackCheckpoint,
        plan: &SavePlan,
        source: &crate::backup::RestoreSourceIdentity,
        installed_sha256: &str,
    ) -> Option<String> {
        let committed: Vec<SaveRole> = source.files.iter().map(|file| file.role).collect();
        let journal = self.restore_journal(
            checkpoint,
            plan,
            source,
            RestoreJournalStatus {
                state: "committed",
                installed_sha256: Some(installed_sha256),
                committed: &committed,
                pending: &[],
                rollback_errors: &[],
            },
        );
        match self.write_restore_journal_value(&checkpoint.id, &journal) {
            Ok(()) => None,
            Err(error) => Some(format!(
                "the save was restored, but its restore journal could not be persisted: {error}"
            )),
        }
    }

    /// Record why a restore did not commit, without masking that reason.
    fn record_restore_failure(
        &self,
        checkpoint: &RestoreRollbackCheckpoint,
        plan: &SavePlan,
        source: &crate::backup::RestoreSourceIdentity,
        error: &str,
        status: RestoreJournalStatus<'_>,
    ) -> Result<(), SaveReadError> {
        let mut journal = self.restore_journal(checkpoint, plan, source, status);
        journal["error"] = serde_json::Value::String(error.to_string());
        self.write_restore_journal_value(&checkpoint.id, &journal)
    }

    /// Persist which role's replacement is about to be dispatched.
    ///
    /// This is written before the rename so a crash between the dispatch and the
    /// completion record leaves a durable marker. A restart can then re-read the
    /// target and distinguish source A, checkpoint B and an external C; an
    /// unrecorded role would otherwise look untouched. Only the failing role is
    /// named here, so the reader never assumes a multi-file atomic replace.
    fn record_restore_progress(
        &self,
        checkpoint: &RestoreRollbackCheckpoint,
        plan: &SavePlan,
        source: &crate::backup::RestoreSourceIdentity,
        committed: &[SaveRole],
        pending: &[SaveRole],
    ) -> Result<(), SaveReadError> {
        let journal = self.restore_journal(
            checkpoint,
            plan,
            source,
            RestoreJournalStatus {
                state: "roles_in_progress",
                installed_sha256: None,
                committed,
                pending,
                rollback_errors: &[],
            },
        );
        self.write_restore_journal_value(&checkpoint.id, &journal)
    }

    /// The journal the shipped product writes beside a restore checkpoint.
    fn restore_journal(
        &self,
        checkpoint: &RestoreRollbackCheckpoint,
        plan: &SavePlan,
        source: &crate::backup::RestoreSourceIdentity,
        status: RestoreJournalStatus<'_>,
    ) -> serde_json::Value {
        // Only the roles this restore replaces are its targets; a role the
        // source does not hold is never written, so recovery must not expect it
        // to reach the source generation.
        let role_results: Vec<serde_json::Value> = checkpoint
            .roles
            .iter()
            .filter_map(|entry| {
                let source_file = source.files.iter().find(|file| file.role == entry.role)?;
                let replaced = status.committed.contains(&entry.role);
                let replace_pending = status.pending.contains(&entry.role);
                let final_state = if status.state == "committed" {
                    "source_installed"
                } else if replaced {
                    match status.state {
                        "rolled_back" => "checkpoint_restored",
                        "recovery_required" => "unknown",
                        _ => "replacement_applied",
                    }
                } else if replace_pending && status.state == "roles_in_progress" {
                    // The replacement was dispatched and the process died before
                    // recording completion. The bookkeeping was written before
                    // the rename, so this role is not "untouched": a reader that
                    // compares the target to A and B can classify it exactly.
                    "replacement_started"
                } else if status.state == "recovery_required" {
                    "untouched_or_external"
                } else {
                    "untouched"
                };
                Some(serde_json::json!({
                    "role": entry.role.label(),
                    "target_path": entry.target,
                    "target_existed_before": entry.existed,
                    "target_before_sha256": entry.sha256,
                    "source_sha256": source_file.sha256.clone(),
                    "replacement_started": replaced || replace_pending,
                    "replacement_completed": replaced,
                    "final_state": final_state,
                }))
            })
            .collect();
        let mut journal = serde_json::json!({
            "schema": "nioh3-save-restore-journal/v1",
            "operation_id": plan.plan_id.clone(),
            "state": status.state,
            "steam_account_id": crate::paths::account_id_from_save_path(&plan.save_path).ok(),
            "save_slot_index": crate::paths::save_slot_index_from_path(&plan.save_path).ok(),
            "source_backup_directory": source.backup_id,
            "source_manifest_sha256": source.manifest_sha256,
            "rollback_checkpoint_directory": checkpoint.id.0,
            "targets": source.files.iter().map(|file| file.role.label()).collect::<Vec<_>>(),
            "role_results": role_results,
        });
        if let Some(digest) = status.installed_sha256 {
            journal["installed_sha256"] = serde_json::Value::String(digest.to_string());
            journal["committed_at_utc"] = serde_json::Value::String(timestamp_label());
        }
        if !status.rollback_errors.is_empty() {
            journal["rollback_errors"] = serde_json::json!(status.rollback_errors);
        }
        journal
    }

    fn write_restore_journal_value(
        &self,
        checkpoint_id: &RollbackCheckpointId,
        journal: &serde_json::Value,
    ) -> Result<(), SaveReadError> {
        let path = self
            .backup_dir(&checkpoint_id.0)
            .join("restore-journal.json");
        let text = serde_json::to_string_pretty(journal).map_err(|error| SaveReadError::Io {
            path: path.display().to_string(),
            message: error.to_string(),
        })?;
        let staged = path.with_extension("json.scroll-generator-journal");
        let crashable_progress = journal.get("state").and_then(Value::as_str)
            == Some("roles_in_progress")
            && journal
                .get("role_results")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|entry| {
                    entry
                        .get("replacement_completed")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                });
        let cut = |candidate: RestoreCut| {
            crashable_progress && self.crash_hook == CrashHook::Exit(candidate)
        };
        let result = (|| -> Result<(), SaveReadError> {
            if cut(RestoreCut::JournalCreate) {
                crash_now(&RestoreCut::JournalCreate);
            }
            let mut handle = fs::File::create(&staged).map_err(|error| SaveReadError::Io {
                path: staged.display().to_string(),
                message: error.to_string(),
            })?;
            if cut(RestoreCut::JournalWrite) {
                crash_now(&RestoreCut::JournalWrite);
            }
            use std::io::Write;
            handle
                .write_all(text.as_bytes())
                .map_err(|error| SaveReadError::Io {
                    path: staged.display().to_string(),
                    message: error.to_string(),
                })?;
            if cut(RestoreCut::JournalFlush) {
                crash_now(&RestoreCut::JournalFlush);
            }
            handle.flush().map_err(|error| SaveReadError::Io {
                path: staged.display().to_string(),
                message: error.to_string(),
            })?;
            handle.sync_all().map_err(|error| SaveReadError::Io {
                path: staged.display().to_string(),
                message: error.to_string(),
            })?;
            if cut(RestoreCut::JournalReplace) {
                crash_now(&RestoreCut::JournalReplace);
            }
            replace_durable(&staged, &path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&staged);
        }
        result
    }

    fn write_backup(
        &self,
        operation_id: &str,
        action: &str,
        baseline: &[FileFingerprint],
    ) -> Result<WrittenCheckpoint, SaveReadError> {
        let backup_id = format!("{}-{}", timestamp_label(), operation_id);
        let directory = self.backup_dir(&backup_id);
        fs::create_dir_all(&self.backup_root).map_err(|error| SaveReadError::Io {
            path: self.backup_root.display().to_string(),
            message: error.to_string(),
        })?;
        fs::create_dir(&directory).map_err(|error| SaveReadError::Io {
            path: directory.display().to_string(),
            message: error.to_string(),
        })?;
        let mut profile = crate::backup::SAVE_SCHEMA_PROFILE;
        let mut copied: Vec<crate::backup::BackupFileEntry> = Vec::new();
        for entry in baseline {
            if !entry.exists {
                continue;
            }
            // Bundle names mirror the shipped layout (`SAVEDATA.BIN`,
            // `BACKUP.BIN`, `SYSTEMSAVEDATA.BIN`); the role label is the
            // manifest's `source_role`, not the file name.
            let backup_file = crate::backup::role_backup_file(entry.role);
            let target = directory.join(backup_file);
            let bytes = read_save_bytes(entry.role, &entry.path, Some(entry.length))?;
            if entry.role == SaveRole::Main && bytes.len() == crate::USER_CONTAINER_BYTES {
                let source = crate::save::DecryptedSave::from_container(&bytes)?;
                profile = crate::backup::schema_profile(source.layout());
            }
            write_durable(&target, &bytes)?;
            let copied_sha256 = sha256_hex(&bytes);
            if !copied_sha256.eq_ignore_ascii_case(&entry.sha256) {
                return Err(SaveReadError::SaveChanged {
                    path: entry.path.display().to_string(),
                });
            }
            copied.push(crate::backup::BackupFileEntry {
                source_role: entry.role.label().to_string(),
                source_path: entry.path.display().to_string(),
                backup_file: backup_file.to_string(),
                size: entry.length,
                sha256: copied_sha256.to_ascii_uppercase(),
            });
        }
        // The manifest identifies the bundle before any save byte is replaced, so
        // a restore can validate schema, profile, account and slot.
        let main = baseline
            .iter()
            .find(|entry| entry.role == SaveRole::Main)
            .ok_or_else(|| SaveReadError::TamperedRecord {
                kind: "plan",
                message: "the baseline has no main-save entry".to_string(),
            })?;
        let manifest = crate::backup::BackupManifest {
            backup_manifest_schema: crate::backup::BACKUP_MANIFEST_SCHEMA.to_string(),
            save_schema_profile: profile.to_string(),
            operation_id: operation_id.to_string(),
            created_at_utc: timestamp_label(),
            action: action.to_string(),
            steam_account_id: crate::paths::account_id_from_save_path(&main.path)?,
            save_slot_index: crate::paths::save_slot_index_from_path(&main.path)?,
            backup_files: copied,
        };
        crate::backup::write_backup_manifest(&directory, &manifest)?;
        Ok(WrittenCheckpoint {
            id: backup_id,
            manifest,
        })
    }

    fn write_receipt(&self, receipt: &OperationReceipt) -> Result<(), SaveReadError> {
        let previous = self
            .receipt(&receipt.operation_id)?
            .map(|record| record.outcome);
        if !receipt.outcome.may_follow(previous) {
            return Err(SaveReadError::TamperedRecord {
                kind: "receipt",
                message: format!(
                    "operation {} cannot move from {:?} to {}",
                    receipt.operation_id, previous, receipt.outcome
                ),
            });
        }
        let directory = self.receipt_dir();
        fs::create_dir_all(&directory).map_err(|error| SaveReadError::Io {
            path: directory.display().to_string(),
            message: error.to_string(),
        })?;
        let path = directory.join(format!("{}.json", receipt.operation_id));
        let text = serde_json::to_string_pretty(receipt).map_err(|error| SaveReadError::Io {
            path: path.display().to_string(),
            message: error.to_string(),
        })?;
        // The authoritative record for one operation must never be truncated in
        // place: a reader that loses the previous valid intent would have no way
        // to tell an interrupted receipt from an untouched target. Stage the new
        // bytes beside the record, flush them, then rename over the old one so a
        // crash leaves either the old record or the new one, never a partial file.
        // Each stage honors its own injected fault so the failure taxonomy can be
        // exercised at create/write/flush/replace independently.
        //
        // Those four stages belong to the *terminal* record: the
        // intent-to-terminal conversion this guard owns. A `pending` intent
        // write never consumes one of them, so an armed stage always fails the
        // authoritative record after the target bytes landed and leaves the
        // durable intent in place for a committed-with-warning recovery.
        let terminal = receipt.outcome != ReceiptOutcome::Pending;
        let staged = path.with_extension("json.scroll-generator-receipt");
        let stage_result = (|| -> Result<(), SaveReadError> {
            if terminal && self.faults.should_fire(FaultPoint::ReceiptCreate) {
                return Err(SaveReadError::InjectedFault {
                    stage: FaultPoint::ReceiptCreate.label().to_string(),
                });
            }
            let mut handle = fs::File::create(&staged).map_err(|error| SaveReadError::Io {
                path: staged.display().to_string(),
                message: error.to_string(),
            })?;
            if terminal && self.faults.should_fire(FaultPoint::ReceiptWrite) {
                return Err(SaveReadError::InjectedFault {
                    stage: FaultPoint::ReceiptWrite.label().to_string(),
                });
            }
            use std::io::Write;
            handle
                .write_all(text.as_bytes())
                .map_err(|error| SaveReadError::Io {
                    path: staged.display().to_string(),
                    message: error.to_string(),
                })?;
            if terminal && self.faults.should_fire(FaultPoint::ReceiptFlush) {
                return Err(SaveReadError::InjectedFault {
                    stage: FaultPoint::ReceiptFlush.label().to_string(),
                });
            }
            handle.flush().map_err(|error| SaveReadError::Io {
                path: staged.display().to_string(),
                message: error.to_string(),
            })?;
            handle.sync_all().map_err(|error| SaveReadError::Io {
                path: staged.display().to_string(),
                message: error.to_string(),
            })?;
            if terminal && self.faults.should_fire(FaultPoint::ReceiptReplace) {
                return Err(SaveReadError::InjectedFault {
                    stage: FaultPoint::ReceiptReplace.label().to_string(),
                });
            }
            replace_durable(&staged, &path)
        })();
        if stage_result.is_err() {
            let _ = fs::remove_file(&staged);
        }
        stage_result
    }
}

/// The process-level cut a deterministic crash harness asks for.
///
/// The production default is [`CrashHook::None`], so an ordinary host performs
/// no extra work: the hook is consulted only inside the restore loop, after the
/// durable per-role journal marker is on disk and before the replacement or the
/// in-process recovery runs. A hooked host terminates the process instead of
/// returning through `finish_restore_failure`, which is what makes the restart
/// classification meaningful rather than a normal rollback.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CrashHook {
    /// Ship behavior: never cut the process.
    #[default]
    None,
    /// Exit the process at the named restore cut, with no recovery running.
    Exit(RestoreCut),
}

/// One named restore cut a crash harness can stop the process at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreCut {
    /// After the role's durable intent is written, before its replacement.
    BeforeReplace(SaveRole),
    /// After the role's replacement but before its completion is recorded.
    AfterReplace(SaveRole),
    /// While staging the first journal update after one role was replaced.
    JournalCreate,
    JournalWrite,
    JournalFlush,
    JournalReplace,
}

impl RestoreCut {
    /// Stable label, including the role, used by the harness and its tests.
    pub fn label(self) -> String {
        match self {
            Self::BeforeReplace(role) => format!("before-replace:{}", role.label()),
            Self::AfterReplace(role) => format!("after-replace:{}", role.label()),
            Self::JournalCreate => "journal-create".to_string(),
            Self::JournalWrite => "journal-write".to_string(),
            Self::JournalFlush => "journal-flush".to_string(),
            Self::JournalReplace => "journal-replace".to_string(),
        }
    }
}

impl SaveRole {
    /// Parse a role back from its journal label.
    pub fn from_label(label: &str) -> Option<Self> {
        [Self::Main, Self::GameBackup, Self::System]
            .into_iter()
            .find(|role| role.label() == label)
    }
}

/// Terminate the process at a named restore cut.
///
/// Only reached through an explicitly armed [`CrashHook`], so no shipped code
/// path calls this. The exit code is fixed so the harness can assert it, and the
/// message goes to stderr so a mistaken production arming is visible.
fn crash_now(cut: &RestoreCut) -> ! {
    eprintln!("deterministic crash cut at {}", cut.label());
    std::process::exit(9);
}

/// Replace one file with `bytes`, durably.
pub fn replace_durable_bytes(
    _source: &Path,
    target: &Path,
    bytes: &[u8],
) -> Result<(), SaveReadError> {
    let prior = read_digest_if_present(SaveRole::Main, target)?;
    let mut stage = SaveStage::create(
        SaveRole::Main,
        target,
        &entropy_id(),
        "rollback",
        bytes,
        &sha256_hex(bytes),
    )?;
    let recovery = stage.path.with_extension("replacement");
    stage.replace_if(&recovery, prior.as_deref(), || {
        if read_digest_if_present(SaveRole::Main, target)? != prior {
            return Err(SaveReadError::SaveChanged {
                path: target.display().to_string(),
            });
        }
        Ok(())
    })
}

/// Write a file and flush it before the caller may rename it.
pub fn write_durable(path: &Path, bytes: &[u8]) -> Result<(), SaveReadError> {
    let handle = fs::File::create(path).map_err(|error| SaveReadError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    flush_bytes(handle, path, bytes)
}

fn flush_bytes(mut handle: fs::File, path: &Path, bytes: &[u8]) -> Result<(), SaveReadError> {
    use std::io::Write;
    handle.write_all(bytes).map_err(|error| SaveReadError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    handle.flush().map_err(|error| SaveReadError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    handle.sync_all().map_err(|error| SaveReadError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    })
}

/// Replace `target` with `staged` in one step.
pub fn replace_durable(staged: &Path, target: &Path) -> Result<(), SaveReadError> {
    fs::rename(staged, target).map_err(|error| SaveReadError::Io {
        path: target.display().to_string(),
        message: error.to_string(),
    })
}

fn entropy_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    format!("{:032x}", nanos ^ (pid << 64))
}

/// Whether a string is one operation id: exactly 32 lowercase hex characters.
pub fn is_operation_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Whether a string is a 64-character hex digest, either case.
pub fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Validate one receipt as untrusted ledger input.
pub fn validate_receipt(receipt: &OperationReceipt) -> Result<(), SaveReadError> {
    if !is_operation_id(&receipt.operation_id) {
        return Err(SaveReadError::TamperedRecord {
            kind: "receipt",
            message: format!(
                "operation id {:?} is not 32 lowercase hex characters",
                receipt.operation_id
            ),
        });
    }
    if receipt
        .candidate_sha256
        .as_deref()
        .is_some_and(|digest| !is_sha256(digest))
    {
        return Err(SaveReadError::TamperedRecord {
            kind: "receipt",
            message: "candidate_sha256 is not a 64-character hex digest".to_string(),
        });
    }
    if let Some(digest) = receipt.installed_sha256.as_deref() {
        if !is_sha256(digest) {
            return Err(SaveReadError::TamperedRecord {
                kind: "receipt",
                message: "installed_sha256 is not a 64-character hex digest".to_string(),
            });
        }
    }
    if let Some(backup_id) = receipt.backup_id.as_deref() {
        if !is_safe_component(backup_id) {
            return Err(SaveReadError::TamperedRecord {
                kind: "receipt",
                message: "backup_id escapes the managed backups root".to_string(),
            });
        }
    }
    Ok(())
}

/// Whether a single path component stays inside the directory that holds it.
pub fn is_safe_component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains(['/', '\\'])
        && !value.contains(':')
        && !value.contains('\0')
}

fn file_name(path: &Path) -> Result<String, SaveReadError> {
    path.file_name()
        .and_then(|value| value.to_str())
        .map(str::to_string)
        .ok_or_else(|| SaveReadError::Io {
            path: path.display().to_string(),
            message: "the save path has no usable file name".to_string(),
        })
}

/// Whether the file at `path` holds exactly the bytes this commit wrote.
fn replaced_by_this_commit(path: &Path, owned_sha256: &str) -> bool {
    match read_digest_if_present(SaveRole::Main, path) {
        Ok(Some(digest)) => digest.eq_ignore_ascii_case(owned_sha256),
        Ok(None) => false,
        Err(_) => false,
    }
}

fn timestamp_label() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{nanos:020}")
}

/// One guarded stage's duration, printed only when the operator asks.
///
/// Off unless `NIOH3_SAVE_TIMING=1`. The acceptance gate reads these lines to
/// attribute a commit's cost to a stage instead of guessing.
fn timing(label: &str, started: std::time::Instant) {
    if std::env::var("NIOH3_SAVE_TIMING")
        .map(|value| value.trim() == "1")
        .unwrap_or(false)
    {
        eprintln!("save-timing\t{label}\t{}", started.elapsed().as_micros());
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::*;
    use std::sync::mpsc;

    #[test]
    fn fault_points_fire_once_across_concurrent_clones_and_can_be_rearmed() {
        let faults = TransactionFaults::default();
        for point in FaultPoint::ALL {
            assert!(!faults.should_fire(point));
            faults.arm(point);
            let fired = AtomicU32::new(0);
            let start = std::sync::Barrier::new(8);
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    let faults = faults.clone();
                    let fired = &fired;
                    let start = &start;
                    scope.spawn(move || {
                        start.wait();
                        if faults.should_fire(point) {
                            fired.fetch_add(1, Ordering::SeqCst);
                        }
                    });
                }
            });
            assert_eq!(fired.load(Ordering::SeqCst), 1, "{}", point.label());
            assert!(!faults.should_fire(point));
            faults.arm(point);
            assert!(faults.should_fire(point));
            assert!(!faults.should_fire(point));
        }
    }

    struct CountedReader<'a> {
        remaining: usize,
        consumed: &'a std::cell::Cell<usize>,
        interrupted: bool,
    }

    impl std::io::Read for CountedReader<'_> {
        fn read(&mut self, target: &mut [u8]) -> std::io::Result<usize> {
            if self.interrupted {
                self.interrupted = false;
                return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
            }
            let count = target.len().min(self.remaining);
            target[..count].fill(0x5A);
            self.remaining -= count;
            self.consumed.set(self.consumed.get() + count);
            Ok(count)
        }
    }

    #[test]
    fn bounded_save_rejects_metadata_before_reading_or_allocating() {
        for (role, maximum) in [
            (SaveRole::Main, crate::crypto::USER_CONTAINER_BYTES as u64),
            (
                SaveRole::GameBackup,
                crate::crypto::USER_CONTAINER_BYTES as u64,
            ),
            (SaveRole::System, SYSTEM_COMPANION_MAX_BYTES),
        ] {
            for (length, expected) in [
                (maximum + 1, None),
                (u64::MAX, None),
                (3, Some(maximum + 1)),
            ] {
                let consumed = std::cell::Cell::new(0);
                let initialized = std::cell::Cell::new(false);
                let result = consume_save_bytes(
                    role,
                    Path::new("owned-save.bin"),
                    CountedReader {
                        remaining: 4096,
                        consumed: &consumed,
                        interrupted: false,
                    },
                    length,
                    expected,
                    |_| initialized.set(true),
                    |_, _| {},
                );
                assert!(matches!(
                    result,
                    Err(SaveReadError::InvalidTransform { .. })
                ));
                assert_eq!(consumed.get(), 0);
                assert!(
                    !initialized.get(),
                    "invalid metadata must precede state allocation"
                );
            }
        }
    }

    #[test]
    fn system_file_grown_by_a_game_update_is_read_whole() {
        let consumed = std::cell::Cell::new(0);
        let initialized = std::cell::Cell::new(false);
        let result = consume_save_bytes(
            SaveRole::System,
            Path::new("owned-account/SYSTEMSAVEDATA00/SAVEDATA.BIN"),
            CountedReader {
                remaining: 235_896,
                consumed: &consumed,
                interrupted: false,
            },
            235_896,
            None,
            |_| initialized.set(true),
            |_, _| {},
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(consumed.get(), 235_896);
        assert!(initialized.get());
    }

    #[test]
    fn bounded_save_rejects_recorded_length_mismatch_before_reading() {
        let consumed = std::cell::Cell::new(0);
        let result = consume_save_bytes(
            SaveRole::System,
            Path::new("owned-save.bin"),
            CountedReader {
                remaining: 3,
                consumed: &consumed,
                interrupted: false,
            },
            3,
            Some(4),
            |_| (),
            |_, _| {},
        );
        assert!(matches!(
            result,
            Err(SaveReadError::IntegrityMismatch { .. })
        ));
        assert_eq!(consumed.get(), 0);
    }

    #[test]
    fn bounded_save_detects_growth_and_shrinkage_without_a_race() {
        for role in [SaveRole::Main, SaveRole::GameBackup, SaveRole::System] {
            for remaining in [5, 4096] {
                let consumed = std::cell::Cell::new(0);
                let result = consume_save_bytes(
                    role,
                    Path::new("owned-save.bin"),
                    CountedReader {
                        remaining,
                        consumed: &consumed,
                        interrupted: false,
                    },
                    8,
                    None,
                    |_| (),
                    |_, _| {},
                );
                assert!(matches!(result, Err(SaveReadError::SaveChanged { .. })));
                assert_eq!(
                    consumed.get(),
                    remaining.min(9),
                    "growth must stop after one extra byte"
                );
            }
        }
    }

    #[test]
    fn bounded_save_hashes_every_chunk_and_the_partial_tail() {
        use sha2::{Digest, Sha256};

        let mut bytes = vec![0x3C; 2 * 64 * 1024 + 17];
        bytes[2 * 64 * 1024..].copy_from_slice(b"distinct-end-tail");
        let digest = consume_save_bytes(
            SaveRole::GameBackup,
            Path::new("owned-save.bin"),
            std::io::Cursor::new(&bytes),
            bytes.len() as u64,
            None,
            |_| Sha256::new(),
            |digest, chunk| digest.update(chunk),
        )
        .unwrap();
        assert_eq!(format!("{:x}", digest.finalize()), sha256_hex(&bytes));
        assert_ne!(sha256_hex(&bytes), sha256_hex(&bytes[..2 * 64 * 1024]));
    }

    #[test]
    fn bounded_save_retries_an_interrupted_read() {
        let consumed = std::cell::Cell::new(0);
        let observed = consume_save_bytes(
            SaveRole::Main,
            Path::new("owned-save.bin"),
            CountedReader {
                remaining: 8,
                consumed: &consumed,
                interrupted: true,
            },
            8,
            None,
            |_| 0usize,
            |count, chunk| *count += chunk.len(),
        )
        .unwrap();
        assert_eq!(observed, 8);
        assert_eq!(consumed.get(), 8);
    }

    #[test]
    fn recovery_digests_bound_all_roles_and_preserve_missing_files() {
        let root = TempRoot::new("digest-bounds");
        let save = write_generation(&root.0);
        for (role, path) in related_save_paths(&save) {
            let file = fs::File::create(&path).unwrap();
            file.set_len(maximum_save_bytes(role) + 1).unwrap();
            drop(file);
            let before = fs::metadata(&path).unwrap();
            assert!(matches!(
                read_digest_if_present(role, &path),
                Err(SaveReadError::InvalidTransform { .. })
            ));
            assert_eq!(
                fs::metadata(&path).unwrap().modified().unwrap(),
                before.modified().unwrap()
            );
            fs::remove_file(&path).unwrap();
            assert_eq!(read_digest_if_present(role, &path).unwrap(), None);
        }
    }

    #[test]
    fn checkpoint_copy_rechecks_role_bounds_after_the_baseline() {
        for role in [SaveRole::GameBackup, SaveRole::System] {
            let root = TempRoot::new("checkpoint-bounds");
            let save = write_generation(&root.0);
            let baseline = capture_related_fingerprints(&save).unwrap();
            let path = related_save_paths(&save)
                .into_iter()
                .find(|(current, _)| *current == role)
                .unwrap()
                .1;
            let file = fs::File::create(&path).unwrap();
            file.set_len(16 * 1024 * 1024).unwrap();
            drop(file);
            let before = fs::metadata(&path).unwrap();
            let host = SaveTransactionHost::new(&root.0.join("state"));
            let result = host.write_backup(&"a".repeat(32), "edit", &baseline);
            assert!(matches!(
                result,
                Err(SaveReadError::InvalidTransform { .. })
            ));
            assert_eq!(fs::metadata(&path).unwrap().len(), before.len());
            assert_eq!(
                fs::metadata(&path).unwrap().modified().unwrap(),
                before.modified().unwrap()
            );
            assert_eq!(fs::read(&save).unwrap(), b"main-generation");
        }
    }
    /// A task-local fixture root that removes itself when the test ends.
    struct TempRoot(PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            let root = std::env::temp_dir().join(format!(
                "nioh3-save-txn-{label}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_generation(root: &Path) -> PathBuf {
        let account = root.join("76561198000000000");
        let save = account.join("SAVEDATA00").join("SAVEDATA.BIN");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        fs::create_dir_all(account.join("SYSTEMSAVEDATA00")).unwrap();
        fs::write(&save, b"main-generation").unwrap();
        fs::write(save.parent().unwrap().join("BACKUP.BIN"), b"game-backup").unwrap();
        fs::write(
            account.join("SYSTEMSAVEDATA00").join("SAVEDATA.BIN"),
            b"system-save",
        )
        .unwrap();
        save
    }

    fn backup_path(save: &Path) -> PathBuf {
        save.parent().unwrap().join("BACKUP.BIN")
    }

    /// One receipt for the atomic-replacement cases, independent of a save.
    fn receipt_record(operation_id: &str, outcome: ReceiptOutcome) -> OperationReceipt {
        OperationReceipt {
            operation_id: operation_id.to_string(),
            kind: "edit".to_string(),
            outcome,
            candidate_sha256: Some("a".repeat(64)),
            installed_sha256: (outcome == ReceiptOutcome::Committed).then(|| "a".repeat(64)),
            backup_id: Some("backup-20260920".to_string()),
            message: None,
        }
    }

    #[test]
    fn the_transition_table_is_the_model_checked_one() {
        let spec = include_str!("../../../spec/save_commit/SaveCommit.tla");
        let table = spec.split("CoreTransitions ==").nth(1).unwrap();
        let table = table.split('}').next().unwrap();
        let words = table.split('"').skip(1).step_by(2).collect::<Vec<_>>();
        assert_eq!(words.len() % 2, 0);
        let allowed = words
            .chunks(2)
            .map(|pair| (pair[0].to_string(), pair[1].to_string()))
            .collect::<Vec<_>>();
        let previous = std::iter::once(None).chain(ReceiptOutcome::ALL.map(Some));
        for from in previous {
            for to in ReceiptOutcome::ALL {
                let edge = (
                    from.map_or("none", ReceiptOutcome::label).to_string(),
                    to.label().to_string(),
                );
                assert_eq!(
                    to.may_follow(from),
                    allowed.contains(&edge),
                    "{from:?} -> {to}"
                );
            }
        }
        for outcome in ReceiptOutcome::ALL {
            let parsed: ReceiptOutcome =
                serde_json::from_value(serde_json::json!(outcome.label())).unwrap();
            assert_eq!(parsed, outcome);
        }
        assert!(serde_json::from_value::<ReceiptOutcome>(serde_json::json!("unknown")).is_err());
    }

    #[test]
    fn write_main_requires_a_matching_product_kind_and_command_before_checkpoint() {
        let root = TempRoot::new("product-discriminator");
        let save = write_generation(&root.0);
        let before = fs::read(&save).unwrap();
        let host = SaveTransactionHost::new(&root.0.join("state")).without_quiescence_delay();
        let plan = host
            .plan_edit(&save, &sha256_hex(&before), Vec::new())
            .unwrap();
        host.store_plan(&plan).unwrap();
        let path = host.plan_dir().join(format!("{}.json", plan.plan_id));
        assert_eq!(host.load_plan_untrusted(&plan.plan_id).unwrap(), plan);
        let valid = serde_json::to_value(&plan).unwrap();
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove("product");
        let mut wrong_kind = valid.clone();
        wrong_kind["kind"] = serde_json::json!("Install");
        let mut wrong_command = valid.clone();
        wrong_command["command"] = serde_json::json!({"RestoreFromBackup":{"backup_id":"foreign"}});
        let mut raw = valid.clone();
        raw["command"] = serde_json::json!({"WriteMain":{"bytes":[42]}});
        let mut no_transform = valid;
        no_transform["product"] = Value::Null;
        for bad in [missing, wrong_kind, wrong_command, raw, no_transform] {
            fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
            assert!(matches!(
                host.commit_by_id(&plan.plan_id),
                Err(SaveReadError::TamperedRecord { .. })
            ));
            let decoded: SavePlan = serde_json::from_value(bad).unwrap();
            assert!(matches!(
                host.commit(&decoded),
                Err(SaveReadError::TamperedRecord { .. })
            ));
            assert_eq!(fs::read(&save).unwrap(), before);
            assert!(!host.backup_root().exists());
            assert_eq!(host.receipt(&plan.plan_id).unwrap(), None);
        }
    }

    fn resign_fixture(root: &TempRoot, host: &SaveTransactionHost) -> (SavePlan, Vec<u8>) {
        let save = root.0.join("123/SAVEDATA00/SAVEDATA.BIN");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        let container = |account: u64, sentinel: u8| {
            let mut plain = vec![0; crate::USER_SAVE_BYTES];
            plain[..crate::USER_SAVE_MAGIC.len()].copy_from_slice(crate::USER_SAVE_MAGIC);
            let offset = crate::resign::HEADER_ACCOUNT_OFFSET;
            plain[offset..offset + 8].copy_from_slice(&account.to_le_bytes());
            plain[0x200] = sentinel;
            crate::patch_user_checksum(&mut plain).unwrap();
            crate::encrypt_container(&plain).unwrap()
        };
        let before = container(123, 1);
        fs::write(&save, &before).unwrap();
        let plan = host
            .plan_product(
                PlanKind::Edit,
                &save,
                &sha256_hex(&before),
                ProductPlanData::Resign {
                    source: container(456, 2),
                    game: crate::UserLayout::Legacy,
                },
            )
            .unwrap();
        (plan, before)
    }

    #[test]
    fn in_memory_resign_replays_the_donor_through_the_guarded_transaction() {
        let root = TempRoot::new("resign-product");
        let host = SaveTransactionHost::new(&root.0.join("state")).without_quiescence_delay();
        let (plan, before) = resign_fixture(&root, &host);
        let save = plan.save_path.clone();
        assert!(host.store_plan(&plan).is_err());
        assert!(serde_json::to_vec(&plan).is_err());
        assert_eq!(fs::read(&save).unwrap(), before);
        let receipt = host.commit(&plan).unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        let checkpoint = host.backup_dir(receipt.backup_id.as_deref().unwrap());
        assert_eq!(fs::read(checkpoint.join("SAVEDATA.BIN")).unwrap(), before);
        let installed = crate::DecryptedSave::from_container(&fs::read(&save).unwrap()).unwrap();
        assert_eq!(
            crate::resign::header_account(installed.as_bytes()).unwrap(),
            123
        );
        assert_eq!(installed.as_bytes()[0x200], 2);
        assert_eq!(
            receipt.installed_sha256,
            Some(sha256_hex(&fs::read(&save).unwrap()))
        );
        assert!(!host.replacement_path(&plan.plan_id).exists());
        assert!(!fs::read_dir(save.parent().unwrap())
            .unwrap()
            .any(|entry| entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("displaced")));
    }

    #[test]
    fn interruption_before_replace_keeps_candidate_and_backup_but_no_installed_digest() {
        let root = TempRoot::new("before-replace");
        let state = root.0.join("state");
        let host = SaveTransactionHost::new(&state).without_quiescence_delay();
        let (plan, before) = resign_fixture(&root, &host);
        host.faults().arm(FaultPoint::AfterReceipt);
        assert!(matches!(
            host.commit(&plan),
            Err(SaveReadError::InjectedFault { .. })
        ));
        let restarted = SaveTransactionHost::new(&state);
        let pending = restarted.receipt(&plan.plan_id).unwrap().unwrap();
        assert_eq!(pending.outcome, ReceiptOutcome::Pending);
        assert!(pending.candidate_sha256.is_some());
        assert_ne!(
            pending.candidate_sha256.as_deref(),
            Some(plan.source_sha256.as_str())
        );
        assert_eq!(pending.installed_sha256, None);
        let settled = restarted
            .settle_unresolved(
                &plan.plan_id,
                &plan.save_path,
                Some(&plan.source_sha256),
                false,
            )
            .unwrap()
            .unwrap();
        assert_eq!(settled.outcome, ReceiptOutcome::NotCommitted);
        assert_eq!(settled.installed_sha256, None);
        assert_eq!(settled.backup_id, pending.backup_id);
        assert_eq!(
            fs::read(
                restarted
                    .backup_dir(settled.backup_id.as_deref().unwrap())
                    .join("SAVEDATA.BIN")
            )
            .unwrap(),
            before
        );
        assert_eq!(fs::read(plan.save_path).unwrap(), before);
    }

    #[cfg(windows)]
    fn assert_external_generation_preserved(rollback: bool) {
        const EXTERNAL: &[u8] = b"external generation C";
        let root = TempRoot::new("displacement");
        let state = root.0.join("state");
        let host = SaveTransactionHost::new(&state).without_quiescence_delay();
        let (plan, before) = resign_fixture(&root, &host);
        if rollback {
            host.faults().arm(FaultPoint::AfterReplace);
        }
        // Pause after the last owner check. The independent writer does not
        // take Studio's lock and must finish before publication continues.
        let marker = host.replacement_path(&plan.plan_id);
        let (send, observed) = mpsc::channel();
        BEFORE_PUBLICATION.set(Some(Box::new(move |target, stage| {
            if stage
                .file_name()
                .unwrap()
                .to_string_lossy()
                .contains("-rollback-")
                == rollback
            {
                let pending = fs::read(&marker).unwrap();
                let path = target.to_path_buf();
                std::thread::spawn(move || fs::write(path, EXTERNAL))
                    .join()
                    .unwrap()
                    .unwrap();
                send.send(pending).unwrap();
            }
        })));
        let result = host.commit(&plan);
        BEFORE_PUBLICATION.set(None);
        assert!(
            matches!(result, Err(SaveReadError::CommitUncertain { .. })),
            "{result:?}"
        );
        let pending: ReplacementIntent =
            serde_json::from_slice(&observed.try_recv().unwrap()).unwrap();
        let saved = plan.save_path.with_file_name(&pending.displaced_backup);
        assert_eq!(fs::read(&saved).unwrap(), EXTERNAL);
        assert_eq!(
            sha256_hex(&fs::read(&plan.save_path).unwrap()),
            pending.staged_sha256
        );
        let restarted = SaveTransactionHost::new(&state);
        let receipt = restarted.receipt(&plan.plan_id).unwrap().unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Uncertain);
        assert_eq!(receipt.installed_sha256, None);
        let message = receipt.message.as_deref().unwrap();
        assert!(message.contains(&pending.displaced_backup));
        assert!(message.contains(&sha256_hex(EXTERNAL)));
        let expected_prior = if rollback {
            receipt.candidate_sha256.clone().unwrap()
        } else {
            sha256_hex(&before)
        };
        assert_eq!(pending.expected_prior_sha256, Some(expected_prior));
        let checkpoint = restarted.backup_dir(receipt.backup_id.as_deref().unwrap());
        assert_eq!(fs::read(checkpoint.join("SAVEDATA.BIN")).unwrap(), before);
        let settle = |ack| {
            restarted
                .settle_unresolved(
                    &plan.plan_id,
                    &plan.save_path,
                    Some(&plan.source_sha256),
                    ack,
                )
                .unwrap()
                .unwrap()
        };
        assert_eq!(settle(false).outcome, ReceiptOutcome::Uncertain);
        assert!(fenced(&restarted, &plan.save_path));
        let acknowledged = settle(true);
        assert_eq!(acknowledged.outcome, ReceiptOutcome::Acknowledged);
        assert_eq!(acknowledged.installed_sha256, None);
        let warning = acknowledged.message.unwrap();
        assert!(warning.contains(&pending.displaced_backup));
        assert!(warning.contains(&sha256_hex(EXTERNAL)));
        assert_eq!(fs::read(saved).unwrap(), EXTERNAL);
    }

    #[cfg(windows)]
    #[test]
    fn forward_replace_preserves_external_bytes_after_the_last_check() {
        assert_external_generation_preserved(false);
    }

    #[cfg(windows)]
    #[test]
    fn rollback_replace_preserves_external_bytes_after_the_last_check() {
        assert_external_generation_preserved(true);
    }

    #[cfg(windows)]
    #[test]
    fn publication_rejects_a_modified_or_byte_identical_substituted_stage() {
        for substitute in [false, true] {
            let root = TempRoot::new("stage-swap");
            let save = root.0.join("SAVEDATA.BIN");
            fs::write(&save, b"prior").unwrap();
            let bytes = b"prepared";
            let mut stage = SaveStage::create(
                SaveRole::Main,
                &save,
                &entropy_id(),
                "install",
                bytes,
                &sha256_hex(bytes),
            )
            .unwrap();
            let name = stage.path.clone();
            let recovery = root.0.join("pending.replacement");
            let result = stage.replace_if(&recovery, Some(&sha256_hex(b"prior")), || {
                if substitute {
                    let other = name.with_extension("other");
                    fs::write(&other, bytes).unwrap();
                    fs::rename(other, &name).unwrap();
                } else {
                    fs::write(&name, b"modified").unwrap();
                }
                Ok(())
            });
            assert!(result.is_err());
            assert!(!recovery.exists());
            drop(stage);
            assert_eq!(fs::read(&save).unwrap(), b"prior");
            if substitute {
                assert_eq!(fs::read(name).unwrap(), bytes);
            }
        }
    }

    #[test]
    fn forward_install_reopens_every_checkpoint_file_and_manifest() {
        let root = TempRoot::new("persisted-checkpoint");
        let save = write_generation(&root.0);
        let before = fs::read(&save).unwrap();
        let host = SaveTransactionHost::new(&root.0.join("state")).without_quiescence_delay();
        let plan = host
            .plan_edit(&save, &sha256_hex(&before), Vec::new())
            .unwrap();
        let main = &plan.baseline[0];
        let checkpoint = host
            .write_backup(&plan.plan_id, "edit", &plan.baseline)
            .unwrap();
        let directory = host.backup_dir(&checkpoint.id);
        fs::create_dir_all(host.receipt_dir()).unwrap();
        let output = b"new generation";
        for name in [
            "SAVEDATA.BIN",
            "BACKUP.BIN",
            "SYSTEMSAVEDATA.BIN",
            "backup-manifest.json",
        ] {
            let path = directory.join(name);
            let original = fs::read(&path).unwrap();
            let mut damaged = original.clone();
            damaged[0] ^= 1;
            fs::write(&path, damaged).unwrap();
            assert!(
                host.install(&plan, &checkpoint, main, output, &sha256_hex(output))
                    .is_err(),
                "{name}"
            );
            assert_eq!(fs::read(&save).unwrap(), before);
            fs::write(&path, original).unwrap();
        }
        host.install(&plan, &checkpoint, main, output, &sha256_hex(output))
            .unwrap();
        assert_eq!(fs::read(&save).unwrap(), output);
    }

    #[test]
    fn rollback_authenticates_truncated_foreign_and_valid_checkpoints() {
        for damage in [
            Some(b"short".as_slice()),
            Some(b"fake-generation".as_slice()),
            None,
        ] {
            let root = TempRoot::new("rollback-identity");
            let save = write_generation(&root.0);
            let before = fs::read(&save).unwrap();
            let host = SaveTransactionHost::new(&root.0.join("state")).without_quiescence_delay();
            let plan = host
                .plan_edit(&save, &sha256_hex(&before), Vec::new())
                .unwrap();
            let main = &plan.baseline[0];
            let checkpoint = host
                .write_backup(&plan.plan_id, "edit", &plan.baseline)
                .unwrap();
            let saved = host.backup_dir(&checkpoint.id).join("SAVEDATA.BIN");
            fs::create_dir_all(host.receipt_dir()).unwrap();
            let output = b"owned generation";
            let owned = sha256_hex(output);
            host.install(&plan, &checkpoint, main, output, &owned)
                .unwrap();
            if let Some(damaged) = damage {
                fs::write(&saved, damaged).unwrap();
            }
            host.faults().arm(FaultPoint::AfterReplace);
            let failure = InstallFailure::AfterRename(
                host.verify_installed(&save, output.len() as u64, &owned, &main.sha256)
                    .unwrap_err(),
            );
            let target =
                host.recover_install(&failure, main, &checkpoint.id, &owned, &plan.plan_id);
            let (outcome, message, digest) = target.record("readback failed", &owned);
            assert_eq!(outcome, ReceiptOutcome::Uncertain);
            if let Some(damaged) = damage {
                assert!(matches!(target, FailedCommitTarget::RecoveryFailed { .. }));
                assert_eq!(fs::read(&save).unwrap(), output);
                assert_eq!(digest.as_deref(), Some(owned.as_str()));
                assert!(message.contains(&main.sha256));
                // A matching pair of foreign disk files cannot prove no write.
                fs::write(&save, damaged).unwrap();
                assert!(host
                    .target_matches_checkpoint(main, &checkpoint.id)
                    .is_err());

                // Even a manifest rewritten to match this foreign generation
                // cannot supersede the source recorded in the outer intent.
                let mut manifest = checkpoint.manifest;
                let entry = &mut manifest.backup_files[0];
                entry.size = damaged.len() as u64;
                entry.sha256 = sha256_hex(damaged);
                crate::backup::write_backup_manifest(&host.backup_dir(&checkpoint.id), &manifest)
                    .unwrap();
                let mut intent = receipt_record(&plan.plan_id, ReceiptOutcome::Pending);
                intent.candidate_sha256 = digest;
                intent.backup_id = Some(checkpoint.id);
                host.write_receipt(&intent).unwrap();
                let unresolved = host
                    .settle_unresolved(&plan.plan_id, &save, Some(&main.sha256), false)
                    .unwrap()
                    .unwrap();
                assert_eq!(unresolved.outcome, ReceiptOutcome::Pending);
            } else {
                assert_eq!(target, FailedCommitTarget::Restored);
                assert_eq!(digest, None);
                assert_eq!(fs::read(&save).unwrap(), before);
                assert!(host
                    .target_matches_checkpoint(main, &checkpoint.id)
                    .unwrap());
            }
        }
    }

    #[test]
    fn save_stages_are_exclusive_verified_and_clean_up_only_their_own_file() {
        let root = TempRoot::new("stage-ownership");
        let save = write_generation(&root.0);
        let before = fs::read(&save).unwrap();
        for purpose in ["install", "rollback", "restore"] {
            let create = |id: &str, bytes: &[u8]| {
                SaveStage::create(
                    SaveRole::Main,
                    &save,
                    id,
                    purpose,
                    bytes,
                    &sha256_hex(bytes),
                )
            };
            let id = "1".repeat(32);
            let mut first = create(&id, b"first").unwrap();
            let other = create(&"2".repeat(32), b"other").unwrap();
            assert_ne!(first.path, other.path);
            assert!(create(&id, b"intruder").is_err());
            assert_eq!(fs::read(&first.path).unwrap(), b"first");
            fs::write(&first.path, b"wrong").unwrap();
            assert!(matches!(
                first.replace_if(
                    &root.0.join("unused.replacement"),
                    Some(&sha256_hex(&before)),
                    || Ok(())
                ),
                Err(SaveReadError::IntegrityMismatch { .. })
            ));
            assert_eq!(fs::read(&save).unwrap(), before);
            let first_path = first.path.clone();
            drop(first);
            assert!(!first_path.exists());
            assert_eq!(fs::read(&other.path).unwrap(), b"other");
            let other_path = other.path.clone();
            drop(other);
            assert!(!other_path.exists());
        }
    }

    #[test]
    fn save_directory_lock_excludes_another_process_and_releases_on_drop() {
        const PROBE: &str = "NIOH3_TEST_SAVE_DIRECTORY_LOCK_PROBE";
        if let Some(mode) = std::env::var_os(PROBE) {
            let save = std::env::current_dir().unwrap().join("SAVEDATA.BIN");
            assert_eq!(fs::read(&save).unwrap(), b"main-generation");
            if mode == "exit-held" {
                let _held = lock_save_directory(&save).unwrap();
                println!("directory lock probe executed");
                std::io::Write::flush(&mut std::io::stdout()).unwrap();
                std::process::exit(0);
            }
            assert_eq!(lock_save_directory(&save).is_ok(), mode == "free");
            println!("directory lock probe executed");
            return;
        }

        let root = TempRoot::new("directory-lock");
        let save = write_generation(&root.0);
        let probe = |mode: &str| {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("save_directory_lock_excludes_another_process_and_releases_on_drop")
                .arg("--nocapture")
                .env(PROBE, mode)
                .current_dir(save.parent().unwrap())
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("directory lock probe executed"),
                "{stdout} {}",
                String::from_utf8_lossy(&output.stderr)
            );
        };
        let guard = lock_save_directory(&save).unwrap();
        assert!(lock_save_directory(&save).is_err());
        let host = SaveTransactionHost::new(&root.0.join("state")).without_quiescence_delay();
        let plan = host
            .plan_edit(&save, &sha256_hex(b"main-generation"), Vec::new())
            .unwrap();
        assert!(matches!(host.commit(&plan), Err(SaveReadError::Io { .. })));
        assert!(!host.backup_root().exists());
        probe("busy");
        drop(guard);
        probe("free");
        probe("exit-held");
        #[cfg(windows)]
        assert!(!save.with_file_name(".scroll-generator.lock").exists());
        drop(lock_save_directory(&save).unwrap());
        assert_eq!(fs::read(&save).unwrap(), b"main-generation");
    }

    #[test]
    fn save_directory_lock_recovers_from_stale_lock_file_and_cleans_up_on_drop() {
        let root = TempRoot::new("stale-directory-lock");
        let save = write_generation(&root.0);
        let lock_path = save.with_file_name(".scroll-generator.lock");
        fs::write(&lock_path, b"").unwrap();
        let guard = lock_save_directory(&save).unwrap();
        assert!(lock_save_directory(&save).is_err());
        drop(guard);
        #[cfg(windows)]
        assert!(!lock_path.exists());
        #[cfg(not(windows))]
        {
            assert_eq!(fs::read(&lock_path).unwrap(), b"");
            let guard = lock_save_directory(&save).unwrap();
            fs::write(&lock_path, b"unused sentinel").unwrap();
            assert!(lock_save_directory(&save).is_err());
            drop(guard);
            drop(lock_save_directory(&save).unwrap());
            assert_eq!(fs::read(&lock_path).unwrap(), b"unused sentinel");
        }
        assert_eq!(fs::read(&save).unwrap(), b"main-generation");
    }

    #[cfg(windows)]
    #[test]
    fn directory_lock_preserves_nonempty_and_read_only_sentinels() {
        let root = TempRoot::new("unexpected-lock");
        let save = write_generation(&root.0);
        let lock = save.with_file_name(".scroll-generator.lock");
        fs::write(&lock, b"not an empty sentinel").unwrap();
        assert!(matches!(
            lock_save_directory(&save),
            Err(SaveReadError::TamperedRecord {
                kind: "save directory lock",
                ..
            })
        ));
        assert_eq!(fs::read(&lock).unwrap(), b"not an empty sentinel");

        fs::write(&lock, b"").unwrap();
        let original = fs::metadata(&lock).unwrap().permissions();
        let mut read_only = original.clone();
        read_only.set_readonly(true);
        fs::set_permissions(&lock, read_only).unwrap();
        assert!(
            matches!(lock_save_directory(&save), Err(SaveReadError::Io { message, .. }) if message.contains("retry"))
        );
        assert_eq!(fs::read(&lock).unwrap(), b"");
        fs::set_permissions(&lock, original).unwrap();
        drop(lock_save_directory(&save).unwrap());
        assert!(!lock.exists());
    }

    #[test]
    fn busy_directory_does_not_settle_or_corrupt_the_operation_and_can_be_retried() {
        let root = TempRoot::new("retry-lock");
        let save = write_generation(&root.0);
        let host = SaveTransactionHost::new(&root.0.join("state"));
        let id = entropy_id();
        let source = sha256_hex(&fs::read(&save).unwrap());
        orphan_pending(&host, &id, &"f".repeat(64));
        let guard = lock_save_directory(&save).unwrap();
        assert!(
            matches!(host.settle_unresolved(&id, &save, Some(&source), true),
            Err(SaveReadError::Io { message, .. }) if message.contains("retry"))
        );
        assert_eq!(
            host.receipt(&id).unwrap().unwrap().outcome,
            ReceiptOutcome::Pending
        );
        drop(guard);
        let receipt = host
            .settle_unresolved(&id, &save, Some(&source), false)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::NotCommitted);
        assert_eq!(receipt.installed_sha256, None);
    }

    #[test]
    fn failed_staging_never_rolls_back_another_writers_identical_output() {
        let root = TempRoot::new("foreign-output");
        let save = write_generation(&root.0);
        let host = SaveTransactionHost::new(&root.0.join("state"));
        let baseline = capture_related_fingerprints(&save).unwrap();
        let checkpoint = host.write_backup(&entropy_id(), "edit", &baseline).unwrap();
        let output = b"matching external write";
        fs::write(&save, output).unwrap();
        let failure = InstallFailure::BeforeRename(SaveReadError::SaveChanged {
            path: save.display().to_string(),
        });
        assert_eq!(
            host.recover_install(
                &failure,
                &baseline[0],
                &checkpoint.id,
                &sha256_hex(output),
                &entropy_id()
            ),
            FailedCommitTarget::Unproven
        );
        assert_eq!(fs::read(&save).unwrap(), output);
        assert!(host
            .rollback(
                &baseline[0],
                &checkpoint.id,
                &sha256_hex(b"other"),
                &entropy_id()
            )
            .is_err());
        assert_eq!(fs::read(&save).unwrap(), output);
    }

    #[test]
    fn a_failed_rollback_keeps_the_digest_that_can_settle_it() {
        let root = TempRoot::new("rollback-kept");
        let save = write_generation(&root.0.join("saves"));
        let owned = sha256_hex(&fs::read(&save).unwrap());
        let host = SaveTransactionHost::new(&root.0.join("state"));
        let operation_id = "55555555555555555555555555555555";
        let (outcome, message, candidate_sha256) = FailedCommitTarget::RecoveryFailed {
            rollback_error: "disk full".to_string(),
        }
        .record("readback failed", &owned);
        assert_eq!(outcome, ReceiptOutcome::Uncertain);
        assert_eq!(candidate_sha256.as_deref(), Some(owned.as_str()));
        orphan_pending(&host, operation_id, &"c".repeat(64));
        let mut receipt = receipt_record(operation_id, outcome);
        receipt.candidate_sha256 = candidate_sha256;
        receipt.message = Some(message);
        host.write_receipt(&receipt).unwrap();
        let settled = host
            .settle_unresolved(operation_id, &save, None, false)
            .unwrap()
            .unwrap();
        assert_eq!(settled.outcome, ReceiptOutcome::Committed);
        assert_eq!(settled.settlement_proof(), None);
        assert!(settled.message.unwrap().contains("disk full"));
    }

    #[test]
    fn the_outer_record_releases_a_commit_whose_core_record_never_landed() {
        let root = TempRoot::new("outer-commit");
        let save = write_generation(&root.0.join("saves"));
        let host = SaveTransactionHost::new(&root.0.join("state"));
        let operation_id = "66666666666666666666666666666666";
        // The game saved since, so the bytes no longer prove the commit.
        orphan_pending(&host, operation_id, &"c".repeat(64));
        assert!(fenced(&host, &save));
        let receipt = host.record_outer_commit(operation_id).unwrap().unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        assert!(!fenced(&host, &save));
        assert_eq!(
            host.record_outer_commit("77777777777777777777777777777777")
                .unwrap(),
            None
        );
    }

    #[test]
    fn a_terminal_receipt_is_never_rewritten() {
        let root = TempRoot::new("receipt-terminal");
        let host = SaveTransactionHost::new(&root.0);
        let operation_id = "88888888888888888888888888888888";
        host.write_receipt(&receipt_record(operation_id, ReceiptOutcome::Pending))
            .unwrap();
        host.write_receipt(&receipt_record(operation_id, ReceiptOutcome::Committed))
            .unwrap();
        for outcome in ReceiptOutcome::ALL {
            let error = host
                .write_receipt(&receipt_record(operation_id, outcome))
                .unwrap_err();
            assert!(
                matches!(error, SaveReadError::TamperedRecord { .. }),
                "{outcome}"
            );
        }
    }

    /// A pending write left by a killed process, whose checkpoint bundle is
    /// gone (the user recycled it), so the fence cannot identify its target.
    fn orphan_pending(host: &SaveTransactionHost, operation_id: &str, installed: &str) {
        let mut intent = receipt_record(operation_id, ReceiptOutcome::Pending);
        intent.candidate_sha256 = Some(installed.to_string());
        host.write_receipt(&intent).unwrap();
    }

    fn fenced(host: &SaveTransactionHost, save: &Path) -> bool {
        matches!(
            host.require_no_unresolved_operation(save, WriteScope::MainOnly),
            Err(SaveReadError::UnresolvedTargetOperation { .. })
        )
    }

    #[test]
    fn pending_replacement_fences_a_matching_output_even_if_the_failure_receipt_was_lost() {
        let root = TempRoot::new("pending-replacement");
        let save = write_generation(&root.0);
        let output = sha256_hex(&fs::read(&save).unwrap());
        let host = SaveTransactionHost::new(&root.0.join("state"));
        let operation = entropy_id();
        orphan_pending(&host, &operation, &output);
        let intent = ReplacementIntent {
            role: SaveRole::Main,
            displaced_backup: format!(".scroll-generator-displaced-{}.bak", entropy_id()),
            expected_prior_sha256: Some(sha256_hex(b"prior")),
            staged_sha256: output,
        };
        let displaced = save.with_file_name(&intent.displaced_backup);
        fs::write(&displaced, b"external generation").unwrap();
        write_durable(
            &host.replacement_path(&operation),
            &serde_json::to_vec(&intent).unwrap(),
        )
        .unwrap();
        let restarted = SaveTransactionHost::new(&root.0.join("state"));
        let receipt = restarted
            .settle_unresolved(&operation, &save, None, false)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Pending);
        assert_eq!(receipt.installed_sha256, None);
        assert!(receipt.message.unwrap().contains(&intent.displaced_backup));
        assert_eq!(
            restarted
                .record_outer_commit(&operation)
                .unwrap()
                .unwrap()
                .outcome,
            ReceiptOutcome::Pending
        );
        assert!(fenced(&restarted, &save));
        assert_eq!(fs::read(displaced).unwrap(), b"external generation");
    }

    #[test]
    fn old_pending_digest_is_only_a_candidate_until_disk_proof() {
        let root = TempRoot::new("legacy-candidate");
        let save = write_generation(&root.0);
        let output = sha256_hex(&fs::read(&save).unwrap());
        let host = SaveTransactionHost::new(&root.0.join("state"));
        let id = entropy_id();
        let legacy = serde_json::json!({
            "operation_id": id,
            "kind": "edit",
            "outcome": "pending",
            "installed_sha256": output,
            "backup_id": null,
            "message": null
        });
        fs::create_dir_all(host.receipt_dir()).unwrap();
        fs::write(
            host.receipt_dir().join(format!("{id}.json")),
            legacy.to_string(),
        )
        .unwrap();
        let pending = host.receipt(&id).unwrap().unwrap();
        assert_eq!(pending.candidate_sha256.as_deref(), Some(output.as_str()));
        assert_eq!(pending.installed_sha256, None);
        let proven = host
            .settle_unresolved(&id, &save, None, false)
            .unwrap()
            .unwrap();
        assert_eq!(proven.outcome, ReceiptOutcome::Committed);
        assert_eq!(proven.installed_sha256, Some(output));
    }

    #[test]
    fn an_interrupted_write_is_settled_from_the_bytes_on_disk() {
        let root = TempRoot::new("settle-proof");
        let save = write_generation(&root.0.join("saves"));
        let current = sha256_hex(&fs::read(&save).unwrap());
        let other = "c".repeat(64);
        let host = SaveTransactionHost::new(&root.0.join("state"));

        // The save holds exactly the bytes the operation prepared: it committed.
        let landed = "11111111111111111111111111111111";
        orphan_pending(&host, landed, &current);
        assert!(fenced(&host, &save));
        let receipt = host
            .settle_unresolved(landed, &save, Some(&other), false)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        assert!(!fenced(&host, &save));

        // The save still holds the reviewed pre-write bytes: it never landed.
        let skipped = "22222222222222222222222222222222";
        orphan_pending(&host, skipped, &other);
        let receipt = host
            .settle_unresolved(skipped, &save, Some(&current), false)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::NotCommitted);
        assert_eq!(receipt.installed_sha256, None);
        assert!(!fenced(&host, &save));
        // A settled receipt is durable and a later settle leaves it alone.
        assert_eq!(host.receipt(skipped).unwrap().unwrap(), receipt);
    }

    #[test]
    fn an_unprovable_write_stays_fenced_until_the_user_acknowledges_it() {
        let root = TempRoot::new("settle-acknowledge");
        let save = write_generation(&root.0.join("saves"));
        let host = SaveTransactionHost::new(&root.0.join("state"));
        let operation_id = "33333333333333333333333333333333";
        // The game saved since: the bytes are neither generation.
        orphan_pending(&host, operation_id, &"c".repeat(64));

        let receipt = host
            .settle_unresolved(operation_id, &save, Some(&"d".repeat(64)), false)
            .unwrap()
            .unwrap();
        assert_eq!(
            receipt.outcome,
            ReceiptOutcome::Pending,
            "no proof, no acknowledgement"
        );
        assert!(fenced(&host, &save));

        let receipt = host
            .settle_unresolved(operation_id, &save, Some(&"d".repeat(64)), true)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Acknowledged);
        assert_eq!(receipt.installed_sha256, None);
        assert_eq!(
            receipt.candidate_sha256,
            Some("c".repeat(64)),
            "evidence kept"
        );
        assert!(receipt.message.unwrap().contains("user reviewed the save"));
        validate_receipt(&host.receipt(operation_id).unwrap().unwrap()).unwrap();
        assert!(!fenced(&host, &save));

        // An unknown operation id has nothing to settle.
        assert_eq!(
            host.settle_unresolved("44444444444444444444444444444444", &save, None, true)
                .unwrap(),
            None
        );
    }

    #[test]
    fn a_role_is_classified_by_the_bytes_it_holds() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let c = "c".repeat(64);
        assert_eq!(
            classify_role_state(None, Some(&a), Some(&b)),
            RoleGeneration::Missing
        );
        assert_eq!(
            classify_role_state(Some(&a), Some(&a), Some(&b)),
            RoleGeneration::Source
        );
        assert_eq!(
            classify_role_state(Some(&b), Some(&a), Some(&b)),
            RoleGeneration::Checkpoint
        );
        assert_eq!(
            classify_role_state(Some(&c), Some(&a), Some(&b)),
            RoleGeneration::External
        );
        // Only the main role of a write records an installed generation, so a
        // role with no source digest resolves to its checkpoint.
        assert_eq!(
            classify_role_state(Some(&b), None, Some(&b)),
            RoleGeneration::Checkpoint
        );
        // An operation with no recorded identity may not be rounded to a state.
        assert_eq!(
            classify_role_state(Some(&c), None, None),
            RoleGeneration::Unknown
        );
        // Case differences are not a different generation.
        assert_eq!(
            classify_role_state(Some(&a.to_uppercase()), Some(&a), Some(&b)),
            RoleGeneration::Source
        );
    }

    /// The four receipt stages that resolve an intent into a terminal record.
    const RECEIPT_STAGES: [FaultPoint; 4] = [
        FaultPoint::ReceiptCreate,
        FaultPoint::ReceiptWrite,
        FaultPoint::ReceiptFlush,
        FaultPoint::ReceiptReplace,
    ];

    fn receipt_siblings(state_root: &Path, operation_id: &str) -> Vec<String> {
        let directory = state_root.join("v2-operations");
        let mut names: Vec<String> = fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .filter(|name| name != &format!("{operation_id}.json"))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_terminal_receipt_stage_never_truncates_the_durable_intent() {
        // RW01: a failure at create/write/flush/replace must leave the previous
        // valid intent byte-identical, so a later reader can still parse the
        // operation's own intent instead of finding a truncated file.
        let root = TempRoot::new("receipt-stages");
        let operation_id = "0123456789abcdef0123456789abcdef";
        let path = root
            .0
            .join("v2-operations")
            .join(format!("{operation_id}.json"));
        for point in RECEIPT_STAGES {
            let writer = SaveTransactionHost::new(&root.0);
            let intent = receipt_record(operation_id, ReceiptOutcome::Pending);
            writer.write_receipt(&intent).unwrap();
            let before = fs::read_to_string(&path).unwrap();
            assert!(serde_json::from_str::<OperationReceipt>(&before).is_ok());

            let faults = TransactionFaults::default();
            faults.arm(point);
            let host = SaveTransactionHost::with_faults(&root.0, faults);
            let terminal = receipt_record(operation_id, ReceiptOutcome::Committed);
            let error = host.write_receipt(&terminal).unwrap_err();
            assert!(
                matches!(&error, SaveReadError::InjectedFault { stage } if stage == point.label()),
                "{point:?}: {error}",
            );
            // The old intent is untouched, not truncated and not renamed away.
            assert_eq!(fs::read_to_string(&path).unwrap(), before, "{point:?}");
            let observed = host.receipt(operation_id).unwrap().unwrap();
            assert_eq!(observed.outcome, ReceiptOutcome::Pending, "{point:?}");
            assert_eq!(
                observed.candidate_sha256, intent.candidate_sha256,
                "{point:?}"
            );
            // No staged sibling may survive a failed stage.
            assert!(
                receipt_siblings(&root.0, operation_id).is_empty(),
                "{point:?}: {:?}",
                receipt_siblings(&root.0, operation_id),
            );
            // The arming was consumed by the failure, so one more write is the
            // terminal record rather than a second injected fault.
            host.write_receipt(&terminal).unwrap();
            assert_eq!(
                host.receipt(operation_id).unwrap().unwrap().outcome,
                ReceiptOutcome::Committed
            );
            fs::remove_file(&path).unwrap();
        }
    }

    #[test]
    fn a_pending_intent_write_never_consumes_a_terminal_stage_arming() {
        // The commit writes its durable intent before it touches the target, so
        // a stage faulted here would abort before any bytes moved and could
        // never express the post-commit case RW01 needs.
        let root = TempRoot::new("receipt-intent");
        let operation_id = "fedcba9876543210fedcba9876543210";
        let faults = TransactionFaults::default();
        faults.arm(FaultPoint::ReceiptReplace);
        let host = SaveTransactionHost::with_faults(&root.0, faults);
        host.write_receipt(&receipt_record(operation_id, ReceiptOutcome::Pending))
            .unwrap();
        let error = host
            .write_receipt(&receipt_record(operation_id, ReceiptOutcome::Committed))
            .unwrap_err();
        assert!(
            matches!(&error, SaveReadError::InjectedFault { stage } if stage == "receipt-replace"),
            "{error}",
        );
        assert_eq!(
            host.receipt(operation_id).unwrap().unwrap().outcome,
            ReceiptOutcome::Pending
        );
    }

    /// Start a writer that rewrites a related file once, after `delay`.
    fn start_writer(target: PathBuf, delay: Duration) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            fs::write(&target, b"the game rewrote this related file").unwrap();
        })
    }

    #[test]
    fn default_quiescence_window_matches_the_shipped_constant() {
        let root = TempRoot::new("default-window");
        let save = write_generation(&root.0);
        let host = SaveTransactionHost::new(&root.0);
        assert_eq!(
            host.quiescence_interval(),
            Duration::from_millis(SAVE_QUIESCENCE_MILLIS),
        );
        let started = std::time::Instant::now();
        host.require_quiescent(&save).unwrap();
        // The window is a real wait, not an instantaneous snapshot.
        assert!(
            started.elapsed() >= Duration::from_millis(SAVE_QUIESCENCE_MILLIS),
            "the guard returned in {:?}, faster than its own window",
            started.elapsed(),
        );
    }

    #[test]
    fn an_external_writer_inside_the_window_is_refused() {
        let root = TempRoot::new("writer-refused");
        let save = write_generation(&root.0);
        let writer = start_writer(backup_path(&save), Duration::from_millis(150));
        let host =
            SaveTransactionHost::new(&root.0).with_quiescence_interval(Duration::from_millis(600));
        let error = host.require_quiescent(&save).unwrap_err();
        assert!(
            matches!(&error, SaveReadError::SaveChanged { .. }),
            "a related file rewritten inside the window must be refused, got {error}",
        );
        writer.join().unwrap();
        // Only the related file moved; the write target is untouched.
        assert_eq!(fs::read(&save).unwrap().as_slice(), b"main-generation");
        assert_eq!(
            fs::read(backup_path(&save)).unwrap().as_slice(),
            b"the game rewrote this related file",
        );
    }

    #[test]
    fn the_window_is_what_catches_the_writer() {
        // Control for the case above: with the delay removed the same writer
        // lands after the two fingerprint passes, so the guard passes. That is
        // what makes the refusal above evidence of the timed window rather than
        // an artifact of the comparison alone.
        let root = TempRoot::new("writer-control");
        let save = write_generation(&root.0);
        let (started, started_rx) = mpsc::channel();
        let target = backup_path(&save);
        let writer = std::thread::spawn(move || {
            started.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(150));
            fs::write(&target, b"the game rewrote this related file").unwrap();
        });
        started_rx.recv().unwrap();
        let host = SaveTransactionHost::new(&root.0).without_quiescence_delay();
        assert!(host.require_quiescent(&save).is_ok());
        writer.join().unwrap();
    }
}
