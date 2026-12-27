//! Port of `nioh3_scroll_editor/runtime_application.RuntimeApplication`.
//!
//! The runtime role keeps live-game ownership outside the killable read-only
//! search worker. The parts of that ownership a broker crash must not be able
//! to discard are modelled in full:
//!
//! - `runtime.status` never touches the game. It publishes the override
//!   session, the retired native calls and the live-addition ownership, exactly
//!   as `RuntimeApplication.status` does, and it prunes the retired list the
//!   same way.
//! - `runtime.start_override` arms the shipped auxiliary descriptor hook and/or
//!   the PC v2.01 challenge-capacity hook through the concrete Windows sessions.
//!   Ownership is retained before the first byte is written and kept whenever a
//!   rollback cannot be confirmed, so an ambiguous target is never reported as
//!   clean.
//! - `runtime.stop_override` and the process `finally` block restore through the
//!   same session objects the start used, so EOF is not permission to abandon a
//!   hook.
//! - `runtime.live_add_*` and `runtime.live_batch_*` are the reviewed insertion
//!   surface. They own a real backup and a real native transport.
//!
//! The three scan methods (`generate`, `search`, `capture_grace`) need a running
//! game. They run the ported shipped loops over the batch oracle: the measured
//! Grace and primary maps, the joint constraint solver, the accelerated Grace
//! enumeration and the plain seed scan all live in [`crate::scan`],
//! [`crate::maps`] and [`crate::grace_capture`]. With no game they fail at the
//! same point the shipped host does - the verified game identity - rather than
//! fabricating an answer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use nioh3_worker::engine::EngineContext;

#[cfg(windows)]
use crate::app::FinalizeStep;
use crate::app::{JobContext, Role, RoleApplication};
use crate::error::HostError;

#[cfg(any(windows, test))]
pub(crate) fn pc3_live_equipment_patch(
    original: &[u8],
    mut patch: nioh3_save::character::EquipmentPatch,
) -> Result<Vec<u8>, HostError> {
    crate::pc30001::installed()?.patch(original, &mut patch)?;
    nioh3_save::character::patch_equipment(original, &patch).map_err(HostError::from_save)
}

/// The one ownership reason a runtime host without a Windows binding can give.
///
/// `shutdown` and the finalization decision both use it so the control plane's
/// error text, the degraded `finalization.reason` and the shutdown reply cannot
/// drift apart.
pub const NON_WINDOWS_OWNERSHIP_REASON: &str = "the runtime adapter requires Windows";

/// The `{count_edit}` reply every count method returns (`CountEdit` in the contract).
/// Remove the backup a count or scroll edit took for a plan it then refused.
///
/// The backup is taken before the game is read; when no plan was written it
/// protects nothing and would only fill the backup list (one per failed
/// review). Only the bundle this call created, named after `backup_id`, is
/// removed.
fn discard_unused_backup(backup_path: &Path, backup_id: &str) {
    let Some(bundle) = backup_path.parent() else {
        return;
    };
    let named = bundle
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(backup_id));
    if named {
        let _ = std::fs::remove_dir_all(bundle);
    }
}

fn count_status_json(status: &nioh3_runtime::mutation::CountStatus) -> Value {
    serde_json::json!({"count_edit": {
        "operation_id": status.operation_id,
        "plan_digest": status.plan_digest,
        "state": status.state.as_str(),
        "seed": status.seed,
        "rarity": status.rarity,
        "old_count": status.old_count,
        "new_count": status.new_count,
        "error": status.error,
    }})
}

/// The protected runtime role.
pub struct RuntimeApplication {
    #[cfg(windows)]
    batch_review: Option<(Value, nioh3_save::character::equipment_batch::Review)>,
    compatibility: crate::compatibility::CompatibilitySession,
    state_root: PathBuf,
    data_root: PathBuf,
    context: Option<EngineContext>,
    context_loader: Option<DeferredContext>,
    /// Candidates the most recent native generation published, keyed by id.
    candidates: HashMap<String, Value>,
    /// The override/live-add ownership state machine.
    #[cfg(windows)]
    host: nioh3_runtime::mutation::WindowsMutationHost,
    /// `enemy_role_by_lookup_key` over the shipped roster, loaded once.
    #[cfg(windows)]
    roster_roles: Option<std::collections::BTreeMap<u32, u8>>,
    #[cfg(windows)]
    skill_markers: nioh3_runtime::skill_capacity_live::MarkerSession,
    /// The reviewed live-addition application, created on first use.
    #[cfg(windows)]
    live_add: Option<nioh3_runtime::mutation::LiveAddApplication>,
    /// The game process lifetime `(pid, creation time)` `live_add` is bound to.
    #[cfg(windows)]
    live_add_process: Option<(u32, u64)>,
    /// Process lifetime that produced the last live character snapshot.
    #[cfg(windows)]
    character_process: Option<(u32, u64)>,
    #[cfg(windows)]
    live_add_context: Option<String>,
    #[cfg(windows)]
    title_owner: Option<crate::title_progress::Retained>,
    #[cfg(windows)]
    equipment_add: Option<nioh3_runtime::mutation::equipment_add::EquipmentAddition>,
    #[cfg(windows)]
    equipment_add_process: Option<(u32, u64)>,
    /// The product tables the offline preview composition reads, loaded once.
    #[cfg(windows)]
    preview: Option<Box<nioh3_data::PreviewResources>>,
    /// Offline generation resource version for the preview tables. `None`
    /// selects the shipped legacy resource; the release default is the version
    /// this build ships with.
    #[cfg(windows)]
    resource_version: Option<(u16, u16, u16, u16)>,
    /// Composed auxiliary halves, keyed by seed: one scan can revisit a seed
    /// across batches, and the shipped generator is deterministic per seed.
    #[cfg(windows)]
    auxiliary_cache: HashMap<u32, nioh3_domain::preview::AuxiliaryPreview>,
    /// Oracle owners whose allocation or remote thread is not yet proven
    /// released. These receipts outlive the job that produced them.
    #[cfg(windows)]
    retired_oracles: Vec<RetiredOracleOwner>,
}

struct DeferredContext {
    contract_dir: PathBuf,
    accelerator: Option<PathBuf>,
    selection: Option<nioh3_worker::engine::ContextSelection>,
}

#[cfg(windows)]
enum RetiredOracleOwner {
    Native(nioh3_runtime::mutation::oracle::OracleRetirement),
    #[cfg(feature = "test-fake")]
    Scripted {
        release_file: Option<PathBuf>,
    },
}

#[cfg(windows)]
impl RetiredOracleOwner {
    fn refresh(&self) -> bool {
        match self {
            Self::Native(owner) => owner.refresh(),
            #[cfg(feature = "test-fake")]
            Self::Scripted { release_file } => {
                release_file.as_ref().is_some_and(|path| path.is_file())
            }
        }
    }

    fn error(&self) -> Option<String> {
        match self {
            Self::Native(owner) => owner.snapshot().error,
            #[cfg(feature = "test-fake")]
            Self::Scripted { .. } => Some("scripted remote call still owns cleanup".to_string()),
        }
    }
}

/// The directory that holds the `game_versions/*.json` runtime profiles.
///
/// Workers are launched with `--data-root <runtime>/data`, while the profile
/// documents live in `data/game_versions`; a root that already names the
/// profile directory is used unchanged. Every runtime identity resolves its
/// profile through this one rule, so no path joins `data/pc_v2_02.json`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn profile_dir_for(data_root: &Path) -> PathBuf {
    let nested = data_root.join("game_versions");
    if nested.is_dir() {
        nested
    } else {
        data_root.to_path_buf()
    }
}

/// Where every native live-add executor keeps its receipts and admission lock.
fn native_executor_directory(state_root: &Path) -> PathBuf {
    state_root.join("live-add").join("native-executor")
}

#[cfg(any(windows, test))]
fn runtime_loadout_version_supported(
    exe_version: &str,
    resource_version: Option<(u16, u16, u16, u16)>,
) -> bool {
    // Packaged `--role runtime` starts without `--game-file-version`, so
    // `resource_version` is `None` until a scroll-generation call populates it.
    // Accept live PC 3.0.2.0 and PC 3.1.1.0 targets when unset or matching, and
    // fail closed whenever a conflicting resource version is already pinned.
    nioh3_domain::loadout::is_supported_build(exe_version)
        && resource_version.is_none_or(|(a, b, c, d)| format!("{a}.{b}.{c}.{d}") == exe_version)
}

#[cfg(any(windows, test))]
fn require_same_runtime_identity(
    expected: &crate::compatibility::ExecutableIdentity,
    actual: &crate::compatibility::ExecutableIdentity,
) -> Result<(), HostError> {
    if expected.pid != actual.pid
        || expected.creation_filetime != actual.creation_filetime
        || !expected.path.eq_ignore_ascii_case(&actual.path)
        || expected.version != actual.version
        || !expected.sha256.eq_ignore_ascii_case(&actual.sha256)
    {
        return Err(HostError::coded("COMPATIBILITY_IDENTITY_CHANGED", format!(
            "Expected PID {} creation {} version {} image {} SHA {}; detected PID {} creation {} version {} image {} SHA {}. Reconnect to the current game and prepare/review a new plan; recover any uncertain receipt before retrying.",
            expected.pid, expected.creation_filetime, expected.version, expected.path, expected.sha256,
            actual.pid, actual.creation_filetime, actual.version, actual.path, actual.sha256,
        )));
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn stale_character_process() -> HostError {
    HostError::coded(
        "CHARACTER_PROCESS_STALE",
        "The game process changed since the character was read. Reload the character before editing.",
    )
}

#[cfg(any(windows, test))]
fn require_character_process(
    expected_pid: u32,
    reviewed: Option<(u32, u64)>,
    current: (u32, u64),
) -> Result<(), HostError> {
    if expected_pid != current.0 || reviewed != Some(current) {
        return Err(stale_character_process());
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn with_reviewed_equipment<T>(
    original: &[u8],
    reviewed_sha: &str,
    edit: impl FnOnce() -> Result<T, HostError>,
) -> Result<T, HostError> {
    use sha2::{Digest, Sha256};

    if !format!("{:x}", Sha256::digest(original)).eq_ignore_ascii_case(reviewed_sha) {
        return Err(HostError::coded(
            "CHARACTER_EQUIPMENT_STALE",
            "The equipment changed in game since it was read; reload and try again",
        ));
    }
    edit()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod compatibility_identity_tests {
    use super::{
        require_character_process, require_same_runtime_identity, with_reviewed_equipment,
    };

    #[test]
    fn stale_equipment_is_rejected_before_patch_validation() {
        use sha2::{Digest, Sha256};

        let record = b"current equipment record";
        let invalid_patch = || {
            Err::<(), _>(crate::HostError::coded(
                "EQUIPMENT_RARITY_UNSUPPORTED",
                "Rarity 6",
            ))
        };
        assert_eq!(
            with_reviewed_equipment(record, &"a".repeat(64), invalid_patch)
                .unwrap_err()
                .code,
            Some("CHARACTER_EQUIPMENT_STALE"),
        );
        let reviewed = format!("{:X}", Sha256::digest(record));
        assert_eq!(
            with_reviewed_equipment(record, &reviewed, invalid_patch)
                .unwrap_err()
                .code,
            Some("EQUIPMENT_RARITY_UNSUPPORTED"),
        );
    }

    #[test]
    fn stale_character_process_is_rejected_before_opening_write_handle() {
        let current = (42, 120);
        for (expected_pid, reviewed) in [(7, Some(current)), (42, Some((42, 119))), (42, None)] {
            let error = require_character_process(expected_pid, reviewed, current).unwrap_err();
            assert_eq!(error.code, Some("CHARACTER_PROCESS_STALE"));
            assert!(error.message.contains("Reload the character"));
        }
        assert!(require_character_process(42, Some(current), current).is_ok());
    }
    use crate::compatibility::ExecutableIdentity;

    #[test]
    fn changed_identity_requires_reconnection_before_admission() {
        let expected = ExecutableIdentity {
            pid: 7,
            creation_filetime: 88,
            path: "D:/Game/Nioh3.exe".into(),
            version: "2.0.2.0".into(),
            sha256: "aabb".into(),
        };
        for field in ["pid", "birth", "path", "version", "hash"] {
            let mut actual = expected.clone();
            match field {
                "pid" => actual.pid += 1,
                "birth" => actual.creation_filetime += 1,
                "path" => actual.path = "D:/Other/Nioh3.exe".into(),
                "version" => actual.version = "2.0.1.0".into(),
                _ => actual.sha256 = "ccdd".into(),
            }
            let error = require_same_runtime_identity(&expected, &actual)
                .err()
                .unwrap();
            assert_eq!(error.code, Some("COMPATIBILITY_IDENTITY_CHANGED"));
            assert!(error.message.contains("Expected PID 7 creation 88"));
            assert!(error.message.contains("Reconnect"));
        }
        let mut actual = expected.clone();
        actual.path = actual.path.to_ascii_uppercase();
        actual.sha256 = actual.sha256.to_ascii_uppercase();
        assert!(require_same_runtime_identity(&expected, &actual).is_ok());
    }
}

impl RuntimeApplication {
    /// Build the runtime role for one state root and data root.
    pub fn new(
        state_root: PathBuf,
        data_root: &Path,
        context: EngineContext,
    ) -> Result<Self, HostError> {
        Self::with_context(state_root, data_root, Some(context), None)
    }

    /// A runtime host can inspect, recover and add equipment without loading
    /// unrelated offline generation tables or selecting an installed image.
    pub fn deferred(
        state_root: PathBuf,
        data_root: &Path,
        contract_dir: &Path,
        accelerator: Option<PathBuf>,
        selection: Option<nioh3_worker::engine::ContextSelection>,
    ) -> Result<Self, HostError> {
        Self::with_context(
            state_root,
            data_root,
            None,
            Some(DeferredContext {
                contract_dir: contract_dir.to_path_buf(),
                accelerator,
                selection,
            }),
        )
    }

    fn uses_pc30001(&self) -> bool {
        if let Some(ctx) = self.context.as_ref() {
            return matches!(
                ctx,
                EngineContext::Production(c)
                    if nioh3_data::is_pc3_supported_version((
                        c.game_file_version.0,
                        c.game_file_version.1,
                        c.game_file_version.2,
                        c.game_file_version.3,
                    ))
            );
        }
        match self.context_loader.as_ref().and_then(|l| l.selection) {
            Some(nioh3_worker::ContextSelection::Production(v)) => {
                nioh3_data::is_pc3_supported_version((v.0, v.1, v.2, v.3))
            }
            Some(_) => false,
            None => std::env::var_os("NIOH3_PC30001_EXECUTABLE").is_some(),
        }
    }
    fn generation_context(&self) -> Result<&EngineContext, HostError> {
        self.context.as_ref().ok_or_else(|| HostError::rejected(
            "Generation resources are not loaded for this operation; prepare it again after selecting a supported game"))
    }

    #[cfg(windows)]
    fn pc3_executable_selection(
        path: &str,
    ) -> Result<nioh3_worker::engine::ContextSelection, HostError> {
        let version = nioh3_runtime::file_version(path).map_err(HostError::from_runtime)?;
        let actual = version.tuple();
        if !nioh3_data::is_pc3_supported_version(actual) {
            return Err(HostError::rejected(format!(
                "Unsupported PC 3.x game executable version {}.{}.{}.{}",
                actual.0, actual.1, actual.2, actual.3
            )));
        }
        Ok(nioh3_worker::engine::ContextSelection::Production(
            nioh3_worker::GameFileVersion(actual.0, actual.1, actual.2, actual.3),
        ))
    }

    fn deferred_completion_selection(
        &self,
        loader: &DeferredContext,
    ) -> Result<nioh3_worker::engine::ContextSelection, HostError> {
        if let Some(selection) = loader.selection {
            return Ok(selection);
        }
        if !self.uses_pc30001() {
            return Ok(nioh3_worker::engine::ContextSelection::Production(
                nioh3_worker::GameFileVersion(2, 0, 2, 0),
            ));
        }
        #[cfg(windows)]
        {
            let path = std::env::var_os("NIOH3_PC30001_EXECUTABLE")
                .and_then(|value| value.into_string().ok())
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    HostError::rejected(
                        "PC 3.x completion requires a valid NIOH3_PC30001_EXECUTABLE path",
                    )
                })?;
            Self::pc3_executable_selection(&path)
        }
        #[cfg(not(windows))]
        {
            Err(HostError::from_runtime(
                nioh3_runtime::RuntimeError::UnsupportedPlatform,
            ))
        }
    }

    fn completion_plan(
        &self,
        params: &Value,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<Value, HostError> {
        if let Some(loader) = &self.context_loader {
            let selection = self.deferred_completion_selection(loader)?;
            let engine = nioh3_worker::engine::Engine::load(
                &self.data_root,
                &loader.contract_dir,
                loader.accelerator.clone(),
                selection,
            )
            .map_err(|error| {
                HostError::coded(
                    error.code,
                    format!(
                        "{}; restore the resource files for this operation and prepare again",
                        error.message
                    ),
                )
            })?;
            return crate::scroll_route::plan_json(engine.context(), params, cancel);
        }
        crate::scroll_route::plan_json(self.generation_context()?, params, cancel)
    }

    /// Ordinary completion is a read-only version-bound resource operation. It must
    /// work with the game closed and must not replace a live target's context.
    fn completion_prediction(&self, params: &Value) -> Result<Value, HostError> {
        if let Some(loader) = &self.context_loader {
            let selection = self.deferred_completion_selection(loader)?;
            let engine = nioh3_worker::engine::Engine::load(
                &self.data_root,
                &loader.contract_dir,
                loader.accelerator.clone(),
                selection,
            )
            .map_err(|error| {
                HostError::coded(
                    error.code,
                    format!(
                        "{}; restore the resource files for this operation and prepare again",
                        error.message
                    ),
                )
            })?;
            return crate::scroll_completion::prediction_json(
                &self.data_root,
                engine.context(),
                params,
            );
        }
        crate::scroll_completion::prediction_json(
            &self.data_root,
            self.generation_context()?,
            params,
        )
    }

    fn ensure_generation_context(&mut self) -> Result<(), HostError> {
        if self.context.is_some() {
            return Ok(());
        }
        let loader = self
            .context_loader
            .as_ref()
            .ok_or_else(HostError::invalid_request)?;
        let (selection, actual_version) = match loader.selection {
            Some(value) => (value, None),
            None => {
                #[cfg(windows)]
                {
                    let identity = crate::compatibility::running_identity()?;
                    let version = nioh3_runtime::file_version(&identity.path)
                        .map_err(HostError::from_runtime)?;
                    let actual = version.tuple();
                    (
                        nioh3_worker::engine::ContextSelection::Production(
                            nioh3_worker::GameFileVersion(actual.0, actual.1, actual.2, actual.3),
                        ),
                        Some(actual),
                    )
                }
                #[cfg(not(windows))]
                {
                    return Err(HostError::from_runtime(
                        nioh3_runtime::RuntimeError::UnsupportedPlatform,
                    ));
                }
            }
        };
        let engine = nioh3_worker::engine::Engine::load(
            &self.data_root,
            &loader.contract_dir,
            loader.accelerator.clone(),
            selection,
        )
        .map_err(|error| {
            HostError::coded(
                error.code,
                format!(
                    "{}; restore the resource files for this operation and prepare again",
                    error.message
                ),
            )
        })?;
        let context = engine.context().clone();
        #[cfg(windows)]
        {
            self.resource_version = actual_version.or_else(|| match &context {
                EngineContext::Production(c) => {
                    let v = c.game_file_version;
                    Some((v.0, v.1, v.2, v.3))
                }
                EngineContext::LegacyTest(_) => Some(nioh3_data::CURRENT_RESOURCE_VERSION),
            });
        }
        #[cfg(not(windows))]
        let _ = actual_version;
        self.context = Some(context);
        Ok(())
    }

    fn with_context(
        state_root: PathBuf,
        data_root: &Path,
        context: Option<EngineContext>,
        context_loader: Option<DeferredContext>,
    ) -> Result<Self, HostError> {
        // A live add whose process died (in this or any earlier version) may
        // have left its admission lock behind; one nobody holds is cleared
        // here so it can never block the player's next addition.
        let _ = nioh3_runtime::mutation::native_executor::AdmissionLock::reset(
            &native_executor_directory(&state_root),
        );
        #[cfg(windows)]
        let selected_resource_version = match &context {
            Some(EngineContext::Production(c)) => {
                let v = c.game_file_version;
                Some((v.0, v.1, v.2, v.3))
            }
            Some(EngineContext::LegacyTest(_)) => Some(nioh3_data::CURRENT_RESOURCE_VERSION),
            None => None,
        };
        Ok(Self {
            #[cfg(windows)]
            batch_review: None,
            compatibility: Default::default(),
            state_root,
            data_root: data_root.to_path_buf(),
            context,
            context_loader,
            candidates: HashMap::new(),
            #[cfg(windows)]
            host: nioh3_runtime::mutation::WindowsMutationHost::new(),
            #[cfg(windows)]
            roster_roles: None,
            #[cfg(windows)]
            skill_markers: Default::default(),
            #[cfg(windows)]
            live_add: None,
            #[cfg(windows)]
            live_add_process: None,
            #[cfg(windows)]
            character_process: None,
            #[cfg(windows)]
            live_add_context: None,
            #[cfg(windows)]
            title_owner: None,
            #[cfg(windows)]
            equipment_add: None,
            #[cfg(windows)]
            equipment_add_process: None,
            #[cfg(windows)]
            preview: None,
            #[cfg(windows)]
            resource_version: selected_resource_version,
            #[cfg(windows)]
            auxiliary_cache: HashMap::new(),
            #[cfg(windows)]
            retired_oracles: Vec::new(),
        })
    }

    /// Clear a live-add admission lock no running executor holds.
    fn reset_live_add_lock(&self) -> Result<Value, HostError> {
        let state = nioh3_runtime::mutation::native_executor::AdmissionLock::reset(
            &native_executor_directory(&self.state_root),
        )
        .map_err(HostError::from_runtime)?;
        Ok(serde_json::json!({ "state": state.as_str() }))
    }

    /// A count editor bound to the running game.
    ///
    /// `prepare`/`execute` own one explicit write to the live process, so they
    /// need the real module base; with no game this fails with the shipped
    /// process-absence error instead of fabricating a plan.
    #[cfg(windows)]
    fn count_editor_for_game(
        &self,
        approved: &crate::compatibility::ExecutableIdentity,
    ) -> Result<nioh3_runtime::mutation::CountEditor, HostError> {
        // The count edit reads the same manager-owned inventory the live-add
        // binding reads, so it resolves the game under that purpose and picks
        // the layout of the exact running version; any other build is refused
        // instead of being read through the PC v2.01 addresses.
        let identity = nioh3_runtime::identify_running_game_for(
            &profile_dir_for(&self.data_root),
            nioh3_runtime::profile::ProfilePurpose::LiveAdd,
        )
        .map_err(HostError::from_runtime)?;
        Self::require_resolved_identity(approved, &identity)?;
        let version = identity.file_version.tuple();
        let layout =
            nioh3_runtime::mutation::count_layout_for_game_version(version).ok_or_else(|| {
                HostError::rejected("Count editing is not accepted for this game version")
            })?;
        let memory = nioh3_runtime::mutation::WindowsCountMemory::new(
            identity.identity.pid,
            identity.module.base,
            layout,
            nioh3_runtime::mutation::WindowsCountProcesses,
        )
        .with_expected_creation(approved.creation_filetime);
        nioh3_runtime::mutation::CountEditor::new(&self.state_root, Box::new(memory))
            .map_err(HostError::from_runtime)
    }

    #[cfg(not(windows))]
    fn count_editor_for_game(
        &self,
        _approved: &crate::compatibility::ExecutableIdentity,
    ) -> Result<(), HostError> {
        Err(HostError::from_runtime(
            nioh3_runtime::RuntimeError::UnsupportedPlatform,
        ))
    }

    /// A count editor for the plan-only methods (`status`, `recover`).
    ///
    /// Neither reads the target, so the memory binding is never opened; the
    /// shipped editor answers them without a running game too.
    #[cfg(windows)]
    fn count_editor_for_plans(&self) -> Result<nioh3_runtime::mutation::CountEditor, HostError> {
        let memory = nioh3_runtime::mutation::WindowsCountMemory::new(
            0,
            0,
            nioh3_runtime::mutation::PC_V201_COUNT_LAYOUT,
            nioh3_runtime::mutation::WindowsCountProcesses,
        );
        nioh3_runtime::mutation::CountEditor::new(&self.state_root, Box::new(memory))
            .map_err(HostError::from_runtime)
    }

    #[cfg(not(windows))]
    fn count_editor_for_plans(&self) -> Result<(), HostError> {
        Err(HostError::from_runtime(
            nioh3_runtime::RuntimeError::UnsupportedPlatform,
        ))
    }

    fn count_prepare(&mut self, source: &Value, new_count: i64) -> Result<Value, HostError> {
        let approved = self.admit_runtime_feature("live_count_edit")?;
        if !self.safe_to_shutdown()? {
            return Err(HostError::rejected(
                "Stop temporary overrides before editing remaining count",
            ));
        }
        let save_path = source
            .get("save_path")
            .and_then(Value::as_str)
            .ok_or_else(HostError::invalid_request)?;
        let source_sha256 = source
            .get("source_sha256")
            .and_then(Value::as_str)
            .ok_or_else(HostError::invalid_request)?;
        let record_hex = source
            .get("record_hex")
            .and_then(Value::as_str)
            .ok_or_else(HostError::invalid_request)?;
        // The editor only verifies a backup; take the verified, restorable
        // checkpoint of exactly the planned bytes here, as live addition does.
        let raw = std::fs::read(save_path).map_err(|error| {
            HostError::from_runtime(nioh3_runtime::RuntimeError::Io {
                path: save_path.to_string(),
                detail: error.to_string(),
            })
        })?;
        if !nioh3_save::save::sha256_hex(&raw).eq_ignore_ascii_case(source_sha256) {
            return Err(HostError::from_runtime(
                nioh3_runtime::RuntimeError::CountSourceChanged {
                    detail: "Save changed; refresh inventory".to_string(),
                },
            ));
        }
        let backup_id = format!(
            "count-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis())
                .unwrap_or_default()
        );
        let backup_path = {
            use nioh3_runtime::mutation::live_add::SaveBackup;
            crate::runtime_backup::SaveBackupAdapter::with_action(
                &self.state_root,
                crate::runtime_backup::COUNT_EDIT_ACTION,
            )
            .checkpoint(Path::new(save_path), &raw, &backup_id)
            .map_err(HostError::from_runtime)?
            .backup_path
        };
        let status = self
            .count_editor_for_game(&approved)
            .and_then(|mut editor| {
                editor
                    .prepare(
                        Path::new(save_path),
                        source_sha256,
                        record_hex,
                        &backup_path,
                        new_count,
                    )
                    .map_err(HostError::from_runtime)
            })
            .inspect_err(|_| discard_unused_backup(&backup_path, &backup_id))?;
        Ok(count_status_json(&status))
    }

    /// `runtime.scroll_edit_prepare`: a reviewed whole-record edit of one live
    /// scroll (header and effects, as the save editor sends them). Execution,
    /// status and recovery are the count edit's, by operation ID.
    fn scroll_edit_prepare(&mut self, source: &Value, edit: &Value) -> Result<Value, HostError> {
        let approved = self.admit_runtime_feature("live_count_edit")?;
        if !self.safe_to_shutdown()? {
            return Err(HostError::rejected(
                "Stop temporary overrides before editing a scroll",
            ));
        }
        let save_path = source
            .get("save_path")
            .and_then(Value::as_str)
            .ok_or_else(HostError::invalid_request)?;
        let source_sha256 = source
            .get("source_sha256")
            .and_then(Value::as_str)
            .ok_or_else(HostError::invalid_request)?;
        let record_hex = source
            .get("record_hex")
            .and_then(Value::as_str)
            .ok_or_else(HostError::invalid_request)?;
        // Check against the saved record before checkpointing. Reapply to the
        // captured live record below so unrelated live changes are retained.
        let installed = nioh3_runtime::pc30001::is_pc3_version(&approved.version)
            .then(crate::pc30001::installed)
            .transpose()?;
        if let Some(equipment) = installed {
            let record = crate::save_app::unhex(record_hex)?
                .try_into()
                .map_err(|_| HostError::invalid_request())?;
            crate::save_app::pc30001_edit_scroll(equipment, &record, edit)?;
        } else {
            crate::save_app::header_patch(edit)?;
            crate::save_app::effect_patches(edit)?;
        }
        let raw = std::fs::read(save_path).map_err(|error| {
            HostError::from_runtime(nioh3_runtime::RuntimeError::Io {
                path: save_path.to_string(),
                detail: error.to_string(),
            })
        })?;
        if !nioh3_save::save::sha256_hex(&raw).eq_ignore_ascii_case(source_sha256) {
            return Err(HostError::from_runtime(
                nioh3_runtime::RuntimeError::CountSourceChanged {
                    detail: "Save changed; refresh inventory".to_string(),
                },
            ));
        }
        let backup_id = format!(
            "scroll-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis())
                .unwrap_or_default()
        );
        let backup_path = {
            use nioh3_runtime::mutation::live_add::SaveBackup;
            crate::runtime_backup::SaveBackupAdapter::with_action(
                &self.state_root,
                crate::runtime_backup::SCROLL_EDIT_ACTION,
            )
            .checkpoint(Path::new(save_path), &raw, &backup_id)
            .map_err(HostError::from_runtime)?
            .backup_path
        };
        let build = |current: &[u8]| -> Result<Vec<u8>, String> {
            let record: [u8; 0xE8] = current
                .try_into()
                .map_err(|_| "Expected a full scroll record".to_string())?;
            match installed {
                Some(equipment) => crate::save_app::pc30001_edit_scroll(equipment, &record, edit),
                None => crate::save_app::scroll_record_edit(&record, edit),
            }
            .map(|record| record.to_vec())
            .map_err(|error| error.message)
        };
        let status = self
            .count_editor_for_game(&approved)
            .and_then(|mut editor| {
                editor
                    .prepare_record(
                        Path::new(save_path),
                        source_sha256,
                        record_hex,
                        &backup_path,
                        &build,
                    )
                    .map_err(HostError::from_runtime)
            })
            .inspect_err(|_| discard_unused_backup(&backup_path, &backup_id))?;
        Ok(count_status_json(&status))
    }

    fn count_execute(&mut self, operation_id: &str, plan_digest: &str) -> Result<Value, HostError> {
        let approved = self.admit_runtime_feature("live_count_edit")?;
        if !self.safe_to_shutdown()? {
            return Err(HostError::rejected(
                "Stop temporary overrides before editing remaining count",
            ));
        }
        let mut editor = self.count_editor_for_game(&approved)?;
        Ok(count_status_json(
            &editor
                .execute(operation_id, plan_digest)
                .map_err(HostError::from_runtime)?,
        ))
    }

    fn count_status(&mut self, operation_id: &str) -> Result<Value, HostError> {
        let editor = self.count_editor_for_plans()?;
        Ok(count_status_json(
            &editor
                .status(operation_id)
                .map_err(HostError::from_runtime)?,
        ))
    }

    fn count_recover(&mut self, operation_id: &str) -> Result<Value, HostError> {
        let mut editor = self.count_editor_for_plans()?;
        Ok(count_status_json(
            &editor
                .recover(operation_id)
                .map_err(HostError::from_runtime)?,
        ))
    }
}

// ---------------------------------------------------------------------------
// Windows: the real ownership, live-addition and native-oracle surface.
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod imp {
    use std::collections::BTreeMap;

    use serde_json::{json, Value};
    use sha2::{Digest, Sha256};

    use nioh3_runtime::mutation::live_add::LiveAddApplication;
    use nioh3_runtime::mutation::session::{OverrideSession, WindowsSessionMemory};
    use nioh3_runtime::mutation::trampoline::{EnemyGroup, OverrideProfile};
    use nioh3_runtime::mutation::{
        catalog::DomainCatalogPolicy, native_abi::live_add_binding_for_game_version,
        native_executor::NativeDebugTransport, native_executor::NativeLiveAddExecutor,
        ChallengeOverrideProfile, LiveAddBatch,
    };
    use nioh3_runtime::{GameIdentity, NativeRuntimeProfile};

    use super::{
        finalize_reason, FinalizeStep, HostError, JobContext, PathBuf, RetiredOracleOwner, Role,
        RoleApplication, RuntimeApplication,
    };
    use crate::oracle::{BatchOracle, NativeOracle};
    use crate::scan::{
        AuxiliaryCriteria, AuxiliarySource, ScanFilters, ScanMatch, ScanProgress, ScanRequest,
    };

    /// The game session the scan's batch oracle drives.
    type RemoteSession = nioh3_runtime::mutation::win_session::WindowsRemoteSession;

    /// The oracle one scan owns.
    enum OracleHandle {
        Native(Box<NativeOracle>),
        #[cfg(feature = "test-fake")]
        Scripted {
            oracle: Box<crate::oracle::scripted::ScriptedOracle>,
            release_file: Option<PathBuf>,
        },
    }

    impl OracleHandle {
        fn batch(&mut self) -> &mut dyn BatchOracle {
            match self {
                OracleHandle::Native(oracle) => oracle.as_mut(),
                #[cfg(feature = "test-fake")]
                OracleHandle::Scripted { oracle, .. } => oracle.as_mut(),
            }
        }

        fn retirement(&self) -> Option<RetiredOracleOwner> {
            match self {
                OracleHandle::Native(oracle) => {
                    let retirement = oracle.0.retirement();
                    (!retirement.snapshot().safe_to_shutdown)
                        .then_some(RetiredOracleOwner::Native(retirement))
                }
                #[cfg(feature = "test-fake")]
                OracleHandle::Scripted {
                    oracle,
                    release_file,
                } => oracle
                    .remote_call_pending()
                    .then(|| RetiredOracleOwner::Scripted {
                        release_file: release_file.clone(),
                    }),
            }
        }

        /// The shipped `with oracle:` exit: the native region is always
        /// released, and the retire decision is taken afterwards.
        fn close(&mut self) {
            match self {
                OracleHandle::Native(oracle) => oracle.close(),
                #[cfg(feature = "test-fake")]
                OracleHandle::Scripted { .. } => {}
            }
        }
    }

    /// The auxiliary generator the scan consults, over the product tables.
    struct HostAuxiliarySource<'a> {
        tables: nioh3_domain::preview::PreviewTables<'a>,
        cache: &'a mut std::collections::HashMap<u32, nioh3_domain::preview::AuxiliaryPreview>,
    }

    impl AuxiliarySource for HostAuxiliarySource<'_> {
        fn compose(
            &mut self,
            seed: u32,
            playthrough: u32,
        ) -> Result<nioh3_domain::preview::AuxiliaryPreview, HostError> {
            if let Some(cached) = self.cache.get(&seed) {
                return Ok(cached.clone());
            }
            let playthrough = u8::try_from(playthrough)
                .map_err(|_| HostError::rejected("playthrough must be between 1 and 5, or None"))?;
            let composed =
                nioh3_domain::preview::compose_auxiliary_preview(seed, playthrough, &self.tables)
                    .map_err(|error| {
                    HostError::rejected(format!(
                        "the ported offline preview cannot compose this candidate, so the \
                     search fails closed rather than dropping it: {error:?}"
                    ))
                })?;
            self.cache.insert(seed, composed.clone());
            Ok(composed)
        }
    }

    fn param_str(params: &Value, name: &str) -> Result<String, HostError> {
        params
            .get(name)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(HostError::invalid_request)
    }

    fn param_u64(params: &Value, name: &str) -> Result<u64, HostError> {
        params
            .get(name)
            .and_then(Value::as_u64)
            .ok_or_else(HostError::invalid_request)
    }

    fn key_set(value: &Value, name: &str) -> std::collections::BTreeSet<u32> {
        value
            .get(name)
            .and_then(Value::as_array)
            .map(|keys| {
                keys.iter()
                    .filter_map(Value::as_u64)
                    .map(|key| key as u32)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn key_groups(value: &Value, name: &str) -> Vec<std::collections::BTreeSet<u32>> {
        value
            .get(name)
            .and_then(Value::as_array)
            .map(|groups| {
                groups
                    .iter()
                    .filter_map(Value::as_array)
                    .map(|group| {
                        group
                            .iter()
                            .filter_map(Value::as_u64)
                            .map(|key| key as u32)
                            .collect()
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn key_list(value: &Value, name: &str) -> Vec<u32> {
        key_set(value, name).into_iter().collect()
    }

    fn group_list(value: &Value, name: &str) -> Vec<Vec<u32>> {
        key_groups(value, name)
            .into_iter()
            .map(|group| group.into_iter().collect())
            .collect()
    }

    /// `models.AuxiliarySearchCriteria(**criteria['auxiliary'])`.
    fn auxiliary_criteria(criteria: &Value) -> AuxiliaryCriteria {
        let Some(auxiliary) = criteria.get("auxiliary") else {
            return AuxiliaryCriteria::default();
        };
        AuxiliaryCriteria {
            required_terrain_effect_keys: key_list(auxiliary, "required_terrain_effect_keys"),
            required_terrain_effect_key_groups: group_list(
                auxiliary,
                "required_terrain_effect_key_groups",
            ),
            required_special_rule_keys: key_list(auxiliary, "required_special_rule_keys"),
            required_special_rule_key_groups: group_list(
                auxiliary,
                "required_special_rule_key_groups",
            ),
            required_enemy_lookup_keys: key_list(auxiliary, "required_enemy_lookup_keys"),
            required_enemy_lookup_key_groups: group_list(
                auxiliary,
                "required_enemy_lookup_key_groups",
            ),
        }
    }

    fn decode_hex(text: &str) -> Result<Vec<u8>, HostError> {
        if !text.len().is_multiple_of(2) {
            return Err(HostError::invalid_request());
        }
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(text.len() / 2);
        let mut index = 0;
        while index < bytes.len() {
            let high = (bytes[index] as char)
                .to_digit(16)
                .ok_or_else(HostError::invalid_request)?;
            let low = (bytes[index + 1] as char)
                .to_digit(16)
                .ok_or_else(HostError::invalid_request)?;
            out.push((high * 16 + low) as u8);
            index += 2;
        }
        Ok(out)
    }

    /// The shipped fail-closed wording for a candidate the ported preview
    /// composition cannot represent.
    fn unsupported_preview(error: impl std::fmt::Debug) -> HostError {
        HostError::coded(
            "UNSUPPORTED_CONTEXT",
            format!(
                "the ported offline preview cannot compose this candidate, so the \
                 search fails closed rather than dropping it: {error:?}"
            ),
        )
    }

    impl RuntimeApplication {
        /// The game identity the native generation oracle uses (native search,
        /// known-seed generation, grace-map capture). Resolved for
        /// [`ProfilePurpose::NativeOracle`] so its scoped approval reaches only
        /// this path.
        ///
        /// [`ProfilePurpose::NativeOracle`]: nioh3_runtime::profile::ProfilePurpose::NativeOracle
        fn oracle_identity(&self) -> Result<GameIdentity, HostError> {
            nioh3_runtime::identify_running_game_for(
                &super::profile_dir_for(&self.data_root),
                nioh3_runtime::profile::ProfilePurpose::NativeOracle,
            )
            .map_err(HostError::from_runtime)
        }

        /// The game identity the temporary override hooks use.
        ///
        /// Resolved for [`ProfilePurpose::TemporaryOverride`], so a version
        /// approved only for these hooks is reachable here while every other
        /// native path keeps its own approval gate.
        ///
        /// [`ProfilePurpose::TemporaryOverride`]: nioh3_runtime::profile::ProfilePurpose::TemporaryOverride
        fn override_identity(&self) -> Result<GameIdentity, HostError> {
            nioh3_runtime::identify_running_game_for(
                &super::profile_dir_for(&self.data_root),
                nioh3_runtime::profile::ProfilePurpose::TemporaryOverride,
            )
            .map_err(HostError::from_runtime)
        }

        /// `runtime.inventory_snapshot`: one bounded read-only page of raw
        /// inventory slots.
        ///
        /// Read-only and non-mutating. It validates the request first, then
        /// detects the sole game and opens one `PROCESS_QUERY_INFORMATION |
        /// PROCESS_VM_READ` handle. Everything after that is bound to that
        /// handle: its image path is queried through it, the fixed-file version
        /// and the pinned SHA-256 are derived from that path, and only then are
        /// the four declared sites and the heap page read.
        ///
        /// It resolves no generation profile, so the generation and live-add
        /// site sets, their approvals and their identity digests are untouched.
        /// The client can choose only `start` and `limit`: the process, the
        /// module, the digest, the profile and the slot domain are fixed here.
        fn inventory_snapshot(&self, params: &Value) -> Result<Value, HostError> {
            use nioh3_runtime::inventory::{
                snapshot_for_version, InventoryRequest, ProcessInventoryMemory,
            };

            // A malformed request must never open a handle.
            let request = InventoryRequest::from_json(params).map_err(HostError::from_runtime)?;
            let process = Self::open_supported_reader()?;
            let memory = ProcessInventoryMemory::new(&process);
            snapshot_for_version(
                &memory,
                &request,
                &nioh3_runtime::file_version(
                    &process.image_path().map_err(HostError::from_runtime)?,
                )
                .map_err(HostError::from_runtime)?
                .display(),
            )
            .map_err(HostError::from_runtime)
        }

        /// Admit only the requested capability. Live addition keeps its own
        /// target/backup/receipt checks; other capabilities retain compatibility
        /// consent. Recovery, status, cancellation and stop never require it.
        pub(super) fn admit_runtime_feature(
            &mut self,
            feature: &str,
        ) -> Result<crate::compatibility::ExecutableIdentity, HostError> {
            let identity = crate::compatibility::running_identity()?;
            self.compatibility.require_feature(&identity, feature)?;
            Ok(identity)
        }

        pub(super) fn require_resolved_identity(
            approved: &crate::compatibility::ExecutableIdentity,
            resolved: &GameIdentity,
        ) -> Result<(), HostError> {
            let actual = crate::compatibility::ExecutableIdentity {
                pid: resolved.identity.pid,
                creation_filetime: resolved.identity.creation_filetime,
                path: resolved.executable.clone(),
                version: resolved.file_version.display(),
                sha256: nioh3_runtime::file_sha256(&resolved.executable)
                    .map_err(HostError::from_runtime)?,
            };
            super::require_same_runtime_identity(approved, &actual)
        }

        fn require_resource_version(
            &self,
            actual: nioh3_runtime::FileVersion,
        ) -> Result<(), HostError> {
            if self.resource_version != Some(actual.tuple()) {
                return Err(HostError::coded("COMPATIBILITY_RESOURCE_CONTEXT_CHANGED", format!(
                    "Studio resources target {:?}; the running game is {}. Select the running Nioh3.exe in Settings, reopen Studio, and prepare the operation again.",
                    self.resource_version, actual.display()
                )));
            }
            Ok(())
        }

        /// A read handle on the process instance the compatibility review saw.
        /// This also serves diagnostics, without approving a version or layout.
        fn open_identity_reader(
            identity: &crate::compatibility::ExecutableIdentity,
        ) -> Result<nioh3_runtime::ReadOnlyProcess, HostError> {
            let process = nioh3_runtime::ReadOnlyProcess::open(
                identity.pid,
                nioh3_runtime::GAME_MODULE_NAME,
                Some(identity.creation_filetime),
            )
            .map_err(HostError::from_runtime)?;
            if !process
                .image_path()
                .map_err(HostError::from_runtime)?
                .eq_ignore_ascii_case(&identity.path)
            {
                return Err(HostError::rejected(
                    "The running image changed since the compatibility review",
                ));
            }
            Ok(process)
        }

        /// Inspect or update a catalog-bound marker data slot.
        fn skill_markers(&mut self, params: &Value) -> Result<Value, HostError> {
            use nioh3_runtime::skill_capacity_live::{GameMarkerMemory, Marker, MarkerError};
            let action = params["action"]
                .as_str()
                .ok_or_else(HostError::invalid_request)?;
            let writes = matches!(action, "place" | "clear");
            let _guard = if writes {
                Some(crate::title_progress::fence(&self.state_root)?)
            } else {
                None
            };
            let target = if writes {
                let object = params["object_id"]
                    .as_u64()
                    .ok_or_else(HostError::invalid_request)?;
                let catalog: Value =
                    serde_json::from_str(include_str!("../data/skill_capacity_catalog_v302.json"))
                        .map_err(|error| HostError::rejected(error.to_string()))?;
                let point = catalog["map_points"]
                    .as_array()
                    .and_then(|points| {
                        points
                            .iter()
                            .find(|point| point["object_id"].as_u64() == Some(object))
                    })
                    .ok_or_else(HostError::invalid_request)?;
                let era = match point["era"].as_str() {
                    Some("战国") => 0x96,
                    Some("平安") => 0xB1,
                    Some("幕末") => 0xE0,
                    Some("江户") => 0x35,
                    Some("岛原 (DLC2)") => 0xEA,
                    _ => return Err(HostError::invalid_request()),
                };
                let icon_id = match (point["category"].as_str(), point["item_type"].as_str()) {
                    (Some("common"), Some("scroll")) => 21655,
                    (Some("common"), Some("note")) => 40480,
                    (Some("samurai"), Some("scroll")) => 20367,
                    (Some("samurai"), Some("note")) => 25196,
                    (Some("ninja"), Some("scroll")) => 22988,
                    (Some("ninja"), Some("note")) => 31364,
                    _ => return Err(HostError::invalid_request()),
                };
                let coord = |name: &str| {
                    point[name]
                        .as_f64()
                        .map(f64::round)
                        .filter(|n| (0.0..=f64::from(u32::MAX)).contains(n))
                        .map(|n| n as u32)
                        .ok_or_else(HostError::invalid_request)
                };
                Some(Marker {
                    era,
                    icon_id,
                    x: coord("x")?,
                    z: coord("z")?,
                })
            } else if action == "inspect" {
                None
            } else {
                return Err(HostError::invalid_request());
            };
            let map_error = |error: MarkerError| HostError::coded(error.code(), error.to_string());
            let identity = self.admit_runtime_feature("live_skill_capacity_markers")?;
            let memory = GameMarkerMemory::open(identity.pid, identity.creation_filetime, writes)
                .map_err(map_error)?;
            if let Some(target) = target {
                let outcome = self
                    .skill_markers
                    .change(&memory, target, action == "clear")
                    .map_err(map_error)?;
                return Ok(json!({"skill_marker_outcome":outcome.as_str()}));
            }
            let status = self.skill_markers.inspect(&memory).map_err(map_error)?;
            let markers: Vec<_> = status.markers.into_iter().map(|visible| {
                let marker = visible.marker;
                json!({"era":marker.era,"icon_id":marker.icon_id,"x":marker.x,"z":marker.z,"owned":visible.owned})
            }).collect();
            Ok(
                json!({"skill_markers":{"eras":status.eras,"markers":markers,"uncertain":status.uncertain}}),
            )
        }

        /// Read-only structural evidence, never a native binding or write grant.
        fn compatibility_probe(identity: &crate::compatibility::ExecutableIdentity) -> Value {
            match Self::open_identity_reader(identity) {
                Ok(process) => {
                    let memory = nioh3_runtime::ProcessInventoryMemory::new(&process);
                    nioh3_runtime::compatibility_probe::probe_character_layouts(
                        &memory,
                        process.module_range(),
                    )
                }
                Err(error) => json!({
                    "status": "structure_only", "outcome": "unavailable",
                    "observed_pid": identity.pid,
                    "observed_creation_filetime": identity.creation_filetime.to_string(),
                    "candidates": [], "note": error.message,
                }),
            }
        }

        /// One read-only handle on a registered build. Whole-file equality is
        /// advisory; individual readers still enforce their own layout checks.
        fn open_supported_reader() -> Result<nioh3_runtime::ReadOnlyProcess, HostError> {
            let pid = nioh3_runtime::single_process_id(nioh3_runtime::GAME_IMAGE_NAME)
                .map_err(HostError::from_runtime)?;
            let creation = nioh3_runtime::process_creation_filetime(pid)
                .map_err(HostError::from_runtime)?
                .ok_or_else(|| {
                    HostError::from_runtime(nioh3_runtime::RuntimeError::ProcessGone { pid })
                })?;
            let process = nioh3_runtime::ReadOnlyProcess::open(
                pid,
                nioh3_runtime::GAME_MODULE_NAME,
                Some(creation),
            )
            .map_err(HostError::from_runtime)?;
            let executable = process.image_path().map_err(HostError::from_runtime)?;
            let status = nioh3_runtime::verify_game_executable(&executable);
            if !status.supported() {
                return Err(HostError::from_runtime(
                    nioh3_runtime::RuntimeError::GameExecutableUnsupported {
                        path: executable,
                        state: status.state.as_str(),
                    },
                ));
            }
            Ok(process)
        }

        fn open_supported_reader_for(
            identity: &crate::compatibility::ExecutableIdentity,
        ) -> Result<nioh3_runtime::ReadOnlyProcess, HostError> {
            if !identity.supported() {
                return Err(HostError::from_runtime(
                    nioh3_runtime::RuntimeError::UnsupportedGameVersion {
                        display: identity.version.clone(),
                    },
                ));
            }
            Self::open_identity_reader(identity)
        }

        fn prestige_read(&self) -> Result<nioh3_runtime::prestige::Snapshot, HostError> {
            let identity = crate::compatibility::running_identity()?;
            let build = identity.player_build().ok_or_else(|| {
                HostError::coded(
                    "PRESTIGE_UNSUPPORTED",
                    "Prestige points require verified PC 2.0.2.0, PC 3.0.2.0, or PC 3.1.1.0",
                )
            })?;
            let process = Self::open_identity_reader(&identity)?;
            let memory = nioh3_runtime::inventory::ProcessInventoryMemory::new(&process);
            nioh3_runtime::prestige::snapshot(&memory, build).map_err(|error| {
                use nioh3_runtime::RuntimeError;
                if let RuntimeError::PrestigeStateInvalid { .. }
                | RuntimeError::PrestigeCharacterUnloaded = error
                {
                    HostError::coded(error.code(), error.to_string())
                } else if let RuntimeError::SignatureMismatch { .. } = error {
                    HostError::coded("PRESTIGE_UNSUPPORTED", error.to_string())
                } else {
                    HostError::from_runtime(error)
                }
            })
        }

        fn title_progress_read(
            &self,
        ) -> Result<nioh3_runtime::title_progress::Snapshot, HostError> {
            let identity = crate::compatibility::running_identity()?;
            let build = identity
                .player_build()
                .filter(|build| build.is_pc3())
                .ok_or_else(|| {
                    HostError::coded(
                        "TITLE_PROGRESS_UNSUPPORTED",
                        "Title progress inspection requires verified PC 3.0.2.0 or 3.1.1.0",
                    )
                })?;
            crate::compatibility::validate_feature(&identity, "live_title_progress").map_err(
                |_| {
                    HostError::coded(
                        "TITLE_PROGRESS_UNSUPPORTED",
                        "Title progress inspection requires verified PC 3.0.2.0 or 3.1.1.0",
                    )
                },
            )?;
            let process = Self::open_identity_reader(&identity)?;
            let memory = nioh3_runtime::inventory::ProcessInventoryMemory::new(&process);
            nioh3_runtime::title_progress::snapshot(&memory, build).map_err(|error| {
                use nioh3_runtime::RuntimeError;
                if let RuntimeError::ProcessGone { .. }
                | RuntimeError::ProcessInstanceChanged { .. } = error
                {
                    HostError::coded("TITLE_PROGRESS_STALE", error.to_string())
                } else if let RuntimeError::NativeDispatch { .. } = error {
                    HostError::coded("TITLE_PROGRESS_UNAVAILABLE", error.to_string())
                } else {
                    HostError::from_runtime(error)
                }
            })
        }

        fn prestige_edit(&mut self, params: &Value) -> Result<Value, HostError> {
            if let Some(receipt) = crate::prestige::replay(&self.state_root, params)? {
                return Ok(receipt);
            }
            self.admit_runtime_feature("live_prestige")?;
            if !self.safe_to_shutdown()? {
                return Err(HostError::rejected(
                    "Finish the active runtime operation before editing prestige",
                ));
            }
            crate::prestige::execute(
                &self.state_root,
                params,
                || self.prestige_read(),
                |before, category, available| {
                    use nioh3_runtime::character::LiveEditOutcome;
                    use nioh3_runtime::mutation::memory::{TargetProcess, WindowsProcess};
                    let opened = (|| {
                        let identity = crate::compatibility::running_identity()?;
                        if identity.player_build() != Some(before.build())
                            || identity.pid != before.pid
                            || identity.creation_filetime != before.birth
                        {
                            return Err(HostError::coded(
                                "PRESTIGE_STALE",
                                "The reviewed process changed",
                            ));
                        }
                        let process = Self::open_identity_reader(&identity)?;
                        let writer = WindowsProcess::open_field_write(before.pid)
                            .map_err(HostError::from_runtime)?;
                        Ok((process, writer))
                    })();
                    let (process, mut writer) = match opened {
                        Ok(handles) => handles,
                        Err(error) => return LiveEditOutcome::Rejected(error.message),
                    };
                    let memory = nioh3_runtime::inventory::ProcessInventoryMemory::new(&process);
                    let outcome = nioh3_runtime::prestige::apply(
                        &memory,
                        &mut writer,
                        before,
                        category,
                        available,
                    );
                    writer.close();
                    outcome
                },
            )
        }

        fn prestige_recover(&self, params: &Value) -> Result<Value, HostError> {
            crate::prestige::recover(
                &self.state_root,
                params,
                || self.prestige_read(),
                |pid, birth| {
                    nioh3_runtime::process_creation_filetime(pid)
                        .map(|actual| actual != Some(birth))
                        .map_err(HostError::from_runtime)
                },
            )
        }

        fn parse_player_resource_modules(
            params: &Value,
        ) -> Result<Vec<nioh3_runtime::player_resources::ResourceModule>, HostError> {
            use nioh3_runtime::player_resources::ResourceModule;
            let Some(raw) = params.get("modules") else {
                return Ok(ResourceModule::ALL.to_vec());
            };
            let arr = raw.as_array().ok_or_else(HostError::invalid_request)?;
            if arr.is_empty() || arr.len() > 4 {
                return Err(HostError::invalid_request());
            }
            let mut modules = Vec::with_capacity(arr.len());
            for entry in arr {
                let name = entry.as_str().ok_or_else(HostError::invalid_request)?;
                let module =
                    ResourceModule::from_name(name).ok_or_else(HostError::invalid_request)?;
                if modules.contains(&module) {
                    return Err(HostError::invalid_request());
                }
                modules.push(module);
            }
            Ok(modules)
        }

        fn open_player_resource_reader(
            &self,
        ) -> Result<
            (
                crate::compatibility::ExecutableIdentity,
                nioh3_runtime::player_build::PlayerBuild,
                nioh3_runtime::ReadOnlyProcess,
            ),
            HostError,
        > {
            let identity = crate::compatibility::running_player_identity()?;
            let build = identity.player_build().ok_or_else(|| {
                HostError::coded(
                    "PLAYER_RESOURCE_UNSUPPORTED",
                    "Unsupported player resource build",
                )
            })?;
            let process = Self::open_player_reader_for(&identity)?;
            Ok((identity, build, process))
        }

        fn open_player_reader_for(
            identity: &crate::compatibility::ExecutableIdentity,
        ) -> Result<nioh3_runtime::ReadOnlyProcess, HostError> {
            let process = nioh3_runtime::ReadOnlyProcess::open(
                identity.pid,
                nioh3_runtime::GAME_MODULE_NAME,
                Some(identity.creation_filetime),
            )
            .map_err(HostError::from_player_runtime)?;
            if !process
                .image_path()
                .map_err(HostError::from_player_runtime)?
                .eq_ignore_ascii_case(&identity.path)
            {
                return Err(HostError::coded(
                    "PLAYER_RESOURCE_SNAPSHOT_STALE",
                    "The running game executable changed before inspection",
                ));
            }
            Ok(process)
        }

        fn player_resources_read_modules(
            &self,
            modules: &[nioh3_runtime::player_resources::ResourceModule],
        ) -> Result<nioh3_runtime::player_resources::PartialSnapshot, HostError> {
            let (_identity, build, process) = self.open_player_resource_reader()?;
            let memory = nioh3_runtime::inventory::ProcessInventoryMemory::new(&process);
            nioh3_runtime::player_resources::snapshot_modules(&memory, build, modules)
                .map_err(HostError::from_player_runtime)
        }

        fn player_resources_read_module(
            &self,
            module: nioh3_runtime::player_resources::ResourceModule,
            selector: Option<u32>,
            approved: Option<&crate::compatibility::ExecutableIdentity>,
        ) -> Result<nioh3_runtime::player_resources::ModuleSnapshot, HostError> {
            let (identity, build, process) = self.open_player_resource_reader()?;
            if approved.is_some_and(|original| *original != identity) {
                return Err(HostError::coded(
                    "PLAYER_RESOURCE_SNAPSHOT_STALE",
                    "The reviewed process changed",
                ));
            }
            let memory = nioh3_runtime::inventory::ProcessInventoryMemory::new(&process);
            match selector {
                Some(clan) => {
                    nioh3_runtime::player_resources::read_for_edit(&memory, build, module, clan)
                }
                None => {
                    nioh3_runtime::player_resources::read_previous_module(&memory, build, module)
                }
            }
            .map_err(HostError::from_player_runtime)
        }

        fn player_resources_read_legacy_id(&self) -> Result<Option<(u32, u64, String)>, HostError> {
            let (_identity, build, process) = self.open_player_resource_reader()?;
            let memory = nioh3_runtime::inventory::ProcessInventoryMemory::new(&process);
            nioh3_runtime::player_resources::legacy_snapshot_id(&memory, build)
                .map_err(HostError::from_player_runtime)
        }

        fn player_resources_admission(
            &mut self,
        ) -> Result<crate::compatibility::ExecutableIdentity, HostError> {
            let approved = crate::compatibility::running_player_identity()?;
            self.compatibility
                .require_feature(&approved, "live_player_resources")?;
            if !self.safe_to_shutdown()? {
                return Err(HostError::coded(
                    "PLAYER_RESOURCE_REFUSED",
                    "Finish the active runtime operation before editing player resources",
                ));
            }
            Ok(approved)
        }

        fn player_resources_edit(&mut self, params: &Value) -> Result<Value, HostError> {
            if let Some(r) = crate::player_resources::replay(&self.state_root, params)? {
                return Ok(r);
            }
            // safe_to_shutdown may retire a title owner under admission. Only
            // take the resource lock after that check, including on refusal.
            let approved = match self.player_resources_admission() {
                Ok(identity) => identity,
                Err(error) => {
                    return crate::player_resources::refuse_admission(
                        &self.state_root,
                        params,
                        error,
                    );
                }
            };
            crate::player_resources::execute(
                &self.state_root,
                params,
                |module, selector| {
                    self.player_resources_read_module(module, selector, Some(&approved))
                },
                |before, field, clan, value| {
                    use nioh3_runtime::character::LiveEditOutcome;
                    use nioh3_runtime::mutation::memory::{TargetProcess, WindowsProcess};
                    let opened = (|| {
                        let identity = crate::compatibility::running_player_identity()?;
                        if identity != approved
                            || identity.player_build() != Some(before.build())
                            || identity.pid != before.pid()
                            || identity.creation_filetime != before.birth()
                        {
                            return Err(HostError::coded(
                                "PLAYER_RESOURCE_SNAPSHOT_STALE",
                                "The reviewed process changed",
                            ));
                        }
                        let process = Self::open_player_reader_for(&identity)?;
                        let writer = WindowsProcess::open_field_write(before.pid())
                            .map_err(HostError::from_player_runtime)?;
                        Ok((process, writer))
                    })();
                    let (process, mut writer) = match opened {
                        Ok(p) => p,
                        Err(e) => {
                            let code = e.inline_code();
                            let detail = if code.starts_with("PLAYER_RESOURCE_") {
                                format!("{code}: {}", e.message)
                            } else {
                                e.message
                            };
                            return LiveEditOutcome::Rejected(detail);
                        }
                    };
                    let result = nioh3_runtime::player_resources::apply_module(
                        &process,
                        &mut writer,
                        before,
                        field,
                        clan,
                        value,
                    );
                    writer.close();
                    result
                },
            )
        }
        fn player_resources_recover(&mut self, params: &Value) -> Result<Value, HostError> {
            // The serialized runtime job owns this transition. Until all
            // retained owners retire, fail retryably instead of publishing a
            // completed job with a fieldless uncertain status result.
            if !self.safe_to_shutdown()? {
                return Err(HostError::rejected(
                    "A previous runtime operation is still finishing; retry recovery shortly",
                ));
            }
            crate::player_resources::recover(
                &self.state_root,
                params,
                |module, selector| self.player_resources_read_module(module, selector, None),
                || self.player_resources_read_legacy_id(),
                |pid, birth| {
                    nioh3_runtime::process_creation_filetime(pid)
                        .map(|actual| actual != Some(birth))
                        .map_err(HostError::from_player_runtime)
                },
            )
        }

        fn shura_jade_read(&self) -> Result<nioh3_runtime::shura_jade::Snapshot, HostError> {
            let identity = crate::compatibility::running_identity()?;
            crate::compatibility::validate_feature(&identity, "live_shura_jade")?;
            let build = identity
                .player_build()
                .filter(|build| build.is_pc3())
                .ok_or_else(|| {
                    HostError::rejected("Blood Jade requires verified PC 3.0.2.0 or 3.1.1.0")
                })?;
            let process = Self::open_identity_reader(&identity)?;
            let memory = nioh3_runtime::ProcessInventoryMemory::new(&process);
            nioh3_runtime::shura_jade::snapshot(&memory, build).map_err(HostError::from_runtime)
        }

        fn shura_jade_edit(&mut self, params: &Value) -> Result<Value, HostError> {
            if let Some(receipt) = crate::shura_jade::replay(&self.state_root, params)? {
                return Ok(receipt);
            }
            self.admit_runtime_feature("live_shura_jade")?;
            if !self.safe_to_shutdown()? {
                return Err(HostError::rejected(
                    "Finish the active runtime operation before editing Blood Jade",
                ));
            }
            crate::shura_jade::execute(
                &self.state_root,
                params,
                || self.shura_jade_read(),
                |reviewed, edit, record| {
                    use nioh3_runtime::character::LiveEditOutcome;
                    use nioh3_runtime::mutation::memory::{TargetProcess, WindowsProcess};
                    let opened = (|| {
                        let identity = crate::compatibility::running_identity()?;
                        crate::compatibility::validate_feature(&identity, "live_shura_jade")?;
                        if identity.player_build() != Some(reviewed.build())
                            || (identity.pid, identity.creation_filetime)
                                != (reviewed.pid, reviewed.birth)
                        {
                            return Err(HostError::rejected("The reviewed process changed"));
                        }
                        let process = Self::open_identity_reader(&identity)?;
                        let writer = WindowsProcess::open_field_write(reviewed.pid)
                            .map_err(HostError::from_runtime)?;
                        Ok((process, writer))
                    })();
                    let (process, mut writer) = match opened {
                        Ok(handles) => handles,
                        Err(error) => return LiveEditOutcome::Rejected(error.message),
                    };
                    let memory = nioh3_runtime::ProcessInventoryMemory::new(&process);
                    let result = nioh3_runtime::shura_jade::apply_with_progress(
                        &memory,
                        &mut writer,
                        reviewed,
                        edit,
                        record,
                    );
                    writer.close();
                    result
                },
            )
        }

        fn shura_jade_recover(&self, params: &Value) -> Result<Value, HostError> {
            crate::shura_jade::recover(
                &self.state_root,
                params,
                || self.shura_jade_read(),
                |pid, birth| {
                    nioh3_runtime::process_creation_filetime(pid)
                        .map(|actual| actual != Some(birth))
                        .map_err(HostError::from_runtime)
                },
            )
        }

        /// `runtime.character_snapshot`: the loaded character's currencies and
        /// every owned equipment record, read twice and published only when
        /// both reads agree.
        fn loadout(&mut self, params: &Value) -> Result<Value, HostError> {
            use nioh3_runtime::inventory::{InventoryProcess, ProcessInventoryMemory};
            let exe = self.admit_runtime_feature("live_character")?;
            if !super::runtime_loadout_version_supported(&exe.version, self.resource_version) {
                return Err(crate::loadout::unsupported());
            }
            let process = Self::open_supported_reader_for(&exe)?;
            let identity = InventoryProcess {
                pid: exe.pid,
                creation_filetime: exe.creation_filetime,
            };
            let (view, snapshot) = nioh3_runtime::loadout::capture(
                &ProcessInventoryMemory::new(&process),
                &exe.version,
                &exe.sha256,
                identity,
                crate::loadout::selection(params)?,
            )
            .map_err(|_| crate::loadout::stale())?;
            crate::loadout::project_for_build(
                &view,
                params,
                &snapshot,
                None,
                crate::pc30001::installed()?,
                std::path::Path::new(&exe.path),
                &exe.version,
            )
        }

        fn character_snapshot(&mut self) -> Result<Value, HostError> {
            use nioh3_runtime::character::LiveItemContainer;
            use nioh3_runtime::inventory::ProcessInventoryMemory;
            use nioh3_save::character::ItemContainer;

            let executable = crate::compatibility::running_identity()?;
            let process = Self::open_supported_reader_for(&executable)?;
            let memory = ProcessInventoryMemory::new(&process);
            let version = nioh3_runtime::character::character_layout(&executable.version)
                .ok_or_else(HostError::invalid_request)?;
            let read = nioh3_runtime::character::read_character_with_layout(&memory, version)
                .map_err(HostError::from_runtime)?;
            let mut currencies = serde_json::Map::new();
            for (currency, value) in &read.currencies {
                currencies.insert(currency.label().to_string(), json!(value));
            }
            let pc = nioh3_runtime::pc30001::is_pc3_version(&executable.version)
                .then(crate::pc30001::installed)
                .transpose()?;
            let mut equipment = Vec::new();
            for slot_index in 0..nioh3_runtime::character::EQUIPMENT_SLOTS {
                let Some(record) = read.record(slot_index) else {
                    continue;
                };
                if nioh3_save::character::equipment_slot_is_empty(record) {
                    continue;
                }
                let fields = nioh3_save::character::equipment_fields(record)
                    .map_err(HostError::from_save)?;
                let class = match pc {
                    Some(e) => crate::item_kinds::installed_class(e, fields.item_id),
                    None => crate::item_kinds::type_class(&self.data_root, fields.item_id),
                };
                let mut row =
                    crate::save_app::equipment_json_for(slot_index, &fields, class, pc.is_some());
                row["record_sha256"] = json!(format!("{:x}", Sha256::digest(record)));
                row["audit"] = match pc {
                    Some(e) => e.audit(record, false),
                    None => crate::equipment_rules::audit_json(&self.data_root, record),
                };
                row["hell"] = json!(record.get(0x1A).is_some_and(|flags| flags & 0x10 != 0));
                equipment.push(row);
            }
            let items = match &read.items {
                Ok(_) => {
                    let mut items = Vec::new();
                    for container in LiveItemContainer::ALL {
                        for slot_index in 0..container.slots() {
                            let Some(record) = read.item(container, slot_index) else {
                                continue;
                            };
                            if !nioh3_save::character::equipment_slot_is_empty(record) {
                                items.push(crate::save_app::item_json(
                                    match container {
                                        LiveItemContainer::Held => ItemContainer::Held,
                                        LiveItemContainer::Storage => ItemContainer::Storage,
                                    },
                                    slot_index,
                                    record,
                                    &self.data_root,
                                    pc,
                                ));
                            }
                        }
                    }
                    Value::Array(items)
                }
                Err(reason) => {
                    eprintln!("live character items layout check failed: {reason}");
                    Value::Null
                }
            };
            self.character_process = Some((read.pid, executable.creation_filetime));
            Ok(json!({
                "source": "runtime",
                "game_version": executable.version,
                "compatibility": self.compatibility.report(&executable),
                "process_id": read.pid,
                "currencies": currencies,
                "equipment_slots": nioh3_runtime::character::EQUIPMENT_SLOTS,
                "equipment": equipment,
                "items": items,
            }))
        }

        /// `runtime.menu_selection`: the item under the in-game inventory menu's
        /// cursor, read-only, so the editor can follow the player's selection.
        fn menu_selection(&self) -> Result<Value, HostError> {
            use nioh3_runtime::character::{
                character_layout, read_menu_selection_with_layout, ClosedMenuReason, MenuSelection,
                DETAIL_READ_SITE_RVA, INVENTORY_MENU_RVA, INVENTORY_MENU_VTABLE_RVA,
                MENU_CLOSED_FLAG_OFFSET, MENU_OPEN_FLAG_OFFSET,
            };
            use nioh3_runtime::inventory::{InventoryMemory, ProcessInventoryMemory};

            let process = Self::open_supported_reader()?;
            // Resolve this read handle's running image. The menu poll needs its
            // FILEVERSION, not a full executable hash or compatibility review.
            let game_file_version = nioh3_runtime::file_version(
                &process.image_path().map_err(HostError::from_runtime)?,
            )
            .map_err(HostError::from_runtime)?
            .display();
            let layout = character_layout(&game_file_version).ok_or_else(|| {
                HostError::from_runtime(nioh3_runtime::RuntimeError::UnsupportedGameVersion {
                    display: game_file_version.clone(),
                })
            })?;
            let pc3 = nioh3_runtime::pc30001::Pc3Build::from_version(&game_file_version);
            let memory = ProcessInventoryMemory::new(&process);
            let selection = read_menu_selection_with_layout(&memory, layout)
                .map_err(HostError::from_runtime)?;
            let process_id = memory.process().pid;
            Ok(match selection {
                MenuSelection::Closed { reason } => {
                    let observation = match reason {
                        ClosedMenuReason::MenuPointerNull => json!({
                            "reason": "menu_pointer_null", "menu_pointer_present": false,
                            "menu_vtable_verified": null, "closed_flag": null, "open_flag": null,
                        }),
                        ClosedMenuReason::Flags { closed, open } => json!({
                            "reason": "menu_flags", "menu_pointer_present": true,
                            "menu_vtable_verified": true, "closed_flag": closed, "open_flag": open,
                        }),
                    };
                    json!({
                        "process_id": process_id, "menu_open": false,
                        "diagnostics": {
                            "game_file_version": game_file_version,
                            "menu_profile": pc3.map_or("pc_v2_02", |b| b.profile_id()),
                            "detail_signature_rva": pc3.map_or(DETAIL_READ_SITE_RVA, |b| b.menu_detail_read()),
                            "detail_signature_verified": true,
                            "player_roots_verified": true,
                            "menu_pointer_rva": pc3.map_or(INVENTORY_MENU_RVA, |b| b.menu_registry()),
                            "menu_vtable_rva": pc3.map_or(INVENTORY_MENU_VTABLE_RVA, |b| b.menu_vtable()),
                            "closed_flag_offset": if pc3.is_some() { 28 } else { MENU_CLOSED_FLAG_OFFSET },
                            "open_flag_offset": if pc3.is_some() { 29 } else { MENU_OPEN_FLAG_OFFSET },
                            "expected_closed_flag": 0, "expected_open_flag": 1,
                            "observation": observation,
                        },
                    })
                }
                MenuSelection::NoSelection => {
                    json!({ "process_id": process_id, "menu_open": true, "slot_index": null })
                }
                MenuSelection::Equipment {
                    slot_index,
                    item_id,
                } => json!({
                    "process_id": process_id,
                    "menu_open": true,
                    "container": "equipment",
                    "slot_index": slot_index,
                    "item_id": item_id,
                }),
                MenuSelection::Scroll {
                    slot_index,
                    item_id,
                } => json!({
                    "process_id": process_id,
                    "menu_open": true,
                    "container": "scroll",
                    "slot_index": slot_index,
                    "item_id": item_id,
                }),
                MenuSelection::Item {
                    container,
                    slot_index,
                    item_id,
                } => json!({
                    "process_id": process_id,
                    "menu_open": true,
                    "container": container.label(),
                    "slot_index": slot_index,
                    "item_id": item_id,
                }),
                MenuSelection::Other { item_id } => json!({
                    "process_id": process_id,
                    "menu_open": true,
                    "slot_index": null,
                    "item_id": item_id,
                }),
            })
        }

        fn equipment_batch(&mut self, operation: &str, params: &Value) -> Result<Value, HostError> {
            use crate::equipment_batch::{
                collection, reject, Journal, Receipt, Selection, Terminal,
            };
            use nioh3_runtime::character::{
                character_layout,
                equipment_unlock::{self, EquipmentFlags, EquipmentFlagsEdit, UnlockOutcome},
            };
            use nioh3_runtime::inventory::ProcessInventoryMemory;
            use nioh3_runtime::mutation::memory::{TargetProcess, WindowsProcess};
            use nioh3_save::character::equipment_batch::{Action, Container, Error, Records};
            let applying = operation == "apply_equipment_batch";
            let journal = Journal::new(&self.state_root, params);
            if applying || operation == "equipment_batch_status" {
                if let Some(result) = journal.lookup(applying)? {
                    return Ok(result);
                }
                if !applying {
                    return Err(reject(Error::ReviewMismatch));
                }
            }
            if operation != "equipment_collection" {
                crate::equipment_batch::require_live_unlock(params)?;
            }
            let executable = self.admit_runtime_feature("live_character")?;
            if !nioh3_runtime::pc30001::is_pc3_version(&executable.version) {
                return Err(reject(Error::CapabilityUnsupported));
            }
            let version = character_layout(&executable.version)
                .ok_or_else(|| reject(Error::CapabilityUnsupported))?;
            let process = Self::open_supported_reader_for(&executable)?;
            let memory = ProcessInventoryMemory::new(&process);
            let snapshot =
                equipment_unlock::capture(&memory, version).map_err(HostError::from_runtime)?;
            let records = Records {
                bag: &snapshot.bag,
                storehouse: snapshot.storehouse.as_deref(),
            };
            let identity = json!({"process_id":snapshot.process.pid,"process_birth":snapshot.process.creation_filetime.to_string(),"snapshot_id":snapshot.digest()});
            if operation == "equipment_collection" {
                self.batch_review = None;
                let mut view = collection(&records, crate::pc30001::installed()?, true);
                for key in ["process_id", "process_birth", "snapshot_id"] {
                    view[key] = identity[key].clone()
                }
                return Ok(json!({"equipment_collection":view}));
            }
            if ["process_id", "process_birth", "snapshot_id"]
                .iter()
                .any(|k| params[*k] != identity[*k])
            {
                return Err(reject(Error::StaleTarget));
            }
            let selection = Selection::decode(params)?;
            let review = records
                .review(Action::Unlock, selection.policy, &selection.targets)
                .map_err(reject)?;
            let binding = json!([identity, selection]);
            if !applying {
                self.batch_review = Some((binding, review.clone()));
                return Ok(json!({"equipment_batch_review":review}));
            }
            if params["confirmed"] != true
                || self.batch_review.take() != Some((binding, review.clone()))
            {
                return Err(reject(Error::ReviewMismatch));
            }
            if review.eligible == 0 {
                return Err(reject(Error::NoEligibleTargets));
            }
            if !self.safe_to_shutdown()? {
                return Err(reject(Error::CapabilityUnsupported));
            }
            let edits: Vec<_> = review
                .targets
                .iter()
                .map(|t| EquipmentFlagsEdit {
                    container: match t.container {
                        Container::Bag => EquipmentFlags::Bag,
                        Container::Storehouse => EquipmentFlags::Storehouse,
                    },
                    slot: t.slot,
                })
                .collect();
            let _guard = nioh3_runtime::mutation::native_executor::AdmissionLock::acquire(
                &super::native_executor_directory(&self.state_root),
            )
            .map_err(HostError::from_runtime)?;
            if let Some(result) = journal.lookup(true)? {
                return Ok(result);
            }
            let sources = crate::compatibility::automatic_sources()?;
            let [source] = sources.as_slice() else {
                return Err(HostError::coded(
                    "EQUIPMENT_UNLOCK_BACKUP_SOURCE_REQUIRED",
                    "A unique checkpoint source is required",
                ));
            };
            crate::runtime_backup::prepare_equipment_checkpoint(
                &self.state_root,
                source,
                &journal.id,
            )
            .map_err(HostError::from_runtime)?;
            let mut writer = WindowsProcess::open_field_write(executable.pid)
                .map_err(HostError::from_runtime)?;
            let mut receipt = Receipt::pending(&journal.id, edits.len());
            journal.begin(&receipt)?;
            let outcome =
                equipment_unlock::apply(&memory, &mut writer, version, &snapshot, &edits, false);
            writer.close();
            match outcome {
                UnlockOutcome::Verified { unlocked } => {
                    receipt.state = Terminal::Verified;
                    receipt.verified_unlocked = unlocked;
                    receipt.remaining_locked = 0;
                    receipt.failure_code = None;
                }
                UnlockOutcome::Rejected(_) => {
                    receipt.state = Terminal::Rejected;
                    receipt.failure_code = Some(Error::StaleTarget.code());
                }
                UnlockOutcome::Uncertain(partial) => {
                    receipt.verified_unlocked = partial.verified_unlocked;
                    receipt.remaining_locked = partial.remaining_locked;
                    receipt.first_failed_container = Some(partial.first_failed_container.label());
                    receipt.first_failed_slot = Some(partial.first_failed_slot);
                    receipt.failure_code = Some(partial.failure_code.as_str());
                }
            }
            // After dispatch, an unreadable journal cannot prove rejection.
            journal.finish(&receipt).or_else(|_| {
                Ok(json!({"equipment_batch": Receipt::pending(&journal.id, edits.len())}))
            })
        }

        fn equipment_unlock_preview(&mut self) -> Result<Value, HostError> {
            use nioh3_runtime::character::{character_layout, equipment_unlock};
            use nioh3_runtime::inventory::ProcessInventoryMemory;

            let executable = self.admit_runtime_feature("live_character")?;
            let version =
                character_layout(&executable.version).ok_or_else(HostError::invalid_request)?;
            let process = Self::open_supported_reader_for(&executable)?;
            let memory = ProcessInventoryMemory::new(&process);
            let snapshot =
                equipment_unlock::capture(&memory, version).map_err(HostError::from_runtime)?;
            let counts = nioh3_save::character::equipment_unlock::scan_records(
                &snapshot.bag,
                snapshot.storehouse.as_deref(),
            );
            let mut preview = crate::equipment_unlock_preview(&counts);
            preview["process_id"] = json!(snapshot.process.pid);
            preview["creation_filetime"] = json!(snapshot.process.creation_filetime.to_string());
            preview["container_sha256"] = json!(snapshot.digest());
            Ok(json!({"equipment_unlock_preview": preview}))
        }

        fn equipment_unlock_all(&mut self, params: &Value) -> Result<Value, HostError> {
            use nioh3_runtime::character::character_layout;
            use nioh3_runtime::character::equipment_unlock::{
                self, EquipmentFlags, EquipmentFlagsEdit, UnlockOutcome,
            };
            use nioh3_runtime::inventory::ProcessInventoryMemory;
            use nioh3_runtime::mutation::memory::{TargetProcess, WindowsProcess};
            use nioh3_save::character::{equipment_unlock::UnlockOptions, EQUIPMENT_RECORD_BYTES};
            use nioh3_save::layout::STOREHOUSE_EQUIPMENT_STRIDE;

            let executable = self.admit_runtime_feature("live_character")?;
            if !self.safe_to_shutdown()? {
                return Err(HostError::rejected(
                    "Equipment unlock requires an idle runtime host",
                ));
            }
            if params["process_id"].as_u64() != Some(u64::from(executable.pid))
                || params["creation_filetime"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    != Some(executable.creation_filetime)
            {
                return Err(super::stale_character_process());
            }
            let options: UnlockOptions = serde_json::from_value(params["options"].clone())
                .map_err(|_| HostError::invalid_request())?;
            let version =
                character_layout(&executable.version).ok_or_else(HostError::invalid_request)?;
            let process = Self::open_supported_reader_for(&executable)?;
            let memory = ProcessInventoryMemory::new(&process);
            let reviewed =
                equipment_unlock::capture(&memory, version).map_err(HostError::from_runtime)?;
            if params["container_sha256"] != reviewed.digest() {
                return Err(HostError::rejected("Equipment changed since preview"));
            }
            if options.include_storehouse && reviewed.storehouse.is_none() {
                return Err(HostError::rejected("Storehouse layout is unverified"));
            }

            let mut edits = Vec::new();
            for (container, stride) in [
                (EquipmentFlags::Bag, EQUIPMENT_RECORD_BYTES),
                (EquipmentFlags::Storehouse, STOREHOUSE_EQUIPMENT_STRIDE),
            ] {
                if let Some(bytes) = reviewed.records(container) {
                    for (slot, record) in bytes.chunks_exact(stride).enumerate() {
                        if options.targets(record, container == EquipmentFlags::Storehouse) {
                            edits.push(EquipmentFlagsEdit { container, slot });
                        }
                    }
                }
            }
            if edits.is_empty() {
                return Err(HostError::rejected("No selected equipment is protected"));
            }

            let _admission = nioh3_runtime::mutation::native_executor::AdmissionLock::acquire(
                &super::native_executor_directory(&self.state_root),
            )
            .map_err(HostError::from_runtime)?;
            let source =
                match params["save_path"].as_str() {
                    Some(path) => PathBuf::from(path),
                    None => match crate::compatibility::automatic_sources()?.as_slice() {
                        [source] => source.clone(),
                        _ => return Err(HostError::coded(
                            "EQUIPMENT_UNLOCK_BACKUP_SOURCE_REQUIRED",
                            "Select the active character's SAVEDATA.BIN for the live checkpoint",
                        )),
                    },
                };
            let id = param_str(params, "operation_id")?;
            crate::runtime_backup::prepare_equipment_checkpoint(&self.state_root, &source, &id)
                .map_err(HostError::from_runtime)?;

            let mut writer = WindowsProcess::open_field_write(executable.pid)
                .map_err(HostError::from_runtime)?;
            let outcome = equipment_unlock::apply(
                &memory,
                &mut writer,
                version,
                &reviewed,
                &edits,
                options.also_remove_favorite,
            );
            writer.close();
            let result = match outcome {
                UnlockOutcome::Verified { unlocked } => json!({
                    "state": "verified", "verified_unlocked": unlocked, "remaining_locked": 0,
                }),
                UnlockOutcome::Rejected(error) => return Err(HostError::rejected(error)),
                UnlockOutcome::Uncertain(partial) => json!({
                    "state": "uncertain", "verified_unlocked": partial.verified_unlocked,
                    "remaining_locked": partial.remaining_locked,
                    "first_failed_container": partial.first_failed_container.label(),
                    "first_failed_slot": partial.first_failed_slot,
                    "failure_code": partial.failure_code.as_str(), "error": partial.error,
                }),
            };
            Ok(json!({"equipment_unlock": result}))
        }

        /// `runtime.character_edit`: compare-and-swap writes of currencies and
        /// modded equipment fields into the running game, and removal of
        /// unworn equipment.
        ///
        /// Every target must still hold the value the caller reviewed; the
        /// write handle carries only VM write rights and each target is read
        /// back. The game saves the new values itself. A removal leaves the
        /// slot exactly as the game frees one and is refused while either
        /// equipment set wears the item.
        fn character_edit(&mut self, params: &Value) -> Result<Value, HostError> {
            let executable = self.admit_runtime_feature("live_character")?;
            use nioh3_runtime::character::{
                LiveCurrency, LiveEdit, LiveEditOutcome, LiveItemContainer,
            };
            use nioh3_runtime::inventory::ProcessInventoryMemory;
            use nioh3_save::character::ItemContainer;

            if !self.safe_to_shutdown()? {
                return Err(HostError::rejected(
                    "Finish the live scroll addition before editing the character",
                ));
            }
            let expected_pid = params
                .get("process_id")
                .and_then(Value::as_u64)
                .and_then(|pid| u32::try_from(pid).ok())
                .ok_or_else(HostError::invalid_request)?;
            super::require_character_process(
                expected_pid,
                self.character_process,
                (executable.pid, executable.creation_filetime),
            )?;
            let process = Self::open_supported_reader_for(&executable)?;
            let memory = ProcessInventoryMemory::new(&process);
            let version = nioh3_runtime::character::character_layout(&executable.version)
                .ok_or_else(HostError::invalid_request)?;
            let read = nioh3_runtime::character::read_character_with_layout(&memory, version)
                .map_err(HostError::from_runtime)?;
            let mut edits = Vec::new();
            let mut currency_changes = Vec::new();
            let reviewed = params.get("expected_currencies").and_then(Value::as_object);
            if let Some(requested) = params.get("currencies").and_then(Value::as_object) {
                for (label, value) in requested {
                    let currency =
                        LiveCurrency::from_label(label).ok_or_else(HostError::invalid_request)?;
                    let replacement = value.as_u64().ok_or_else(HostError::invalid_request)?;
                    let expected = reviewed
                        .and_then(|values| values.get(label))
                        .and_then(Value::as_u64)
                        .ok_or_else(HostError::invalid_request)?;
                    if expected == replacement {
                        continue;
                    }
                    currency_changes.push(json!({
                        "currency": label,
                        "before": expected,
                        "after": replacement,
                    }));
                    edits.push(LiveEdit::Currency {
                        currency,
                        expected,
                        replacement,
                    });
                }
            }
            let mut equipment_changes = Vec::new();
            for requested in params
                .get("equipment")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let slot_index = requested
                    .get("slot_index")
                    .and_then(Value::as_u64)
                    .ok_or_else(HostError::invalid_request)?
                    as usize;
                let reviewed_sha = requested
                    .get("expected_record_sha256")
                    .and_then(Value::as_str)
                    .ok_or_else(HostError::invalid_request)?;
                let original = read
                    .record(slot_index)
                    .ok_or_else(HostError::invalid_request)?
                    .to_vec();
                let replacement = super::with_reviewed_equipment(&original, reviewed_sha, || {
                    let mut patch: nioh3_save::character::EquipmentPatch = serde_json::from_value(
                        requested
                            .get("patch")
                            .cloned()
                            .ok_or_else(HostError::invalid_request)?,
                    )
                    .map_err(|_| HostError::invalid_request())?;
                    if nioh3_runtime::pc30001::is_pc3_version(&executable.version) {
                        return super::pc3_live_equipment_patch(&original, patch);
                    } else {
                        crate::pc30001::reject_legacy_set_bonus_plus(&patch)?;
                        crate::equipment_rules::fill_effect_markers_for_record(
                            &self.data_root,
                            &original,
                            &mut patch,
                        );
                    }
                    nioh3_save::character::patch_equipment(&original, &patch)
                        .map_err(HostError::from_save)
                })?;
                if replacement == original {
                    continue;
                }
                let before = nioh3_save::character::equipment_fields(&original)
                    .map_err(HostError::from_save)?;
                let after = nioh3_save::character::equipment_fields(&replacement)
                    .map_err(HostError::from_save)?;
                let is_pc3 = nioh3_runtime::pc30001::is_pc3_version(&executable.version);
                let reviewed = Self::equipment_edit_review(
                    &self.data_root,
                    slot_index,
                    &after,
                    &replacement,
                    is_pc3,
                )?;
                equipment_changes.push(json!({
                    "slot_index": slot_index,
                    "before": crate::save_app::equipment_json_for(slot_index, &before, None, is_pc3),
                    "after": reviewed,
                }));
                edits.push(LiveEdit::Equipment {
                    slot_index,
                    expected: original,
                    replacement,
                });
            }
            let mut removed = Vec::new();
            let removals = params
                .get("remove")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            for requested in removals {
                let slot_index = requested
                    .get("slot_index")
                    .and_then(Value::as_u64)
                    .ok_or_else(HostError::invalid_request)?
                    as usize;
                let reviewed_sha = requested
                    .get("expected_record_sha256")
                    .and_then(Value::as_str)
                    .ok_or_else(HostError::invalid_request)?;
                if edits.iter().any(|edit| {
                    matches!(edit, LiveEdit::Equipment { slot_index: other, .. } if *other == slot_index)
                }) {
                    return Err(HostError::invalid_request());
                }
                let original = read
                    .record(slot_index)
                    .ok_or_else(HostError::invalid_request)?
                    .to_vec();
                if !format!("{:x}", Sha256::digest(&original)).eq_ignore_ascii_case(reviewed_sha) {
                    return Err(HostError::rejected(
                        "The equipment changed in game since it was read; reload and try again",
                    ));
                }
                if nioh3_save::character::equipment_is_worn(&original) {
                    return Err(HostError::rejected(
                        "Unequip the item in game before removing it",
                    ));
                }
                let replacement = nioh3_save::character::free_equipment_slot(&original)
                    .map_err(HostError::from_save)?;
                let before = nioh3_save::character::equipment_fields(&original)
                    .map_err(HostError::from_save)?;
                removed.push(json!({
                    "slot_index": slot_index,
                    "before": crate::save_app::equipment_json_for(
                        slot_index,
                        &before,
                        None,
                        nioh3_runtime::pc30001::is_pc3_version(&executable.version),
                    ),
                }));
                edits.push(LiveEdit::Equipment {
                    slot_index,
                    expected: original,
                    replacement,
                });
            }
            let mut item_changes = Vec::new();
            for requested in params
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let container = requested
                    .get("container")
                    .and_then(Value::as_str)
                    .and_then(LiveItemContainer::from_label)
                    .ok_or_else(HostError::invalid_request)?;
                let slot_index = requested
                    .get("slot_index")
                    .and_then(Value::as_u64)
                    .ok_or_else(HostError::invalid_request)?
                    as usize;
                let reviewed_sha = requested
                    .get("expected_record_sha256")
                    .and_then(Value::as_str)
                    .ok_or_else(HostError::invalid_request)?;
                let quantity = requested
                    .get("quantity")
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok())
                    .ok_or_else(HostError::invalid_request)?;
                let original = match &read.items {
                    Ok(_) => read
                        .item(container, slot_index)
                        .ok_or_else(HostError::invalid_request)?
                        .to_vec(),
                    Err(reason) => return Err(HostError::rejected(reason.clone())),
                };
                if !format!("{:x}", Sha256::digest(&original)).eq_ignore_ascii_case(reviewed_sha) {
                    return Err(HostError::rejected(
                        "The item changed in game since it was read; reload and try again",
                    ));
                }
                let item_container = match container {
                    LiveItemContainer::Held => ItemContainer::Held,
                    LiveItemContainer::Storage => ItemContainer::Storage,
                };
                let installed = (item_container == ItemContainer::Held
                    && nioh3_runtime::pc30001::is_pc3_version(&executable.version))
                .then(crate::pc30001::installed)
                .transpose()?;
                let bounds = crate::item_kinds::quantity_bounds(
                    &self.data_root,
                    installed,
                    item_container,
                    &original,
                );
                let replacement =
                    nioh3_save::character::patch_item_quantity(&original, quantity, bounds)
                        .map_err(HostError::from_save)?;
                if replacement == original {
                    continue;
                }
                item_changes.push(json!({
                    "container": container.label(),
                    "slot_index": slot_index,
                    "item_id": u16::from_le_bytes([original[0], original[1]]),
                    "before": nioh3_save::character::item_quantity(&original),
                    "after": quantity,
                }));
                edits.push(LiveEdit::Item {
                    container,
                    slot_index,
                    expected: original,
                    replacement,
                });
            }
            if edits.is_empty() {
                return Err(HostError::rejected("Nothing to change"));
            }
            use nioh3_runtime::mutation::memory::{TargetProcess, WindowsProcess};
            let mut writer = WindowsProcess::open_field_write(executable.pid)
                .map_err(HostError::from_runtime)?;
            if writer
                .creation_filetime()
                .map_err(HostError::from_runtime)?
                != Some(executable.creation_filetime)
            {
                return Err(super::stale_character_process());
            }
            let outcome = nioh3_runtime::character::apply_live_edits_with_layout(
                &memory,
                &mut writer,
                expected_pid,
                &edits,
                version,
            );
            writer.close();
            let (state, error) = match outcome {
                LiveEditOutcome::Verified => ("verified", Value::Null),
                LiveEditOutcome::Rejected(message) => ("rejected", json!(message)),
                LiveEditOutcome::Uncertain(message) => ("uncertain", json!(message)),
            };
            Ok(json!({"character_edit": {
                "state": state,
                "process_id": expected_pid,
                "currencies": currency_changes,
                "equipment": equipment_changes,
                "removed": removed,
                "items": item_changes,
                "error": error,
            }}))
        }

        /// `_enemy_role_by_lookup_key` over the shipped roster.
        fn roster_roles(&mut self) -> Result<&BTreeMap<u32, u8>, HostError> {
            if self.roster_roles.is_none() {
                let resources = nioh3_data::load_enemy_resources(&self.data_root)
                    .map_err(|error| HostError::coded("RESOURCE_MISMATCH", error.to_string()))?;
                let roles = nioh3_domain::roster::enemy_role_by_lookup_key(&resources.roster)
                    .map_err(|error| HostError::rejected(error.to_string()))?;
                self.roster_roles = Some(roles);
            }
            self.roster_roles
                .as_ref()
                .ok_or_else(|| HostError::rejected("roster unavailable"))
        }

        /// `RuntimeApplication.status`: publish the live-addition ownership
        /// before taking the snapshot, then the override session and the
        /// retired native calls.
        pub(super) fn status(&mut self) -> Result<Value, HostError> {
            self.retired_oracles.retain(|owner| !owner.refresh());
            let retired_count = self.retired_oracles.len() as u64;
            let retired_error = self
                .retired_oracles
                .iter()
                .find_map(RetiredOracleOwner::error);
            let ownership = match self.live_add.as_mut() {
                Some(application) => {
                    Some(application.ownership().map_err(HostError::from_runtime)?)
                }
                None => None,
            };
            let status = match ownership.as_ref() {
                Some(ownership) => self.host.status_with_live_add(ownership),
                None => self.host.status(),
            };
            let mut value = status.to_json();
            if !crate::title_progress::retire(&self.state_root, &mut self.title_owner) {
                value["safe_to_shutdown"] = json!(false);
                value["pending_remote_calls"] =
                    json!(value["pending_remote_calls"].as_u64().unwrap_or(0) + 1);
                value["error"] = json!("Title progress native cleanup is pending");
            }
            if let Some(application) = self.equipment_add.as_mut() {
                if !application.safe_to_shutdown() {
                    value["safe_to_shutdown"] = Value::Bool(false);
                    value["pending_remote_calls"] =
                        json!(value["pending_remote_calls"].as_u64().unwrap_or(0) + 1);
                    value["error"] = json!(format!(
                        "Equipment native owner retained; recover operation {}",
                        application.pending_preview().unwrap_or("the last addition")
                    ));
                }
            }
            if retired_count > 0 {
                let base_pending = value
                    .get("pending_remote_calls")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                value["pending_remote_calls"] = json!(base_pending + retired_count);
                value["safe_to_shutdown"] = Value::Bool(false);
                if value.get("error").is_none_or(Value::is_null) {
                    value["error"] = json!(retired_error);
                }
            }
            Ok(value)
        }

        /// `RuntimeApplication.stop_override`. A failed restoration retains
        /// ownership, so the error propagates instead of being swallowed.
        pub(super) fn stop_override(&mut self) -> Result<Value, HostError> {
            let status = self.host.stop_override().map_err(HostError::from_runtime)?;
            Ok(status.to_json())
        }

        pub(super) fn safe_to_shutdown(&mut self) -> Result<bool, HostError> {
            Ok(self.status()?.get("safe_to_shutdown") == Some(&Value::Bool(true)))
        }

        /// `RuntimeApplication.start_override`.
        pub(super) fn start_override(&mut self, profile: &Value) -> Result<Value, HostError> {
            crate::encounter::admit(profile)?;
            let approved = self.admit_runtime_feature("temporary_override")?;
            if profile
                .get("challenge_capacity")
                .is_some_and(|value| !value.is_null())
            {
                self.compatibility
                    .require_feature(&approved, "challenge_capacity_override")?;
            }
            if !self.safe_to_shutdown()? {
                return Err(HostError::rejected(
                    "Stop the existing override and wait for pending native calls",
                ));
            }
            let resolved = self.override_identity()?;
            Self::require_resolved_identity(&approved, &resolved)?;
            self.require_resource_version(resolved.file_version)?;
            let GameIdentity {
                identity,
                profile: runtime_profile,
                ..
            } = resolved;
            let sessions = self
                .build_sessions(profile, identity.pid, runtime_profile)?
                .into_iter()
                .map(|session| session.with_expected_creation(approved.creation_filetime))
                .collect();
            let status = self
                .host
                .start_override(sessions)
                .map_err(HostError::from_runtime)?;
            Ok(status.to_json())
        }

        pub(crate) fn capacity_selector(profile: &Value) -> Result<u8, HostError> {
            match profile
                .get("revision")
                .or_else(|| profile.get("encounter")?.get("revision"))
            {
                None => Ok(2),
                Some(v) => v
                    .as_u64()
                    .filter(|n| matches!(n, 1 | 2))
                    .map(|n| n as u8)
                    .ok_or_else(HostError::invalid_request),
            }
        }
        /// The shipped session list for one `runtime.start_override` profile.
        ///
        /// The auxiliary session is created when the profile changes any
        /// descriptor field and the challenge session when a capacity is
        /// requested; a profile that changes nothing is refused before any
        /// session is built.
        fn build_sessions(
            &mut self,
            profile: &Value,
            pid: u32,
            runtime_profile: NativeRuntimeProfile,
        ) -> Result<Vec<OverrideSession<WindowsSessionMemory>>, HostError> {
            let seed = profile
                .get("seed")
                .and_then(Value::as_u64)
                .ok_or_else(HostError::invalid_request)? as u32;
            let enemy_keys: Vec<u32> = profile
                .get("enemy_keys")
                .and_then(Value::as_array)
                .map(|keys| {
                    keys.iter()
                        .filter_map(Value::as_u64)
                        .map(|key| key as u32)
                        .collect()
                })
                .unwrap_or_default();
            let special_rule_keys = match profile.get("special_rule_keys") {
                None | Some(Value::Null) => None,
                Some(value) => {
                    let keys = value.as_array().ok_or_else(HostError::invalid_request)?;
                    if keys.len() != 3 {
                        return Err(HostError::rejected(
                            "special_rule_keys must contain exactly three keys",
                        ));
                    }
                    let mut resolved = [0u16; 3];
                    for (index, key) in keys.iter().enumerate() {
                        let value = key.as_u64().ok_or_else(HostError::invalid_request)?;
                        resolved[index] = u16::try_from(value).map_err(|_| {
                            HostError::rejected("special_rule_keys must fit in uint16")
                        })?;
                    }
                    Some(resolved)
                }
            };
            let challenge_capacity = match profile.get("challenge_capacity") {
                None | Some(Value::Null) => None,
                Some(value) => Some(
                    u8::try_from(value.as_u64().ok_or_else(HostError::invalid_request)?).map_err(
                        |_| {
                            HostError::rejected("Expected a uint32 seed and a capacity from 1 to 7")
                        },
                    )?,
                ),
            };

            let mut sessions = Vec::new();
            if let Some(request) = profile.get("encounter") {
                if runtime_profile.display_version != nioh3_runtime::pc30001::V30101_DISPLAY {
                    return Err(HostError::coded(
                        "SCROLL_ENCOUNTER_UNSUPPORTED",
                        "Custom missions require PC 3.1.1.0",
                    ));
                }
                let plan =
                    crate::encounter::resolve(&crate::pc30001::installed()?.r, seed, request)?;
                if let Some(rank) = OverrideSession::mission_rank(
                    &plan,
                    pid,
                    runtime_profile.clone(),
                    WindowsSessionMemory,
                )
                .map_err(|_| HostError::coded("SCROLL_ENCOUNTER_INVALID", "Invalid mission rank"))?
                {
                    sessions.push(rank);
                }
                if let Some(spawn) = OverrideSession::combatant(
                    &plan,
                    pid,
                    runtime_profile.clone(),
                    WindowsSessionMemory,
                )
                .map_err(|_| {
                    HostError::coded("SCROLL_ENCOUNTER_INVALID", "Invalid combatant settings")
                })? {
                    sessions.push(spawn);
                }
                if plan.full_growth() {
                    crate::encounter::verify_growth_table()?;
                    sessions.push(
                        OverrideSession::growth(
                            &plan,
                            pid,
                            runtime_profile.clone(),
                            WindowsSessionMemory,
                        )
                        .map_err(|_| {
                            HostError::coded("SCROLL_ENCOUNTER_INVALID", "Invalid growth mode")
                        })?,
                    );
                }
                sessions.push(
                    OverrideSession::encounter(
                        plan,
                        pid,
                        runtime_profile.clone(),
                        WindowsSessionMemory,
                    )
                    .map_err(|_| {
                        HostError::coded("SCROLL_ENCOUNTER_INVALID", "Encounter bounds rejected")
                    })?,
                );
            }
            if !enemy_keys.is_empty() || special_rule_keys.is_some() {
                let installed;
                let roles =
                    if nioh3_runtime::pc30001::is_pc3_display(&runtime_profile.display_version) {
                        let r = &crate::pc30001::installed()?.r;
                        let mut map = BTreeMap::new();
                        for row in r
                            .roster_original
                            .rows()
                            .iter()
                            .chain(r.roster_expanded.rows())
                        {
                            let key = crate::pc30001::long(row, 4);
                            if key != 0
                                && map
                                    .insert(key, row[21])
                                    .is_some_and(|prior| prior != row[21])
                            {
                                return Err(HostError::rejected("Ambiguous enemy role"));
                            }
                        }
                        installed = map;
                        &installed
                    } else {
                        self.roster_roles()?
                    };
                let mut groups = Vec::with_capacity(enemy_keys.len());
                for key in &enemy_keys {
                    let role = roles.get(key).copied().ok_or_else(|| {
                        HostError::rejected(format!(
                            "unknown enemy lookup key {key} for a temporary override"
                        ))
                    })?;
                    groups.push(EnemyGroup {
                        lookup_key: *key,
                        role: u32::from(role),
                    });
                }
                sessions.push(
                    OverrideSession::auxiliary(
                        OverrideProfile {
                            seed,
                            enemy_groups: groups,
                            special_rule_keys,
                            terrain_value: None,
                        },
                        pid,
                        runtime_profile.clone(),
                        WindowsSessionMemory,
                    )
                    .map_err(HostError::from_runtime)?,
                );
            }
            if let Some(capacity) = challenge_capacity {
                sessions.push(
                    if nioh3_runtime::pc30001::is_pc3_display(&runtime_profile.display_version) {
                        let selector = Self::capacity_selector(profile)?;
                        OverrideSession::challenge_with_selector(
                            ChallengeOverrideProfile { seed, capacity },
                            selector,
                            pid,
                            runtime_profile,
                            WindowsSessionMemory,
                        )
                    } else {
                        OverrideSession::challenge(
                            ChallengeOverrideProfile { seed, capacity },
                            pid,
                            runtime_profile,
                            WindowsSessionMemory,
                        )
                    }
                    .map_err(HostError::from_runtime)?,
                );
            }
            if sessions.is_empty() {
                return Err(HostError::rejected("Select at least one temporary field"));
            }
            Ok(sessions)
        }

        /// The live-add binding the host selects for one resolved executable
        /// version.
        ///
        /// Selection only. It returns the identifiers the executor already
        /// accepts, and the executor still proves the advertised profile id and,
        /// where the binding pins one, the exact executable digest before any
        /// read or dispatch. Split out so the selection is unit-testable with no
        /// running game and no native call.
        pub(crate) fn live_add_binding_for_version(
            file_version: nioh3_runtime::FileVersion,
        ) -> Result<
            (
                &'static nioh3_runtime::mutation::native_abi::LiveAddLayout,
                &'static str,
            ),
            HostError,
        > {
            live_add_binding_for_game_version(file_version.tuple()).ok_or_else(|| {
                HostError::rejected("Live addition is not accepted for this game version")
            })
        }

        /// Build the insertion adapter from the actual process and its existing
        /// operation-specific binding. The executor checks the target's native
        /// code and containers, without loading a generation research profile.
        /// Cached native owners and durable operations retain their original
        /// process lifetime; only an idle adapter may be rebuilt after restart.
        fn live_add_application(&mut self) -> Result<&mut LiveAddApplication, HostError> {
            // Receipt recovery needs no generation resources. A context loaded
            // later is used only by future preparations; never discard owners.
            let candidate_context = self
                .context
                .as_ref()
                .map(|context| context.digest().to_string());
            if self.live_add_context != candidate_context
                && self
                    .live_add
                    .as_mut()
                    .is_some_and(|app| app.safe_to_shutdown())
            {
                self.live_add = None;
            }
            // The cached executor is bound to one game process lifetime. When the
            // game has since exited or restarted and the executor owns no native
            // state, rebuild it for the running game instead of querying a dead
            // process forever. An executor that still owns native state keeps its
            // lifetime, and durable operations stay bound to the process they
            // were planned against.
            if self.live_add.is_some() {
                if let Ok(current) = crate::compatibility::running_identity() {
                    let running = (current.pid, current.creation_filetime);
                    if self.live_add_process != Some(running)
                        && self
                            .live_add
                            .as_mut()
                            .is_some_and(|application| application.safe_to_shutdown())
                    {
                        self.live_add = None;
                    }
                }
            }
            if self.live_add.is_none() {
                let identity = crate::compatibility::running_identity()?;
                crate::compatibility::validate_feature(&identity, "live_scroll_add")?;
                let process = Self::open_identity_reader(&identity)?;
                let version =
                    nioh3_runtime::file_version(&identity.path).map_err(HostError::from_runtime)?;
                let (layout, display_version) = Self::live_add_binding_for_version(version)?;
                // Prove the module belongs to this process before constructing the transport.
                let _module = process.module_range();
                let directory = super::native_executor_directory(&self.state_root);
                let transport = NativeDebugTransport::new(
                    identity.pid,
                    *layout,
                    nioh3_runtime::GAME_MODULE_NAME,
                    &directory,
                )
                .map_err(HostError::from_runtime)?
                .with_expected_creation(identity.creation_filetime);
                let executor = NativeLiveAddExecutor::new(transport, *layout, display_version)
                    .with_compatible_executable();
                let application = LiveAddApplication::new(
                    &self.state_root,
                    candidate_context.as_deref().unwrap_or(""),
                    Box::new(executor),
                    Box::new(crate::runtime_backup::SaveBackupAdapter::new(
                        &self.state_root,
                    )),
                    Box::new(DomainCatalogPolicy::new()),
                )
                .map_err(HostError::from_runtime)?;
                self.live_add = Some(application);
                self.live_add_context = candidate_context;
                self.live_add_process = Some((identity.pid, identity.creation_filetime));
            }
            self.live_add
                .as_mut()
                .ok_or_else(|| HostError::rejected("live-add application unavailable"))
        }

        fn live_add_application_for(
            &mut self,
            approved: &crate::compatibility::ExecutableIdentity,
        ) -> Result<&mut LiveAddApplication, HostError> {
            let actual = crate::compatibility::running_identity()?;
            super::require_same_runtime_identity(approved, &actual)?;
            self.live_add_application()?;
            if self.live_add_process != Some((approved.pid, approved.creation_filetime)) {
                return Err(HostError::coded("COMPATIBILITY_IDENTITY_CHANGED", format!(
                    "Expected PID {} creation {}; the live-add adapter is bound to {:?}. Reconnect and prepare a new plan; recover any uncertain receipt before retrying.",
                    approved.pid, approved.creation_filetime, self.live_add_process
                )));
            }
            self.live_add
                .as_mut()
                .ok_or_else(|| HostError::rejected("live-add application unavailable"))
        }

        pub(crate) fn equipment_abi(
            version: &str,
        ) -> Result<nioh3_runtime::mutation::native_abi::EquipmentAbi, HostError> {
            use nioh3_runtime::mutation::native_abi::EquipmentAbi;
            match version {
                "3.0.1.0" => Ok(EquipmentAbi::Pc30001),
                "3.0.2.0" => Ok(EquipmentAbi::Pc30002),
                "3.1.1.0" => Ok(EquipmentAbi::Pc30101),
                "2.0.2.0" => Ok(EquipmentAbi::Pc202),
                _ => Err(HostError::rejected("Unsupported equipment ABI")),
            }
        }
        fn equipment_application(
            &mut self,
            operation: Option<&str>,
            approved: Option<&crate::compatibility::ExecutableIdentity>,
        ) -> Result<&mut nioh3_runtime::mutation::equipment_add::EquipmentAddition, HostError>
        {
            use nioh3_runtime::mutation::equipment_add::EquipmentAddition;
            if let Some(expected) = approved {
                let actual = crate::compatibility::running_identity()?;
                super::require_same_runtime_identity(expected, &actual)?;
            }
            let pid = if let Some(id) = operation {
                EquipmentAddition::operation_pid(&self.state_root, id)
                    .map_err(HostError::from_runtime)?
            } else if let Some(expected) = approved {
                Self::open_supported_reader_for(expected)?.identity().pid
            } else {
                Self::open_supported_reader()?.identity().pid
            };
            if approved.is_some_and(|expected| expected.pid != pid) {
                return Err(HostError::coded("COMPATIBILITY_IDENTITY_CHANGED", format!(
                    "The reviewed game PID is {}; this equipment plan belongs to PID {pid}. Reconnect and prepare a new plan; recover any uncertain receipt before retrying.",
                    approved.map(|expected| expected.pid).unwrap_or_default()
                )));
            }
            let approved_process =
                approved.map(|identity| (identity.pid, identity.creation_filetime));
            if self
                .equipment_add
                .as_ref()
                .is_none_or(|app| app.pid() != pid)
                || (approved.is_some() && self.equipment_add_process != approved_process)
            {
                if self
                    .equipment_add
                    .as_mut()
                    .is_some_and(|app| !app.safe_to_shutdown())
                {
                    return Err(HostError::rejected(
                        "Equipment native owner is still retained",
                    ));
                }
                let abi = if let Some(identity) = approved {
                    Self::equipment_abi(&identity.version)?
                } else if let Some(reader) = Self::open_supported_reader()
                    .ok()
                    .filter(|r| r.identity().pid == pid)
                {
                    Self::equipment_abi(
                        &nioh3_runtime::file_version(
                            &reader.image_path().map_err(HostError::from_runtime)?,
                        )
                        .map_err(HostError::from_runtime)?
                        .display(),
                    )?
                } else {
                    // Receipt-only operations remain accessible after process exit.
                    // Every new prepare/execute still requires a reviewed live identity.
                    Self::equipment_abi(match self.resource_version {
                        Some((3, 0, 1, 0)) => nioh3_runtime::pc30001::VERSION,
                        Some((3, 0, 2, 0)) => nioh3_runtime::pc30001::V30002_VERSION,
                        Some((3, 1, 1, 0)) => nioh3_runtime::pc30001::V30101_VERSION,
                        _ if self.uses_pc30001() => nioh3_runtime::pc30001::V30101_VERSION,
                        _ => "2.0.2.0",
                    })?
                };
                let application = EquipmentAddition::new_for_abi(pid, &self.state_root, abi)
                    .map_err(HostError::from_runtime)?
                    .with_compatible_executable();
                self.equipment_add = Some(match approved {
                    Some(identity) => {
                        application.with_expected_creation(identity.creation_filetime)
                    }
                    None => application,
                });
                self.equipment_add_process = approved_process;
            }
            self.equipment_add
                .as_mut()
                .ok_or_else(|| HostError::rejected("Equipment addition unavailable"))
        }

        pub(super) fn equipment_add_result(
            state: Value,
            include_enhanced_skill: bool,
        ) -> Result<Value, HostError> {
            Self::equipment_add_result_with_bonus_kind(
                state,
                include_enhanced_skill,
                |item, skill| {
                    crate::pc30001::installed()
                        .ok()?
                        .enhanced_skills(item)
                        .into_iter()
                        .find(|entry| entry.skill == skill)
                        .map(|entry| entry.bonus_kind)
                },
            )
        }

        pub(super) fn equipment_add_result_with_bonus_kind(
            mut state: Value,
            include_enhanced_skill: bool,
            bonus_kind: impl FnOnce(
                u16,
                u16,
            )
                -> Option<nioh3_pc30001::equipment_rules::EnhancedSkillBonusKind>,
        ) -> Result<Value, HostError> {
            let raw = state
                .get("preview_record_hex")
                .and_then(Value::as_str)
                .map(|hex| {
                    hex.as_bytes()
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| {
                            std::str::from_utf8(pair)
                                .ok()
                                .and_then(|v| u8::from_str_radix(v, 16).ok())
                                .ok_or_else(HostError::invalid_request)
                        })
                        .collect::<Result<Vec<u8>, _>>()
                })
                .transpose()?;
            state["preview"] = if let Some(record) = raw {
                let mut fields = nioh3_save::character::equipment_fields(&record)
                    .map_err(HostError::from_save)?;
                // The builder output has no equipment-set membership. Only
                // the committed slot's tail is an owned-record worn marker.
                fields.worn = false;
                if state["operation_id"].is_string() && state["plan_digest"].is_string() {
                    let mut projection = crate::equipment_seeds::comparison(&record)?;
                    projection["operation_id"] = state["operation_id"].clone();
                    projection["plan_digest"] = state["plan_digest"].clone();
                    projection["enhanced_skill"] = json!(fields.enhanced_skill);
                    state["comparison"] = projection;
                }
                let mut preview = crate::save_app::equipment_json_for(
                    state["slot_index"].as_u64().unwrap_or(0) as usize,
                    &fields,
                    None,
                    include_enhanced_skill,
                );
                if include_enhanced_skill && fields.enhanced_skill != 0 {
                    if let Some(kind) = bonus_kind(fields.item_id, fields.enhanced_skill) {
                        preview["enhanced_skill_bonus_kind"] = json!(kind);
                    }
                }
                preview
            } else {
                Value::Null
            };
            if let Some(object) = state.as_object_mut() {
                object.remove("preview_record_hex");
            }
            Ok(json!({"equipment_add":state}))
        }

        pub(super) fn equipment_edit_review(
            data_root: &std::path::Path,
            slot: usize,
            fields: &nioh3_save::character::EquipmentFields,
            replacement: &[u8],
            pc3: bool,
        ) -> Result<Value, HostError> {
            let mut reviewed = crate::save_app::equipment_json_for(slot, fields, None, pc3);
            if pc3 {
                let installed = crate::pc30001::installed()?;
                reviewed["type_class"] = json!(crate::item_kinds::installed_class(
                    installed,
                    fields.item_id
                ));
                reviewed["audit"] = installed.audit(replacement, false);
            } else {
                reviewed["audit"] = crate::equipment_rules::audit_json(data_root, replacement);
            }
            Ok(reviewed)
        }

        /// `{'live_add': snapshot}`.
        fn live_add_result(result: Value) -> Value {
            json!({"live_add": result})
        }

        fn live_add_snapshot(
            &mut self,
            operation: &str,
            params: &Value,
        ) -> Result<Value, HostError> {
            let operation_id = param_str(params, "operation_id")?;
            let snapshot = if operation == "live_add_recover" {
                self.live_add_application()?.recover(&operation_id)
            } else {
                // These application methods only read or claim the durable journal.
                // Keep cached native ownership untouched and work after a worker restart.
                let operations = nioh3_runtime::mutation::operations::LiveAddOperations::new(
                    &self.state_root.join("live-add"),
                )
                .map_err(HostError::from_runtime)?;
                if operation == "live_add_status" {
                    operations.snapshot(&operation_id)
                } else {
                    operations.cancel(&operation_id)
                }
            }
            .map_err(HostError::from_runtime)?;
            Ok(Self::live_add_result(snapshot.to_json()))
        }

        /// `RuntimeApplication.live_batch_status`: the reduced UI envelope.
        fn live_batch_status(&mut self, batch_id: &str) -> Result<Value, HostError> {
            let operations = nioh3_runtime::mutation::operations::LiveAddOperations::new(
                &self.state_root.join("live-add"),
            )
            .map_err(HostError::from_runtime)?;
            let value = LiveAddBatch::status_from_operations(&operations, batch_id)
                .map_err(HostError::from_runtime)?;
            let children = value
                .get("children")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let verified = children
                .iter()
                .filter(|child| child["state"].as_str() == Some("verified"))
                .count();
            Ok(json!({
                "live_batch": {
                    "batch_id": batch_id,
                    "plan_digest": value.get("plan_digest").cloned().unwrap_or(Value::Null),
                    "state": value.get("state").cloned().unwrap_or(Value::Null),
                    "count": value.get("requested_count").cloned().unwrap_or(Value::Null),
                    "verified_count": verified,
                    "item_states": value["item_states"].clone(),
                    "child_operation_ids": children
                        .iter()
                        .map(|child| child["operation_id"].clone())
                        .collect::<Vec<_>>(),
                }
            }))
        }

        /// The shared `runtime.search`/`generate`/`capture_grace` pre-flight.
        ///
        /// Everything the shipped host does before the native seed scan is
        /// ported: the template must belong to this core, the runtime host must
        /// be idle, and the game identity must resolve. With no game the last
        /// step is the shipped process-absence failure.
        fn preflight(&mut self, template: &Value, method: &str) -> Result<(), HostError> {
            let digest = template
                .get("context_digest")
                .and_then(Value::as_str)
                .ok_or_else(HostError::invalid_request)?;
            if digest != self.generation_context()?.digest() {
                return Err(HostError::rejected(
                    "Template context differs from the running core",
                ));
            }
            if !self.safe_to_shutdown()? {
                let subject = if method == "capture_grace" {
                    "Map capture"
                } else {
                    "Native generation"
                };
                return Err(HostError::rejected(format!(
                    "{subject} requires an idle runtime host"
                )));
            }
            Ok(())
        }

        /// The product preview tables, loaded once on first use.
        fn preview_resources(&mut self) -> Result<&nioh3_data::PreviewResources, HostError> {
            if self.preview.is_none() {
                let loaded = match self.resource_version {
                    Some(version) => nioh3_data::load_preview_resources_for_file_version(
                        &self.data_root,
                        version,
                    ),
                    None => nioh3_data::load_preview_resources(&self.data_root),
                }
                .map_err(|error| HostError::coded("RESOURCE_MISMATCH", error.to_string()))?;
                self.preview = Some(Box::new(loaded));
            }
            self.preview
                .as_deref()
                .ok_or_else(|| HostError::rejected("preview tables unavailable"))
        }

        /// Take the oracle for one scan.
        ///
        /// The product path verifies the game identity and opens the native
        /// oracle; the off-by-default `test-fake` build may instead answer from
        /// a scripted table so the loops are exercised with fixed rows.
        fn open_oracle(&mut self) -> Result<OracleHandle, HostError> {
            #[cfg(feature = "test-fake")]
            if let Some(path) =
                std::env::var_os("NIOH3_PROTECTED_ORACLE_SCRIPT").filter(|value| !value.is_empty())
            {
                let script_path = std::path::Path::new(&path);
                let scripted = crate::oracle::scripted::load_script(script_path)
                    .map_err(HostError::rejected)?;
                let release_file = std::fs::read_to_string(script_path)
                    .ok()
                    .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                    .and_then(|payload| {
                        payload
                            .get("retirement_release_file")
                            .and_then(Value::as_str)
                            .map(PathBuf::from)
                    });
                return Ok(OracleHandle::Scripted {
                    oracle: Box::new(scripted),
                    release_file,
                });
            }
            // The scripted branch above never allocates in another process.
            // Every real generate/search/grace capture enters through here.
            let consent_identity = self.admit_runtime_feature("native_generation")?;
            let identity = self.oracle_identity()?;
            Self::require_resolved_identity(&consent_identity, &identity)?;
            self.require_resource_version(identity.file_version)?;
            let mut oracle = NativeOracle::new(
                identity.identity.pid,
                identity.module.base,
                identity.profile.clone(),
            )
            .map_err(HostError::from_runtime)?;
            let session =
                RemoteSession::open(identity.identity.pid).map_err(HostError::from_runtime)?;
            oracle
                .open_bound(Box::new(session), identity.identity, identity.module)
                .map_err(HostError::from_runtime)?;
            Ok(OracleHandle::Native(Box::new(oracle)))
        }

        /// The scan filters one request implies.
        fn build_request(
            &self,
            operation: &str,
            params: &Value,
            template: &Value,
        ) -> Result<ScanRequest, HostError> {
            let template_hex = template
                .get("template_hex")
                .and_then(Value::as_str)
                .ok_or_else(HostError::invalid_request)?;
            let template_bytes = decode_hex(template_hex)?;
            let rarity = param_u64(params, "rarity")? as u8;
            let level = param_u64(params, "level")? as u16;
            let recommended_level = param_u64(params, "recommended_level")? as u16;
            let playthrough = match operation {
                "capture_grace" => Some(param_u64(params, "playthrough")? as u32),
                _ => Some(param_u64(params, "playthrough")? as u32),
            };
            let mut filters = ScanFilters::new(rarity, playthrough);
            let mut start_seed = params.get("seed").and_then(Value::as_u64).unwrap_or(0) as u32;
            let mut max_seeds = 1u64;
            if operation == "search" {
                max_seeds = param_u64(params, "max_seeds")?;
                if let Some(criteria) = params.get("criteria") {
                    filters.primary_effect_ids = key_set(criteria, "primary_effect_ids");
                    filters.required_secondary_ids = key_set(criteria, "required_secondary_ids");
                    filters.required_secondary_id_groups =
                        key_groups(criteria, "required_secondary_id_groups");
                    filters.grace_effect_id = criteria
                        .get("grace_effect_id")
                        .and_then(Value::as_u64)
                        .map(|value| value as u32);
                    if filters.grace_effect_id.is_some() {
                        // Rarity 4 hides Grace in stage-one slot 5; rarity 5 and
                        // the accelerated paths read the final slot 6.
                        filters.grace_effect_slot = if rarity == 4 { 5 } else { 6 };
                    }
                    filters.auxiliary = auxiliary_criteria(criteria);
                }
            }
            if operation == "capture_grace" {
                // The capture itself takes no filters; the caller's result is
                // the map, not a candidate.
                filters.grace_effect_id = None;
                max_seeds = 0;
                start_seed = 0;
            }
            Ok(ScanRequest {
                template: template_bytes,
                start_seed,
                seed_step: 1,
                max_seeds,
                level,
                recommended_level,
                transfer_count: 0,
                filters,
                acceleration: crate::scan::ScanAcceleration::default(),
            })
        }

        /// `worker_contracts.candidate_payload` for one accepted native record.
        fn compose_payload(&mut self, matched: &ScanMatch, level: u16) -> Result<Value, HostError> {
            let seed = matched.seed;
            let playthrough = matched.playthrough.unwrap_or(3) as u8;
            let resources = self.preview_resources()?;
            let tables = nioh3_domain::preview::PreviewTables {
                roster: &resources.roster,
                context: &resources.context,
                rules: &resources.rules,
                states: &resources.states,
            };
            let auxiliary =
                nioh3_domain::preview::compose_auxiliary_preview(seed, playthrough, &tables)
                    .map_err(unsupported_preview)?;
            // The shipped payload publishes the enemy-state half for the NG3
            // playthrough only, and never generates it otherwise.
            let enemy_states = if playthrough == 3 {
                Some([
                    nioh3_domain::preview::compose_enemy_state_preview(
                        seed,
                        playthrough,
                        nioh3_domain::enemy::MissionVariant::Solo,
                        &tables,
                    )
                    .map_err(unsupported_preview)?,
                    nioh3_domain::preview::compose_enemy_state_preview(
                        seed,
                        playthrough,
                        nioh3_domain::enemy::MissionVariant::Expedition,
                        &tables,
                    )
                    .map_err(unsupported_preview)?,
                ])
            } else {
                None
            };
            let composition = nioh3_worker::engine::ComposedPreview {
                auxiliary,
                enemy_states,
                initial_challenge_capacity:
                    nioh3_domain::sequence::generate_challenge_attempt_count(seed),
            };
            let candidate = nioh3_worker::model::Candidate {
                seed,
                playthrough: matched.playthrough.map(|value| value as u8),
                rarity: matched.rarity,
                record_stage: matched.record_stage,
                record: matched.record.clone(),
                installation_record: matched.installation_record.clone(),
                effects: crate::scan::record_effect_entries(&matched.record)?,
                joint_search_trial: matched.joint_search_trial,
            };
            let mut payload = nioh3_worker::payload::candidate_payload_json(
                &candidate,
                self.generation_context()?.digest(),
                &composition,
            );
            // `worker_contracts.candidate_payload(candidate, service, evidence=...)`
            // takes the label as an argument: the offline worker publishes its
            // certified-replay label, while the protected runtime path publishes
            // the native generation label. The shared builder emits the former,
            // so this path states its own.
            if let Some(object) = payload.as_object_mut() {
                object.insert(
                    "evidence".to_string(),
                    Value::String("native_finalized_generation".to_string()),
                );
            }
            // The shipped search also retains the broker-only transfer block so
            // `runtime.export` can hand the same candidate to the save side.
            let wire = nioh3_worker::payload::transfer_json(
                &candidate,
                self.generation_context()?.digest(),
                level,
            );
            if let Some(candidate_id) = wire.get("candidate_id").and_then(Value::as_str) {
                self.candidates
                    .insert(candidate_id.to_string(), wire.clone());
            }
            Ok(payload)
        }

        /// `RuntimeApplication.generate` / `.search`.
        fn run_search(
            &mut self,
            operation: &str,
            params: &Value,
            ctx: &JobContext,
        ) -> Result<Value, HostError> {
            let template = params
                .get("template")
                .cloned()
                .ok_or_else(HostError::invalid_request)?;
            self.preflight(&template, operation)?;
            let mut request = self.build_request(operation, params, &template)?;
            let needs_auxiliary = !request.filters.auxiliary.is_empty();
            let mut handle = self.open_oracle()?;
            let mut last: Option<ScanProgress> = None;
            let mut cancel = || ctx.cancelled();
            // The shipped host prepares measured maps only for a bounded search
            // (`max_seeds > 1` with criteria), and only then turns acceleration
            // on; `runtime.generate` never measures anything.
            let mut phases: Vec<Value> = Vec::new();
            if operation == "search" && request.max_seeds > 1 {
                let fingerprint = template
                    .get("save_fingerprint")
                    .and_then(Value::as_str)
                    .ok_or_else(HostError::invalid_request)?
                    .to_string();
                let digest = self.generation_context()?.digest().to_string();
                let maps = crate::maps::prepare_maps(
                    handle.batch(),
                    &self.state_root,
                    &request.template,
                    &fingerprint,
                    &digest,
                    request.filters.playthrough.unwrap_or(0) as u8,
                    request.filters.rarity,
                    request.level,
                    request.recommended_level,
                    request.transfer_count,
                    request.filters.grace_effect_id,
                    &request.filters.primary_effect_ids,
                    &mut cancel,
                    &mut |_phase, value| {
                        ctx.progress(value.clone());
                        phases.push(value);
                    },
                )?;
                let after_trial = params
                    .get("after_trial")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let uses_primary = maps.uses_primary();
                let empty = maps.is_empty();
                request.acceleration.maps = maps;
                if uses_primary {
                    request.acceleration.joint_start_after_trial = after_trial;
                } else if !empty {
                    // A Grace-only map resumes by seed, one below the requested
                    // start so the caller's own seed is still considered.
                    request.acceleration.grace_start_after_seed = if request.start_seed != 0 {
                        Some(request.start_seed - 1)
                    } else {
                        None
                    };
                }
            }
            let outcome = {
                let Self {
                    preview,
                    auxiliary_cache,
                    ..
                } = self;
                if preview.is_none() {
                    let loaded = match self.resource_version {
                        Some(version) => nioh3_data::load_preview_resources_for_file_version(
                            &self.data_root,
                            version,
                        ),
                        None => nioh3_data::load_preview_resources(&self.data_root),
                    }
                    .map_err(|error| HostError::coded("RESOURCE_MISMATCH", error.to_string()))?;
                    *preview = Some(Box::new(loaded));
                }
                let resources = preview
                    .as_deref()
                    .ok_or_else(|| HostError::rejected("preview tables unavailable"))?;
                let tables = nioh3_domain::preview::PreviewTables {
                    roster: &resources.roster,
                    context: &resources.context,
                    rules: &resources.rules,
                    states: &resources.states,
                };
                let mut source = HostAuxiliarySource {
                    tables,
                    cache: auxiliary_cache,
                };
                let auxiliary: Option<&mut dyn AuxiliarySource> = if needs_auxiliary {
                    Some(&mut source)
                } else {
                    None
                };
                let mut report = |progress: ScanProgress| {
                    last = Some(progress);
                    ctx.progress(progress.to_json());
                };
                crate::scan::scan_next_candidate(
                    handle.batch(),
                    &request,
                    auxiliary,
                    &mut cancel,
                    &mut report,
                )
            };
            handle.close();
            if let Some(owner) = handle.retirement() {
                self.retired_oracles.push(owner);
            }
            let matched = outcome?;
            match matched {
                Some(matched) => {
                    let level = request.level;
                    let payload = self.compose_payload(&matched, level)?;
                    Ok(json!({"candidate": payload}))
                }
                None => {
                    let resume_seed = last
                        // `min(0xFFFFFFFF, ...)` is exactly the u32 saturation
                        // the shipped resume cursor performs.
                        .map(|progress| progress.current_seed.saturating_add(1))
                        .unwrap_or_else(|| request.start_seed.saturating_add(1));
                    Ok(json!({
                        "candidate": Value::Null,
                        "resume_trial": last.and_then(|progress| progress.joint_trial),
                        "resume_seed": resume_seed,
                    }))
                }
            }
        }

        /// `RuntimeApplication.capture_grace`.
        ///
        /// The map is measured from the game's own generator and persisted under
        /// the state root so a later search can reuse it while the game is
        /// closed. Nothing about the save is written: only the cache.
        fn capture_grace(&mut self, params: &Value, ctx: &JobContext) -> Result<Value, HostError> {
            let template_value = params
                .get("template")
                .cloned()
                .ok_or_else(HostError::invalid_request)?;
            self.preflight(&template_value, "capture_grace")?;
            let template_hex = template_value
                .get("template_hex")
                .and_then(Value::as_str)
                .ok_or_else(HostError::invalid_request)?;
            let template = decode_hex(template_hex)?;
            let fingerprint = template_value
                .get("save_fingerprint")
                .and_then(Value::as_str)
                .ok_or_else(HostError::invalid_request)?
                .to_string();
            let playthrough = param_u64(params, "playthrough")? as u8;
            let rarity = param_u64(params, "rarity")? as u8;
            let level = param_u64(params, "level")? as u16;
            let recommended_level = param_u64(params, "recommended_level")? as u16;

            let mut handle = self.open_oracle()?;
            let mut cancel = || ctx.cancelled();
            let outcome = crate::grace_capture::build_live_grace_output_map(
                handle.batch(),
                &template,
                playthrough,
                rarity,
                level,
                recommended_level,
                0,
                &mut cancel,
                &mut |progress| ctx.progress(progress.to_json()),
            );
            handle.close();
            if let Some(owner) = handle.retirement() {
                self.retired_oracles.push(owner);
            }
            let mapping = outcome?;
            let digest = self.generation_context()?.digest().to_string();
            let path = crate::save_app::grace_map_cache_path(
                &self.state_root,
                &fingerprint,
                playthrough,
                rarity,
                &digest,
            );
            let payload =
                crate::save_app::grace_map_to_cache_payload(&mapping, &fingerprint, &digest)?;
            crate::grace_capture::save_grace_map_cache(&path, &payload)?;
            Ok(json!({
                "captured": true,
                "playthrough": playthrough,
                "rarity": rarity,
            }))
        }
    }

    impl RoleApplication for RuntimeApplication {
        fn role(&self) -> Role {
            Role::Runtime
        }

        fn context_payload(&self) -> Value {
            self.context
                .as_ref()
                .map(crate::app::protected_context_payload)
                .unwrap_or(Value::Null)
        }

        fn direct(&mut self, method: &str, params: &Value) -> Result<Value, HostError> {
            if method == "runtime.compatibility" {
                if params["action"] == "cancel" {
                    self.compatibility.cancel();
                    return Ok(json!({"compatibility":{"cancelled":true,"accepted":false}}));
                }
                let identity = match crate::compatibility::running_identity() {
                    Ok(value) => value,
                    Err(error)
                        if error.message.contains("not found")
                            || error.message.contains("no running process") =>
                    {
                        return Ok(json!({"compatibility":{"present":false}}))
                    }
                    Err(error) => return Err(error),
                };
                let mut report = match params["action"].as_str() {
                    Some("inspect") => self.compatibility.report(&identity),
                    Some("prepare") => match crate::compatibility::automatic_sources() {
                        Ok(sources) => {
                            self.compatibility
                                .prepare(&identity, &self.state_root, &sources)
                        }
                        Err(error) => self.compatibility.prepare_failed(&identity, &error.message),
                    },
                    Some("accept") => self.compatibility.accept(
                        &identity,
                        params["plan_id"]
                            .as_str()
                            .ok_or_else(HostError::invalid_request)?,
                        params["confirmed"] == true,
                        params["backup_confirmed"] == true,
                    )?,
                    _ => return Err(HostError::invalid_request()),
                };
                if !identity.supported()
                    && matches!(params["action"].as_str(), Some("inspect" | "prepare"))
                {
                    report["probe"] = Self::compatibility_probe(&identity);
                }
                return Ok(json!({"compatibility":report}));
            }
            if method == "runtime.status" {
                return self.status();
            }
            if method == "runtime.inventory_snapshot" {
                return self.inventory_snapshot(params);
            }
            if method == "runtime.title_progress_status" {
                return crate::title_progress::status(&self.state_root, params);
            }
            if method == "runtime.prestige_status" {
                return crate::prestige::status(&self.state_root, params);
            }
            if method == "runtime.shura_jade_status" {
                return crate::shura_jade::status(&self.state_root, params);
            }
            if method == "runtime.shura_jade_snapshot" {
                return self.shura_jade_read().map(crate::shura_jade::snapshot_json);
            }
            if method == "runtime.player_status" {
                return crate::player_resources::status(&self.state_root, params);
            }
            if method == "runtime.prestige_snapshot" {
                return self.prestige_read().map(|snapshot| snapshot.json());
            }
            if method == "runtime.title_progress_snapshot" {
                if params.get("edit_version").is_some() {
                    return crate::title_progress::review(params);
                }
                return self.title_progress_read().map(|snapshot| snapshot.json());
            }
            if method == "runtime.player_resources" {
                let modules = Self::parse_player_resource_modules(params)?;
                return self
                    .player_resources_read_modules(&modules)
                    .map(|snapshot| snapshot.json());
            }
            if method == "runtime.character_snapshot" {
                return self.character_snapshot();
            }
            if method == "runtime.skill_capacity_markers" {
                return self.skill_markers(params);
            }
            if method == "runtime.menu_selection" {
                return self.menu_selection();
            }
            if method == "runtime.reset_live_add_lock" {
                return self.reset_live_add_lock();
            }
            if self.uses_pc30001()
                && matches!(
                    method,
                    "runtime.equipment_rules"
                        | "runtime.equipment_selection"
                        | "runtime.equipment_definitions"
                        | "runtime.effect_values"
                        | "runtime.equipment_seeds"
                        | "runtime.equipment_grace_seeds"
                )
            {
                return crate::pc30001::query(
                    &self.data_root,
                    method.trim_start_matches("runtime."),
                    params,
                );
            }
            if method == "runtime.equipment_rules" {
                return crate::equipment_rules::equipment_rules_json(&self.data_root, params);
            }
            if method == "runtime.effect_values" {
                return crate::equipment_rules::effect_values_json(&self.data_root, params);
            }
            if method == "runtime.equipment_seeds" {
                return crate::equipment_seeds::equipment_seeds_json(&self.data_root, params);
            }
            if method == "runtime.equipment_grace_seeds" {
                return crate::equipment_seeds::equipment_grace_seeds_json(&self.data_root, params);
            }
            if method == "runtime.scroll_completion_predict" {
                return self.completion_prediction(params);
            }
            Err(HostError::rejected(format!(
                "INVALID_REQUEST: {method} is not an inline protected method"
            )))
        }

        fn run(
            &mut self,
            operation: &str,
            params: Value,
            ctx: &JobContext,
        ) -> Result<Value, HostError> {
            // Existing player writers take this same admission after replay.
            let _guard = if matches!(
                operation,
                "character_edit"
                    | "apply_equipment_batch"
                    | "equipment_unlock_all"
                    | "count_execute"
                    | "start_override"
                    | "live_add_prepare"
                    | "live_add_execute"
                    | "equipment_add_prepare"
                    | "equipment_add_execute"
                    | "live_batch_prepare"
                    | "live_batch_execute"
                    | "generate"
                    | "search"
                    | "capture_grace"
            ) {
                Some(crate::title_progress::fence(&self.state_root)?)
            } else {
                None
            };
            if matches!(
                operation,
                "generate" | "search" | "capture_grace" | "start_override"
            ) || matches!(operation, "live_add_prepare" | "live_batch_prepare")
            {
                self.ensure_generation_context()?;
            }
            match operation {
                "status" => self.status(),
                "scroll_completion_plan" => self.completion_plan(&params, ctx.cancel_flag()),
                "loadout_index" | "loadout_detail" => self.loadout(&params),
                "loadout_review"
                | "prepare_loadout_items"
                | "prepare_loadout_preset"
                | "prepare_loadout_equip" => Err(crate::loadout::unsupported()),
                "equipment_collection"
                | "equipment_batch_review"
                | "apply_equipment_batch"
                | "equipment_batch_status" => self.equipment_batch(operation, &params),
                "equipment_unlock_preview" => self.equipment_unlock_preview(),
                "equipment_unlock_all" => self.equipment_unlock_all(&params),
                "character_edit" => self.character_edit(&params),
                "title_progress_edit" => {
                    if let Some(v) = crate::title_progress::replay(&self.state_root, &params)? {
                        return Ok(v);
                    }
                    if !self.safe_to_shutdown()? {
                        return Err(HostError::coded(
                            "TITLE_PROGRESS_OWNER_PENDING",
                            "Finish the active runtime operation",
                        ));
                    }
                    crate::title_progress::execute(
                        &self.state_root,
                        &super::native_executor_directory(&self.state_root),
                        &params,
                        ctx.shared_cancel(),
                        &mut self.title_owner,
                    )
                }
                "title_progress_recover" => {
                    if !crate::title_progress::retire(&self.state_root, &mut self.title_owner) {
                        return crate::title_progress::status(&self.state_root, &params);
                    }
                    crate::title_progress::recover(&self.state_root, &params)
                }
                "prestige_edit" => self.prestige_edit(&params),
                "prestige_recover" => self.prestige_recover(&params),
                "player_edit" => self.player_resources_edit(&params),
                "player_recover" => self.player_resources_recover(&params),
                "shura_jade_edit" => self.shura_jade_edit(&params),
                "shura_jade_recover" => self.shura_jade_recover(&params),
                "stop_override" => self.stop_override(),
                "start_override" => {
                    let profile = params
                        .get("profile")
                        .cloned()
                        .ok_or_else(HostError::invalid_request)?;
                    self.start_override(&profile)
                }
                "export" => {
                    let candidate_id = param_str(&params, "candidate_id")?;
                    self.candidates.get(&candidate_id).cloned().ok_or_else(|| {
                        HostError::rejected("Native candidate expired; generate again")
                    })
                }
                "count_prepare" => {
                    let source = params
                        .get("source")
                        .cloned()
                        .ok_or_else(HostError::invalid_request)?;
                    let new_count = params
                        .get("new_count")
                        .and_then(Value::as_i64)
                        .ok_or_else(HostError::invalid_request)?;
                    self.count_prepare(&source, new_count)
                }
                "count_execute" => {
                    let operation_id = param_str(&params, "operation_id")?;
                    let plan_digest = param_str(&params, "plan_digest")?;
                    self.count_execute(&operation_id, &plan_digest)
                }
                "scroll_edit_prepare" => {
                    let source = params
                        .get("source")
                        .cloned()
                        .ok_or_else(HostError::invalid_request)?;
                    let edit = params
                        .get("edit")
                        .cloned()
                        .ok_or_else(HostError::invalid_request)?;
                    self.scroll_edit_prepare(&source, &edit)
                }
                "count_status" => {
                    let operation_id = param_str(&params, "operation_id")?;
                    self.count_status(&operation_id)
                }
                "count_recover" => {
                    let operation_id = param_str(&params, "operation_id")?;
                    self.count_recover(&operation_id)
                }
                "equipment_add_prepare" => {
                    let approved = self.admit_runtime_feature("live_equipment_add")?;
                    if !self.safe_to_shutdown()? {
                        return Err(HostError::rejected(
                            "Equipment addition requires an idle runtime host",
                        ));
                    }
                    let item_id = params
                        .get("item_id")
                        .and_then(Value::as_u64)
                        .ok_or_else(HostError::invalid_request)?
                        as u16;
                    let enhanced_skill = params
                        .get("enhanced_skill")
                        .map(|value| {
                            value
                                .as_u64()
                                .and_then(|n| u16::try_from(n).ok())
                                .ok_or_else(HostError::invalid_request)
                        })
                        .transpose()?;
                    let (rules, set_bonus_plus) =
                        if nioh3_runtime::pc30001::is_pc3_version(&approved.version) {
                            crate::pc30001::validate(&params)?;
                            let rarity = params["rarity"].as_u64().unwrap_or_default() as u8;
                            let e = crate::pc30001::installed()?;
                            e.check_hell(item_id, 0, false, 0, 0)?;
                            if let Some(skill) = enhanced_skill {
                                e.check_enhanced_skill(item_id, rarity, false, skill, 0)?;
                            }
                            let template = e.r.item(item_id).map_err(HostError::rejected)?;
                            (
                                e.rules(),
                                nioh3_pc30001::equipment_rules::set_bonus_plus_eligible(
                                    template, rarity,
                                ),
                            )
                        } else {
                            if enhanced_skill.is_some() {
                                return Err(HostError::coded(
                                    "INVALID_ENHANCED_SKILL",
                                    "Enhanced martial arts require PC 3.x",
                                ));
                            }
                            (
                                crate::equipment_rules::rules(&self.data_root).ok_or_else(
                                    || HostError::rejected("Equipment tables unavailable"),
                                )?,
                                false,
                            )
                        };
                    let equipment = rules.item(item_id).ok_or_else(|| {
                        HostError::rejected("Select equipment from the current game's item table")
                    })?;
                    let id = param_str(&params, "operation_id")?;
                    let source = match params.get("save_path").and_then(Value::as_str) {
                        Some(path) => PathBuf::from(path),
                        None => {
                            let sources = crate::compatibility::automatic_sources()?;
                            match sources.as_slice() {
                                [source] => source.clone(),
                                _ => return Err(HostError::coded("EQUIPMENT_BACKUP_SOURCE_REQUIRED",
                                    "More than one save was found. Select the current character's SAVEDATA.BIN backup path, then prepare again; no native preview has run.")),
                            }
                        }
                    };
                    let checkpoint = crate::runtime_backup::prepare_equipment_checkpoint(
                        &self.state_root,
                        &source,
                        &id,
                    )
                    .map_err(HostError::from_runtime)?;
                    let mut params = params;
                    params["save_checkpoint"] = checkpoint;
                    params["set_bonus_plus"] = json!(set_bonus_plus);
                    // Only the installed item row supplies the native acquisition class.
                    params["equipment_class"] = json!(equipment.hell_class);
                    let result = self
                        .equipment_application(None, Some(&approved))?
                        .prepare(&id, &params)
                        .map_err(HostError::from_runtime)?;
                    Self::equipment_add_result(
                        result,
                        nioh3_runtime::pc30001::is_pc3_version(&approved.version),
                    )
                }
                "equipment_add_execute" => {
                    let approved = self.admit_runtime_feature("live_equipment_add")?;
                    if !self.safe_to_shutdown()? {
                        return Err(HostError::rejected(
                            "Equipment addition requires an idle runtime host",
                        ));
                    }
                    let id = param_str(&params, "operation_id")?;
                    let digest = param_str(&params, "plan_digest")?;
                    let result = self
                        .equipment_application(Some(&id), Some(&approved))?
                        .execute(&id, &digest)
                        .map_err(HostError::from_runtime)?;
                    Self::equipment_add_result(
                        result,
                        nioh3_runtime::pc30001::is_pc3_version(&approved.version),
                    )
                }
                "equipment_add_status" | "equipment_add_recover" | "equipment_add_cancel" => {
                    let id = param_str(&params, "operation_id")?;
                    let is_pc3 = crate::pc30001::installed().is_ok();
                    if let Some(state)=nioh3_runtime::mutation::equipment_add::EquipmentAddition::unregistered_status(&self.state_root,&id).map_err(HostError::from_runtime)? {
                        return Self::equipment_add_result(state, is_pc3);
                    }
                    let application = self.equipment_application(Some(&id), None)?;
                    let result = match operation {
                        "equipment_add_recover" => application.recover(&id),
                        "equipment_add_cancel" => application.cancel(&id),
                        _ => application.status(&id),
                    }
                    .map_err(HostError::from_runtime)?;
                    Self::equipment_add_result(result, is_pc3)
                }
                "live_add_prepare" => {
                    let approved = self.admit_runtime_feature("live_scroll_add")?;
                    if !self.safe_to_shutdown()? {
                        return Err(HostError::rejected(
                            "Live addition requires an idle runtime host",
                        ));
                    }
                    let candidate = params
                        .get("candidate")
                        .cloned()
                        .ok_or_else(HostError::invalid_request)?;
                    let save_path = PathBuf::from(param_str(&params, "save_path")?);
                    let previous = params
                        .get("previous_operation_id")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    let application = self.live_add_application_for(&approved)?;
                    let prepared = application
                        .prepare(&candidate, &save_path, previous.as_deref())
                        .map_err(HostError::from_runtime)?;
                    Ok(Self::live_add_result(prepared.to_json()))
                }
                "live_add_execute" => {
                    let approved = self.admit_runtime_feature("live_scroll_add")?;
                    if !self.safe_to_shutdown()? {
                        return Err(HostError::rejected(
                            "Resolve existing runtime ownership before insertion",
                        ));
                    }
                    let operation_id = param_str(&params, "operation_id")?;
                    let plan_digest = param_str(&params, "plan_digest")?;
                    let application = self.live_add_application_for(&approved)?;
                    let snapshot = application
                        .execute(&operation_id, &plan_digest)
                        .map_err(HostError::from_runtime)?;
                    Ok(Self::live_add_result(snapshot.to_json()))
                }
                "live_add_status" | "live_add_recover" | "live_add_cancel" => {
                    self.live_add_snapshot(operation, &params)
                }
                "live_batch_prepare" => {
                    let approved = self.admit_runtime_feature("live_scroll_add")?;
                    if !self.safe_to_shutdown()? {
                        return Err(HostError::rejected(
                            "Live addition requires an idle runtime host",
                        ));
                    }
                    let candidates = params
                        .get("candidates")
                        .and_then(Value::as_array)
                        .cloned()
                        .ok_or_else(HostError::invalid_request)?;
                    let save_path = PathBuf::from(param_str(&params, "save_path")?);
                    let application = self.live_add_application_for(&approved)?;
                    let plan = LiveAddBatch::prepare(application, &candidates, &save_path)
                        .map_err(HostError::from_runtime)?;
                    let batch_id = plan
                        .get("batch_id")
                        .and_then(Value::as_str)
                        .ok_or_else(HostError::invalid_request)?
                        .to_string();
                    self.live_batch_status(&batch_id)
                }
                "live_batch_execute" => {
                    let approved = self.admit_runtime_feature("live_scroll_add")?;
                    if !self.safe_to_shutdown()? {
                        return Err(HostError::rejected(
                            "Resolve existing runtime ownership before insertion",
                        ));
                    }
                    let batch_id = param_str(&params, "batch_id")?;
                    let plan_digest = param_str(&params, "plan_digest")?;
                    let application = self.live_add_application_for(&approved)?;
                    LiveAddBatch::execute(
                        application,
                        &batch_id,
                        &plan_digest,
                        &mut || ctx.cancelled(),
                        &mut |value| ctx.progress(value),
                    )
                    .map_err(HostError::from_runtime)?;
                    self.live_batch_status(&batch_id)
                }
                "live_batch_cancel" => {
                    let batch_id = param_str(&params, "batch_id")?;
                    let operations = nioh3_runtime::mutation::operations::LiveAddOperations::new(
                        &self.state_root.join("live-add"),
                    )
                    .map_err(HostError::from_runtime)?;
                    LiveAddBatch::cancel_from_operations(&operations, &batch_id)
                        .map_err(HostError::from_runtime)?;
                    self.live_batch_status(&batch_id)
                }
                "live_batch_status" => {
                    let batch_id = param_str(&params, "batch_id")?;
                    self.live_batch_status(&batch_id)
                }
                "generate" | "search" | "capture_grace" => {
                    if operation == "capture_grace" {
                        return self.capture_grace(&params, ctx);
                    }
                    if operation == "generate" {
                        let seed = param_u64(&params, "seed")?;
                        let natural =
                            u32::try_from(seed).is_ok_and(crate::maps::is_natural_scroll_id);
                        if !natural {
                            return Err(HostError::rejected(
                                "INVALID_SCROLL_ID: this scroll ID cannot occur in the game",
                            ));
                        }
                    }
                    self.run_search(operation, &params, ctx)
                }
                other => Err(HostError::rejected(format!(
                    "OPERATION_REJECTED: runtime.{other} is not a method the protected \
                     runtime contract can express"
                ))),
            }
        }

        fn shutdown(&mut self) -> Result<Value, HostError> {
            // Port of `RuntimeApplication.shutdown`: stop the override, then
            // report ownership. A failed restoration is reported rather than
            // raised, so the host keeps its owner.
            match self.stop_override() {
                Ok(_) => self.status(),
                Err(error) => Ok(json!({
                    "safe_to_shutdown": false,
                    "error": error.message,
                })),
            }
        }

        fn finalize(&mut self) -> FinalizeStep {
            // One decision per attempt. The host owns the bounded retry
            // schedule and the degraded state it ends in; this only reports
            // whether ownership is proven released and, when it is not, why.
            match self.shutdown() {
                Ok(value) if value.get("safe_to_shutdown") == Some(&Value::Bool(true)) => {
                    FinalizeStep::Released
                }
                Ok(value) => FinalizeStep::Retained {
                    reason: finalize_reason(&value, "runtime ownership is unresolved"),
                },
                Err(error) => FinalizeStep::Retained {
                    reason: format!(
                        "runtime status could not be read during finalization: {}",
                        error.message
                    ),
                },
            }
        }
    }
}

/// The shipped ownership reason for a `safe_to_shutdown: false` snapshot.
///
/// Non-Windows answers with `the runtime adapter requires Windows`, which says
/// the state cannot be resolved here at all rather than that it is still being
/// worked on.
fn finalize_reason(value: &Value, fallback: &str) -> String {
    match value.get("error") {
        Some(Value::String(message)) if !message.trim().is_empty() => message.trim().to_string(),
        _ => fallback.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Non-Windows: the protected runtime role cannot own a live target.
// ---------------------------------------------------------------------------

#[cfg(not(windows))]
mod imp {
    use serde_json::{json, Value};

    use super::{
        FinalizeStep, HostError, JobContext, Role, RoleApplication, RuntimeApplication,
        NON_WINDOWS_OWNERSHIP_REASON,
    };

    impl RuntimeApplication {
        pub(super) fn admit_runtime_feature(
            &mut self,
            _feature: &str,
        ) -> Result<crate::compatibility::ExecutableIdentity, HostError> {
            Self::unsupported()
        }

        fn unsupported<T>() -> Result<T, HostError> {
            Err(HostError::from_runtime(
                nioh3_runtime::RuntimeError::UnsupportedPlatform,
            ))
        }

        pub(super) fn status(&mut self) -> Result<Value, HostError> {
            Self::unsupported()
        }

        pub(super) fn stop_override(&mut self) -> Result<Value, HostError> {
            Self::unsupported()
        }

        pub(super) fn safe_to_shutdown(&mut self) -> Result<bool, HostError> {
            Self::unsupported()
        }

        pub(super) fn inventory_snapshot(&mut self, _params: &Value) -> Result<Value, HostError> {
            Self::unsupported()
        }

        pub(super) fn character_snapshot(&mut self) -> Result<Value, HostError> {
            Self::unsupported()
        }

        pub(super) fn menu_selection(&mut self) -> Result<Value, HostError> {
            Self::unsupported()
        }
    }

    impl RoleApplication for RuntimeApplication {
        fn role(&self) -> Role {
            Role::Runtime
        }

        fn context_payload(&self) -> Value {
            self.context
                .as_ref()
                .map(crate::app::protected_context_payload)
                .unwrap_or(Value::Null)
        }

        fn direct(&mut self, method: &str, params: &Value) -> Result<Value, HostError> {
            if method == "runtime.status" {
                return self.status();
            }
            if method == "runtime.inventory_snapshot" {
                return self.inventory_snapshot(params);
            }
            if method == "runtime.title_progress_status" {
                return crate::title_progress::status(&self.state_root, params);
            }
            if method == "runtime.prestige_status" {
                return crate::prestige::status(&self.state_root, params);
            }
            if method == "runtime.shura_jade_status" {
                return crate::shura_jade::status(&self.state_root, params);
            }
            if method == "runtime.shura_jade_snapshot" {
                return Self::unsupported();
            }
            if method == "runtime.player_status" {
                return crate::player_resources::status(&self.state_root, params);
            }
            if matches!(
                method,
                "runtime.prestige_snapshot"
                    | "runtime.title_progress_snapshot"
                    | "runtime.player_resources"
            ) {
                return Self::unsupported();
            }
            if method == "runtime.character_snapshot" {
                return self.character_snapshot();
            }
            if method == "runtime.menu_selection" {
                return self.menu_selection();
            }
            if method == "runtime.reset_live_add_lock" {
                return self.reset_live_add_lock();
            }
            if self.uses_pc30001()
                && matches!(
                    method,
                    "runtime.equipment_rules"
                        | "runtime.equipment_selection"
                        | "runtime.equipment_definitions"
                        | "runtime.effect_values"
                        | "runtime.equipment_seeds"
                        | "runtime.equipment_grace_seeds"
                )
            {
                return crate::pc30001::query(
                    &self.data_root,
                    method.trim_start_matches("runtime."),
                    params,
                );
            }
            if method == "runtime.equipment_rules" {
                return crate::equipment_rules::equipment_rules_json(&self.data_root, params);
            }
            if method == "runtime.effect_values" {
                return crate::equipment_rules::effect_values_json(&self.data_root, params);
            }
            if method == "runtime.equipment_seeds" {
                return crate::equipment_seeds::equipment_seeds_json(&self.data_root, params);
            }
            if method == "runtime.equipment_grace_seeds" {
                return crate::equipment_seeds::equipment_grace_seeds_json(&self.data_root, params);
            }
            if method == "runtime.scroll_completion_predict" {
                return self.completion_prediction(params);
            }
            Err(HostError::rejected(format!(
                "INVALID_REQUEST: {method} is not an inline protected method"
            )))
        }

        fn run(
            &mut self,
            operation: &str,
            params: Value,
            _ctx: &JobContext,
        ) -> Result<Value, HostError> {
            match operation {
                "export" => {
                    let candidate_id = params
                        .get("candidate_id")
                        .and_then(Value::as_str)
                        .ok_or_else(HostError::invalid_request)?;
                    self.candidates.get(candidate_id).cloned().ok_or_else(|| {
                        HostError::rejected("Native candidate expired; generate again")
                    })
                }
                "status"
                | "scroll_completion_plan"
                | "stop_override"
                | "start_override"
                | "generate"
                | "search"
                | "capture_grace"
                | "live_add_prepare"
                | "live_add_execute"
                | "live_add_status"
                | "equipment_add_prepare"
                | "equipment_add_execute"
                | "equipment_add_status"
                | "equipment_add_recover"
                | "equipment_add_cancel"
                | "live_add_recover"
                | "live_add_cancel"
                | "live_batch_prepare"
                | "live_batch_execute"
                | "live_batch_cancel"
                | "live_batch_status"
                | "count_prepare"
                | "scroll_edit_prepare"
                | "count_execute"
                | "count_status"
                | "count_recover"
                | "inventory_snapshot"
                | "title_progress_edit"
                | "title_progress_recover"
                | "prestige_edit"
                | "prestige_recover"
                | "player_edit"
                | "player_recover"
                | "shura_jade_edit"
                | "shura_jade_recover"
                | "character_edit" => Self::unsupported(),
                other => Err(HostError::rejected(format!(
                    "OPERATION_REJECTED: runtime.{other} is not a method the protected \
                     runtime contract can express"
                ))),
            }
        }

        fn shutdown(&mut self) -> Result<Value, HostError> {
            Ok(json!({
                "safe_to_shutdown": false,
                "error": NON_WINDOWS_OWNERSHIP_REASON,
            }))
        }

        fn finalize(&mut self) -> FinalizeStep {
            // There is no Windows binding here, so no in-process attempt can
            // ever resolve the owner. Report that instead of spending the whole
            // bounded schedule: the host still stays retained, but one attempt
            // is enough to reach the explicit degraded state.
            FinalizeStep::Terminal {
                reason: NON_WINDOWS_OWNERSHIP_REASON.to_string(),
            }
        }
    }
}

/// Product-selection coverage for the host's live-add binding.
///
/// This proves which identifiers the host builds its executor with. It is
/// selection evidence only: it does not run a native dispatch, and the native
/// path plus disk persistence are observed separately by the acceptance run.
#[cfg(all(test, windows))]
mod live_add_selection_tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use nioh3_runtime::mutation::native_abi::{LiveAddLayout, PC_V202_LIVE_ADD_CANDIDATE};
    use nioh3_runtime::FileVersion;

    use super::RuntimeApplication;

    fn select(version: FileVersion) -> (&'static LiveAddLayout, &'static str) {
        RuntimeApplication::live_add_binding_for_version(version)
            .expect("this version selects a binding")
    }

    #[test]
    fn legacy_live_edit_preview_attaches_the_inventory_audit() {
        use nioh3_save::character::{equipment_fields, EQUIPMENT_RECORD_BYTES};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut record = [0; EQUIPMENT_RECORD_BYTES];
        record[..2].copy_from_slice(&37792u16.to_le_bytes());
        for slot in record[0x34..0xDC].as_chunks_mut::<24>().0 {
            slot[4..8].fill(0xff);
        }
        let fields = equipment_fields(&record).unwrap();
        let expected = crate::equipment_rules::audit_json(&root, &record);
        assert!(!expected.is_null());
        let preview =
            RuntimeApplication::equipment_edit_review(&root, 4, &fields, &record, false).unwrap();
        assert_eq!(preview["slot_index"], 4);
        assert_eq!(preview["audit"], expected);
    }

    #[test]
    fn pc3_equipment_add_prepare_serializes_all_enhanced_bonus_kinds() {
        use crate::contract::Contract;
        use nioh3_pc30001::equipment_rules::EnhancedSkillBonusKind;
        use nioh3_save::character::EQUIPMENT_RECORD_BYTES;
        use serde_json::json;

        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts");
        let mut contract = Contract::load(&root).unwrap();
        contract.enable_pc30001().unwrap();
        let mut record = [0; EQUIPMENT_RECORD_BYTES];
        record[..2].copy_from_slice(&37792u16.to_le_bytes());
        record[0x12..0x14].copy_from_slice(&0x91B3u16.to_le_bytes());
        let record_hex: String = record.iter().map(|byte| format!("{byte:02x}")).collect();
        for (kind, label) in [
            (EnhancedSkillBonusKind::Damage50, "damage_50"),
            (EnhancedSkillBonusKind::Secondary20, "secondary_20"),
            (
                EnhancedSkillBonusKind::HellOverrideNoExtra,
                "hell_override_no_extra",
            ),
        ] {
            let result = RuntimeApplication::equipment_add_result_with_bonus_kind(
                json!({
                    "operation_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
                    "plan_digest": "a".repeat(64), "state": "prepared",
                    "process_id": 42, "slot_index": 7, "error": null,
                    "preview_record_hex": record_hex,
                }),
                true,
                |item, skill| {
                    assert_eq!((item, skill), (37792, 0x91B3));
                    Some(kind)
                },
            )
            .unwrap();
            let preview = &result["equipment_add"]["preview"];
            assert_eq!(preview["enhanced_skill"], 0x91B3);
            assert_eq!(preview["enhanced_skill_bonus_kind"], label);
            let response = json!({"protocol": 1, "id": "prepare", "ok": true, "result": result});
            assert!(contract.response_valid(&response), "{response}");
        }
    }

    #[test]
    fn equipment_add_preview_and_committed_slot_are_unworn() {
        use nioh3_save::character::{
            equipment_fields, EQUIPMENT_NOT_WORN, EQUIPMENT_RECORD_BYTES, EQUIPMENT_SET_OFFSETS,
        };
        use serde_json::json;

        let mut builder_output = [0; EQUIPMENT_RECORD_BYTES];
        builder_output[..2].copy_from_slice(&37792u16.to_le_bytes());
        // Both zero words would indicate worn if these bytes came from a held slot.
        assert!(equipment_fields(&builder_output).unwrap().worn);
        let preview_hex: String = builder_output.iter().map(|b| format!("{b:02x}")).collect();
        for state in ["prepared", "verified"] {
            let response = RuntimeApplication::equipment_add_result(
                json!({
                    "state": state, "preview_record_hex": preview_hex, "slot_index": 452,
                }),
                false,
            )
            .unwrap();
            assert_eq!(response["equipment_add"]["preview"]["worn"], false);
        }

        let mut committed_slot = builder_output;
        for offset in EQUIPMENT_SET_OFFSETS {
            committed_slot[offset..offset + 4].copy_from_slice(&EQUIPMENT_NOT_WORN.to_le_bytes());
        }
        let fields = equipment_fields(&committed_slot).unwrap();
        assert_eq!(
            crate::save_app::equipment_json_for(452, &fields, None, false)["worn"],
            false
        );
    }

    #[test]
    fn the_host_selects_one_live_add_binding_per_exact_version() {
        use nioh3_runtime::mutation::native_abi::{
            EquipmentAbi, PC_V30001_LIVE_ADD, PC_V30002_LIVE_ADD, PC_V30101_LIVE_ADD,
        };
        let (pc, display) = select(FileVersion::new(3, 0, 1, 0));
        assert_eq!(*pc, PC_V30001_LIVE_ADD);
        assert_eq!(display, nioh3_runtime::pc30001::DISPLAY);
        let (pc2, display2) = select(FileVersion::new(3, 0, 2, 0));
        assert_eq!(*pc2, PC_V30002_LIVE_ADD);
        assert_eq!(display2, nioh3_runtime::pc30001::V30002_DISPLAY);
        let (pc3, display3) = select(FileVersion::new(3, 1, 1, 0));
        assert_eq!(*pc3, PC_V30101_LIVE_ADD);
        assert_eq!(display3, nioh3_runtime::pc30001::V30101_DISPLAY);
        assert_eq!(
            RuntimeApplication::equipment_abi("3.0.1.0").unwrap(),
            EquipmentAbi::Pc30001
        );
        assert_eq!(
            RuntimeApplication::equipment_abi("3.0.2.0").unwrap(),
            EquipmentAbi::Pc30002
        );
        assert_eq!(
            RuntimeApplication::equipment_abi("3.1.1.0").unwrap(),
            EquipmentAbi::Pc30101
        );
        assert_eq!(
            RuntimeApplication::capacity_selector(&serde_json::json!({})).unwrap(),
            2
        );
        assert_eq!(
            RuntimeApplication::capacity_selector(&serde_json::json!({"revision":1})).unwrap(),
            1
        );
        assert!(RuntimeApplication::capacity_selector(&serde_json::json!({"revision":3})).is_err());
        let profile_root = super::profile_dir_for(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        );
        assert!(profile_root.join("pc_v3_00_01.json").is_file());
        assert!(profile_root.join("pc_v3_00_02.json").is_file());
        assert!(profile_root.join("pc_v3_01_01.json").is_file());
        let (layout, display) = select(FileVersion::new(2, 0, 1, 0));
        assert_eq!(layout.profile_id, "pc-v2.01-live-add-r1");
        assert_eq!(display, "PC v2.01");

        let (layout, display) = select(FileVersion::new(2, 0, 2, 0));
        assert_eq!(layout.profile_id, "pc-v2.02-live-add-candidate");
        assert_eq!(display, "PC v2.02");
        // The selected v2.02 layout is field-for-field the accepted constant the
        // native acceptance observed - not a renamed twin or a re-derived one.
        assert_eq!(*layout, PC_V202_LIVE_ADD_CANDIDATE);
        // ... and the accepted binding still attaches the pinned executable
        // digest, so the wrong build refuses before any read or dispatch.
        let binding =
            nioh3_runtime::mutation::native_executor::accepted_live_add_binding(layout, display)
                .expect("the accepted binding table names this pair");
        assert_eq!(
            binding.executable_sha256,
            Some("E22C4A635E4EC1E27A177B76E27D7F6A637F426C0ED3928B60F5693BC52AE130")
        );

        for (major, minor, build, revision) in [(2, 0, 0, 2), (2, 0, 2, 1), (2, 0, 3, 0)] {
            assert!(
                RuntimeApplication::live_add_binding_for_version(FileVersion::new(
                    major, minor, build, revision
                ))
                .is_err(),
                "{major}.{minor}.{build}.{revision} must select nothing"
            );
        }
    }
}

/// The runtime identity must read its profile from `data/game_versions`.
///
/// v0.8.0 passed the worker's `--data-root` (`.../data`) straight to the
/// profile loader, which then opened `data/pc_v2_02.json` and failed with an OS
/// "file not found" before any approval decision. These tests pin the shared
/// resolver against the shipped tree and prove the resolved directory reaches
/// the real loader for each purpose.
#[cfg(test)]
mod profile_dir_tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use nioh3_runtime::profile::{profile_for_game_version_for, ProfilePurpose};
    use nioh3_runtime::FileVersion;
    use std::path::Path;

    use super::profile_dir_for;

    fn data_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data")
    }

    #[test]
    fn the_worker_data_root_resolves_to_the_profile_directory() {
        let data_root = data_root();
        let profile_dir = profile_dir_for(&data_root);
        assert_eq!(profile_dir, data_root.join("game_versions"));
        assert!(profile_dir.join("pc_v2_02.json").is_file());
        assert!(profile_dir.join("pc_v3_00_01.json").is_file());
        assert!(profile_dir.join("pc_v3_00_02.json").is_file());
        // A root that already names the profile directory is used unchanged.
        assert_eq!(profile_dir_for(&profile_dir), profile_dir);
    }

    #[test]
    fn the_resolved_directory_reaches_the_version_approval_gate() {
        let profile_dir = profile_dir_for(&data_root());
        let v202 = FileVersion::new(2, 0, 2, 0);
        // The temporary overrides are approved for PC v2.02 ...
        let resolved =
            profile_for_game_version_for(v202, &profile_dir, ProfilePurpose::TemporaryOverride)
                .expect("the override purpose resolves the shipped v2.02 profile");
        assert_eq!(resolved.display_version, "PC v2.02");
        // ... and so is the native generation oracle ...
        let oracle = profile_for_game_version_for(v202, &profile_dir, ProfilePurpose::NativeOracle)
            .expect("the oracle purpose resolves the shipped v2.02 profile");
        assert_eq!(oracle, resolved);
        // ... while the blanket native-write purpose still refuses it by name,
        // never with an IO error about a misplaced file.
        let refused =
            profile_for_game_version_for(v202, &profile_dir, ProfilePurpose::NativeWrites)
                .expect_err("PC v2.02 is not blanket-approved");
        assert_eq!(
            refused,
            nioh3_runtime::RuntimeError::ProfileNotApproved {
                profile: "PC v2.02".to_string(),
            }
        );
    }
}

#[cfg(all(test, windows))]
mod receipt_control_tests {
    #![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

    use super::*;
    use nioh3_runtime::mutation::native_executor::AdmissionLock;
    use nioh3_runtime::mutation::operations::LiveAddOperations;
    use serde_json::json;

    const OPERATION: &str = "20000000-0000-4000-8000-000000000001";
    const BATCH: &str = "20000000-0000-4000-8000-000000000002";

    struct Fixture {
        root: PathBuf,
        operations: LiveAddOperations,
    }

    impl Fixture {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "nioh3-receipt-control-{}-{stamp}",
                std::process::id()
            ));
            let operations = LiveAddOperations::new(&root.join("live-add")).unwrap();
            Self { root, operations }
        }

        fn prepare(&self) -> nioh3_runtime::mutation::operations::OperationSnapshot {
            self.operations
                .prepare(
                    OPERATION,
                    &json!({
                        "operation_id": OPERATION,
                        "pid": u32::MAX,
                        "process_creation_time": "owned-journal-fixture",
                    }),
                )
                .unwrap()
        }

        fn batch(&self) -> PathBuf {
            let first = self.prepare();
            let plan = json!({
                "batch_id": BATCH,
                "candidates": [{"candidate_id":"owned-candidate"}],
                "first": first.to_json(),
                "save_path": "owned-journal-only-no-save",
            });
            let digest = nioh3_save::save::sha256_hex(
                nioh3_runtime::mutation::count::canonical_json(&plan).as_bytes(),
            );
            let directory = self.root.join("live-add/batches").join(BATCH);
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(
                directory.join("plan.json"),
                serde_json::to_vec(&json!({"plan":plan,"digest":digest})).unwrap(),
            )
            .unwrap();
            directory
        }

        fn invoke(&self, operation: &'static str, params: Value) -> Value {
            // Every call starts a fresh application, with no selected image,
            // no loaded resources, and only the previous worker's journal.
            let mut application = RuntimeApplication::deferred(
                self.root.clone(),
                &self.root.join("missing-data"),
                &self.root.join("missing-contracts"),
                None,
                None,
            )
            .unwrap();
            let jobs = crate::jobs::ProtectedJobs::new();
            jobs.start(operation, false, move |context| {
                let result = application.run(operation, params, context);
                assert!(
                    application.live_add.is_none(),
                    "No native adapter may be created"
                );
                assert!(
                    application.context.is_none(),
                    "No generation resources may load"
                );
                result
            })
            .unwrap();
            jobs.join();
            jobs.current()["job"].clone()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_restarted_worker_reads_and_cancels_a_prepared_scroll_without_game_or_resources() {
        let fixture = Fixture::new();
        let prepared = fixture.prepare();
        let params = json!({"operation_id":OPERATION});
        let status = fixture.invoke("live_add_status", params.clone());
        assert_eq!(status["state"], "completed", "{status}");
        assert_eq!(status["result"]["live_add"]["state"], "prepared");
        assert_eq!(
            status["result"]["live_add"]["plan_digest"],
            prepared.plan_digest
        );

        let cancelled = fixture.invoke("live_add_cancel", params.clone());
        assert_eq!(cancelled["state"], "completed", "{cancelled}");
        assert_eq!(cancelled["result"]["live_add"]["state"], "cancelled");
        let restarted = fixture.invoke("live_add_status", params);
        assert_eq!(restarted["result"]["live_add"]["state"], "cancelled");
    }

    #[test]
    fn a_restarted_worker_preserves_an_uncertain_scroll_claim() {
        let fixture = Fixture::new();
        let prepared = fixture.prepare();
        fixture
            .operations
            .claim(OPERATION, &prepared.plan_digest)
            .unwrap();
        let claim_path = fixture
            .operations
            .directory(OPERATION)
            .unwrap()
            .join("claim.json");
        let claim = std::fs::read(&claim_path).unwrap();
        let params = json!({"operation_id":OPERATION});
        let status = fixture.invoke("live_add_status", params.clone());
        assert_eq!(status["result"]["live_add"]["state"], "uncertain");
        let cancelled = fixture.invoke("live_add_cancel", params);
        assert_eq!(cancelled["state"], "failed", "{cancelled}");
        assert_eq!(std::fs::read(claim_path).unwrap(), claim);
        assert_eq!(
            fixture
                .operations
                .snapshot(OPERATION)
                .unwrap()
                .state
                .as_str(),
            "uncertain"
        );
    }

    #[test]
    fn a_restarted_worker_cancels_a_prepared_batch_without_releasing_a_native_lock() {
        let fixture = Fixture::new();
        fixture.batch();
        let native_directory = fixture.root.join("live-add/native-executor");
        let _held = AdmissionLock::acquire(&native_directory).unwrap();
        let params = json!({"batch_id":BATCH});
        let status = fixture.invoke("live_batch_status", params.clone());
        assert_eq!(status["state"], "completed", "{status}");
        assert_eq!(status["result"]["live_batch"]["state"], "prepared");
        let cancelled = fixture.invoke("live_batch_cancel", params.clone());
        assert_eq!(cancelled["state"], "completed", "{cancelled}");
        assert_eq!(cancelled["result"]["live_batch"]["state"], "cancelled");
        let restarted = fixture.invoke("live_batch_status", params);
        assert_eq!(restarted["result"]["live_batch"]["state"], "cancelled");
        assert_eq!(
            restarted["result"]["live_batch"]["item_states"],
            json!(["not_started"])
        );
        assert_eq!(
            fixture
                .operations
                .snapshot(OPERATION)
                .unwrap()
                .state
                .as_str(),
            "cancelled"
        );
        assert!(AdmissionLock::acquire(&native_directory).is_err());
        assert!(native_directory.join("admission.lock").is_file());
    }

    #[test]
    fn a_restarted_worker_reports_an_uncertain_batch_without_cancelling_its_child() {
        let fixture = Fixture::new();
        let directory = fixture.batch();
        let (digest, _) = fixture.operations.plan(OPERATION).unwrap();
        fixture.operations.claim(OPERATION, &digest).unwrap();
        let envelope: Value =
            serde_json::from_slice(&std::fs::read(directory.join("plan.json")).unwrap()).unwrap();
        std::fs::write(
            directory.join("claim.json"),
            serde_json::to_vec(&json!({"digest":envelope["digest"]})).unwrap(),
        )
        .unwrap();
        std::fs::write(
            directory.join("child-000.json"),
            serde_json::to_vec(&json!({"operation_id":OPERATION})).unwrap(),
        )
        .unwrap();
        let claim = std::fs::read(directory.join("claim.json")).unwrap();
        let params = json!({"batch_id":BATCH});
        let status = fixture.invoke("live_batch_status", params.clone());
        assert_eq!(status["state"], "completed", "{status}");
        assert_eq!(status["result"]["live_batch"]["state"], "uncertain");
        assert_eq!(
            status["result"]["live_batch"]["item_states"],
            json!(["unresolved"])
        );
        let cancelled = fixture.invoke("live_batch_cancel", params);
        assert_eq!(cancelled["state"], "failed", "{cancelled}");
        assert_eq!(std::fs::read(directory.join("claim.json")).unwrap(), claim);
        assert_eq!(
            fixture
                .operations
                .snapshot(OPERATION)
                .unwrap()
                .state
                .as_str(),
            "uncertain"
        );
        assert!(!directory.join("receipt.json").exists());
    }
}

#[cfg(test)]
mod count_reply_tests {
    #![allow(clippy::unwrap_used)]

    use nioh3_runtime::mutation::{CountState, CountStatus};
    use serde_json::json;

    /// Every `runtime.count_*` reply must pass the protected contract; until
    /// v0.8.5 the bare status object failed it, so live count edits never ran.
    #[test]
    fn count_replies_pass_the_contract() {
        let contract = crate::Contract::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/contracts"),
        )
        .unwrap();
        for state in [
            CountState::Prepared,
            CountState::Verified,
            CountState::Rejected,
            CountState::Uncertain,
        ] {
            let reply = super::count_status_json(&CountStatus {
                operation_id: "9335f8e1-772c-4774-b401-b9e01d9afd36".to_string(),
                plan_digest: "c4a0501c263a4fbd380a5c5df415550031cb97035b9eac10fbf55b7427857b08"
                    .to_string(),
                state,
                seed: 170_827_512,
                rarity: 3,
                old_count: 6,
                new_count: 5,
                error: None,
            });
            let frame = json!({"protocol": 1, "id": "count", "ok": true, "result": reply});
            assert!(contract.response_valid(&frame), "{frame}");
        }
    }

    #[test]
    fn runtime_loadout_version_gate_allows_lazy_pc302_runtime() {
        assert!(super::runtime_loadout_version_supported("3.0.2.0", None));
        assert!(super::runtime_loadout_version_supported(
            "3.0.2.0",
            Some((3, 0, 2, 0))
        ));
        assert!(super::runtime_loadout_version_supported("3.1.1.0", None));
        assert!(super::runtime_loadout_version_supported(
            "3.1.1.0",
            Some((3, 1, 1, 0))
        ));
        assert!(!super::runtime_loadout_version_supported(
            "3.1.1.0",
            Some((3, 0, 2, 0))
        ));
        assert!(!super::runtime_loadout_version_supported(
            "3.0.2.0",
            Some((3, 1, 1, 0))
        ));
        assert!(!super::runtime_loadout_version_supported(
            "3.0.2.0",
            Some((3, 0, 1, 0))
        ));
        assert!(!super::runtime_loadout_version_supported(
            "3.0.2.0",
            Some((2, 0, 2, 0))
        ));
        assert!(!super::runtime_loadout_version_supported("3.0.1.0", None));
        assert!(!super::runtime_loadout_version_supported("2.0.2.0", None));
    }

    #[test]
    fn deferred_completion_selection_preserves_exact_pc3_versions() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let data_root = root.join("data");
        let contract_dir = root.join("packages/contracts");
        let state_root =
            std::env::temp_dir().join(format!("nioh3-deferred-selection-{}", std::process::id()));

        for version in [
            nioh3_worker::GameFileVersion(3, 0, 1, 0),
            nioh3_worker::GameFileVersion(3, 0, 2, 0),
            nioh3_worker::GameFileVersion(3, 1, 1, 0),
        ] {
            let expected = nioh3_worker::engine::ContextSelection::Production(version);
            let app = super::RuntimeApplication::deferred(
                state_root.clone(),
                &data_root,
                &contract_dir,
                None,
                Some(expected),
            )
            .unwrap();
            let loader = app.context_loader.as_ref().unwrap();
            assert_eq!(app.deferred_completion_selection(loader).unwrap(), expected);
        }

        #[cfg(windows)]
        {
            assert!(super::RuntimeApplication::pc3_executable_selection(
                "Z:\\nonexistent\\Nioh3.exe"
            )
            .is_err());
            if let Ok(path) = std::env::var("NIOH3_PC30001_EXECUTABLE") {
                if !path.is_empty() {
                    let version = nioh3_runtime::file_version(&path).unwrap().tuple();
                    let expected = nioh3_worker::engine::ContextSelection::Production(
                        nioh3_worker::GameFileVersion(version.0, version.1, version.2, version.3),
                    );
                    assert_eq!(
                        super::RuntimeApplication::pc3_executable_selection(&path).unwrap(),
                        expected
                    );
                    let app = super::RuntimeApplication::deferred(
                        state_root.clone(),
                        &data_root,
                        &contract_dir,
                        None,
                        None,
                    )
                    .unwrap();
                    let loader = app.context_loader.as_ref().unwrap();
                    assert_eq!(app.deferred_completion_selection(loader).unwrap(), expected);
                    let resolved = nioh3_worker::engine::Engine::load(
                        &data_root,
                        &contract_dir,
                        None,
                        app.deferred_completion_selection(loader).unwrap(),
                    )
                    .unwrap();
                    let direct = nioh3_worker::engine::Engine::load(
                        &data_root,
                        &contract_dir,
                        None,
                        expected,
                    )
                    .unwrap();
                    assert_eq!(resolved.context().digest(), direct.context().digest());
                }
            }
        }
    }
}
