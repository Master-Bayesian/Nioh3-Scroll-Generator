//! Explicit, process-bound consent for executable variants, with verified backups.
use crate::HostError;
use nioh3_runtime::player_build::{BindingMismatch, PlayerBuild};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_BACKUP_BYTES: u64 = 128 * 1024 * 1024;
const REQUIRED_CHECKS: [&str; 7] = [
    "process_identity",
    "code_and_layout",
    "ownership_and_bounds",
    "verified_backup",
    "single_writer",
    "recovery_receipts",
    "readback",
];
static BACKUP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ExecutableIdentity {
    pub pid: u32,
    pub creation_filetime: u64,
    pub path: String,
    pub version: String,
    pub sha256: String,
}
impl ExecutableIdentity {
    pub fn reference(&self) -> bool {
        PlayerBuild::verified(&self.version, &self.sha256).is_some()
    }

    fn runtime_check(&self, phase: &str) -> String {
        format!(
            "origin=runtime phase={phase} game_version={} reference_match={}",
            self.version,
            self.reference()
        )
    }

    fn binding_failure(&self, reason: BindingMismatch) -> String {
        self.runtime_check(match reason {
            BindingMismatch::Version => "version",
            BindingMismatch::Fingerprint => "binary_identity",
        })
    }

    #[cfg(any(test, windows))]
    pub(crate) fn prestige_verification_failure(&self) -> HostError {
        HostError::coded("PRESTIGE_UNSUPPORTED", self.runtime_check("verify"))
    }
    #[cfg(windows)]
    pub(crate) fn player_build(&self) -> Option<nioh3_runtime::player_build::PlayerBuild> {
        PlayerBuild::for_version(&self.version).ok()
    }
    pub fn supported(&self) -> bool {
        matches!(
            self.version.as_str(),
            "2.0.0.2" | "2.0.1.0" | "2.0.2.0" | "3.0.1.0" | "3.0.2.0" | "3.1.1.0"
        )
    }
}

#[derive(Serialize)]
struct Difference {
    code: &'static str,
    expected: String,
    actual: String,
}
fn differences(identity: &ExecutableIdentity) -> Vec<Difference> {
    let mut result = Vec::new();
    let is_pc3 = identity.version.starts_with("3.");
    let expected =
        if let Some(build) = nioh3_runtime::pc30001::Pc3Build::from_version(&identity.version) {
            if matches!(build, nioh3_runtime::pc30001::Pc3Build::V30001) {
                result.push(Difference {
                    code: "live_write_acceptance_pending",
                    expected: "verified_reference".into(),
                    actual: "pc_v3_00_01_live_write_unaccepted".into(),
                });
            }
            build.sha256()
        } else if is_pc3 {
            nioh3_runtime::pc30001::V30101_SHA256
        } else {
            nioh3_runtime::INVENTORY_EXECUTABLE_SHA256
        };
    if !matches!(
        identity.version.as_str(),
        "2.0.2.0" | "3.0.1.0" | "3.0.2.0" | "3.1.1.0"
    ) {
        result.push(Difference {
            code: "game_version",
            expected: if is_pc3 { "3.1.1.0" } else { "2.0.2.0" }.into(),
            actual: identity.version.clone(),
        });
    }
    if !identity.sha256.eq_ignore_ascii_case(expected) {
        result.push(Difference {
            code: "executable_sha256",
            expected: expected.into(),
            actual: identity.sha256.clone(),
        });
    }
    if matches!(identity.version.as_str(), "2.0.0.2" | "2.0.1.0") {
        result.push(Difference {
            code: "character_layout_evidence",
            expected: "verified_reference".into(),
            actual: "experimental_version_selected".into(),
        });
    }
    result
}
/// These live modules share the same verified layouts for reads and writes.
/// A binding is a prerequisite, never permission to read or modify a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoundFeature {
    Prestige,
    TitleProgress,
    PlayerResources,
    ShuraJade,
    SkillMarkers,
}

impl BoundFeature {
    const ALL: [Self; 5] = [
        Self::Prestige,
        Self::TitleProgress,
        Self::PlayerResources,
        Self::ShuraJade,
        Self::SkillMarkers,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Prestige => "live_prestige",
            Self::TitleProgress => "live_title_progress",
            Self::PlayerResources => "live_player_resources",
            Self::ShuraJade => "live_shura_jade",
            Self::SkillMarkers => "live_skill_capacity_markers",
        }
    }

    fn binding(self, identity: &ExecutableIdentity) -> Result<PlayerBuild, BindingMismatch> {
        let pc3_only = match self {
            Self::Prestige | Self::PlayerResources => false,
            Self::TitleProgress | Self::ShuraJade | Self::SkillMarkers => true,
        };
        if pc3_only && !nioh3_runtime::pc30001::is_pc3_version(&identity.version) {
            return Err(BindingMismatch::Version);
        }
        // Skill markers have their own exact-image runtime binding outside Player Editor.
        let build = if self == Self::SkillMarkers {
            PlayerBuild::check(&identity.version, &identity.sha256)?
        } else {
            PlayerBuild::for_version(&identity.version)?
        };
        if pc3_only && !build.is_pc3() {
            return Err(BindingMismatch::Version);
        }
        Ok(build)
    }

    fn flag(self, identity: &ExecutableIdentity) -> (&'static str, bool) {
        (self.name(), self.binding(identity).is_ok())
    }

    #[cfg(any(test, windows))]
    pub(crate) fn for_read(self, identity: &ExecutableIdentity) -> Result<PlayerBuild, HostError> {
        self.binding(identity).map_err(|reason| {
            let message = identity.binding_failure(reason);
            match self {
                Self::Prestige => HostError::coded("PRESTIGE_UNSUPPORTED", message),
                Self::TitleProgress => HostError::coded("TITLE_PROGRESS_UNSUPPORTED", message),
                Self::PlayerResources => HostError::coded("PLAYER_RESOURCE_UNSUPPORTED", message),
                Self::ShuraJade | Self::SkillMarkers => {
                    HostError::rejected(format!("COMPATIBILITY_FEATURE_UNSUPPORTED: {message}"))
                }
            }
        })
    }
}

fn feature_flags(identity: &ExecutableIdentity) -> [(&'static str, bool); 14] {
    let pc3 = nioh3_runtime::pc30001::is_pc3_version(&identity.version);
    [
        ("offline_search", identity.supported()),
        ("save_edit", identity.supported()),
        (
            "live_scroll_add",
            identity.version == "2.0.1.0" || identity.version == "2.0.2.0" || pc3,
        ),
        ("live_character", identity.supported()),
        BoundFeature::Prestige.flag(identity),
        BoundFeature::TitleProgress.flag(identity),
        BoundFeature::PlayerResources.flag(identity),
        BoundFeature::ShuraJade.flag(identity),
        ("live_equipment_add", identity.version == "2.0.2.0" || pc3),
        BoundFeature::SkillMarkers.flag(identity),
        (
            "live_count_edit",
            identity.version == "2.0.1.0" || identity.version == "2.0.2.0" || pc3,
        ),
        ("native_generation", identity.supported() && !pc3),
        ("temporary_override", identity.supported()),
        (
            "challenge_capacity_override",
            identity.version == "2.0.1.0" || identity.version == "2.0.2.0" || pc3,
        ),
    ]
}

/// Select the title review capability. Actual dispatch requires compatibility
/// admission and fresh verification of the code windows and tables.
#[cfg(windows)]
pub(crate) fn title_writer(
    identity: &ExecutableIdentity,
) -> Result<nioh3_runtime::title_progress::WriterCapability, HostError> {
    BoundFeature::TitleProgress
        .binding(identity)
        .map_err(|reason| {
            HostError::coded(
                "TITLE_PROGRESS_UNSUPPORTED",
                identity.binding_failure(reason),
            )
        })?;
    Ok(nioh3_runtime::title_progress::WriterCapability::OrdinaryDefeatInsertionAndEvent)
}

fn operation_scoped(feature: &str) -> bool {
    matches!(feature, "live_scroll_add" | "live_equipment_add")
}

/// Check version-specific runtime capability, without granting write authority.
/// Live additions must still pass their own backup, code/layout, identity,
/// ownership, plan, receipt and readback checks at the operation boundary.
pub fn validate_feature(identity: &ExecutableIdentity, feature: &str) -> Result<(), HostError> {
    if let Some(bound) = BoundFeature::ALL
        .into_iter()
        .find(|bound| bound.name() == feature)
    {
        return bound.binding(identity).map(|_| ()).map_err(|reason| {
            HostError::rejected(format!(
                "COMPATIBILITY_FEATURE_UNSUPPORTED: {}",
                identity.binding_failure(reason)
            ))
        });
    }
    if !feature_flags(identity).into_iter().any(|(name, enabled)| {
        enabled && name == feature && !matches!(name, "offline_search" | "save_edit")
    }) {
        return Err(HostError::rejected(format!(
            "COMPATIBILITY_FEATURE_UNSUPPORTED: {feature} has no verified binding for actual FILEVERSION {}. Select a game version with a verified binding for this operation, reconnect, and prepare again; no operation was authorized.",
            identity.version
        )));
    }
    Ok(())
}

fn allowed_features(identity: &ExecutableIdentity) -> Vec<String> {
    let pc3 = nioh3_runtime::pc30001::is_pc3_version(&identity.version);
    feature_flags(identity)
        .into_iter()
        .filter(|(name, enabled)| {
            *enabled
                && !matches!(*name, "offline_search" | "save_edit")
                && (pc3 || !operation_scoped(name))
        })
        .map(|(name, _)| name.to_string())
        .collect()
}

fn operation_scoped_features(identity: &ExecutableIdentity) -> Vec<String> {
    if nioh3_runtime::pc30001::is_pc3_version(&identity.version) {
        return Vec::new();
    }
    feature_flags(identity)
        .into_iter()
        .filter(|(name, enabled)| *enabled && operation_scoped(name))
        .map(|(name, _)| name.to_string())
        .collect()
}

#[derive(Serialize)]
struct BackupFile {
    source: PathBuf,
    copy: PathBuf,
    bytes: u64,
    sha256: String,
}
struct VerifiedBackup {
    files: Vec<BackupFile>,
    manifest: PathBuf,
    manifest_bytes: u64,
    manifest_sha256: String,
}
impl VerifiedBackup {
    fn report(&self) -> Value {
        json!({"attempted":true,"verified":true,
            "paths":self.files.iter().map(|file| &file.copy).collect::<Vec<_>>(),
            "manifest":self.manifest,"files":self.files,"error":Value::Null})
    }
    fn verify_sources(&self) -> Result<(), String> {
        for file in &self.files {
            for _ in 0..2 {
                verify_file(&file.source, file.bytes, &file.sha256).map_err(|error| {
                    format!("Source changed after backup; prepare and review a fresh plan: {error}")
                })?;
            }
        }
        Ok(())
    }
    fn verify(&self) -> Result<(), String> {
        verify_file(&self.manifest, self.manifest_bytes, &self.manifest_sha256)?;
        for file in &self.files {
            verify_file(&file.copy, file.bytes, &file.sha256)?;
        }
        Ok(())
    }
}
struct PendingPlan {
    plan_id: String,
    bypassed_checks: Vec<String>,
    allowed_features: Vec<String>,
    audit_root: PathBuf,
    audit_path: Option<PathBuf>,
}
impl PendingPlan {
    fn report(&self) -> Value {
        json!({"plan_id":self.plan_id,"bypassed_checks":self.bypassed_checks,
            "allowed_features":self.allowed_features,"required_checks":REQUIRED_CHECKS,
            "audit_path":self.audit_path})
    }
}
#[derive(Default)]
pub struct CompatibilitySession {
    identity: Option<ExecutableIdentity>,
    backup: Option<VerifiedBackup>,
    backup_report: Option<Value>,
    plan: Option<PendingPlan>,
    accepted: bool,
    audit_error: Option<String>,
}
impl CompatibilitySession {
    fn bind(&mut self, identity: &ExecutableIdentity) {
        if self.identity.as_ref() != Some(identity) {
            self.identity = Some(identity.clone());
            self.backup = None;
            self.backup_report = None;
            self.cancel();
        }
    }
    /// Cancellation does not depend on finding a running game process.
    pub fn cancel(&mut self) {
        self.accepted = false;
        self.plan = None;
        self.audit_error = None;
    }
    fn report_current(&self, identity: &ExecutableIdentity) -> Value {
        let mut hard_blocks = Vec::new();
        if !identity.supported() {
            hard_blocks.push(json!({"code":"unsupported_version","detail":"No trusted resource, character layout or native ABI binding exists for this version; a local structure match does not authorize mutation"}));
        }
        if !identity.reference() {
            match &self.backup_report {
                None => hard_blocks.push(json!({"code":"backup_required","detail":"Prepare a fresh verified save backup for global compatibility consent; live scroll/equipment additions verify their own operation backups"})),
                Some(report) if self.backup.is_none() => hard_blocks.push(json!({"code":"backup_unverified","detail":report["error"]})),
                Some(_) => {}
            }
        }
        if let Some(error) = &self.audit_error {
            hard_blocks.push(json!({"code":"consent_audit_failed","detail":error}));
        }
        let features: serde_json::Map<String, Value> = feature_flags(identity)
            .into_iter()
            .map(|(name, enabled)| (name.to_string(), json!(enabled)))
            .collect();
        json!({"present":true,"process_id":identity.pid,"process_creation_time":identity.creation_filetime,
            "executable":identity.path,"game_version":identity.version,"sha256":identity.sha256,
            "reference_match":identity.reference(),"warning":!identity.reference(),"accepted":self.accepted,
            "backup":self.backup_report,"features":features,"differences":differences(identity),
            "operation_scoped_features":operation_scoped_features(identity),
            "hard_blocks":hard_blocks,"plan":self.plan.as_ref().map(PendingPlan::report)})
    }
    pub fn report(&mut self, identity: &ExecutableIdentity) -> Value {
        self.bind(identity);
        if self.backup.is_some() {
            // Inspect records a changed or missing copy as a hard block too.
            self.recheck_backup(false);
        }
        self.report_current(identity)
    }
    fn recheck_backup(&mut self, current_sources: bool) -> bool {
        let Some(backup) = &self.backup else {
            return false;
        };
        let verified = backup.verify().and_then(|()| {
            if current_sources {
                backup.verify_sources()
            } else {
                Ok(())
            }
        });
        match verified {
            Ok(()) => true,
            Err(error) => {
                if let Some(report) = &mut self.backup_report {
                    report["verified"] = json!(false);
                    report["error"] = json!(error);
                }
                self.backup = None;
                self.cancel();
                false
            }
        }
    }
    pub fn prepare_failed(&mut self, identity: &ExecutableIdentity, error: &str) -> Value {
        self.bind(identity);
        self.cancel();
        self.backup = None;
        self.backup_report =
            Some(json!({"attempted":true,"verified":false,"paths":[],"error":error}));
        self.report_current(identity)
    }
    pub fn prepare(
        &mut self,
        identity: &ExecutableIdentity,
        root: &Path,
        sources: &[PathBuf],
    ) -> Value {
        self.bind(identity);
        // Every explicit preparation replaces consent and reads current source bytes.
        self.cancel();
        self.backup = None;
        match backup(root, sources) {
            Ok(backup) => {
                let report = backup.report();
                if identity.supported() && !identity.reference() {
                    // The fresh manifest path includes a timestamp and sequence nonce.
                    let binding = json!({"identity":identity,"backup":report,"manifest_sha256":backup.manifest_sha256});
                    let plan_id = format!("{:x}", Sha256::digest(binding.to_string().as_bytes()));
                    self.plan = Some(PendingPlan {
                        plan_id,
                        bypassed_checks: differences(identity)
                            .iter()
                            .map(|difference| difference.code.to_string())
                            .collect(),
                        allowed_features: allowed_features(identity),
                        audit_root: root.join("compatibility-consents"),
                        audit_path: None,
                    });
                }
                self.backup_report = Some(report);
                self.backup = Some(backup);
            }
            Err(error) => return self.prepare_failed(identity, &error),
        }
        self.report_current(identity)
    }
    pub fn accept(
        &mut self,
        identity: &ExecutableIdentity,
        reviewed_plan_id: &str,
        confirmed: bool,
        backup_confirmed: bool,
    ) -> Result<Value, HostError> {
        self.bind(identity);
        self.accepted = false;
        if !identity.supported() {
            return Err(HostError::rejected(
                "Unsupported game version; no trusted resource/layout/ABI binding",
            ));
        }
        if !confirmed || !backup_confirmed {
            return Err(HostError::rejected("COMPATIBILITY_CONFIRMATION_REQUIRED: review the exact plan and confirm both the risks and the verified backup"));
        }
        if self
            .plan
            .as_ref()
            .is_none_or(|plan| plan.plan_id != reviewed_plan_id)
        {
            return Err(HostError::rejected(
                "COMPATIBILITY_PLAN_MISMATCH: prepare and review the current compatibility plan",
            ));
        }
        if !self.recheck_backup(true) {
            let detail = self
                .backup_report
                .as_ref()
                .and_then(|report| report["error"].as_str())
                .unwrap_or("No verified backup is available");
            return Err(HostError::rejected(format!(
                "COMPATIBILITY_BACKUP_REQUIRED: {detail}; prepare and review a fresh plan"
            )));
        }
        let plan = self
            .plan
            .as_ref()
            .ok_or_else(|| HostError::rejected("COMPATIBILITY_PLAN_MISMATCH"))?;
        let backup = self
            .backup
            .as_ref()
            .ok_or_else(|| HostError::rejected("COMPATIBILITY_BACKUP_REQUIRED"))?;
        match persist_consent(plan, identity, backup) {
            Ok(path) => {
                if let Some(plan) = &mut self.plan {
                    plan.audit_path = Some(path);
                }
                self.audit_error = None;
                self.accepted = true;
                Ok(self.report_current(identity))
            }
            Err(error) => {
                self.audit_error = Some(error.clone());
                Err(HostError::rejected(format!(
                    "COMPATIBILITY_AUDIT_FAILED: {error}"
                )))
            }
        }
    }
    pub fn require_feature(
        &mut self,
        identity: &ExecutableIdentity,
        feature: &str,
    ) -> Result<(), HostError> {
        validate_feature(identity, feature)?;
        if !nioh3_runtime::pc30001::is_pc3_version(&identity.version) && operation_scoped(feature) {
            // This is capability admission only. These operations own their
            // verified backups and all native write checks independently of
            // global compatibility consent or its cancellation state.
            return Ok(());
        }
        self.require(identity)
    }
    pub fn require(&mut self, identity: &ExecutableIdentity) -> Result<(), HostError> {
        self.bind(identity);
        if !identity.supported() {
            return Err(HostError::rejected(
                "Unsupported game version; no trusted resource/layout/ABI binding",
            ));
        }
        if identity.reference() {
            return Ok(());
        }
        if !self.accepted || self.plan.is_none() {
            return Err(HostError::rejected("COMPATIBILITY_CONFIRMATION_REQUIRED: prepare a fresh plan for the current process, review it and confirm a verified backup"));
        }
        if !self.recheck_backup(false) {
            let detail = self
                .backup_report
                .as_ref()
                .and_then(|report| report["error"].as_str())
                .unwrap_or("No verified backup is available");
            return Err(HostError::rejected(format!(
                "COMPATIBILITY_BACKUP_REQUIRED: {detail}; prepare and review a fresh plan"
            )));
        }
        Ok(())
    }
}

fn read_bounded(path: &Path, maximum: u64) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(maximum + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.is_empty() || bytes.len() as u64 > maximum {
        return Err(format!(
            "{}: file size is outside the bounded backup range",
            path.display()
        ));
    }
    Ok(bytes)
}
fn verify_file(path: &Path, expected_bytes: u64, expected_sha256: &str) -> Result<(), String> {
    let bytes = read_bounded(path, expected_bytes)?;
    if bytes.len() as u64 != expected_bytes
        || format!("{:x}", Sha256::digest(&bytes)) != expected_sha256
    {
        return Err(format!(
            "{}: backup bytes or SHA-256 no longer match the verified manifest",
            path.display()
        ));
    }
    Ok(())
}
fn timestamp() -> Result<u128, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .map_err(|error| error.to_string())
}
fn backup(root: &Path, sources: &[PathBuf]) -> Result<VerifiedBackup, String> {
    if sources.is_empty() {
        return Err("No save was found automatically; a verified backup is required and manual confirmation cannot replace it".into());
    }
    let parent = root.join("compatibility-backups");
    std::fs::create_dir_all(&parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    let directory = parent.join(format!(
        "{}-{}-{}",
        timestamp()?,
        std::process::id(),
        BACKUP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&directory).map_err(|error| format!("{}: {error}", directory.display()))?;
    let mut files = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        let bytes = read_bounded(source, MAX_BACKUP_BYTES)?;
        if read_bounded(source, MAX_BACKUP_BYTES)? != bytes {
            return Err("Save changed while preparing the backup; retry at an idle screen".into());
        }
        let target = directory.join(format!("{index:02}-SAVEDATA.BIN"));
        let mut copy = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|error| format!("{}: {error}", target.display()))?;
        copy.write_all(&bytes)
            .and_then(|()| copy.sync_all())
            .map_err(|error| format!("{}: {error}", target.display()))?;
        let sha256 = format!("{:x}", Sha256::digest(&bytes));
        verify_file(&target, bytes.len() as u64, &sha256)?;
        files.push(BackupFile {
            source: source.clone(),
            copy: target,
            bytes: bytes.len() as u64,
            sha256,
        });
    }
    let manifest = directory.join("manifest.json");
    let bytes =
        serde_json::to_vec_pretty(&json!({"schema":"nioh3-compatibility-backup/v1","files":files}))
            .map_err(|error| error.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&manifest)
        .map_err(|error| error.to_string())?;
    file.write_all(&bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| error.to_string())?;
    let verified = VerifiedBackup {
        files,
        manifest,
        manifest_bytes: bytes.len() as u64,
        manifest_sha256: format!("{:x}", Sha256::digest(&bytes)),
    };
    verified.verify()?;
    prune_backups(&parent, &directory);
    Ok(verified)
}

/// Compatibility backups kept besides the current one. A consent needs only
/// its own backup; ordinary save writes keep separate per-operation backups.
const KEPT_COMPATIBILITY_BACKUPS: usize = 3;

/// Remove all but the newest compatibility backups. Accepting compatibility
/// for every new game process otherwise adds a full copy of every save each
/// launch. Directory names start with a fixed-width nanosecond timestamp.
fn prune_backups(parent: &Path, current: &Path) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    let mut directories: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| path != current)
        .collect();
    directories.sort();
    let excess = directories
        .len()
        .saturating_sub(KEPT_COMPATIBILITY_BACKUPS - 1);
    for old in directories.into_iter().take(excess) {
        // Best effort: a copy that cannot be removed now is retried next time.
        let _ = std::fs::remove_dir_all(old);
    }
}
fn persist_consent(
    plan: &PendingPlan,
    identity: &ExecutableIdentity,
    backup: &VerifiedBackup,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(&plan.audit_root).map_err(|error| {
        format!(
            "{}: {error}; restore access and prepare again",
            plan.audit_root.display()
        )
    })?;
    let path = plan.audit_root.join(format!("{}.json", plan.plan_id));
    let record = json!({"schema":"nioh3-compatibility-consent/v1","plan_id":plan.plan_id,
        "identity":identity,"bypassed_checks":plan.bypassed_checks,"allowed_features":plan.allowed_features,
        "required_checks":REQUIRED_CHECKS,"backup_manifest":backup.manifest,
        "backup_manifest_sha256":backup.manifest_sha256,"backup_files":backup.files,
        "confirmed":true,"backup_confirmed":true,"accepted_unix_nanos":timestamp()?.to_string()});
    let bytes = serde_json::to_vec_pretty(&record).map_err(|error| error.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| {
            format!(
                "{}: {error}; restore access and prepare again",
                path.display()
            )
        })?;
    file.write_all(&bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| error.to_string())?;
    Ok(path)
}

/// Keep discovery errors distinct from an empty automatic-save folder.
pub fn discover_sources(root: &Path) -> Result<Vec<PathBuf>, HostError> {
    let sources = nioh3_save::paths::discover_save_paths(root).map_err(|error| {
        let reason = HostError::from_save(error);
        HostError::rejected(format!(
            "Save discovery under {} failed: {}; restore access and prepare again",
            root.display(),
            reason.message
        ))
    })?;
    if sources.is_empty() {
        return Err(HostError::rejected(format!("No save was found under {}; expected <account>/SAVEDATAxx/SAVEDATA.BIN. Create a save in game or restore access to this folder, then prepare again", root.display())));
    }
    Ok(sources)
}
pub fn automatic_sources() -> Result<Vec<PathBuf>, HostError> {
    let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        .ok_or_else(|| HostError::rejected("LOCALAPPDATA is unavailable; restore the application environment and prepare again"))?;
    discover_sources(&root.join("KoeiTecmo/NIOH3/Savedata"))
}
#[cfg(windows)]
pub(crate) fn running_identity_raw() -> Result<ExecutableIdentity, nioh3_runtime::RuntimeError> {
    use nioh3_runtime::RuntimeError;
    let pid = nioh3_runtime::single_process_id(nioh3_runtime::GAME_IMAGE_NAME)?;
    let creation =
        nioh3_runtime::process_creation_filetime(pid)?.ok_or(RuntimeError::ProcessGone { pid })?;
    let process =
        nioh3_runtime::ReadOnlyProcess::open(pid, nioh3_runtime::GAME_MODULE_NAME, Some(creation))?;
    let path = process.image_path()?;
    // An unknown readable FILEVERSION belongs in diagnostics, never a fallback binding.
    let version = nioh3_runtime::file_version(&path)?.display();
    let sha256 = nioh3_runtime::file_sha256(&path)?;
    Ok(ExecutableIdentity {
        pid,
        creation_filetime: creation,
        path,
        version,
        sha256,
    })
}
#[cfg(windows)]
pub(crate) fn running_player_identity() -> Result<(ExecutableIdentity, PlayerBuild), HostError> {
    let identity = running_identity_raw().map_err(HostError::from_player_runtime)?;
    let build = BoundFeature::PlayerResources.for_read(&identity)?;
    Ok((identity, build))
}

#[cfg(windows)]
pub fn running_identity() -> Result<ExecutableIdentity, HostError> {
    running_identity_raw().map_err(HostError::from_runtime)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod prune_tests {
    use super::*;

    #[test]
    fn only_the_newest_compatibility_backups_remain() {
        let root = std::env::temp_dir().join(format!("compat-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let save = root.join("SAVEDATA.BIN");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&save, b"save").unwrap();
        let mut last = None;
        for _ in 0..6 {
            last = Some(backup(&root, std::slice::from_ref(&save)).unwrap());
        }
        let parent = root.join("compatibility-backups");
        let kept = std::fs::read_dir(&parent).unwrap().count();
        assert_eq!(kept, KEPT_COMPATIBILITY_BACKUPS);
        last.unwrap().verify().unwrap();
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[test]
fn pc30001_requires_a_reviewed_backup() {
    let mut id = ExecutableIdentity {
        pid: 41,
        creation_filetime: 1,
        path: "installed.exe".into(),
        version: "3.0.1.0".into(),
        sha256: nioh3_runtime::pc30001::SHA256.to_lowercase(),
    };
    assert!(id.supported() && !id.reference());
    assert_eq!(
        feature_flags(&id)
            .iter()
            .filter(|(_, enabled)| *enabled)
            .count(),
        8
    );
    assert!(validate_feature(&id, "native_generation").is_err());
    assert!(validate_feature(&id, "unverified").is_err());
    let mut session = CompatibilitySession::default();
    assert_eq!(session.report(&id)["warning"], true);
    assert_eq!(differences(&id).len(), 1);
    assert_eq!(differences(&id)[0].code, "live_write_acceptance_pending");
    assert!(session.require(&id).is_err());
    for feature in ["live_scroll_add", "live_equipment_add", "live_character"] {
        assert!(session.require_feature(&id, feature).is_err());
    }
    assert!(session.accept(&id, "unreviewed", true, true).is_err());
    id.sha256 = "bad".into();
    assert!(differences(&id)
        .iter()
        .any(|d| d.code == "executable_sha256" && d.expected == nioh3_runtime::pc30001::SHA256));
}

#[test]
fn pc30002_matches_reference_when_hash_matches_and_blocks_mismatch() {
    let mut id = ExecutableIdentity {
        pid: 42,
        creation_filetime: 1,
        path: "installed.exe".into(),
        version: "3.0.2.0".into(),
        sha256: nioh3_runtime::pc30001::V30002_SHA256.to_lowercase(),
    };
    assert!(id.supported() && id.reference());
    assert!(validate_feature(&id, "native_generation").is_err());
    let mut session = CompatibilitySession::default();
    let report = session.report(&id);
    assert_eq!(report["reference_match"], true);
    assert_eq!(report["warning"], false);
    assert!(differences(&id).is_empty());
    assert!(session.require(&id).is_ok());
    id.sha256 = "bad".into();
    assert!(id.supported() && !id.reference());
    let mismatch_report = session.report(&id);
    assert_eq!(mismatch_report["reference_match"], false);
    assert_eq!(mismatch_report["warning"], true);
    let diffs = differences(&id);
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].code, "executable_sha256");
    assert_eq!(diffs[0].expected, nioh3_runtime::pc30001::V30002_SHA256);
    assert!(session.require(&id).is_err());
}

#[test]
fn live_features_and_reasons_agree_for_version_identity_and_layout() {
    use nioh3_runtime::pc30001::{SHA256, V30101_SHA256};
    let cases = [
        ("3.1.1.0", V30101_SHA256, true, true, None),
        (
            "3.0.2.0",
            nioh3_runtime::pc30001::V30002_SHA256,
            true,
            true,
            None,
        ),
        (
            "3.0.2.0",
            V30101_SHA256,
            true,
            false,
            Some("binary_identity"),
        ),
        ("3.1.1.0", "different", true, false, Some("binary_identity")),
        ("3.0.1.0", SHA256, true, false, Some("version")),
        ("9.9.9.9", V30101_SHA256, false, false, Some("version")),
    ];
    for (version, hash, supported, matched, phase) in cases {
        let id = ExecutableIdentity {
            pid: 1001,
            creation_filetime: 2002,
            path: "C:/Users/PRIVATE/game.exe".into(),
            version: version.into(),
            sha256: hash.into(),
        };
        let mut session = CompatibilitySession::default();
        let report = session.report(&id);
        assert_eq!(report["reference_match"], matched);
        for independent in [
            "offline_search",
            "save_edit",
            "live_character",
            "live_scroll_add",
            "live_equipment_add",
        ] {
            assert_eq!(
                report["features"][independent], supported,
                "{version}: {independent}"
            );
        }
        for feature in BoundFeature::ALL {
            let name = feature.name();
            if phase == Some("binary_identity") && feature != BoundFeature::SkillMarkers {
                assert_eq!(report["features"][name], true);
                assert!(feature.for_read(&id).is_ok());
                assert!(session.require_feature(&id, name).is_err_and(|error| error
                    .message
                    .starts_with("COMPATIBILITY_CONFIRMATION_REQUIRED")));
                continue;
            }
            assert_eq!(report["features"][name], matched, "{version}: {name}");
            let read = feature.for_read(&id);
            let write = session.require_feature(&id, name);
            assert_eq!(read.is_ok(), matched);
            assert_eq!(write.is_ok(), matched);
            if let Some(stage) = phase {
                let safe = format!(
                    "origin=runtime phase={stage} game_version={version} reference_match=false"
                );
                let denial = format!("COMPATIBILITY_FEATURE_UNSUPPORTED: {safe}");
                assert_eq!(write.err().map(|e| e.message), Some(denial.clone()));
                let expected = match feature {
                    BoundFeature::ShuraJade | BoundFeature::SkillMarkers => denial,
                    BoundFeature::Prestige
                    | BoundFeature::TitleProgress
                    | BoundFeature::PlayerResources => safe,
                };
                assert_eq!(read.err().map(|e| e.message), Some(expected));
            }
        }
        if matched {
            let err = id.prestige_verification_failure();
            assert_eq!(err.code, Some("PRESTIGE_UNSUPPORTED"));
            assert_eq!(
                err.message,
                format!("origin=runtime phase=verify game_version={version} reference_match=true")
            );
        }
    }
    let pc2 = ExecutableIdentity {
        pid: 1,
        creation_filetime: 2,
        path: "legacy".into(),
        version: "2.0.2.0".into(),
        sha256: nioh3_runtime::INVENTORY_EXECUTABLE_SHA256.into(),
    };
    assert!(BoundFeature::Prestige.for_read(&pc2).is_ok());
    assert!(BoundFeature::PlayerResources.for_read(&pc2).is_ok());
    assert!(matches!(BoundFeature::TitleProgress.for_read(&pc2), Err(e)
        if e.code == Some("TITLE_PROGRESS_UNSUPPORTED")
            && e.message == "origin=runtime phase=version game_version=2.0.2.0 reference_match=true"
    ));
}

#[test]
fn pc30101_matches_reference_when_hash_matches_and_blocks_mismatch() {
    let mut id = ExecutableIdentity {
        pid: 43,
        creation_filetime: 1,
        path: "installed.exe".into(),
        version: "3.1.1.0".into(),
        sha256: nioh3_runtime::pc30001::V30101_SHA256.to_lowercase(),
    };
    assert!(id.supported() && id.reference());
    assert!(validate_feature(&id, "native_generation").is_err());
    for feature in [
        "live_title_progress",
        "live_shura_jade",
        "live_skill_capacity_markers",
        "live_prestige",
        "live_player_resources",
        "live_scroll_add",
        "live_equipment_add",
    ] {
        assert!(validate_feature(&id, feature).is_ok(), "{feature}");
    }
    let mut session = CompatibilitySession::default();
    let report = session.report(&id);
    assert_eq!(report["reference_match"], true);
    assert_eq!(report["warning"], false);
    assert!(differences(&id).is_empty());
    assert!(session.require(&id).is_ok());
    id.sha256 = "bad".into();
    assert!(id.supported() && !id.reference());
    assert!(validate_feature(&id, "live_title_progress").is_ok());
    assert!(validate_feature(&id, "live_shura_jade").is_ok());
    assert!(validate_feature(&id, "live_skill_capacity_markers").is_err());
    let diffs = differences(&id);
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].code, "executable_sha256");
    assert_eq!(diffs[0].expected, nioh3_runtime::pc30001::V30101_SHA256);
    assert!(session.require(&id).is_err());
}

#[test]
fn skill_capacity_markers_require_the_exact_pc302_reference() {
    let mut identity = ExecutableIdentity {
        pid: 1,
        creation_filetime: 2,
        path: "fixture.exe".into(),
        version: "3.0.2.0".into(),
        sha256: nioh3_runtime::pc30001::V30002_SHA256.to_owned(),
    };
    assert!(validate_feature(&identity, "live_skill_capacity_markers").is_ok());
    identity.version = "3.1.1.0".into();
    identity.sha256 = nioh3_runtime::pc30001::V30101_SHA256.to_owned();
    assert!(validate_feature(&identity, "live_skill_capacity_markers").is_ok());
    identity.sha256 = "a".repeat(64);
    assert!(validate_feature(&identity, "live_skill_capacity_markers").is_err());
    identity.version = "3.0.1.0".into();
    identity.sha256 = nioh3_runtime::pc30001::SHA256.to_owned();
    assert!(validate_feature(&identity, "live_skill_capacity_markers").is_err());
}

#[cfg(windows)]
#[test]
fn title_review_selects_supported_pc3_layouts() {
    for (version, sha256) in [
        ("3.0.2.0", nioh3_runtime::pc30001::V30002_SHA256),
        ("3.1.1.0", nioh3_runtime::pc30001::V30101_SHA256),
        ("3.1.1.0", &"a".repeat(64)),
    ] {
        let verified = ExecutableIdentity {
            pid: 42,
            creation_filetime: 1,
            path: "Nioh3.exe".into(),
            version: version.into(),
            sha256: sha256.to_lowercase(),
        };
        assert_eq!(
            title_writer(&verified),
            Ok(nioh3_runtime::title_progress::WriterCapability::OrdinaryDefeatInsertionAndEvent),
            "{version}"
        );
    }

    for (label, version, sha256) in [
        ("pc30001", "3.0.1.0", nioh3_runtime::pc30001::SHA256),
        (
            "pc202",
            "2.0.2.0",
            nioh3_runtime::INVENTORY_EXECUTABLE_SHA256,
        ),
    ] {
        let id = ExecutableIdentity {
            pid: 42,
            creation_filetime: 1,
            path: "Nioh3.exe".into(),
            version: version.into(),
            sha256: sha256.into(),
        };
        assert!(
            matches!(
                title_writer(&id),
                Err(HostError {
                    code: Some("TITLE_PROGRESS_UNSUPPORTED"),
                    ..
                })
            ),
            "{label}"
        );
    }
}
