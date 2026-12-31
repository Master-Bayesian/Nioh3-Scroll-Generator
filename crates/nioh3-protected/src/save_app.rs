//! Port of `nioh3_scroll_editor/save_application.SaveApplication`.
//!
//! The save role owns snapshot-bound plans over the frozen `nioh3-save`
//! transaction host. Every write touches only the fixture the caller registered
//! through `save.register`; no user save and no game process is involved, and
//! the guarded commit semantics (quiescent baseline, backup before write,
//! durable replace, readback, no replay of an operation id) come from the crate
//! rather than being re-derived here.
//!
//! Layout note: the protocol ledger mirrors the shipped path and shape
//! (`<state_root>/v2-operations/<plan_id>.json`), so a restarted host reconciles
//! the same receipts. The transaction crate's own plan/receipt/backup bundle is
//! rooted one level down (`<state_root>/protected-internal`) so the two never
//! write the same file.
//!
//! Authority note: the save-core journal under
//! `<state_root>/protected-internal/v2-operations/<plan_id>.json` is the single
//! authority for whether an operation committed, rolled back, or still needs
//! recovery. This outer ledger projects that authority instead of deciding for
//! itself: `save.operation` and `save.operations` overlay the core receipt onto
//! a stale `executing` intent, and `commit` resolves the same intent through that
//! receipt. Two identities stay separate on the wire:
//! `details.reviewed_source_sha256` is the target generation the human reviewed
//! (the drift guard), while `details.installed_sha256` is the source bytes the
//! commit installed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use nioh3_data::PreviewResources;
use nioh3_domain::effect::{EffectResourceBytes, EffectTableIndex, GraceMap};
use nioh3_domain::install_materialize::{
    materialize_certified_install_record, materialize_certified_record,
    materialize_ng3_certified_record, InstallMaterializeError,
};
use nioh3_domain::preview::{compose_auxiliary_preview, PreviewTables};
use nioh3_domain::record::{
    ScrollRecordBytes, EFFECT_SLOT_BASE, EFFECT_SLOT_COUNT, EFFECT_SLOT_STRIDE,
};
use nioh3_domain::sequence::generate_challenge_attempt_count;
use nioh3_domain::sequence::materialize_ng3_rarity4_stage_one_record;
use nioh3_save::backup::backup_page;
use nioh3_save::character::{
    build_equipment_record, equipment_fields, equipment_record, equipment_reservations,
    equipment_slot_is_empty, free_equipment_slot_unequipping, item_quantity, item_quantity_limit,
    item_record, item_region, next_free_equipment_slot, patch_equipment, patch_item_quantity,
    read_currency, CharacterEdit, Currency, EquipmentFields, EquipmentPatch, ItemContainer,
    EQUIPMENT_SLOT_COUNT, ITEM_RECORD_BYTES,
};
use nioh3_save::codec::prepare_candidate_for_install;
use nioh3_save::crypto::{SYSTEM_CONTAINER_BYTES, USER_CONTAINER_BYTES};
use nioh3_save::error::SaveReadError;
use nioh3_save::inventory::{SaveInventory, ScrollInventoryEntry};
use nioh3_save::resign::resign_for_layout;
use nioh3_save::save::DecryptedSave;
use nioh3_save::transaction::{
    OperationReceipt, PlanCommand, PlanKind, ReceiptOutcome, SavePlan, SaveTransactionHost,
};
use nioh3_save::transform::{
    patch_local_scroll_header, patch_local_scroll_record, read_local_effect_slots, EffectPatch,
    HeaderPatch, InstallRequest, LocalEffectSlot, SlotEdit,
};
use nioh3_worker::engine::EngineContext;
use nioh3_worker::grace_map as worker_grace_map;
use nioh3_worker::recommended_level::RecommendedLevelCurve;
use nioh3_worker::GameFileVersion;

use crate::app::{JobContext, Role, RoleApplication};
use crate::error::HostError;

/// The held equipment count the game keeps and shows (`n/2000`).
const HELD_EQUIPMENT_LIMIT: usize = 2000;

const PLAN_TTL: Duration = Duration::from_secs(600);
const RECORD_BYTES: usize = 0xE8;
/// The live scroll serial a count or scroll edit identifies its scroll by.
const COUNT_SERIAL_RANGE: std::ops::Range<usize> = nioh3_runtime::mutation::count::SERIAL_OFFSET
    ..nioh3_runtime::mutation::count::SERIAL_OFFSET + 8;
/// `cache_application.grace_map_cache_path`'s directory under the state root.
const GRACE_MAP_CACHE_DIR: &str = "grace-output-maps";
/// `models.CandidateRecordStage` spellings the transfer carries.
const STAGE_FINAL_RECORD: &str = "final_record";
const STAGE_NATIVE_STAGE_ONE: &str = "native_stage_one";
const STAGE_EFFECT_SEQUENCE_ONLY: &str = "effect_sequence_only";
/// `models.ScrollCandidate.install_blocker`'s effect-sequence refusal.
const EFFECT_SEQUENCE_REFUSAL: &str =
    "当前候选只包含离线词条序列，而且该周目/稀有度尚未通过完整记录原生一致性门禁，\
暂不允许写入。";
/// `save_application.materialize_live_many`'s batch guard.
const MATERIALIZE_BATCH_REFUSAL: &str = "Expected 1-200 distinct candidates";
/// `save_application.materialize_live_many`'s non-materializing level guard.
const RECOMMENDED_LEVEL_REFUSAL: &str = "Regenerate candidate with the selected recommended level";
/// `save_application.SaveApplication.operation`'s stale-intent warning.
///
/// The protected host reports it for a claimed write whose outcome the save
/// core never recorded, so an interrupted operation never reads as success.
const STALE_INTENT_WARNING: &str =
    "Previous process ended before recording the outcome; inspect backups and \
     current save before further writes";
const ACKNOWLEDGED_WARNING: &str =
    "The outcome could not be proven from the bytes on disk; the user reviewed the save \
     and accepted its current contents";

const SAVE_PRE_INTENT_REFUSED: &str = "SAVE_PRE_INTENT_REFUSED";

/// The desktop joins the job code and message as "CODE: message". Only a
/// fresh consumed plan can take this path, before its first publish attempt.
fn pre_intent_refused(reason: &'static str) -> HostError {
    HostError::coded(SAVE_PRE_INTENT_REFUSED, reason)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LedgerWrite {
    FirstIntent,
    Terminal,
}

enum Settlement {
    Core(OperationReceipt),
    ReviewedSource,
    Acknowledged,
}

/// The outer ledger's word for one operation, as published to the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommitStatus {
    Executing,
    Committed,
    CommittedWithWarning,
    NotCommitted,
    Unknown,
    Acknowledged,
}

impl CommitStatus {
    const fn label(self) -> &'static str {
        match self {
            Self::Executing => "executing",
            Self::Committed => "committed",
            Self::CommittedWithWarning => "committed_with_warning",
            Self::NotCommitted => "not_committed",
            Self::Unknown => "unknown",
            Self::Acknowledged => "acknowledged",
        }
    }

    fn of(receipt: &Value) -> Option<Self> {
        match receipt.get("commit_status").and_then(Value::as_str)? {
            "executing" => Some(Self::Executing),
            "committed" => Some(Self::Committed),
            "committed_with_warning" => Some(Self::CommittedWithWarning),
            "not_committed" => Some(Self::NotCommitted),
            "unknown" => Some(Self::Unknown),
            "acknowledged" => Some(Self::Acknowledged),
            _ => None,
        }
    }

    /// Whether this record still leaves its save's outcome open.
    const fn is_unresolved(self) -> bool {
        match self {
            Self::Executing | Self::Unknown => true,
            Self::Committed
            | Self::CommittedWithWarning
            | Self::NotCommitted
            | Self::Acknowledged => false,
        }
    }
}

/// Whether an outer receipt still leaves its save's outcome open.
fn is_unresolved_status(receipt: &Value) -> bool {
    CommitStatus::of(receipt).is_some_and(CommitStatus::is_unresolved)
}
const AUDIT_COVERAGE_SCOPE: &str = "generated_effect_projection";
const AUDIT_STATUS_INSUFFICIENT: &str = "insufficient_data";
const AUDIT_COMPARED_FIELDS: [&str; 6] = [
    "record_type",
    "playthrough",
    "seed",
    "level",
    "rarity",
    "effects[*].(prefix,effect_id,value,metadata,tail_0,tail_1)",
];
const AUDIT_IGNORED_FIELDS: [&str; 8] = [
    "recommended_level",
    "generation_serial",
    "transfer_count",
    "completion_salt",
    "account_id",
    "inventory_key",
    "challenge_count",
    "unmodelled_history",
];

struct Snapshot {
    snapshot_id: String,
    source_sha256: String,
    inventory: std::sync::Arc<SaveInventory>,
}

struct Plan {
    save_id: String,
    source_hash: String,
    kind: &'static str,
    save_plan: SavePlan,
    expires_at: Instant,
}

mod equipment_affix_search;
mod grace_search;
mod loadout;
mod pc30001;
mod soul_core_search;
pub(crate) use pc30001::pc30001_edit_scroll;
use pc30001::SaveSource;

/// The save role application.
pub struct SaveApplication {
    loadout_review: Option<loadout::Review>,
    affix_resume: equipment_affix_search::Cache,
    shrine_snapshot: Option<soul_core_search::Snapshot>,
    batch_review: Option<(
        String,
        String,
        crate::equipment_batch::Selection,
        nioh3_save::character::equipment_batch::Review,
    )>,
    fault_mode: SaveFaultMode,
    state_root: PathBuf,
    settings_root: PathBuf,
    transaction_root: PathBuf,
    data_root: PathBuf,
    source: SaveSource,
    saves: HashMap<String, PathBuf>,
    snapshots: HashMap<String, Snapshot>,
    pending_refresh: HashMap<String, String>,
    plans: HashMap<String, Plan>,
    receipts: HashMap<String, Value>,
    /// The last validated decrypt per save, keyed by the container digest that
    /// was validated when it was produced. A repeated `save.inventory` for
    /// unchanged bytes reuses it; any digest change falls back to a fresh
    /// decrypt, so the cache can never serve a stale generation.
    inventory_cache: HashMap<String, (String, SaveInventory)>,
    // At most one validated container before an inventory exists (e.g. when
    // opening equipment directly). Never consulted by character edit plans.
    recent_read: Option<(String, String, DecryptedSave)>,
    /// `load_preview_resources`, held for the process lifetime after first use.
    preview_resources: Option<ResourceCache<PreviewResources>>,
    /// The shipped effect tables plus their measured Grace maps.
    materialization: Option<ResourceCache<MaterializationResources>>,
}

#[derive(Default)]
enum SaveFaultMode {
    #[default]
    Disabled,
    Development,
}

/// The verified tables one installation record is materialized from.
struct MaterializationResources {
    index: EffectTableIndex,
    effect: EffectResourceBytes,
}

/// The offline resource selection one frozen generation context resolved to.
///
/// A production context carries the exact installed executable version, so the
/// lazy loaders resolve the same versioned interface the search worker's
/// materializer uses. `None` is the opt-in, non-production legacy identity: it
/// keeps the pre-version loader so its explicit tests reproduce the shipped
/// v2.00.02 payload.
///
/// `cache_identity` is the digest of the same frozen context, so a cache entry
/// can never be handed to a different identity: the two values are read from one
/// context and compared together.
#[derive(Clone, PartialEq, Eq)]
struct ResourceBinding {
    cache_identity: String,
    version: Option<(u16, u16, u16, u16)>,
}

/// One lazily loaded resource set plus the binding it was loaded for.
struct ResourceCache<T> {
    binding: ResourceBinding,
    value: T,
}

impl SaveApplication {
    /// Build the save role for one state root and data root.
    pub fn new(
        state_root: PathBuf,
        data_root: &Path,
        context: EngineContext,
    ) -> Result<Self, HostError> {
        let curve = nioh3_worker::recommended_level::load(data_root)
            .map_err(|error| HostError::coded("RESOURCE_MISMATCH", error.to_string()))?;
        Ok(Self::with_source(
            state_root,
            data_root,
            SaveSource::Generation { context, curve },
        ))
    }

    fn with_source(state_root: PathBuf, data_root: &Path, source: SaveSource) -> Self {
        Self {
            affix_resume: Default::default(),
            shrine_snapshot: None,
            loadout_review: None,
            batch_review: None,
            fault_mode: SaveFaultMode::Disabled,
            settings_root: default_state_root(data_root),
            transaction_root: state_root.join("protected-internal"),
            state_root,
            data_root: data_root.to_path_buf(),
            source,
            saves: HashMap::new(),
            snapshots: HashMap::new(),
            pending_refresh: HashMap::new(),
            plans: HashMap::new(),
            receipts: HashMap::new(),
            inventory_cache: HashMap::new(),
            recent_read: None,
            preview_resources: None,
            materialization: None,
        }
    }

    /// Bind settings changes to the desktop profile that launched the worker.
    pub fn with_settings_root(mut self, settings_root: PathBuf) -> Self {
        self.settings_root = settings_root;
        self
    }

    /// Enable fault selectors for an explicitly acknowledged development launch.
    pub fn with_development_faults(mut self) -> Self {
        self.fault_mode = SaveFaultMode::Development;
        self
    }

    fn host(&self) -> SaveTransactionHost {
        // The transaction's own plans and receipts stay private (they would
        // collide with the protected ledger under `v2-operations`), while the
        // bundles live in the canonical public root the shipped host uses, so a
        // user's existing backups are discovered and restored in place.
        let backup_root = self.backup_root();
        let fault = match self.fault_mode {
            SaveFaultMode::Disabled => None,
            SaveFaultMode::Development => host_fault_point(),
        };
        match fault {
            Some(point) => {
                SaveTransactionHost::with_faults(&self.transaction_root, fault_set_for(point))
                    .with_backup_root(backup_root)
            }
            None => SaveTransactionHost::new(&self.transaction_root).with_backup_root(backup_root),
        }
    }

    /// `savegame.SaveInstaller`'s `state_root/backups`, unchanged by migration.
    fn backup_root(&self) -> PathBuf {
        self.state_root.join("backups")
    }

    fn ledger_dir(&self) -> PathBuf {
        self.state_root.join("v2-operations")
    }

    fn save_path(&self, save_id: &str) -> Result<PathBuf, HostError> {
        self.saves.get(save_id).cloned().ok_or_else(|| {
            HostError::rejected("Unknown save ID; select or discover the save first")
        })
    }

    /// Only call with a digest computed from the current file, never a UI value.
    fn cached_read(&self, save_id: &str, digest: &str) -> Option<&DecryptedSave> {
        if let Some((key, inventory)) = self.inventory_cache.get(save_id) {
            if key.eq_ignore_ascii_case(digest) {
                return Some(inventory.decrypted());
            }
        }
        self.recent_read.as_ref().and_then(|(id, key, save)| {
            (id == save_id && key.eq_ignore_ascii_case(digest)).then_some(save)
        })
    }

    fn register_path(&mut self, selected: PathBuf) -> Result<Value, HostError> {
        let name = selected
            .file_name()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_uppercase);
        if name.as_deref() != Some("SAVEDATA.BIN") {
            return Err(HostError::rejected("Select a character SAVEDATA.BIN"));
        }
        let account = nioh3_save::paths::account_id_from_save_path(&selected)
            .map_err(HostError::from_save)?;
        let slot = nioh3_save::paths::save_slot_index_from_path(&selected)
            .map_err(HostError::from_save)?;
        let save_id = save_id_for(&selected);
        if !self.saves.contains_key(&save_id) && self.saves.len() >= 16 {
            return Err(HostError::rejected(
                "Save registry is full; restart the idle save worker",
            ));
        }
        self.saves.insert(save_id.clone(), selected.clone());
        let mut reference = json!({
            "save_id": save_id,
            "path": python_path_string(&selected),
            "account_id": account.to_string(),
            "save_slot": slot,
        });
        // What the game's load menu shows, so a player can tell saves apart by
        // level and playthrough; the save slot order there changes with use.
        // An unreadable save still registers, without a summary.
        // When it is missing, say which step failed so a report can tell a
        // different save layout from an unreadable file.
        let summary = read_save_bytes(&selected)
            .map_err(|error| format!("read: {error}"))
            .and_then(|bytes| {
                let digest = sha256_bytes(&bytes);
                let save = match self.cached_read(&save_id, &digest) {
                    Some(cached) => cached,
                    None => {
                        let decrypted = DecryptedSave::from_container(&bytes)
                            .map_err(|error| format!("decrypt: {error}"))?;
                        &self
                            .recent_read
                            .insert((save_id.clone(), digest, decrypted))
                            .2
                    }
                };
                nioh3_save::character::save_summary(save.as_bytes())
                    .ok_or_else(|| nioh3_save::character::save_summary_problem(save.as_bytes()))
            });
        match summary {
            Ok(summary) => reference["summary"] = json!(summary),
            Err(problem) => reference["summary_unavailable"] = json!(problem),
        }
        Ok(reference)
    }

    fn register(&mut self, path: &str) -> Result<Value, HostError> {
        let selected = resolve_strict(Path::new(path))?;
        self.register_path(selected)
    }

    /// `SaveApplication.discover`: the shipped per-user save location.
    ///
    /// `savegame.discover_save_paths()` computes
    /// `%LOCALAPPDATA%/KoeiTecmo/NIOH3/Savedata` and never consults the state
    /// root, so the protected host must not either - the state root is the
    /// application's own data directory, which holds no game saves.
    fn discover(&mut self) -> Value {
        let mut saves = Vec::new();
        if let Some(root) = shipped_savedata_root() {
            if let Ok(paths) = nioh3_save::paths::discover_save_paths(&root) {
                for path in paths.into_iter().take(16) {
                    if let Ok(reference) = self.register_path(path) {
                        saves.push(reference);
                    }
                }
            }
        }
        json!({"saves": saves})
    }

    fn inventory(&mut self, save_id: &str) -> Result<Value, HostError> {
        let result = self.refresh_inventory(save_id);
        if let Some(correlation) = self.pending_refresh.get(save_id) {
            let status = if result.is_ok() {
                "succeeded"
            } else {
                "failed"
            };
            eprintln!("save_guard stage=inventory correlation_id={correlation} refresh={status} dispatch=false");
            if result.is_ok() {
                self.pending_refresh.remove(save_id);
            }
        }
        result
    }

    fn refresh_inventory(&mut self, save_id: &str) -> Result<Value, HostError> {
        let (before, inventory) = self.current_inventory(save_id)?;
        let snapshot_id = new_snapshot_id();
        let mut entries = Vec::new();
        self.source
            .layout_gate(inventory.decrypted().layout(), false)?;
        // An old save may be the source or destination of a pre-conversion
        // import. Its scroll revision byte predates the PC3 generator profile.
        let legacy_curve = if self.source.installed().is_some()
            && inventory.decrypted().layout() == nioh3_save::UserLayout::Legacy
        {
            Some(
                nioh3_worker::recommended_level::load(&self.data_root)
                    .map_err(|e| HostError::coded("RESOURCE_MISMATCH", e.to_string()))?,
            )
        } else {
            None
        };
        for entry in inventory.scroll_entries(false) {
            entries.push(self.entry_json(&entry, legacy_curve.as_ref())?);
        }
        let mut response = json!({
            "save_id": save_id,
            "snapshot_id": snapshot_id,
            "source_sha256": before,
            "account_id": inventory.account_id.to_string(),
            "empty_slots": inventory.empty_slots.len(),
            "entries": entries,
        });
        response["context_digest"] = self.context_payload()["context_digest"].clone();
        if let Some(progress) =
            nioh3_save::character::generation_progress(inventory.decrypted().as_bytes())
        {
            response["highest_played"] = json!(progress.highest_played());
        }
        self.snapshots.insert(
            save_id.to_string(),
            Snapshot {
                snapshot_id,
                source_sha256: before,
                inventory: std::sync::Arc::new(inventory),
            },
        );
        Ok(response)
    }

    /// The save's inventory as it is on disk now, with its digest.
    fn current_inventory(&mut self, save_id: &str) -> Result<(String, SaveInventory), HostError> {
        let save_path = self.save_path(save_id)?;
        let bytes = read_save_bytes(&save_path)?;
        let before = sha256_bytes(&bytes).to_uppercase();
        // The decrypted inventory is a pure function of the validated container
        // bytes: reuse it when the digest is unchanged and decrypt again the
        // moment it is not.
        let inventory = match self.inventory_cache.get(save_id) {
            Some((digest, cached)) if digest.eq_ignore_ascii_case(&before) => cached.clone(),
            _ => {
                let decrypted = match self.cached_read(save_id, &before) {
                    Some(save) => save.clone(),
                    None => DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?,
                };
                let loaded = SaveInventory::load(&save_path, decrypted, true)
                    .map_err(HostError::from_save)?;
                if before != sha256_file(&save_path)? {
                    return Err(HostError::rejected("Save changed while reading inventory"));
                }
                if self
                    .recent_read
                    .as_ref()
                    .is_some_and(|(id, _, _)| id == save_id)
                {
                    self.recent_read = None;
                }
                self.inventory_cache
                    .insert(save_id.to_string(), (before.clone(), loaded.clone()));
                loaded
            }
        };
        Ok((before, inventory))
    }

    /// `save.character`: the stored currencies and every owned equipment record.
    ///
    /// Bound to the encrypted file digest it was read from; an edit must name
    /// that digest, so a save that changed since the read is never patched.
    fn character(&mut self, save_id: &str) -> Result<Value, HostError> {
        let save_path = self.save_path(save_id)?;
        let bytes = read_save_bytes(&save_path)?;
        let before = sha256_bytes(&bytes).to_uppercase();
        let decrypted = match self.cached_read(save_id, &before) {
            Some(cached) => cached,
            None => {
                let save = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
                &self
                    .recent_read
                    .insert((save_id.to_owned(), before.clone(), save))
                    .2
            }
        };
        if before != sha256_file(&save_path)? {
            return Err(HostError::rejected(
                "Save changed while reading the character",
            ));
        }
        self.source.layout_gate(decrypted.layout(), false)?;
        let plain = decrypted.as_bytes();
        let mut currencies = serde_json::Map::new();
        for currency in Currency::ALL {
            let value = read_currency(plain, currency)
                .map(|value| json!(value))
                .unwrap_or(Value::Null);
            currencies.insert(currency.label().to_string(), value);
        }
        let legacy = self.source.installed().is_none().then(|| {
            (
                nioh3_save::character::generation_progress(plain),
                nioh3_save::character::EquipmentDropHistory::from_plain(plain),
            )
        });
        let progress = self
            .source
            .installed()
            .and_then(|_| nioh3_save::character::generation_progress(plain));
        let installed_generation = self.source.installed().map(|s| {
            let learned = nioh3_save::character::learned_skill_keys(plain)
                .map(|keys| keys.intersection(&s.equipment.skills).copied().collect());
            crate::equipment_seeds::generation_json(progress.as_ref(), learned.as_ref())
        });
        let mut equipment = Vec::new();
        for slot_index in 0..EQUIPMENT_SLOT_COUNT {
            let record = equipment_record(plain, slot_index).map_err(HostError::from_save)?;
            if equipment_slot_is_empty(record) {
                continue;
            }
            let fields = equipment_fields(record).map_err(HostError::from_save)?;
            let class = match self.source.installed() {
                Some(source) => {
                    crate::item_kinds::installed_class(source.equipment, fields.item_id)
                }
                None => crate::item_kinds::type_class(&self.data_root, fields.item_id),
            };
            let mut row = equipment_json_for(
                slot_index,
                &fields,
                class,
                self.source.installed().is_some(),
            );
            if let Some((progress, unlocks)) = &legacy {
                row["audit"] = crate::equipment_rules::audit_with_drop_history(
                    &self.data_root,
                    record,
                    progress.as_ref(),
                    Some(unlocks),
                );
            }
            if let Some(source) = self.source.installed() {
                row["audit"] = source.equipment.audit(record, false);
                if matches!(
                    source.file_version,
                    GameFileVersion(3, 0, 2, 0) | GameFileVersion(3, 1, 1, 0)
                ) && matches!(fields.rarity, 4 | 5)
                    && progress
                        .as_ref()
                        .and_then(|p| {
                            grace_search::context(
                                &source.equipment.r,
                                record,
                                p.difficulty,
                                source.file_version,
                            )
                        })
                        .is_some_and(|ctx| {
                            nioh3_domain::grace_seeker::predict_limited(record, ctx, 1).is_ok()
                        })
                {
                    row["grace_candidate"] = json!(true);
                }
            }
            row["hell"] = json!(record.get(0x1A).is_some_and(|flags| flags & 0x10 != 0));
            equipment.push(row);
        }
        Ok(json!({
            "save_id": save_id,
            "source_sha256": before,
            "currencies": currencies,
            "equipment_slots": EQUIPMENT_SLOT_COUNT,
            "equipment": equipment,
            "items": save_items_json(plain, &self.data_root, self.source.installed().map(|s| s.equipment)),
            "generation": installed_generation.or_else(||legacy.as_ref().map(|(progress,unlocks)|crate::equipment_seeds::generation_json(
                progress.as_ref(),unlocks.admitted_accessory_skills(),
            ))),
        }))
    }

    fn equipment_batch(&mut self, method: &str, params: &Value) -> Result<Value, HostError> {
        use crate::equipment_batch::{collection, reject, Selection};
        use nioh3_save::character::equipment_batch::{Error, FrozenReview, Records};
        let id = param_str(params, "save_id")?;
        let path = self.save_path(&id)?;
        let bytes = read_save_bytes(&path)?;
        let hash = sha256_bytes(&bytes).to_ascii_uppercase();
        let decrypted = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
        self.source
            .layout_gate(decrypted.layout(), method == "prepare_equipment_batch")?;
        let pc = self
            .source
            .installed()
            .ok_or_else(|| reject(Error::CapabilityUnsupported))?;
        let plain = decrypted.as_bytes();
        let records = Records::save(plain).map_err(HostError::from_save)?;
        if method == "equipment_collection" {
            self.batch_review = None;
            let mut result = collection(&records, pc.equipment, false);
            result["source_sha256"] = json!(hash);
            return Ok(json!({"equipment_collection":result}));
        }
        if params["source_sha256"] != hash {
            return Err(reject(Error::StaleTarget));
        }
        let selection = Selection::decode(params)?;
        if method == "equipment_batch_review" {
            let review = records
                .review(selection.action, selection.policy, &selection.targets)
                .map_err(reject)?;
            self.batch_review = Some((id, hash, selection, review.clone()));
            return Ok(json!({"equipment_batch_review":review}));
        }
        let (owner, source, selected, summary) = self
            .batch_review
            .take()
            .ok_or_else(|| reject(Error::ReviewMismatch))?;
        if owner != id || source != hash || selected != selection {
            return Err(reject(Error::ReviewMismatch));
        }
        let review =
            FrozenReview::freeze(plain, selection.action, selection.policy, selection.targets)
                .map_err(reject)?;
        if review.summary() != &summary {
            return Err(reject(Error::ReviewMismatch));
        }
        let plan = self
            .host()
            .plan_product(
                nioh3_save::PlanKind::Edit,
                &path,
                &hash,
                nioh3_save::ProductPlanData::EquipmentBatch { review },
            )
            .map_err(HostError::from_save)?;
        Ok(self.plan_payload(&id, &hash, "edit", plan, json!({"equipment_batch":summary})))
    }

    fn equipment_unlock_preview(&self, params: &Value) -> Result<Value, HostError> {
        let save_id = param_str(params, "save_id")?;
        let bytes = read_save_bytes(&self.save_path(&save_id)?)?;
        let decrypted = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
        self.source.layout_gate(decrypted.layout(), false)?;
        let counts = nioh3_save::character::equipment_unlock::preview(decrypted.as_bytes())
            .map_err(HostError::from_save)?;
        let mut preview = crate::equipment_unlock_preview(&counts);
        preview["source_sha256"] = json!(sha256_bytes(&bytes).to_ascii_uppercase());
        Ok(json!({"equipment_unlock_preview": preview}))
    }

    fn prepare_equipment_unlock(&mut self, params: &Value) -> Result<Value, HostError> {
        use nioh3_save::character::equipment_unlock::{self, UnlockOptions};
        use nioh3_save::{PlanKind, ProductPlanData};

        let save_id = param_str(params, "save_id")?;
        let source_hash = param_str(params, "source_sha256")?.to_ascii_uppercase();
        let path = self.save_path(&save_id)?;
        let bytes = read_save_bytes(&path)?;
        if sha256_bytes(&bytes).to_ascii_uppercase() != source_hash {
            return Err(HostError::rejected(
                "Save changed since equipment unlock preview",
            ));
        }
        let decrypted = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
        self.source.layout_gate(decrypted.layout(), true)?;
        let options: UnlockOptions = serde_json::from_value(params["options"].clone())
            .map_err(|_| HostError::invalid_request())?;
        let before =
            equipment_unlock::preview(decrypted.as_bytes()).map_err(HostError::from_save)?;
        let mut plain = decrypted.as_bytes().to_vec();
        equipment_unlock::clear(&mut plain, options).map_err(HostError::from_save)?;
        let after = equipment_unlock::preview(&plain).map_err(HostError::from_save)?;
        if before == after {
            return Err(HostError::rejected("No selected equipment is protected"));
        }
        let plan = self
            .host()
            .plan_product(
                PlanKind::Edit,
                &path,
                &source_hash,
                ProductPlanData::EquipmentUnlock { options },
            )
            .map_err(HostError::from_save)?;
        Ok(self.plan_payload(
            &save_id,
            &source_hash,
            "edit",
            plan,
            json!({"equipment_unlock": {"before": before, "after": after}}),
        ))
    }

    fn shura_jade_snapshot(&self, save_id: &str) -> Result<Value, HostError> {
        let bytes = read_save_bytes(&self.save_path(save_id)?)?;
        let decrypted = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
        self.source.layout_gate(decrypted.layout(), false)?;
        let snapshot =
            nioh3_save::shura_jade::snapshot(decrypted.as_bytes()).map_err(HostError::from_save)?;
        Ok(json!({
            "save_id": save_id, "source_sha256": sha256_bytes(&bytes).to_uppercase(),
            "shura_jade": crate::shura_jade::save_values(snapshot),
        }))
    }

    fn shura_jade_prepare(&mut self, params: &Value) -> Result<Value, HostError> {
        let save_id = param_str(params, "save_id")?;
        let source_hash = param_str(params, "source_sha256")?;
        let save_path = self.save_path(&save_id)?;
        let bytes = read_save_bytes(&save_path)?;
        if !source_hash.eq_ignore_ascii_case(&sha256_bytes(&bytes)) {
            return Err(HostError::rejected(
                "Save changed since the Blood Jade review",
            ));
        }
        let decrypted = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
        self.source.layout_gate(decrypted.layout(), true)?;
        let original =
            nioh3_save::shura_jade::snapshot(decrypted.as_bytes()).map_err(HostError::from_save)?;
        let intent = crate::shura_jade::requested_edit(params)?;
        let edit = intent.into();
        let updated = original.replacement(edit).map_err(HostError::from_save)?;
        let plan = self
            .host()
            .plan_shura_jade(&save_path, &source_hash, edit)
            .map_err(HostError::from_save)?;
        Ok(self.plan_payload(
            &save_id,
            &source_hash,
            "edit",
            plan,
            json!({
                "shura_jade": {"before": crate::shura_jade::save_values(original),
                              "after": crate::shura_jade::save_values(updated), "intent": intent.intent()},
            }),
        ))
    }

    /// `save.prepare_character_edit`: currency and modded equipment edits.
    ///
    /// Each edit is gated on the value read from the named source generation;
    /// the plan commits through the ordinary backup/commit path.
    fn prepare_character_edit(&mut self, params: &Value) -> Result<Value, HostError> {
        let save_id = param_str(params, "save_id")?;
        let source_hash = param_str(params, "source_sha256")?;
        let save_path = self.save_path(&save_id)?;
        let bytes = read_save_bytes(&save_path)?;
        if !format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(&source_hash) {
            return Err(HostError::rejected(
                "Save changed since it was read; reload the character",
            ));
        }
        let decrypted = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
        self.source.layout_gate(decrypted.layout(), true)?;
        let plain = decrypted.as_bytes();
        let mut edits = Vec::new();
        let mut currency_changes = Vec::new();
        if let Some(requested) = params.get("currencies").and_then(Value::as_object) {
            for (label, value) in requested {
                let currency =
                    Currency::from_label(label).ok_or_else(HostError::invalid_request)?;
                let replacement = value.as_u64().ok_or_else(HostError::invalid_request)?;
                let expected = read_currency(plain, currency).map_err(HostError::from_save)?;
                if expected == replacement {
                    continue;
                }
                currency_changes.push(json!({
                    "currency": currency.label(),
                    "before": expected,
                    "after": replacement,
                }));
                edits.push(CharacterEdit::Currency {
                    currency,
                    expected,
                    replacement,
                });
            }
        }
        let audit_context = std::cell::LazyCell::new(|| {
            (
                nioh3_save::character::generation_progress(plain),
                nioh3_save::character::EquipmentDropHistory::from_plain(plain),
            )
        });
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
                .ok_or_else(HostError::invalid_request)? as usize;
            let mut patch: EquipmentPatch = serde_json::from_value(
                requested
                    .get("patch")
                    .cloned()
                    .ok_or_else(HostError::invalid_request)?,
            )
            .map_err(|_| HostError::invalid_request())?;
            let original = equipment_record(plain, slot_index)
                .map_err(HostError::from_save)?
                .to_vec();
            if equipment_slot_is_empty(&original) {
                return Err(HostError::rejected(
                    "Only occupied equipment slots may be edited",
                ));
            }
            if let Some(install) = self.source.installed() {
                install.gear_patch(&original, &mut patch)?;
            } else {
                crate::pc30001::reject_legacy_set_bonus_plus(&patch)?;
                crate::equipment_rules::fill_effect_markers_for_record(
                    &self.data_root,
                    &original,
                    &mut patch,
                );
            }
            let replacement = patch_equipment(&original, &patch).map_err(HostError::from_save)?;
            if replacement == original {
                continue;
            }
            let before = equipment_fields(&original).map_err(HostError::from_save)?;
            let after = equipment_fields(&replacement).map_err(HostError::from_save)?;
            let mut reviewed =
                equipment_json_for(slot_index, &after, None, self.source.installed().is_some());
            if self.source.installed().is_none() {
                let (progress, history) = &*audit_context;
                reviewed["audit"] = crate::equipment_rules::audit_with_drop_history(
                    &self.data_root,
                    &replacement,
                    progress.as_ref(),
                    Some(history),
                );
            }
            if let Some(source) = self.source.installed() {
                reviewed["audit"] = source.equipment.audit(&replacement, false);
            }
            equipment_changes.push(json!({
                "slot_index": slot_index,
                "before": equipment_json_for(slot_index, &before, None, self.source.installed().is_some()),
                "after": reviewed,
            }));
            edits.push(CharacterEdit::Equipment {
                slot_index,
                expected_original: original,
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
                .and_then(ItemContainer::from_label)
                .ok_or_else(HostError::invalid_request)?;
            let slot_index = requested
                .get("slot_index")
                .and_then(Value::as_u64)
                .ok_or_else(HostError::invalid_request)? as usize;
            let quantity = requested
                .get("quantity")
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .ok_or_else(HostError::invalid_request)?;
            let original = item_record(plain, container, slot_index)
                .map_err(HostError::from_save)?
                .to_vec();
            let bounds = crate::item_kinds::quantity_bounds(
                &self.data_root,
                self.source.installed().map(|s| s.equipment),
                container,
                &original,
            );
            let replacement =
                patch_item_quantity(&original, quantity, bounds).map_err(HostError::from_save)?;
            if replacement == original {
                continue;
            }
            item_changes.push(json!({
                "container": container.label(),
                "slot_index": slot_index,
                "item_id": u16::from_le_bytes([original[0], original[1]]),
                "before": item_quantity(&original),
                "after": quantity,
            }));
            edits.push(CharacterEdit::Item {
                container,
                slot_index,
                expected_original: original,
                replacement,
            });
        }
        let mut removed = Vec::new();
        let mut removed_slots = Vec::new();
        for requested in params
            .get("remove")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let slot_index = requested
                .get("slot_index")
                .and_then(Value::as_u64)
                .ok_or_else(HostError::invalid_request)? as usize;
            if edits.iter().any(|edit| {
                matches!(edit, CharacterEdit::Equipment { slot_index: edited, .. }
                    | CharacterEdit::RemoveEquipment { slot_index: edited, .. } if *edited == slot_index)
            }) {
                return Err(HostError::invalid_request());
            }
            let original = equipment_record(plain, slot_index)
                .map_err(HostError::from_save)?
                .to_vec();
            if equipment_slot_is_empty(&original) {
                return Err(HostError::rejected(
                    "Only occupied equipment slots may be edited",
                ));
            }
            // Built again from the committed source at apply time; this only
            // proves the record can be freed.
            free_equipment_slot_unequipping(&original).map_err(HostError::from_save)?;
            let before = equipment_fields(&original).map_err(HostError::from_save)?;
            removed.push(json!({
                "slot_index": slot_index,
                "before": equipment_json_for(slot_index, &before, None, self.source.installed().is_some()),
            }));
            removed_slots.push(slot_index);
            edits.push(CharacterEdit::RemoveEquipment {
                slot_index,
                expected_original: original,
            });
        }
        nioh3_save::loadout::ActiveBank::Held
            .validate(plain, &removed_slots)
            .map_err(HostError::from_save)?;
        let mut added = Vec::new();
        let requested_adds = params
            .get("add")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let pc = self.source.installed().map(|s| s.equipment);
        if requested_adds.len() > 16 {
            return Err(HostError::rejected("Add at most 16 items at a time"));
        }
        if !requested_adds.is_empty() {
            let reservations = equipment_reservations(plain, requested_adds.len())
                .map_err(HostError::from_save)?;
            let mut taken: Vec<usize> = edits
                .iter()
                .filter_map(|edit| {
                    let CharacterEdit::RemoveEquipment { slot_index, .. } = edit else {
                        return None;
                    };
                    Some(*slot_index)
                })
                .collect();
            // The game keeps at most 2000 held items (shown as n/2000) although
            // the container has more slots; an item past that count is lost.
            let held = (0..EQUIPMENT_SLOT_COUNT)
                .filter(|&slot| {
                    equipment_record(plain, slot)
                        .is_ok_and(|record| !equipment_slot_is_empty(record))
                })
                .count();
            if held - taken.len().min(held) + requested_adds.len() > HELD_EQUIPMENT_LIMIT {
                return Err(HostError::rejected(format!(
                    "EQUIPMENT_INVENTORY_FULL: {held}/{HELD_EQUIPMENT_LIMIT}"
                )));
            }
            // Seeded adds use the character's own difficulty and progress,
            // read from this save, whatever the request carried.
            let (progress, unlocks) = if pc.is_some() {
                (nioh3_save::character::generation_progress(plain), None)
            } else {
                let (progress, history) = &*audit_context;
                (progress.clone(), Some(history))
            };
            let learned = pc.and_then(|e| {
                nioh3_save::character::learned_skill_keys(plain)
                    .map(|keys| keys.intersection(&e.skills).copied().collect())
            });
            for (requested, (key, serial)) in requested_adds.iter().zip(reservations) {
                let seeded = requested.get("seed").is_some();
                let new = if seeded {
                    None
                } else {
                    Some(crate::equipment_rules::new_equipment_for(
                        &self.data_root,
                        requested,
                        pc,
                    )?)
                };
                let generated = if seeded {
                    let state =
                        crate::equipment_seeds::state_from_save(progress.as_ref(), requested)?;
                    Some(crate::equipment_seeds::generated_record_with_skills_for(
                        &self.data_root,
                        requested,
                        state,
                        if pc.is_some() {
                            learned.as_ref()
                        } else {
                            unlocks.and_then(|history| history.admitted_accessory_skills())
                        },
                        pc,
                    )?)
                } else {
                    None
                };
                let slot_index = nioh3_save::character::next_equipment_destination(plain, &taken)
                    .map_err(HostError::from_save)?
                    .ok_or_else(|| HostError::rejected("The equipment inventory is full"))?;
                taken.push(slot_index);
                let free = equipment_record(plain, slot_index)
                    .map_err(HostError::from_save)?
                    .to_vec();
                let record = match (&new, &generated) {
                    (_, Some(generated)) => {
                        nioh3_save::character::build_generated_equipment_record(
                            &free, generated, key, serial,
                        )
                    }
                    (Some(new), None) => build_equipment_record(&free, new, key, serial),
                    (None, None) => return Err(HostError::invalid_request()),
                }
                .map_err(HostError::from_save)?;
                let after = equipment_fields(&record).map_err(HostError::from_save)?;
                let audit = if let Some(e) = pc {
                    let replayed = if seeded {
                        let state =
                            crate::equipment_seeds::state_from_save(progress.as_ref(), requested)?;
                        let mut replay = requested.clone();
                        replay["seed"] = json!(after.seed);
                        let expected = crate::equipment_seeds::generated_record_with_skills_for(
                            &self.data_root,
                            &replay,
                            state,
                            learned.as_ref(),
                            Some(e),
                        )?;
                        let stored = record
                            .as_slice()
                            .try_into()
                            .map_err(|_| HostError::invalid_request())?;
                        crate::equipment_seeds::check_pc3_install_parity(&expected, stored)?;
                        true
                    } else {
                        false
                    };
                    e.audit(&record, replayed)
                } else if seeded {
                    crate::equipment_rules::audit_with_seed_replay(
                        &self.data_root,
                        &record,
                        progress.as_ref(),
                        unlocks,
                    )
                } else {
                    crate::equipment_rules::audit_with_drop_history(
                        &self.data_root,
                        &record,
                        progress.as_ref(),
                        unlocks,
                    )
                };
                added.push(json!({
                    "slot_index": slot_index,
                    "after": equipment_json_for(slot_index, &after, None, pc.is_some()),
                    "audit": audit,
                    "seeded": seeded,
                }));
                edits.push(CharacterEdit::AddEquipment {
                    slot_index,
                    expected_free: free,
                    record,
                    key,
                    serial,
                });
            }
        }
        if edits.is_empty() {
            return Err(HostError::rejected("Nothing to change"));
        }
        let plan = self
            .host()
            .plan_character_edit(&save_path, &source_hash, edits)
            .map_err(HostError::from_save)?;
        let modded = !equipment_changes.is_empty()
            || added
                .iter()
                .any(|entry| entry["audit"]["natural"] != Value::Bool(true));
        Ok(self.plan_payload(
            &save_id,
            &source_hash,
            "edit",
            plan,
            json!({
                "currencies": currency_changes,
                "equipment": equipment_changes,
                "items": item_changes,
                "removed": removed,
                "added": added,
                "modded": modded,
            }),
        ))
    }

    /// `save.audit_scrolls`: read-only generation replay bound to the retained
    /// save snapshot and the host's exact production context. This operation
    /// intentionally reports replay evidence separately from legality: the
    /// current normal-input domain is not proven, so every row remains
    /// `insufficient_data` even when the generated projection matches.
    fn skill_capacity(&self, save_id: &str) -> Result<Value, HostError> {
        let path = self.save_path(save_id)?;
        let bytes = read_save_bytes(&path)?;
        let save = DecryptedSave::from_container(&bytes).map_err(HostError::from_save)?;
        self.source.layout_gate(save.layout(), false)?;
        let source = sha256_bytes(&bytes).to_uppercase();
        if source != sha256_file(&path)? {
            return Err(HostError::coded("SOURCE_STALE", "SOURCE_STALE"));
        }
        let report = nioh3_save::skill_capacity::analyze(
            &save,
            include_str!("../data/skill_capacity_catalog_v302.json"),
        )
        .map_err(HostError::from_save)?;
        let collections = nioh3_save::collections::analyze(
            save.as_bytes(),
            include_str!("../data/collections_catalog_v311.json"),
        )
        .map_err(HostError::from_save)?;
        let calibration: Value =
            serde_json::from_str(include_str!("../data/skill_capacity_map_calibration.json"))
                .map_err(|error| {
                    HostError::rejected(format!("Invalid skill capacity map calibration: {error}"))
                })?;
        Ok(
            json!({"skill_capacity":report,"map_calibration":calibration,
            "collections":collections,"source_sha256":source}),
        )
    }

    fn audit_scrolls(&mut self, save_id: &str, snapshot_id: &str) -> Result<Value, HostError> {
        let source_sha256 = self
            .current_snapshot_hash(save_id, snapshot_id, "audit_scrolls")?
            .to_lowercase();
        let (_, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        let context = audit_context_payload(self.source.generation()?);
        let context_reason = audit_context_reason(self.source.generation()?);
        let mut replay = if let SaveSource::Pc30001(installed) = &mut self.source {
            AuditReplay::Installed(installed)
        } else if let Some(reason) = context_reason {
            AuditReplay::Unavailable(reason)
        } else {
            AuditReplay::Generation(self.materialization_resources()?)
        };
        let rows = inventory
            .scroll_entries(false)
            .iter()
            .map(|entry| audit_entry(entry, &mut replay))
            .collect::<Result<Vec<_>, HostError>>()?;
        Ok(json!({
            "save_id": save_id,
            "snapshot_id": snapshot_id,
            "source_sha256": source_sha256,
            "status": AUDIT_STATUS_INSUFFICIENT,
            "coverage_scope": AUDIT_COVERAGE_SCOPE,
            "context": context,
            "rows": rows,
        }))
    }

    fn entry_json(
        &self,
        entry: &ScrollInventoryEntry,
        legacy: Option<&RecommendedLevelCurve>,
    ) -> Result<Value, HostError> {
        let record = *entry.record_bytes();
        let header = if legacy.is_some() {
            local_header(&record)?
        } else {
            self.source.local_header(&record)?
        };
        let effects = read_local_effect_slots(&record).map_err(HostError::from_save)?;
        let seed = header["seed"].as_u64().unwrap_or(0) as u32;
        let recommended = header["recommended_level"].as_u64().unwrap_or(0) as i32;
        let (canonical, displayed, attempts) = if let Some(curve) = legacy {
            let raw = curve.canonical_internal_level(recommended);
            (
                raw,
                curve.displayed_level(raw),
                generate_challenge_attempt_count(seed),
            )
        } else {
            self.source.derived(&record, seed, recommended)?
        };
        let derived = json!({
            "initial_challenge_capacity": attempts,
            "remaining_challenge_attempts": record[0x33],
            "recommended_displayed_level": displayed,
            "recommended_raw_was_clamped": recommended != canonical,
            // The stored raw value is reported unchanged so an editor can keep
            // it when nothing else changed instead of rewriting an over-cap record.
            "recommended_raw_level": recommended,
        });
        let marks = nioh3_save::layout::record_marks(&record);
        Ok(json!({
            "slot_index": entry.slot_index,
            "header": header,
            "locked": marks.map(|marks| marks.locked),
            "favorite": marks.map(|marks| marks.favorite),
            "record_hex": hex(&record),
            "effects": effects.into_iter().map(effect_json).collect::<Vec<_>>(),
            "derived": derived,
        }))
    }

    fn template(
        &self,
        save_id: &str,
        snapshot_id: &str,
        playthrough: u8,
    ) -> Result<Value, HostError> {
        let snapshot = self.snapshot(save_id, snapshot_id)?;
        let template = snapshot
            .inventory
            .template_record_for_playthrough(playthrough)
            .map_err(HostError::from_save)?;
        Ok(json!({
            "template_hex": hex(template.as_bytes()),
            "save_fingerprint": snapshot.inventory.decrypted().sha256(),
            "source_sha256": snapshot.source_sha256.to_lowercase(),
            "context_digest": self.source.generation()?.digest(),
        }))
    }

    fn snapshot(&self, save_id: &str, snapshot_id: &str) -> Result<&Snapshot, HostError> {
        match self.snapshots.get(save_id) {
            Some(snapshot) if snapshot.snapshot_id == snapshot_id => Ok(snapshot),
            _ => Err(HostError::rejected("Snapshot expired; refresh inventory")),
        }
    }

    /// `SaveApplication.live_add_source`: broker-only handoff of the registered,
    /// still-current save path for the runtime side's backup checks.
    fn live_add_source(&mut self, save_id: &str, snapshot_id: &str) -> Result<Value, HostError> {
        self.current_snapshot_hash(save_id, snapshot_id, "live_add_source")?;
        Ok(json!({"save_path": python_path_string(&self.save_path(save_id)?)}))
    }

    /// `SaveApplication.count_edit_source`: the occupied slot's record for a
    /// remaining-count plan.
    fn count_edit_source(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        slot_index: usize,
    ) -> Result<Value, HostError> {
        let (snapshot_sha256, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        let mut entry = inventory
            .entry(slot_index)
            .map_err(|_| HostError::rejected("Select an occupied scroll slot"))?;
        let mut source_sha256 = snapshot_sha256;
        // A live edit changes the game, not this snapshot, and the game saves on
        // its own (shrines, autosave). Follow the same scroll, by its serial,
        // into the save as it is now instead of refusing every edit after one.
        let (current_sha256, current) = self.current_inventory(save_id)?;
        if !current_sha256.eq_ignore_ascii_case(&source_sha256) {
            let serial = &entry.record_bytes()[COUNT_SERIAL_RANGE];
            entry = current
                .scroll_entries(false)
                .into_iter()
                .find(|candidate| &candidate.record_bytes()[COUNT_SERIAL_RANGE] == serial)
                .ok_or_else(|| {
                    HostError::rejected("The scroll is no longer in the current inventory")
                })?;
            source_sha256 = current_sha256;
        }
        Ok(json!({
            "count_source": {
                "save_path": python_path_string(&self.save_path(save_id)?),
                "source_sha256": source_sha256,
                "record_hex": hex(entry.record_bytes()),
            }
        }))
    }

    /// `SaveApplication._snapshot`: the retained hash, re-checked against disk.
    fn current_snapshot_hash(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        stage: &'static str,
    ) -> Result<String, HostError> {
        let snapshot = self.snapshot(save_id, snapshot_id)?;
        let save_path = self.save_path(save_id)?;
        let current = sha256_file(&save_path)?;
        if current != snapshot.source_sha256 {
            let correlation = new_snapshot_id();
            eprintln!("save_guard stage={stage} correlation_id={correlation} snapshot={:.8} expected={:.12} current={current:.12} refresh=pending dispatch=false",
                snapshot.snapshot_id,snapshot.source_sha256);
            self.snapshots.remove(save_id);
            self.pending_refresh.insert(save_id.to_owned(), correlation);
            return Err(HostError::rejected(
                "Save changed after preview; refresh inventory",
            ));
        }
        Ok(snapshot.source_sha256.clone())
    }

    fn snapshot_copy(
        &self,
        save_id: &str,
        snapshot_id: &str,
    ) -> Result<(String, SaveInventory), HostError> {
        let snapshot = self.snapshot(save_id, snapshot_id)?;
        Ok((
            snapshot.source_sha256.clone(),
            (*snapshot.inventory).clone(),
        ))
    }

    /// The resource selection the frozen generation context resolved to.
    ///
    /// Only the production variant carries an executable version, and it is
    /// never inferred: the host resolved it through the same
    /// `ContextSelection::Production` path the worker uses, so an unregistered
    /// version already failed closed at startup.
    fn resource_binding(&self) -> Result<ResourceBinding, HostError> {
        let version = match self.source.generation()? {
            EngineContext::Production(context) => Some((
                context.game_file_version.0,
                context.game_file_version.1,
                context.game_file_version.2,
                context.game_file_version.3,
            )),
            EngineContext::LegacyTest(_) => None,
        };
        Ok(ResourceBinding {
            cache_identity: self.source.generation()?.digest().to_string(),
            version,
        })
    }

    /// `load_preview_resources`, loaded on first use like the shipped caches.
    ///
    /// The auxiliary half is composed from the context tables of the selected
    /// resource directory, so a production context must read the same versioned
    /// directory the worker's preview used instead of the shipped legacy one.
    fn preview_resources(&mut self) -> Result<&PreviewResources, HostError> {
        let binding = self.resource_binding()?;
        if !matches!(&self.preview_resources, Some(cache) if cache.binding == binding) {
            let loaded = match binding.version {
                Some(version) => {
                    nioh3_data::load_preview_resources_for_file_version(&self.data_root, version)
                }
                None => nioh3_data::load_preview_resources(&self.data_root),
            }
            .map_err(|error| HostError::rejected(error.to_string()))?;
            self.preview_resources = Some(ResourceCache {
                binding,
                value: loaded,
            });
        }
        self.preview_resources
            .as_ref()
            .map(|cache| &cache.value)
            .ok_or_else(|| HostError::rejected("auxiliary preview resources are unavailable"))
    }

    /// `load_effect_resource` plus its table index, loaded on first use.
    ///
    /// Both halves - the effect tables behind record composition and the
    /// measured Grace maps - come from the version-selected resource, so a
    /// production candidate is materialized from the tables its search-side
    /// preview was composed with.
    fn materialization_resources(&mut self) -> Result<&MaterializationResources, HostError> {
        let binding = self.resource_binding()?;
        if !matches!(&self.materialization, Some(cache) if cache.binding == binding) {
            let effect = match binding.version {
                Some(version) => {
                    nioh3_data::load_effect_resource_for_file_version(&self.data_root, version)
                }
                None => nioh3_data::load_effect_resource(&self.data_root),
            }
            .map_err(|error| HostError::rejected(error.to_string()))?;
            let index = EffectTableIndex::from_resource(&effect)
                .map_err(|error| HostError::rejected(format!("{error:?}")))?;
            self.materialization = Some(ResourceCache {
                binding,
                value: MaterializationResources { index, effect },
            });
        }
        self.materialization
            .as_ref()
            .map(|cache| &cache.value)
            .ok_or_else(|| HostError::rejected("effect resources are unavailable"))
    }

    /// `SaveApplication.auxiliary_preview`: the complete offline auxiliary
    /// object for one displayed Seed, serialized exactly like `json.dumps`.
    fn auxiliary_preview(&mut self, seed: u32, playthrough: u8) -> Result<Value, HostError> {
        if let SaveSource::Pc30001(installed) = &mut self.source {
            return installed.auxiliary_preview(seed, playthrough);
        }
        let resources = self.preview_resources()?;
        let tables = PreviewTables {
            roster: &resources.roster,
            context: &resources.context,
            rules: &resources.rules,
            states: &resources.states,
        };
        let auxiliary = compose_auxiliary_preview(seed, playthrough, &tables)
            .map_err(|error| HostError::rejected(error.to_string()))?;
        let enemy_groups: Vec<Value> = auxiliary
            .enemy_groups
            .iter()
            .map(|group| {
                Value::Array(
                    group
                        .entries
                        .iter()
                        .map(|entry| {
                            json!({
                                "lookup_key": entry.lookup_key,
                                "role": entry.role,
                            })
                        })
                        .collect(),
                )
            })
            .collect();
        let special_rules: Vec<Value> = auxiliary
            .special_rules
            .entries
            .iter()
            .map(|entry| {
                json!({
                    "key": entry.key,
                    // `raw_value` is a binary32 in the reference and is carried
                    // through its exact f64 widening, which is what Python's
                    // `json.dumps(float(f32))` prints.
                    "raw_value": entry.raw_value.map(f64::from),
                    "display_value": entry.display_value,
                    "display_unit": entry.display_unit,
                    "display_grade": entry.display_grade,
                    "qualifier_kind": entry.qualifier_kind,
                    "qualifier_key": entry.qualifier_key,
                })
            })
            .collect();
        let value = json!({
            "terrain": {
                "value": auxiliary.terrain.value,
                "display_effect_keys": auxiliary.terrain.display_effect_keys,
            },
            "enemy_groups": enemy_groups,
            "special_rules": special_rules,
            "initial_challenge_capacity": generate_challenge_attempt_count(seed),
        });
        Ok(json!({"auxiliary_json": python_json(&value)}))
    }

    /// `SaveApplication.cached_grace`: the on-disk measured map for this save
    /// fingerprint, playthrough, rarity and generation context.
    ///
    /// The payload is decoded by the worker's existing Grace-map codec; only the
    /// save-context fingerprint gate and the cache path are added here, because
    /// the worker codec carries the digest gate alone.
    fn cached_grace(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        playthrough: u8,
        rarity: u8,
    ) -> Result<Value, HostError> {
        self.current_snapshot_hash(save_id, snapshot_id, "cached_grace")?;
        let (_source_hash, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        let fingerprint = inventory.decrypted().sha256();
        let digest = self.source.generation()?.digest().to_string();
        let path =
            grace_map_cache_path(&self.state_root, &fingerprint, playthrough, rarity, &digest);
        let payload = read_json_file(&path)?;
        let mapping = worker_grace_map::from_cache_payload(&payload, Some(&digest))
            .map_err(HostError::rejected)?;
        let stored = payload
            .get("context_fingerprint")
            .map(|value| {
                value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_string)
            })
            .unwrap_or_default();
        if stored.trim().to_lowercase() != fingerprint.trim().to_lowercase() {
            return Err(HostError::rejected(
                "Grace output map belongs to a different save context",
            ));
        }
        let cache = grace_map_to_cache_payload(&mapping, &fingerprint, &digest)?;
        Ok(json!({"cache_json": python_json(&cache)}))
    }

    /// `SaveApplication.materialize_live_many`: the broker-only installation
    /// producer.
    ///
    /// A certified effect-sequence candidate is materialized through the domain
    /// stage-one/final pair, and the two records stay separate: the exported
    /// `installation_record_hex` is the record the save must receive and
    /// `record_hex` is the completed record the reveal path produces. Every
    /// other candidate keeps the shipped non-materializing branch. Nothing is
    /// written here, so no plan, receipt or backup is created.
    fn materialize_live_many(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        candidates: &Value,
        recommended_level: u16,
        transfer_count: u32,
    ) -> Result<Value, HostError> {
        let payloads = candidates
            .as_array()
            .filter(|list| (1..=200).contains(&list.len()))
            .ok_or_else(|| HostError::rejected(MATERIALIZE_BATCH_REFUSAL))?;
        let mut seen: Vec<&str> = Vec::with_capacity(payloads.len());
        for payload in payloads {
            let candidate_id = payload
                .get("candidate_id")
                .and_then(Value::as_str)
                .ok_or_else(|| HostError::rejected(MATERIALIZE_BATCH_REFUSAL))?;
            if seen.contains(&candidate_id) {
                return Err(HostError::rejected(MATERIALIZE_BATCH_REFUSAL));
            }
            seen.push(candidate_id);
        }

        self.current_snapshot_hash(save_id, snapshot_id, "materialize_live_many")?;
        let (_source_hash, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        let save_path = python_path_string(&self.save_path(save_id)?);
        let context_digest = self.source.generation()?.digest().to_string();

        let mut exported = Vec::with_capacity(payloads.len());
        if let SaveSource::Pc30001(installed) = &mut self.source {
            for payload in payloads {
                exported.push(installed.materialize_for_live(
                    &inventory,
                    payload,
                    recommended_level,
                    transfer_count,
                )?);
            }
        } else {
            let resources = self.materialization_resources()?;
            for payload in payloads {
                let source = import_candidate(payload, &context_digest)?;
                // `OperationCommand.INSTALL_GENERATED` through
                // `CandidateApplicationService.prepare_generated_install`; the
                // plan it returns is not read by this method.
                require_installable(&source)?;
                let level = payload
                    .get("level")
                    .and_then(Value::as_u64)
                    .ok_or_else(HostError::invalid_request)?;
                exported.push(materialize_one(
                    resources,
                    &inventory,
                    &context_digest,
                    &source,
                    level,
                    recommended_level,
                    transfer_count,
                )?);
            }
        }
        Ok(json!({"candidates": exported, "save_path": save_path}))
    }

    fn plan_payload(
        &mut self,
        save_id: &str,
        source_hash: &str,
        kind: &'static str,
        save_plan: SavePlan,
        preview: Value,
    ) -> Value {
        let response = json!({
            "plan_id": save_plan.plan_id,
            "save_id": save_id,
            "kind": kind,
            "source_sha256": source_hash,
            "expires_in_seconds": 600,
            "preview": preview,
        });
        self.plans.insert(
            save_plan.plan_id.clone(),
            Plan {
                save_id: save_id.to_string(),
                source_hash: source_hash.to_string(),
                kind,
                save_plan,
                expires_at: Instant::now() + PLAN_TTL,
            },
        );
        response
    }

    fn prepare_edit(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        edits: &Value,
    ) -> Result<Value, HostError> {
        let (source_hash, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        self.source
            .layout_gate(inventory.decrypted().layout(), true)?;
        let edits = edits
            .as_array()
            .ok_or_else(|| HostError::rejected("Expected an edit list"))?;
        let mut seen: Vec<usize> = Vec::new();
        let mut slot_edits = Vec::new();
        let mut changes = Vec::new();
        for edit in edits {
            let slot_index = edit
                .get("slot_index")
                .and_then(Value::as_u64)
                .ok_or_else(HostError::invalid_request)? as usize;
            if seen.contains(&slot_index) {
                return Err(HostError::rejected(
                    "A slot cannot be edited twice in one plan",
                ));
            }
            seen.push(slot_index);
            let entry = inventory
                .entry(slot_index)
                .map_err(|_| HostError::rejected("Only occupied scroll slots may be edited"))?;
            let original = *entry.record_bytes();
            let replacement = self.source.edit_scroll(&original, edit)?;
            let after_header = self.source.local_header(&replacement)?;
            changes.push(json!({
                "slot_index": slot_index,
                "before_header": self.source.local_header(&original)?,
                "after_header": after_header,
                "changed_offsets": original
                    .iter()
                    .zip(replacement.iter())
                    .enumerate()
                    .filter(|(_, (before, after))| before != after)
                    .map(|(index, _)| index)
                    .collect::<Vec<_>>(),
                "before_effects": effects_json(&original)?,
                "after_effects": effects_json(&replacement)?,
            }));
            slot_edits.push(SlotEdit {
                slot_index,
                expected_original: original,
                replacement,
            });
        }
        let save_path = self.save_path(save_id)?;
        let plan = self
            .host()
            .plan_edit(&save_path, &source_hash, slot_edits)
            .map_err(HostError::from_save)?;
        Ok(self.plan_payload(
            save_id,
            &source_hash,
            "edit",
            plan,
            json!({"changes": changes, "local_only": true}),
        ))
    }

    fn prepare_delete(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        slots: &Value,
    ) -> Result<Value, HostError> {
        let (source_hash, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        self.source
            .layout_gate(inventory.decrypted().layout(), true)?;
        let slots = slots
            .as_array()
            .ok_or_else(|| HostError::rejected("Delete requires distinct occupied scroll slots"))?;
        let mut indices: Vec<usize> = Vec::new();
        for slot in slots {
            let index = slot.as_u64().ok_or_else(|| {
                HostError::rejected("Delete requires distinct occupied scroll slots")
            })? as usize;
            inventory.entry(index).map_err(|_| {
                HostError::rejected("Delete requires distinct occupied scroll slots")
            })?;
            if indices.contains(&index) {
                return Err(HostError::rejected(
                    "Delete requires distinct occupied scroll slots",
                ));
            }
            indices.push(index);
        }
        nioh3_save::loadout::ActiveBank::Scroll
            .validate(inventory.decrypted().as_bytes(), &indices)
            .map_err(HostError::from_save)?;
        let save_path = self.save_path(save_id)?;
        let plan = self
            .host()
            .plan_delete(&save_path, &source_hash, indices.clone())
            .map_err(HostError::from_save)?;
        Ok(self.plan_payload(
            save_id,
            &source_hash,
            "delete",
            plan,
            json!({"slots": indices, "local_only": true}),
        ))
    }

    /// The installation record for one candidate payload.
    ///
    /// Mirrors `save_application.SaveApplication.prepare_install`: the candidate
    /// is imported and policy-checked first, so a stale generation context is
    /// refused with the shipped context error; a certified
    /// `effect_sequence_only` candidate is then *materialized* through the same
    /// `materialize_one` the live batch path uses, instead of being refused for
    /// its stage. Every other candidate must already carry a complete
    /// installation record whose recommended level matches.
    fn resolve_install_record(
        &mut self,
        inventory: &SaveInventory,
        candidate: &Value,
        recommended_level: u16,
        transfer_count: u32,
    ) -> Result<([u8; RECORD_BYTES], Value), HostError> {
        let context_digest = self.source.generation()?.digest().to_string();
        self.source
            .layout_gate(inventory.decrypted().layout(), true)?;
        if let SaveSource::Pc30001(pc) = &mut self.source {
            return pc.install(inventory, candidate, recommended_level, transfer_count);
        }
        let source = import_candidate(candidate, &context_digest)?;
        require_installable(&source)?;
        if can_materialize_for_install(&source) {
            let level = candidate
                .get("level")
                .and_then(Value::as_u64)
                .ok_or_else(HostError::invalid_request)?;
            let exported = {
                let resources = self.materialization_resources()?;
                materialize_one(
                    resources,
                    inventory,
                    &context_digest,
                    &source,
                    level,
                    recommended_level,
                    transfer_count,
                )?
            };
            // The shipped preview keeps the *input* candidate's identity while
            // the record comes from the materialized pair.
            return install_record_from(candidate, &exported, recommended_level, transfer_count);
        }
        install_record(candidate, recommended_level, transfer_count)
    }

    fn prepare_install(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        candidate: &Value,
        recommended_level: u16,
        transfer_count: u32,
    ) -> Result<Value, HostError> {
        let (source_hash, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        // The shipped host imports the candidate before it looks at the record,
        // so a payload from another generation context is refused with the
        // context error even when its stage is also unacceptable. A certified
        // `effect_sequence_only` candidate is materialized here exactly as
        // `save_application.prepare_install` does.
        let (record, preview) =
            self.resolve_install_record(&inventory, candidate, recommended_level, transfer_count)?;
        if inventory.decrypted().layout() == nioh3_save::UserLayout::Pc30001 {
            nioh3_save::transform::scroll_destinations(inventory.decrypted().as_bytes(), 1)
                .map_err(HostError::from_save)?;
        }
        let save_path = self.save_path(save_id)?;
        let plan = self
            .host()
            .plan_install(
                &save_path,
                &source_hash,
                InstallRequest {
                    candidate_record: record,
                    transfer_count,
                },
            )
            .map_err(HostError::from_save)?;
        Ok(self.plan_payload(save_id, &source_hash, "install", plan, preview))
    }

    fn prepare_install_many(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        candidates: &Value,
        recommended_level: u16,
        transfer_count: u32,
    ) -> Result<Value, HostError> {
        let list = candidates
            .as_array()
            .filter(|list| (1..=200).contains(&list.len()))
            .ok_or_else(|| HostError::rejected("Batch size must be 1-200"))?;
        let (source_hash, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        let mut requests = Vec::new();
        let mut items = Vec::new();
        for candidate in list {
            let (record, preview) = self.resolve_install_record(
                &inventory,
                candidate,
                recommended_level,
                transfer_count,
            )?;
            requests.push(InstallRequest {
                candidate_record: record,
                transfer_count,
            });
            items.push(preview);
        }
        if inventory.decrypted().layout() == nioh3_save::UserLayout::Pc30001 {
            nioh3_save::transform::scroll_destinations(
                inventory.decrypted().as_bytes(),
                requests.len(),
            )
            .map_err(HostError::from_save)?;
        }
        let save_path = self.save_path(save_id)?;
        let plan = self
            .host()
            .plan_install_many(&save_path, &source_hash, requests)
            .map_err(HostError::from_save)?;
        Ok(self.plan_payload(
            save_id,
            &source_hash,
            "install_many",
            plan,
            json!({"count": items.len(), "items": items}),
        ))
    }

    /// `save.prepare_resign`: replace the selected character save with another
    /// save re-signed to this account (存档改签). The source path comes from
    /// the native file picker; the plan commits through the ordinary
    /// backup/commit path, so the replaced save is backed up first.
    fn prepare_resign(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        source_path: &str,
    ) -> Result<Value, HostError> {
        let (source_hash, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        let target = inventory.decrypted().layout();
        self.source.layout_gate(target, false)?;
        let game = if self.source.installed().is_some() {
            nioh3_save::UserLayout::Pc30001
        } else {
            nioh3_save::UserLayout::Legacy
        };
        let save_path = self.save_path(save_id)?;
        let account = nioh3_save::paths::account_id_from_save_path(&save_path)
            .map_err(HostError::from_save)?;
        let source = Path::new(source_path);
        let container = read_save_bytes(source)?;
        if container.len() != USER_CONTAINER_BYTES {
            return Err(HostError::rejected(
                "The chosen file is not a Nioh 3 character save (SAVEDATA.BIN)",
            ));
        }
        let resigned =
            resign_for_layout(&container, account, game).map_err(HostError::from_save)?;
        let plan = self
            .host()
            .plan_product(
                PlanKind::Edit,
                &save_path,
                &source_hash,
                nioh3_save::ProductPlanData::Resign {
                    source: container,
                    game,
                },
            )
            .map_err(HostError::from_save)?;
        Ok(self.plan_payload(
            save_id,
            &source_hash,
            "resign",
            plan,
            json!({
                "source_path": python_path_string(source),
                "from_account": resigned.from_account.to_string(),
                "to_account": account.to_string(),
                "rebound_scrolls": resigned.rebound_scrolls,
            }),
        ))
    }

    fn prepare_restore(
        &mut self,
        save_id: &str,
        snapshot_id: &str,
        backup_id: &str,
    ) -> Result<Value, HostError> {
        let (source_hash, inventory) = self.snapshot_copy(save_id, snapshot_id)?;
        self.source
            .layout_gate(inventory.decrypted().layout(), false)?;
        let allowed = self.backups(save_id)?;
        let permitted = allowed["backups"].as_array().is_some_and(|entries| {
            entries
                .iter()
                .any(|entry| entry["backup_id"].as_str() == Some(backup_id))
        });
        if !permitted {
            return Err(HostError::rejected(
                "Backup does not belong to the selected save",
            ));
        }
        let save_path = self.save_path(save_id)?;
        let plan = self
            .host()
            .plan(
                PlanKind::Restore,
                &save_path,
                &source_hash,
                PlanCommand::RestoreFromBackup {
                    backup_id: backup_id.to_string(),
                },
            )
            .map_err(HostError::from_save)?;
        Ok(self.plan_payload(
            save_id,
            &source_hash,
            "restore",
            plan,
            json!({"backup_id": backup_id}),
        ))
    }

    fn backups(&mut self, save_id: &str) -> Result<Value, HostError> {
        let save_path = self.save_path(save_id)?;
        let account = nioh3_save::paths::account_id_from_save_path(&save_path)
            .map_err(HostError::from_save)?;
        let slot = nioh3_save::paths::save_slot_index_from_path(&save_path)
            .map_err(HostError::from_save)?;
        let entries = backup_page(
            &self.state_root,
            account,
            slot,
            self.source.installed().is_some(),
        )
        .map_err(HostError::from_save)?;
        let pins = self.host().backup_dependencies();
        let mut backups = Vec::new();
        for listing in entries {
            let retention = match &pins {
                Ok(dependencies) if dependencies.requires_listing(&listing) => "required",
                Ok(_) => "ready",
                Err(_) => "unverified",
            };
            let entry = listing.entry;
            let modified = listing
                .modified
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_millis().to_string())
                .unwrap_or_default();
            backups.push(json!({
                "timestamp": modified,
                "backup_id": entry.backup_id,
                "recycle_status":retention,
                "action": entry.action,
                "manifest_schema": entry.manifest_schema.unwrap_or_default(),
                "file_count": entry.file_count,
            }));
        }
        Ok(json!({"backups": backups}))
    }

    fn recycle_backups(&mut self, save_id: &str, backup_ids: &Value) -> Result<Value, HostError> {
        let requested = backup_ids
            .as_array()
            .filter(|list| !list.is_empty())
            .ok_or_else(|| HostError::rejected("Select backups belonging to this save"))?;
        let ids = requested
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| HostError::rejected("Select backups belonging to this save"))
            })
            .collect::<Result<Vec<_>, HostError>>()?;
        let save = self.save_path(save_id)?;
        self.host()
            .recycle_backups(
                &self.state_root,
                &save,
                &ids,
                self.source.installed().is_some(),
            )
            .map_err(HostError::from_save)?;
        self.backups(save_id)
    }

    fn discard(&mut self, plan_id: &str) -> Value {
        if let Some(plan) = self.plans.remove(plan_id) {
            let _ = self.host().discard(plan.save_plan);
        }
        json!({"discarded": true})
    }

    fn operation(&mut self, plan_id: &str, acknowledge: bool) -> Result<Value, HostError> {
        if let Some(receipt) = self.receipts.get(plan_id) {
            if !is_unresolved_status(receipt) {
                self.retry_core_commit(plan_id, receipt);
                return Ok(receipt.clone());
            }
        }
        if plan_id.len() != 32 || !plan_id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(HostError::rejected("Invalid operation ID"));
        }
        let path = self.ledger_dir().join(format!("{plan_id}.json"));
        if !path.is_file() {
            return Err(HostError::rejected("Unknown operation ID"));
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|error| HostError::rejected(format!("{}: {error}", path.display())))?;
        let mut value: Value = serde_json::from_str(&text).map_err(|error| {
            HostError::rejected(format!("operation ledger is not JSON: {error}"))
        })?;
        // A pre-fix outer ledger can contain a candidate mislabeled as an
        // installation, even in a terminal non-commit returned after restart.
        let installed = matches!(
            CommitStatus::of(&value),
            Some(CommitStatus::Committed | CommitStatus::CommittedWithWarning)
        );
        if let Some(details) = value
            .get_mut("details")
            .and_then(Value::as_object_mut)
            .filter(|_| !installed)
        {
            details.remove("installed_sha256");
        }
        if CommitStatus::of(&value) == Some(CommitStatus::Executing) {
            self.project_core_authority(plan_id, &mut value);
            // The projected word becomes the durable record so the ledger and the
            // public receipt cannot disagree after a restart. It stays a
            // projection: the core journal remains the authority, so a failed
            // rewrite only costs the next reader one recomputation.
            self.persist_terminal_receipt(plan_id, &mut value);
        }
        if is_unresolved_status(&value) {
            self.settle(plan_id, &mut value, acknowledge);
        }
        self.retry_core_commit(plan_id, &value);
        self.receipts.insert(plan_id.to_string(), value.clone());
        Ok(value)
    }

    /// A warning may be cached even if its terminal ledger write failed.
    /// Establish durable outer authority before releasing the core fence.
    fn retry_core_commit(&self, plan_id: &str, receipt: &Value) {
        if CommitStatus::of(receipt) != Some(CommitStatus::CommittedWithWarning) {
            return;
        }
        let settle = || -> Result<(), HostError> {
            let path = self.ledger_dir().join(format!("{plan_id}.json"));
            let bytes = std::fs::read(&path)
                .map_err(|error| HostError::rejected(format!("{}: {error}", path.display())))?;
            let durable: Value = serde_json::from_slice(&bytes).map_err(|error| {
                HostError::rejected(format!("operation ledger is not JSON: {error}"))
            })?;
            if durable["operation_id"] != plan_id {
                return Err(HostError::rejected("Operation ledger id mismatch"));
            }
            match CommitStatus::of(&durable) {
                Some(CommitStatus::Executing) => {
                    self.write_ledger(plan_id, receipt, LedgerWrite::Terminal)?
                }
                Some(CommitStatus::Committed | CommitStatus::CommittedWithWarning) => {}
                Some(
                    CommitStatus::Unknown | CommitStatus::NotCommitted | CommitStatus::Acknowledged,
                )
                | None => {
                    return Err(HostError::rejected(
                        "Outer operation ledger does not establish a commit",
                    ));
                }
            }
            self.host()
                .record_outer_commit(plan_id)
                .map_err(HostError::from_save)?;
            Ok(())
        };
        if let Err(error) = settle() {
            eprintln!(
                "protected save host: could not settle the core record of {plan_id}: {}",
                error.message
            );
        }
    }

    /// Settle an `unknown` outer receipt from the bytes on disk, or record the
    /// user's acknowledgement when the bytes cannot prove the outcome.
    ///
    /// The core receipt stays the authority: a proven or acknowledged outcome
    /// is written there first, and only then projected onto the outer ledger. A
    /// missing core receipt means the core never recorded its intent, so only
    /// the reviewed source generation can prove the save was not written.
    fn settle(&self, plan_id: &str, value: &mut Value, acknowledge: bool) {
        let details = value.get("details").cloned().unwrap_or(Value::Null);
        let save_path = details
            .get("save_path")
            .and_then(Value::as_str)
            .map(PathBuf::from);
        let reviewed = details
            .get("reviewed_source_sha256")
            .and_then(Value::as_str)
            .map(str::to_string);
        let settled = match save_path.as_deref() {
            Some(save_path) => match self.host().settle_unresolved(
                plan_id,
                save_path,
                reviewed.as_deref(),
                acknowledge,
            ) {
                Ok(Some(receipt)) => match receipt.outcome {
                    ReceiptOutcome::Committed
                    | ReceiptOutcome::NotCommitted
                    | ReceiptOutcome::Acknowledged => Some(Settlement::Core(receipt)),
                    ReceiptOutcome::Pending | ReceiptOutcome::Uncertain => {
                        // Refresh evidence (including retained displaced files)
                        // without promoting an unresolved status.
                        project_core_receipt(value, &receipt);
                        None
                    }
                    ReceiptOutcome::Discarded => None,
                },
                Ok(None) => {
                    let current = std::fs::read(save_path)
                        .ok()
                        .map(|bytes| format!("{:x}", Sha256::digest(bytes)));
                    let unchanged = matches!(
                        (current.as_deref(), reviewed.as_deref()),
                        (Some(current), Some(reviewed)) if current.eq_ignore_ascii_case(reviewed)
                    );
                    // An interrupted restore can replace a companion before the
                    // main role. Missing core evidence cannot disprove a write
                    // once this restore's checkpoint or replacement exists.
                    let eligible = details["kind"] != "restore"
                        || self.host().restore_not_started(plan_id).unwrap_or(false);
                    if unchanged && eligible {
                        Some(Settlement::ReviewedSource)
                    } else if acknowledge {
                        Some(Settlement::Acknowledged)
                    } else {
                        None
                    }
                }
                Err(error) => {
                    if let SaveReadError::Io { path, message } = &error {
                        if save_path
                            .parent()
                            .is_some_and(|directory| directory == Path::new(path))
                        {
                            value["warning"] = json!(message);
                        }
                    } else if let SaveReadError::TamperedRecord {
                        kind: "save directory lock",
                        message,
                    } = &error
                    {
                        value["warning"] = json!(message);
                    }
                    eprintln!(
                        "protected save host: could not settle {plan_id}: {}",
                        HostError::from_save(error).message
                    );
                    None
                }
            },
            None if acknowledge => Some(Settlement::Acknowledged),
            None => None,
        };
        let Some(settled) = settled else {
            return;
        };
        let outcome = match settled {
            Settlement::Core(receipt) => project_core_receipt(value, &receipt),
            Settlement::ReviewedSource | Settlement::Acknowledged => {
                // The core never recorded intent. Do not carry over purported
                // installation facts from an older outer projection.
                let acknowledged = matches!(settled, Settlement::Acknowledged);
                let status = if acknowledged {
                    CommitStatus::Acknowledged
                } else {
                    CommitStatus::NotCommitted
                };
                value["commit_status"] = json!(status.label());
                value["warning"] = if acknowledged {
                    json!(ACKNOWLEDGED_WARNING)
                } else {
                    Value::Null
                };
                if let Some(details) = value.get_mut("details").and_then(Value::as_object_mut) {
                    details.remove("installed_sha256");
                    details.remove("backup_id");
                    details.remove("core_outcome");
                    if acknowledged {
                        details.remove("resolution_message");
                    } else {
                        details.insert(
                            "resolution_message".to_owned(),
                            json!("The save still holds the reviewed source generation"),
                        );
                    }
                }
                status
            }
        };
        if let Some(details) = value.get_mut("details").and_then(Value::as_object_mut) {
            details.insert(
                "resolution".to_string(),
                json!(if outcome == CommitStatus::Acknowledged {
                    "acknowledged"
                } else {
                    "proven"
                }),
            );
        }
        self.persist_terminal_receipt(plan_id, value);
    }

    /// Project the save-core receipt onto a stale outer intent.
    ///
    /// The save-core operation journal is the single authority for a commit's
    /// terminal state, so a restarted host reads it through the transaction
    /// crate rather than deciding `committed`/`rolled_back` from the outer
    /// ledger. An unreadable core leaves the intent untouched, which then reads
    /// as `unknown` instead of fabricating an outcome the core never recorded.
    fn project_core_authority(&self, plan_id: &str, value: &mut Value) {
        let receipt = match self.host().receipt(plan_id) {
            Ok(Some(receipt)) => receipt,
            Ok(None) | Err(_) => {
                value["commit_status"] = json!(CommitStatus::Unknown.label());
                value["warning"] = json!(STALE_INTENT_WARNING);
                return;
            }
        };
        project_core_receipt(value, &receipt);
    }

    fn operations(&mut self, save_id: &str) -> Result<Value, HostError> {
        self.save_path(save_id)?;
        let directory = self.ledger_dir();
        let mut receipts = Vec::new();
        if directory.is_dir() {
            let mut paths: Vec<PathBuf> = std::fs::read_dir(&directory)
                .map_err(|error| HostError::rejected(error.to_string()))?
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("json"))
                .collect();
            // Newest first, like `SaveApplication.operations`. Operation ids are
            // random, so ordering by file name showed an arbitrary window.
            let modified = |path: &PathBuf| {
                std::fs::metadata(path)
                    .and_then(|metadata| metadata.modified())
                    .ok()
            };
            paths.sort_by(|left, right| {
                modified(right)
                    .cmp(&modified(left))
                    .then_with(|| right.cmp(left))
            });
            for path in paths {
                let stem = path
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .map(str::to_string);
                let Some(stem) = stem else { continue };
                let Ok(receipt) = self.operation(&stem, false) else {
                    continue;
                };
                if receipt.get("save_id").and_then(Value::as_str) != Some(save_id) {
                    continue;
                }
                // The display window is 128 receipts, but an unresolved
                // operation is never hidden by it: the client decides whether a
                // write is still uncertain from this list.
                let unresolved = is_unresolved_status(&receipt);
                if receipts.len() < 128 || unresolved {
                    receipts.push(receipt);
                }
            }
        }
        Ok(json!({"operations": receipts}))
    }

    fn commit(&mut self, plan_id: &str) -> Result<Value, HostError> {
        if self.receipts.contains_key(plan_id)
            || self.ledger_dir().join(format!("{plan_id}.json")).is_file()
        {
            // The outer ledger already has a durable entry for this operation.
            // `operation` projects the save-core journal onto it, so a stale
            // `executing` intent whose core commit really landed resolves to the
            // core's own `committed` state instead of a blanket `unknown` that a
            // later retry could try to replay. A terminal outer record is
            // returned exactly as written.
            return self.operation(plan_id, false);
        }
        // A plan leaves the prepared set before dispatch. After any attempt
        // to create the intent, a retry cannot enter pre-intent handling.
        let plan = self
            .plans
            .remove(plan_id)
            .ok_or_else(|| HostError::rejected("Plan expired; prepare a new plan"))?;
        if plan.expires_at <= Instant::now() {
            return Err(pre_intent_refused("Plan expired; prepare a new plan"));
        }
        let save_id = plan.save_id;
        let kind = plan.kind;
        let source_hash = plan.source_hash;
        let save_plan = plan.save_plan;
        let save_path = self
            .save_path(&save_id)
            .map_err(|_| pre_intent_refused("The selected save is no longer registered"))?;
        let current = sha256_file(&save_path)
            .map_err(|_| pre_intent_refused("Could not read the selected save"))?;
        if current != source_hash {
            return Err(pre_intent_refused(
                "Save changed after preparation; no write attempted",
            ));
        }
        // Durable intent precedes every write, exactly as the shipped
        // `SaveApplication.commit` does before its installer call. A process
        // death anywhere after this point leaves a receipt naming the operation,
        // the save and the reviewed identity, so a restart can report `unknown`
        // with the shipped warning instead of losing the claimed write.
        let mut intent = json!({
            "operation_id": plan_id,
            "save_id": save_id,
            "commit_status": CommitStatus::Executing.label(),
            "warning": Value::Null,
            "details": {
                "save_path": python_path_string(&save_path),
                "reviewed_source_sha256": source_hash,
                "kind": kind,
            },
        });
        if let Some(source) = &save_plan.restore_source {
            intent["details"]["backup_id"] = json!(source.backup_id);
        }
        self.write_ledger(plan_id, &intent, LedgerWrite::FirstIntent)?;
        let core_started = std::time::Instant::now();
        let gate = self
            .source
            .installed()
            .map(|pc| pc.check_write())
            .transpose();
        let core = match gate {
            Ok(_) => self.host().commit(&save_plan),
            Err(error) => Err(SaveReadError::InvalidTransform {
                message: error.message,
            }),
        };
        if host_timing_enabled() {
            eprintln!(
                "host-timing\tcore-commit\t{}",
                core_started.elapsed().as_micros()
            );
        }
        // The business commit and the quality of its bookkeeping are two
        // separate facts. A core that already wrote the target must never turn
        // into a `failed` job with `result = None` just because a record could
        // not be persisted, and an unprovable outcome must read as `unknown`
        // rather than as a retryable not-committed result.
        let mut result = intent;
        match core {
            Ok(receipt) => {
                project_core_receipt(&mut result, &receipt);
            }
            Err(SaveReadError::CommitCompletedWithWarning { warning, .. }) => {
                // Installation was verified, even if the last durable core
                // record is still pending. It retains the output and backup.
                if let Ok(Some(receipt)) = self.host().receipt(plan_id) {
                    // This specific error is emitted only after verified readback.
                    let verified = receipt.installed_sha256.or(receipt.candidate_sha256);
                    if let Some(digest) = verified {
                        result["details"]["installed_sha256"] = json!(digest);
                    }
                    result["details"]["backup_id"] = json!(receipt.backup_id);
                }
                result["details"]["core_outcome"] = json!("committed_with_warning");
                result["commit_status"] = json!(CommitStatus::CommittedWithWarning.label());
                result["warning"] = json!(warning);
            }
            Err(SaveReadError::CommitUncertain { message }) => {
                if let Ok(Some(receipt)) = self.host().receipt(plan_id) {
                    result["details"]["backup_id"] = json!(receipt.backup_id);
                }
                result["commit_status"] = json!(CommitStatus::Unknown.label());
                result["details"]["core_outcome"] = json!(ReceiptOutcome::Uncertain.label());
                result["warning"] = json!(message);
            }
            Err(error) => {
                self.record_refused_commit(plan_id, &error);
                return Err(HostError::from_save(error));
            }
        }
        self.persist_terminal_receipt(plan_id, &mut result);
        self.receipts.insert(plan_id.to_string(), result.clone());
        self.snapshots.remove(&save_id);
        Ok(result)
    }

    /// Bookkeeping failures must neither demote a completed write nor let
    /// the client mistake a failed ledger update for clean success.
    fn persist_terminal_receipt(&self, plan_id: &str, result: &mut Value) {
        if let Err(error) = self.write_ledger(plan_id, result, LedgerWrite::Terminal) {
            if CommitStatus::of(result) == Some(CommitStatus::Committed) {
                result["commit_status"] = json!(CommitStatus::CommittedWithWarning.label());
            }
            let note = format!("Operation ledger update failed: {}", error.message);
            let warning = match result["warning"].as_str().map(str::trim) {
                Some(existing) if !existing.is_empty() => format!("{existing} {note}"),
                _ => note,
            };
            result["warning"] = json!(warning);
            eprintln!(
                "protected save host: could not persist the terminal receipt for {plan_id}: {}",
                error.message
            );
        }
    }

    /// Close the outer intent of a commit the core refused.
    ///
    /// No core receipt, or a `not_committed` one, means the target never moved,
    /// so the intent written before the core ran must not read as a claimed
    /// write. Any other core state keeps the intent for recovery.
    fn record_refused_commit(&self, plan_id: &str, error: &SaveReadError) {
        let core = match self.host().receipt(plan_id) {
            Ok(None) => None,
            Ok(Some(receipt)) if receipt.outcome == ReceiptOutcome::NotCommitted => Some(receipt),
            Ok(Some(_)) | Err(_) => return,
        };
        let path = self.ledger_dir().join(format!("{plan_id}.json"));
        let Some(mut value) = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        else {
            return;
        };
        if let Some(receipt) = core {
            project_core_receipt(&mut value, &receipt);
        } else {
            value["commit_status"] = json!(CommitStatus::NotCommitted.label());
        }
        value["warning"] = json!(error.to_string());
        if let Err(failure) = self.write_ledger(plan_id, &value, LedgerWrite::Terminal) {
            eprintln!(
                "protected save host: could not close the refused intent for {plan_id}: {}",
                failure.message
            );
        }
    }

    /// Persist one outer ledger record.
    ///
    /// Only a fresh, consumed plan may stage its first intent. Terminal
    /// writes (including recovery) always retain the post-dispatch fence.
    fn write_ledger(
        &self,
        plan_id: &str,
        result: &Value,
        write: LedgerWrite,
    ) -> Result<(), HostError> {
        let terminal = write == LedgerWrite::Terminal;
        let directory = self.ledger_dir();
        std::fs::create_dir_all(&directory).map_err(|error| {
            if terminal {
                HostError::rejected(error.to_string())
            } else {
                pre_intent_refused("Could not create the operation ledger directory")
            }
        })?;
        let path = directory.join(format!("{plan_id}.json"));
        let temporary = path.with_extension("tmp");
        let text = serde_json::to_string(result).map_err(|error| {
            if terminal {
                HostError::rejected(error.to_string())
            } else {
                pre_intent_refused("Could not encode the operation intent")
            }
        })?;
        // Exclusive creation also prevents a pre-existing link at the temporary
        // name from turning a staging failure into an ambiguous public write.
        if write == LedgerWrite::FirstIntent {
            use std::io::Write;
            let mut handle = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temporary)
                .map_err(|_| {
                    pre_intent_refused("Could not create the temporary operation intent")
                })?;
            handle
                .write_all(text.as_bytes())
                .and_then(|()| handle.sync_all())
                .map_err(|_| {
                    pre_intent_refused("Could not write and sync the temporary operation intent")
                })?;
            drop(handle);
            // Never infer non-publication from a rename error or a missing file.
            return std::fs::rename(&temporary, &path)
                .map_err(|error| HostError::rejected(error.to_string()));
        }
        let fault = match self.fault_mode {
            SaveFaultMode::Disabled => None,
            SaveFaultMode::Development => take_ledger_fault(),
        };
        if fault == Some(LedgerFault::Temp) {
            return Err(ledger_fault_error(plan_id, "temp"));
        }
        // The receipt must survive a crash, not just a rename: write, flush to
        // the device, then replace, mirroring `_write_receipt`'s fsync.
        match fault {
            Some(LedgerFault::Write) | Some(LedgerFault::Flush) => {
                std::fs::write(&temporary, text.as_bytes())
                    .map_err(|error| HostError::rejected(error.to_string()))?;
                return Err(ledger_fault_error(
                    plan_id,
                    if fault == Some(LedgerFault::Flush) {
                        "flush"
                    } else {
                        "write"
                    },
                ));
            }
            _ => {
                nioh3_save::transaction::write_durable(&temporary, text.as_bytes())
                    .map_err(HostError::from_save)?;
            }
        }
        if fault == Some(LedgerFault::Rename) {
            return Err(ledger_fault_error(plan_id, "rename"));
        }
        std::fs::rename(&temporary, &path).map_err(|error| HostError::rejected(error.to_string()))
    }

    fn data_directory(&self, action: &str, path: Option<&str>) -> Result<Value, HostError> {
        if action == "inspect" {
            return Ok(json!({
                "data_directory": python_path_string(&self.state_root),
                "restart_required": false,
            }));
        }
        let selected = match action {
            "reset" => self.settings_root.clone(),
            "set" => match path.filter(|value| !value.is_empty()) {
                Some(value) => PathBuf::from(value),
                None => return Err(HostError::rejected("Invalid data directory action")),
            },
            _ => return Err(HostError::rejected("Invalid data directory action")),
        };
        let saved = write_data_root(&selected, &self.settings_root)?;
        Ok(json!({
            "data_directory": python_path_string(&saved),
            "restart_required": true,
        }))
    }
}

impl RoleApplication for SaveApplication {
    fn affix_job(&self, params: Value) -> Result<crate::app::AffixJob, HostError> {
        self.affix_snapshot(params)
    }

    fn role(&self) -> Role {
        Role::Save
    }

    fn context_payload(&self) -> Value {
        self.source.handshake()
    }

    fn direct(&mut self, method: &str, params: &Value) -> Result<Value, HostError> {
        if method == "save.skill_capacity" || self.source.installed().is_some() {
            return self.dispatch(method.trim_start_matches("save."), params.clone());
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
        let started = std::time::Instant::now();
        let result = if operation == "soul_core_search" {
            self.source.authorize_operation(operation)?;
            self.soul_core_search(&params, ctx)
        } else if operation == "grace_search" {
            self.source.authorize_operation(operation)?;
            self.grace_search(&params, ctx.cancel_flag())
        } else if operation == "scroll_completion_plan" {
            self.source.authorize_operation(operation)?;
            crate::scroll_route::plan_json(self.source.generation()?, &params, ctx.cancel_flag())
        } else if operation == "loadout_detail" {
            self.source.authorize_operation(operation)?;
            self.loadout(operation, &params, Some(ctx.cancel_flag()))
        } else {
            self.dispatch(operation, params)
        };
        if host_timing_enabled() {
            // Diagnostic only, off unless the operator asks for it. The gate
            // reads these lines from stderr to separate real per-operation cost
            // from client-side round-trip time.
            eprintln!(
                "host-timing\t{operation}\t{}",
                started.elapsed().as_micros()
            );
        }
        result
    }

    fn shutdown(&mut self) -> Result<Value, HostError> {
        Ok(json!({"safe_to_shutdown": true}))
    }
}

impl SaveApplication {
    /// One dispatched save operation, timed by [`RoleApplication::run`].
    fn dispatch(&mut self, operation: &str, params: Value) -> Result<Value, HostError> {
        self.source.authorize_operation(operation)?;
        match operation {
            "equipment_rules"
            | "equipment_selection"
            | "equipment_definitions"
            | "equipment_seeds"
            | "equipment_grace_seeds"
            | "effect_values"
                if self.source.installed().is_some() =>
            {
                crate::pc30001::query(&self.data_root, operation, &params)
            }
            "scroll_completion_predict" if self.source.installed().is_some() => {
                crate::scroll_completion::prediction_json(
                    &self.data_root,
                    self.source.generation()?,
                    &params,
                )
            }
            "register" => {
                let path = param_str(&params, "path")?;
                self.register(&path)
            }
            "discover" => Ok(self.discover()),
            "loadout_index"
            | "loadout_detail"
            | "loadout_review"
            | "prepare_loadout_items"
            | "prepare_loadout_preset"
            | "prepare_loadout_equip" => self.loadout(operation, &params, None),
            "inventory" => self.inventory(&param_str(&params, "save_id")?),
            "character" => self.character(&param_str(&params, "save_id")?),
            "equipment_collection" | "equipment_batch_review" | "prepare_equipment_batch" => {
                self.equipment_batch(operation, &params)
            }
            "equipment_unlock_preview" => self.equipment_unlock_preview(&params),
            "prepare_equipment_unlock_all" => self.prepare_equipment_unlock(&params),
            "skill_capacity" => self.skill_capacity(&param_str(&params, "save_id")?),
            "prepare_character_edit" => self.prepare_character_edit(&params),
            "shura_jade_snapshot" => self.shura_jade_snapshot(&param_str(&params, "save_id")?),
            "shura_jade_prepare" => self.shura_jade_prepare(&params),
            "audit_scrolls" => self.audit_scrolls(
                &param_str(&params, "save_id")?,
                &param_str(&params, "snapshot_id")?,
            ),
            "template" => {
                let playthrough = param_u64(&params, "playthrough")? as u8;
                self.template(
                    &param_str(&params, "save_id")?,
                    &param_str(&params, "snapshot_id")?,
                    playthrough,
                )
            }
            "prepare_edit" => {
                let edits = params.get("edits").cloned().unwrap_or(Value::Null);
                self.prepare_edit(
                    &param_str(&params, "save_id")?,
                    &param_str(&params, "snapshot_id")?,
                    &edits,
                )
            }
            "prepare_delete" => {
                let slots = params.get("slots").cloned().unwrap_or(Value::Null);
                self.prepare_delete(
                    &param_str(&params, "save_id")?,
                    &param_str(&params, "snapshot_id")?,
                    &slots,
                )
            }
            "prepare_install" => {
                let candidate = params
                    .get("candidate")
                    .cloned()
                    .ok_or_else(HostError::invalid_request)?;
                self.prepare_install(
                    &param_str(&params, "save_id")?,
                    &param_str(&params, "snapshot_id")?,
                    &candidate,
                    param_u64(&params, "recommended_level")? as u16,
                    param_u64(&params, "transfer_count")? as u32,
                )
            }
            "prepare_install_many" => {
                let candidates = params
                    .get("candidates")
                    .cloned()
                    .ok_or_else(HostError::invalid_request)?;
                self.prepare_install_many(
                    &param_str(&params, "save_id")?,
                    &param_str(&params, "snapshot_id")?,
                    &candidates,
                    param_u64(&params, "recommended_level")? as u16,
                    param_u64(&params, "transfer_count")? as u32,
                )
            }
            "prepare_resign" => self.prepare_resign(
                &param_str(&params, "save_id")?,
                &param_str(&params, "snapshot_id")?,
                &param_str(&params, "source_path")?,
            ),
            "prepare_restore" => {
                let backup_id = param_str(&params, "backup_id")?;
                self.prepare_restore(
                    &param_str(&params, "save_id")?,
                    &param_str(&params, "snapshot_id")?,
                    &backup_id,
                )
            }
            "auxiliary_preview" => {
                let seed = param_u64(&params, "seed")? as u32;
                let playthrough = param_u64(&params, "playthrough")? as u8;
                self.auxiliary_preview(seed, playthrough)
            }
            "cached_grace" => {
                let playthrough = param_u64(&params, "playthrough")? as u8;
                let rarity = param_u64(&params, "rarity")? as u8;
                self.cached_grace(
                    &param_str(&params, "save_id")?,
                    &param_str(&params, "snapshot_id")?,
                    playthrough,
                    rarity,
                )
            }
            "materialize_live_many" => {
                let candidates = params
                    .get("candidates")
                    .cloned()
                    .ok_or_else(HostError::invalid_request)?;
                self.materialize_live_many(
                    &param_str(&params, "save_id")?,
                    &param_str(&params, "snapshot_id")?,
                    &candidates,
                    param_u64(&params, "recommended_level")? as u16,
                    param_u64(&params, "transfer_count")? as u32,
                )
            }
            "backups" => self.backups(&param_str(&params, "save_id")?),
            "live_add_source" => self.live_add_source(
                &param_str(&params, "save_id")?,
                &param_str(&params, "snapshot_id")?,
            ),
            "count_edit_source" => self.count_edit_source(
                &param_str(&params, "save_id")?,
                &param_str(&params, "snapshot_id")?,
                param_u64(&params, "slot_index")? as usize,
            ),
            "recycle_backups" => {
                let ids = params.get("backup_ids").cloned().unwrap_or(Value::Null);
                self.recycle_backups(&param_str(&params, "save_id")?, &ids)
            }
            "discard" => {
                let plan_id = param_str(&params, "plan_id")?;
                Ok(self.discard(&plan_id))
            }
            "commit" => {
                let plan_id = param_str(&params, "plan_id")?;
                self.commit(&plan_id)
            }
            "operation" => {
                let plan_id = param_str(&params, "plan_id")?;
                let acknowledge = params
                    .get("acknowledge")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.operation(&plan_id, acknowledge)
            }
            "operations" => self.operations(&param_str(&params, "save_id")?),
            "data_directory" => {
                let action = param_str(&params, "action")?;
                let path = params
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.data_directory(&action, path.as_deref())
            }
            "backup_location" => {
                // The shipped host's public backup root, so the UI and any
                // pre-migration bundles agree on one directory.
                let directory = self.backup_root();
                std::fs::create_dir_all(&directory)
                    .map_err(|error| HostError::rejected(error.to_string()))?;
                Ok(json!({"backup_directory": python_path_string(&directory)}))
            }
            other => Err(HostError::rejected(format!(
                "OPERATION_REJECTED: the protected save host does not serve {other}"
            ))),
        }
    }
}

/// One occupied item record for the character page.
pub(crate) fn item_json(
    container: ItemContainer,
    slot_index: usize,
    record: &[u8],
    data_root: &Path,
    installed: Option<&crate::pc30001::Equipment>,
) -> Value {
    let bounds = crate::item_kinds::quantity_bounds(data_root, installed, container, record);
    json!({
        "container": container.label(),
        "slot_index": slot_index,
        "item_id": u16::from_le_bytes([record[0], record[1]]),
        "quantity": item_quantity(record),
        "limit": item_quantity_limit(record, bounds),
        "record_sha256": format!("{:x}", Sha256::digest(record)),
    })
}

/// Every occupied held and stored item, or `null` when an array header does
/// not match the expected layout.
fn save_items_json(
    plain: &[u8],
    data_root: &Path,
    installed: Option<&crate::pc30001::Equipment>,
) -> Value {
    let mut items = Vec::new();
    for container in ItemContainer::ALL {
        let Ok(region) = item_region(plain, container) else {
            return Value::Null;
        };
        for (slot_index, record) in region.as_chunks::<ITEM_RECORD_BYTES>().0.iter().enumerate() {
            if !equipment_slot_is_empty(record) {
                items.push(item_json(
                    container, slot_index, record, data_root, installed,
                ));
            }
        }
    }
    Value::Array(items)
}

pub(crate) fn equipment_json_for(
    slot_index: usize,
    fields: &EquipmentFields,
    type_class: Option<u32>,
    pc3: bool,
) -> Value {
    let effects: Vec<Value> = fields
        .effects
        .iter()
        .enumerate()
        .map(|(index, (effect_id, value))| {
            let mut effect = json!({
                "index": index,
                "effect_id": effect_id,
                "value": value,
                "star": fields.stars.get(index).copied().unwrap_or(false),
            });
            if fields.familiarity_slots.get(index) == Some(&true) {
                effect["familiarity_applied"] = json!(true);
            }
            if fields.skill_slots.get(index) == Some(&true) {
                effect["skill_slot"] = json!(true);
            }
            effect
        })
        .collect();
    let mut value = json!({
        "slot_index": slot_index,
        "item_id": fields.item_id,
        "appearance_id": fields.appearance_id,
        "quantity": fields.quantity,
        "level": fields.level,
        "level_before_forge": fields.level_before_forge,
        "plus": fields.plus,
        "familiarity": fields.familiarity,
        "inventory_key": fields.inventory_key,
        "seed": fields.seed,
        "rarity": fields.rarity,
        "hell": fields.hell,
        "hell_skill": fields.hell_skill,
        "worn": fields.worn,
        "locked": fields.locked,
        "favorite": fields.favorite,
        "type_class": type_class,
        "effects": effects,
    });
    if pc3 {
        value["enhanced_skill"] = json!(fields.enhanced_skill);
        value["set_bonus_plus"] = json!(fields.set_bonus_plus);
    }
    value
}

fn effects_json(record: &[u8; RECORD_BYTES]) -> Result<Vec<Value>, HostError> {
    Ok(read_local_effect_slots(record)
        .map_err(HostError::from_save)?
        .into_iter()
        .map(effect_json)
        .collect())
}

fn effect_json(effect: LocalEffectSlot) -> Value {
    json!({
        "slot_index": effect.slot_index,
        "effect_id": effect.effect_id,
        "value": effect.value,
        "prefix": effect.prefix,
        "metadata": effect.metadata,
        "tail_0": effect.tail_0,
        "tail_1": effect.tail_1,
    })
}

fn audit_context_value(payload: &Value, key: &str) -> Value {
    payload.get(key).cloned().unwrap_or(Value::Null)
}

fn audit_context_payload(context: &EngineContext) -> Value {
    let payload = context.to_payload();
    json!({
        "product_version": audit_context_value(&payload, "product_version"),
        "game_profile": audit_context_value(&payload, "game_profile"),
        "game_file_version": audit_context_value(&payload, "game_file_version"),
        "versioned_resource_dir": audit_context_value(&payload, "versioned_resource_dir"),
        "bundle_digest": audit_context_value(&payload, "bundle_digest"),
        "versioned_digest": audit_context_value(&payload, "versioned_digest"),
        "resources_digest": audit_context_value(&payload, "resources_digest"),
        "algorithm_version": audit_context_value(&payload, "algorithm_version"),
        "policy_version": audit_context_value(&payload, "policy_version"),
        "context_digest": audit_context_value(&payload, "context_digest"),
        "legacy_context_digest": audit_context_value(&payload, "legacy_context_digest"),
        "production_authority": audit_context_value(&payload, "production_authority"),
        "seed_accelerator_abi": audit_context_value(&payload, "seed_accelerator_abi"),
        "seed_accelerator_build_id": audit_context_value(&payload, "seed_accelerator_build_id"),
    })
}

fn audit_context_reason(context: &EngineContext) -> Option<&'static str> {
    match context {
        EngineContext::Production(context)
            if matches!(
                context.game_file_version,
                GameFileVersion(2, 0, 2, 0)
                    | GameFileVersion(3, 0, 1, 0)
                    | GameFileVersion(3, 0, 2, 0)
                    | GameFileVersion(3, 1, 1, 0)
            ) =>
        {
            None
        }
        EngineContext::Production(_) => Some("unsupported_game_file_version"),
        EngineContext::LegacyTest(_) => Some("context_not_production"),
    }
}

fn audit_projection(record: &ScrollRecordBytes, playthrough: u8) -> Result<Value, String> {
    let effects = read_local_effect_slots(record.as_bytes())
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|effect| {
            json!({
                "slot_index": effect.slot_index,
                "prefix": effect.prefix,
                "effect_id": effect.effect_id,
                "value": effect.value,
                "metadata": effect.metadata,
                "tail_0": effect.tail_0,
                "tail_1": effect.tail_1,
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "record_type": record.record_type(),
        "playthrough": playthrough,
        "seed": record.displayed_seed(),
        "level": record.level(),
        "rarity": record.rarity(),
        "effects": effects,
    }))
}

fn audit_record_mismatches(observed: &Value, expected: &Value) -> Vec<String> {
    let mut mismatches = Vec::new();
    for field in ["record_type", "playthrough", "seed", "level", "rarity"] {
        if observed.get(field) != expected.get(field) {
            mismatches.push(field.to_string());
        }
    }
    let observed_effects = observed.get("effects").and_then(Value::as_array);
    let expected_effects = expected.get("effects").and_then(Value::as_array);
    match (observed_effects, expected_effects) {
        (Some(observed), Some(expected)) => {
            for index in 0..observed.len().max(expected.len()) {
                if observed.get(index) != expected.get(index) {
                    mismatches.push(format!("effects[{index}]"));
                }
            }
        }
        _ => mismatches.push("effects".to_string()),
    }
    mismatches
}

fn audit_phase_result(phase: &str, observed: &Value, expected: &Value) -> Value {
    let mismatches = audit_record_mismatches(observed, expected);
    json!({
        "phase": phase,
        "matched": mismatches.is_empty(),
        "expected_projection": expected,
        "mismatches": mismatches,
    })
}

fn audit_replay(
    entry: &ScrollInventoryEntry,
    resources: &MaterializationResources,
    observed: &Value,
) -> Result<Vec<Value>, String> {
    let template = entry.record();
    let seed = entry.seed();
    let level = template.level();
    let recommended_level = template.recommended_level();
    let generation_serial = entry.generation_serial();
    let transfer_count = entry.transfer_count();
    let grace_map = resources
        .effect
        .grace_maps
        .first()
        .ok_or_else(|| "v2.02 R4 grace map is unavailable".to_string())?;
    match entry.rarity() {
        3 => {
            let (record, _) = materialize_ng3_certified_record(
                &resources.index,
                grace_map,
                template,
                3,
                seed,
                level,
                recommended_level,
                generation_serial,
                transfer_count,
            )
            .map_err(|error| format!("{error:?}"))?;
            let expected = audit_projection(&record, 3)?;
            Ok(vec![audit_phase_result("R3", observed, &expected)])
        }
        4 => {
            let (stage_record, _) = materialize_ng3_rarity4_stage_one_record(
                &resources.index,
                grace_map,
                template,
                seed,
                level,
                recommended_level,
                generation_serial,
                transfer_count,
            )
            .map_err(|error| format!("{error:?}"))?;
            let (final_record, _) = materialize_ng3_certified_record(
                &resources.index,
                grace_map,
                template,
                4,
                seed,
                level,
                recommended_level,
                generation_serial,
                transfer_count,
            )
            .map_err(|error| error.to_string())?;
            let stage = audit_projection(&stage_record, 3)?;
            let final_projection = audit_projection(&final_record, 3)?;
            Ok(vec![
                audit_phase_result("stage_one", observed, &stage),
                audit_phase_result("final", observed, &final_projection),
            ])
        }
        _ => Err("unsupported rarity for replay".to_string()),
    }
}

enum AuditReplay<'a> {
    Generation(&'a MaterializationResources),
    Installed(&'a mut pc30001::Installed),
    Unavailable(&'static str),
}

fn audit_entry(
    entry: &ScrollInventoryEntry,
    source: &mut AuditReplay<'_>,
) -> Result<Value, HostError> {
    let record = entry.record();
    let record_type = entry.record_type();
    let playthrough = entry.playthrough();
    let observed_projection = playthrough
        .map(|value| audit_projection(record, value))
        .transpose()
        .map_err(|error| HostError::rejected(format!("audit projection failed: {error}")))?;
    let mut reasons = vec!["normal_input_domain_unproven".to_string()];
    if let AuditReplay::Unavailable(reason) = source {
        reasons.push(reason.to_string());
    }
    let replay = if let AuditReplay::Installed(pc) = source {
        observed_projection
            .as_ref()
            .map(|observed| pc.audit_replay(entry, observed))
    } else if record_type != nioh3_domain::sequence::NG3_RECORD_TYPE {
        reasons.push("unsupported_record_type".to_string());
        None
    } else if playthrough != Some(nioh3_domain::sequence::NG3_PLAYTHROUGH) {
        reasons.push("unsupported_playthrough".to_string());
        None
    } else if !matches!(entry.rarity(), 3 | 4) {
        reasons.push("unsupported_rarity".to_string());
        None
    } else if let AuditReplay::Generation(resources) = source {
        observed_projection
            .as_ref()
            .map(|observed| audit_replay(entry, resources, observed))
    } else {
        None
    };
    let attempted = replay.is_some();
    let phase_results = match replay {
        Some(Ok(phases)) => phases,
        Some(Err(error)) => {
            reasons.push(format!("replay_error:{error}"));
            Vec::new()
        }
        None => Vec::new(),
    };
    let matched_phase = phase_results.iter().find_map(|phase| {
        (phase["matched"] == Value::Bool(true))
            .then(|| phase["phase"].as_str().unwrap_or_default().to_string())
    });
    let matched = matched_phase.is_some();
    if attempted {
        if matched {
            reasons.push("replay_match".to_string());
        } else if !reasons
            .iter()
            .any(|reason| reason.starts_with("replay_error:"))
        {
            reasons.push("replay_mismatch".to_string());
        }
    }
    let observed_projection = observed_projection.unwrap_or(Value::Null);
    let record_sha256 = format!("{:x}", Sha256::digest(record.as_bytes()));
    Ok(json!({
        "slot_index": entry.slot_index,
        "record_offset": entry.record_offset,
        "record_sha256": record_sha256,
        "record_type": record_type,
        "playthrough": playthrough,
        "seed": entry.seed(),
        "level": record.level(),
        "rarity": entry.rarity(),
        "coverage_scope": AUDIT_COVERAGE_SCOPE,
        "status": AUDIT_STATUS_INSUFFICIENT,
        "reasons": reasons,
        "replay_evidence": {
            "attempted": attempted,
            "matched": matched,
            "matched_phase": matched_phase,
            "compared_fields": AUDIT_COMPARED_FIELDS,
            "ignored_fields": AUDIT_IGNORED_FIELDS,
            "observed_projection": observed_projection,
            "phase_results": phase_results,
        },
    }))
}

fn install_record(
    candidate: &Value,
    recommended_level: u16,
    transfer_count: u32,
) -> Result<([u8; RECORD_BYTES], Value), HostError> {
    install_record_from(candidate, candidate, recommended_level, transfer_count)
}

/// One installation record plus the preview the UI receives.
///
/// `identity` is the payload the caller sent — the shipped host echoes its
/// `candidate_id`, seed, rarity, playthrough and level in the preview even when
/// the record itself came from a materialization — while `record_source` is the
/// payload whose `installation_record_hex`/`record_hex` is installed.
fn install_record_from(
    identity: &Value,
    record_source: &Value,
    recommended_level: u16,
    transfer_count: u32,
) -> Result<([u8; RECORD_BYTES], Value), HostError> {
    let stage = record_source
        .get("record_stage")
        .and_then(Value::as_str)
        .ok_or_else(HostError::invalid_request)?;
    if stage == "effect_sequence_only" {
        return Err(HostError::rejected(
            "当前候选只包含离线词条序列，而且该周目/稀有度尚未通过完整记录原生一致性门禁，\
暂不允许写入。",
        ));
    }
    if stage == "native_stage_one" && record_source.get("rarity").and_then(Value::as_u64) == Some(4)
    {
        return Err(HostError::rejected(
            "当前候选仍是原生中间态，包含尚未完成最终解析的结果码，拒绝写入。",
        ));
    }
    let selected = record_source
        .get("installation_record_hex")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| record_source.get("record_hex").and_then(Value::as_str))
        .ok_or_else(HostError::invalid_request)?;
    let bytes = unhex(selected)?;
    let record: [u8; RECORD_BYTES] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| HostError::rejected("Candidate record length is invalid"))?;
    if u16::from_le_bytes([record[0x10], record[0x11]]) != recommended_level {
        return Err(HostError::rejected(
            "Recommended level differs from the native candidate; regenerate before installation",
        ));
    }
    // `models.ScrollCandidate.custom_only`: an early-playthrough rarity-4 scroll
    // is a custom-only identity, and the shipped install preview publishes the
    // flag for the UI.
    let playthrough = identity.get("playthrough").and_then(Value::as_u64);
    let custom_only = matches!(playthrough, Some(1) | Some(2))
        && identity.get("rarity").and_then(Value::as_u64) == Some(4);
    let preview = json!({
        "candidate_id": identity.get("candidate_id").cloned().unwrap_or(Value::Null),
        "seed": identity.get("seed").cloned().unwrap_or(Value::Null),
        "rarity": identity.get("rarity").cloned().unwrap_or(Value::Null),
        "playthrough": playthrough.map_or(Value::Null, |value| json!(value)),
        "level": identity.get("level").cloned().unwrap_or(Value::Null),
        "recommended_level": recommended_level,
        "transfer_count": transfer_count,
        "installation_sha256": sha256_bytes(&record),
        "custom_only": custom_only,
    });
    Ok((record, preview))
}

/// One scroll record with an editor edit (`header`, `effects`) applied.
///
/// The editor always sends the whole header. When every field equals the
/// stored record the header is untouched, so its bytes - including the
/// `+0x08`/`+0x12`/`+0x31` mirrors - stay exactly as stored instead of being
/// re-normalized by an effect-only edit. The save edit and the live edit
/// share it, so both write the same bytes for the same request.
pub(crate) fn scroll_record_edit(
    original: &[u8; RECORD_BYTES],
    edit: &Value,
) -> Result<[u8; RECORD_BYTES], HostError> {
    let header = header_patch(edit)?;
    let patch = if header_json(&header) == local_header(original)? {
        *original
    } else {
        patch_local_scroll_header(original, &header).map_err(HostError::from_save)?
    };
    let effects = effect_patches(edit)?;
    let mut record = if effects.is_empty() {
        patch
    } else {
        patch_local_scroll_record(&patch, &effects).map_err(HostError::from_save)?
    };
    // Optional protection / favourite marks: only those flag bits change.
    let mark = |name: &str| -> Result<Option<bool>, HostError> {
        match edit.get("marks").and_then(|marks| marks.get(name)) {
            None => Ok(None),
            Some(value) => value
                .as_bool()
                .map(Some)
                .ok_or_else(HostError::invalid_request),
        }
    };
    nioh3_save::layout::set_record_marks(&mut record, mark("locked")?, mark("favorite")?)
        .ok_or_else(HostError::invalid_request)?;
    Ok(record)
}

pub(crate) fn header_patch(edit: &Value) -> Result<HeaderPatch, HostError> {
    let header = edit.get("header").ok_or_else(HostError::invalid_request)?;
    let field = |name: &str| -> Result<u64, HostError> {
        header
            .get(name)
            .and_then(Value::as_u64)
            .ok_or_else(HostError::invalid_request)
    };
    Ok(HeaderPatch {
        playthrough: field("playthrough")? as u8,
        level: field("level")? as u16,
        recommended_level: field("recommended_level")? as u16,
        seed: field("seed")? as u32,
        rarity: field("rarity")? as u8,
        transfer_count: field("transfer_count")? as u32,
    })
}

pub(crate) fn header_json(header: &HeaderPatch) -> Value {
    json!({
        "playthrough": header.playthrough,
        "level": header.level,
        "recommended_level": header.recommended_level,
        "seed": header.seed,
        "rarity": header.rarity,
        "transfer_count": header.transfer_count,
    })
}

pub(crate) fn effect_patches(edit: &Value) -> Result<Vec<EffectPatch>, HostError> {
    let Some(effects) = edit.get("effects").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut patches = Vec::new();
    for effect in effects {
        let field = |name: &str| effect.get(name).and_then(Value::as_u64).map(|v| v as u32);
        patches.push(EffectPatch {
            slot_index: effect
                .get("slot_index")
                .and_then(Value::as_u64)
                .ok_or_else(HostError::invalid_request)? as usize,
            prefix: field("prefix"),
            effect_id: field("effect_id"),
            value: field("value"),
            metadata: field("metadata"),
            tail_0: field("tail_0"),
            tail_1: field("tail_1"),
        });
    }
    Ok(patches)
}

pub(crate) fn local_header(record: &[u8; RECORD_BYTES]) -> Result<Value, HostError> {
    let record_type = u16::from_le_bytes([record[0], record[1]]);
    let playthrough = nioh3_save::transform::playthrough_of(record_type)
        .ok_or_else(|| HostError::rejected("record is not a mapped scroll"))?;
    Ok(json!({
        "playthrough": playthrough,
        "level": u16::from_le_bytes([record[0x06], record[0x07]]),
        "recommended_level": u16::from_le_bytes([record[0x10], record[0x11]]),
        "seed": u32::from_le_bytes([record[0x20], record[0x21], record[0x22], record[0x23]]),
        "rarity": record[0x30],
        "transfer_count": u32::from_le_bytes([
            record[0xDC], record[0xDD], record[0xDE], record[0xDF],
        ]),
    }))
}

fn param_str(params: &Value, name: &str) -> Result<String, HostError> {
    params
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(HostError::invalid_request)
}

/// Whether per-operation host timing is printed to stderr.
///
/// Diagnostic only, and off unless `NIOH3_SAVE_HOST_TIMING=1`. The acceptance
/// gate turns it on to attribute time *inside* the host instead of inferring it
/// from client round trips.
fn host_timing_enabled() -> bool {
    std::env::var("NIOH3_SAVE_HOST_TIMING")
        .map(|value| value.trim() == "1")
        .unwrap_or(false)
}

/// The save-core fault point one process should inject, if any.
///
/// Acceptance and diagnosis drive the save-core fault gate from outside the
/// process, using the environment of an explicitly acknowledged development
/// launch. Ordinary launches ignore fault selectors.
fn host_fault_point() -> Option<nioh3_save::transaction::FaultPoint> {
    let value = std::env::var("NIOH3_SAVE_HOST_FAULT").ok()?;
    nioh3_save::transaction::FaultPoint::ALL
        .into_iter()
        .find(|point| point.label() == value.trim())
}

/// One armed fault set for an externally selected point.
fn fault_set_for(
    point: nioh3_save::transaction::FaultPoint,
) -> nioh3_save::transaction::TransactionFaults {
    let faults = nioh3_save::transaction::TransactionFaults::default();
    faults.arm(point);
    faults
}

/// The same projection serves live commits, interrupted outer intents and
/// subsequent settlement. A pending digest is an intention, not proof.
fn project_core_receipt(value: &mut Value, receipt: &OperationReceipt) -> CommitStatus {
    let status = commit_word(receipt.outcome);
    let proof = receipt.settlement_proof();
    value["commit_status"] = json!(status.label());
    value["warning"] = match receipt.message.as_deref().map(str::trim) {
        Some(message) if !message.is_empty() && proof.is_none() => json!(message),
        _ if status == CommitStatus::Unknown => json!(STALE_INTENT_WARNING),
        _ => Value::Null,
    };
    if let Some(details) = value.get_mut("details").and_then(Value::as_object_mut) {
        details.insert("core_outcome".to_owned(), json!(receipt.outcome.label()));
        details.remove("resolution");
        details.remove("resolution_message");
        details.remove("installed_sha256");
        if let (CommitStatus::Committed, Some(installed)) = (status, &receipt.installed_sha256) {
            details.insert("installed_sha256".to_owned(), json!(installed));
        }
        if let Some(backup) = &receipt.backup_id {
            details.insert("backup_id".to_owned(), json!(backup));
        } else {
            details.remove("backup_id");
        }
        if let Some(message) = proof {
            details.insert("resolution".to_owned(), json!("proven"));
            details.insert("resolution_message".to_owned(), json!(message));
        } else if status == CommitStatus::Acknowledged {
            details.insert("resolution".to_owned(), json!("acknowledged"));
        }
    }
    status
}

/// The published word for one save-core outcome.
fn commit_word(outcome: ReceiptOutcome) -> CommitStatus {
    match outcome {
        ReceiptOutcome::Committed => CommitStatus::Committed,
        ReceiptOutcome::NotCommitted => CommitStatus::NotCommitted,
        ReceiptOutcome::Acknowledged => CommitStatus::Acknowledged,
        ReceiptOutcome::Pending | ReceiptOutcome::Uncertain | ReceiptOutcome::Discarded => {
            CommitStatus::Unknown
        }
    }
}

/// One stage of the outer ledger write the RW02 gate can fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LedgerFault {
    /// Fail before the staged record exists.
    Temp,
    /// Fail after the staged record was created without a device flush.
    Write,
    /// Fail after the staged bytes were written, before the device flush.
    Flush,
    /// Fail after the staged record is durable, before the replacement.
    Rename,
}

/// Whether the outer-ledger fault gate already fired in this process.
static LEDGER_FAULT_FIRED: AtomicBool = AtomicBool::new(false);

/// The outer-ledger fault one process should inject, if any.
///
/// `NIOH3_SAVE_LEDGER_FAULT` names one stage (`temp`, `write`, `flush`,
/// `rename`) of the *terminal* ledger write. It travels in the environment like
/// `NIOH3_SAVE_HOST_FAULT`, is unset in every ordinary run, and fires at most
/// once so a restart in the same test is fault-free.
fn take_ledger_fault() -> Option<LedgerFault> {
    let value = std::env::var("NIOH3_SAVE_LEDGER_FAULT").ok()?;
    let fault = match value.trim() {
        "temp" => LedgerFault::Temp,
        "write" => LedgerFault::Write,
        "flush" => LedgerFault::Flush,
        "rename" => LedgerFault::Rename,
        _ => return None,
    };
    (!LEDGER_FAULT_FIRED.swap(true, Ordering::SeqCst)).then_some(fault)
}

/// The refusal the RW02 gate returns for one injected ledger stage.
fn ledger_fault_error(plan_id: &str, stage: &str) -> HostError {
    HostError::rejected(format!(
        "injected outer-ledger fault at {stage} for operation {plan_id}"
    ))
}

fn param_u64(params: &Value, name: &str) -> Result<u64, HostError> {
    params
        .get(name)
        .and_then(Value::as_u64)
        .ok_or_else(HostError::invalid_request)
}

/// One transferred candidate, mirroring `models.ScrollCandidate`'s fields.
struct TransferredCandidate {
    seed: u32,
    playthrough: Option<u8>,
    rarity: u8,
    stage: &'static str,
    record: Vec<u8>,
    installation_record: Option<Vec<u8>>,
    effects: Vec<TransferredEffect>,
}

/// One transferred effect, in the wire order `models.ScrollEffect` uses.
struct TransferredEffect {
    slot: u32,
    effect_id: u32,
    value: i64,
    metadata: u32,
    prefix: u32,
    tail_0: u32,
    tail_1: u32,
    roll_percent: Option<i64>,
}

fn transferred_effects(payload: &Value) -> Result<Vec<TransferredEffect>, HostError> {
    let identity_error =
        || HostError::rejected("Candidate identity does not match the transferred payload");
    let mut effects = Vec::new();
    for item in payload
        .get("effects")
        .and_then(Value::as_array)
        .ok_or_else(identity_error)?
    {
        let field = |key: &str| -> Result<u32, HostError> {
            item.get(key)
                .and_then(Value::as_u64)
                .map(|value| value as u32)
                .ok_or_else(identity_error)
        };
        effects.push(TransferredEffect {
            slot: field("slot")?,
            effect_id: field("effect_id")?,
            value: item
                .get("value")
                .and_then(Value::as_i64)
                .ok_or_else(identity_error)?,
            metadata: field("metadata")?,
            prefix: field("prefix")?,
            tail_0: field("tail_0")?,
            tail_1: field("tail_1")?,
            roll_percent: item.get("roll_percent").and_then(Value::as_i64),
        });
    }
    Ok(effects)
}

/// `candidate_transfer.import_candidate`.
fn import_candidate(
    payload: &Value,
    context_digest: &str,
) -> Result<TransferredCandidate, HostError> {
    let identity_error =
        || HostError::rejected("Candidate identity does not match the transferred payload");
    if payload.get("context_digest").and_then(Value::as_str) != Some(context_digest) {
        return Err(HostError::rejected(
            "Candidate generation context has changed",
        ));
    }
    let text = |key: &str| -> Result<String, HostError> {
        payload
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(identity_error)
    };
    let number = |key: &str| -> Result<u64, HostError> {
        payload
            .get(key)
            .and_then(Value::as_u64)
            .ok_or_else(identity_error)
    };
    let stage = match text("record_stage")?.as_str() {
        STAGE_FINAL_RECORD => STAGE_FINAL_RECORD,
        STAGE_NATIVE_STAGE_ONE => STAGE_NATIVE_STAGE_ONE,
        STAGE_EFFECT_SEQUENCE_ONLY => STAGE_EFFECT_SEQUENCE_ONLY,
        _ => return Err(identity_error()),
    };
    let record = unhex(&text("record_hex")?).map_err(|_| identity_error())?;
    let installation_record = match payload
        .get("installation_record_hex")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    {
        Some(value) => Some(unhex(value).map_err(|_| identity_error())?),
        None => None,
    };
    let effects = transferred_effects(payload)?;
    let candidate = TransferredCandidate {
        seed: number("seed")? as u32,
        playthrough: payload
            .get("playthrough")
            .and_then(Value::as_u64)
            .map(|value| value as u8),
        rarity: number("rarity")? as u8,
        stage,
        record,
        installation_record,
        effects,
    };
    if candidate_identity(
        context_digest,
        candidate.seed,
        candidate.playthrough,
        candidate.rarity,
        candidate.stage,
        &candidate.record,
        candidate.installation_record.as_deref(),
        &candidate.effects,
    ) != text("candidate_id")?
    {
        return Err(identity_error());
    }
    Ok(candidate)
}

/// `models.ScrollCandidate.can_materialize_for_install`.
///
/// Playthroughs 1 and 2 join NG3: their offline generation matches the native
/// generator byte for byte (`docs/knowledge/V082_NG12_OFFLINE_PARITY_20260927.md`).
fn can_materialize_for_install(candidate: &TransferredCandidate) -> bool {
    candidate.stage == STAGE_EFFECT_SEQUENCE_ONLY
        && matches!(candidate.playthrough, Some(1..=3))
        && matches!(candidate.rarity, 3..=5)
}

/// The `OperationCommand.INSTALL_GENERATED` policy decision.
///
/// `OperationPolicy.evaluate` refuses with `CANDIDATE_NOT_INSTALLABLE`, so a
/// refused candidate is a coded job failure carrying `install_blocker`'s text
/// verbatim.
fn require_installable(candidate: &TransferredCandidate) -> Result<(), HostError> {
    if let Some(blocker) = install_blocker(candidate) {
        return Err(HostError::coded("CANDIDATE_NOT_INSTALLABLE", blocker));
    }
    Ok(())
}

/// Exact port of `models.ScrollCandidate.install_blocker`.
fn install_blocker(candidate: &TransferredCandidate) -> Option<String> {
    if matches!(candidate.playthrough, Some(4) | Some(5)) {
        return Some("四、五周目候选仅供研究预览，禁止通过生成候选安装写入存档。".to_string());
    }
    if let Some(installation) = &candidate.installation_record {
        if installation.len() != RECORD_BYTES {
            return Some("候选携带的待揭露记录长度无效，拒绝写入。".to_string());
        }
        let installed_seed = u32::from_le_bytes([
            installation[0x20],
            installation[0x21],
            installation[0x22],
            installation[0x23],
        ]);
        if installed_seed != candidate.seed {
            return Some("候选预览与待揭露记录的 Seed 不一致，拒绝写入。".to_string());
        }
        if installation[0x30] != candidate.rarity {
            return Some("候选预览与待揭露记录的稀有度不一致，拒绝写入。".to_string());
        }
        if !candidate.record.is_empty() && installation[..2] != candidate.record[..2] {
            return Some("候选预览与待揭露记录的绘卷类型不一致，拒绝写入。".to_string());
        }
    }
    if candidate.stage == STAGE_EFFECT_SEQUENCE_ONLY {
        if can_materialize_for_install(candidate) {
            return None;
        }
        return Some(EFFECT_SEQUENCE_REFUSAL.to_string());
    }
    if candidate.stage == STAGE_NATIVE_STAGE_ONE && candidate.rarity == 4 {
        // Fail closed: the observed resolution list is incomplete by
        // definition, so a rarity-4 native stage-one record always carries an
        // unresolved terminal slot.
        return Some(
            "当前候选仍是原生中间态，包含尚未完成最终解析的结果码，拒绝写入。".to_string(),
        );
    }
    if candidate.stage == STAGE_NATIVE_STAGE_ONE && candidate.rarity < 4 {
        return Some("当前低稀有度原生候选尚未通过最终记录一致性验证，暂不允许写入。".to_string());
    }
    None
}

/// `savegame.read_local_scroll_header`'s guards plus its recommended level.
fn record_recommended_level(record: &[u8]) -> Result<u16, HostError> {
    if record.len() != RECORD_BYTES {
        return Err(HostError::rejected("record must be exactly 0xE8 bytes"));
    }
    let record_type = u16::from_le_bytes([record[0], record[1]]);
    if nioh3_save::transform::playthrough_of(record_type).is_none() {
        return Err(HostError::rejected(format!(
            "record type 0x{record_type:04X} is not a mapped scroll"
        )));
    }
    Ok(u16::from_le_bytes([record[0x10], record[0x11]]))
}

/// The shipped non-materializing branch's recommended-level refusal.
fn recommended_level_guard(record: &[u8], recommended_level: u16) -> Result<(), HostError> {
    if record_recommended_level(record)? != recommended_level {
        return Err(HostError::rejected(RECOMMENDED_LEVEL_REFUSAL));
    }
    Ok(())
}

/// `effect_sequence`'s refusal surface, reported like the shipped `ValueError`.
fn install_error(error: InstallMaterializeError) -> HostError {
    HostError::rejected(error.to_string())
}

/// The measured map the certified materializers bind to for one rarity.
///
/// Rarity 4 uses the stage-one map and rarity 5 the final Grace map; rarity 3
/// has no special slot of its own and never reads it.
fn grace_map_for_rarity(
    resources: &MaterializationResources,
    rarity: u8,
) -> Result<&GraceMap, HostError> {
    let maps = &resources.effect.grace_maps;
    let selected = if rarity == 5 {
        maps.get(1)
    } else {
        maps.first()
    };
    selected.ok_or_else(|| HostError::rejected("the shipped Grace maps are unavailable"))
}

/// One candidate's export, exactly as `materialize_live_many` builds it.
fn materialize_one(
    resources: &MaterializationResources,
    inventory: &SaveInventory,
    context_digest: &str,
    source: &TransferredCandidate,
    level: u64,
    recommended_level: u16,
    transfer_count: u32,
) -> Result<Value, HostError> {
    if !can_materialize_for_install(source) {
        recommended_level_guard(&source.record, recommended_level)?;
        let record = prepare_candidate_for_install(&source.record, transfer_count)
            .map_err(HostError::from_save)?;
        let installation = match source.installation_record.as_deref() {
            Some(bytes) => Some(
                prepare_candidate_for_install(bytes, transfer_count)
                    .map_err(HostError::from_save)?,
            ),
            None => None,
        };
        return Ok(export_candidate(
            context_digest,
            level,
            source.seed,
            source.playthrough,
            source.rarity,
            source.stage,
            &record,
            installation.as_ref().map(|bytes| bytes.as_slice()),
            &source.effects,
        ));
    }

    let playthrough = source.playthrough.unwrap_or(3);
    let template = inventory
        .template_record_for_playthrough(playthrough)
        .map_err(HostError::from_save)?;
    // NG3 binds its bundled maps; NG1/NG2 need none (embedded rarity-4 map, no
    // rarity-5 Grace).
    let grace_map = if playthrough == 3 {
        Some(grace_map_for_rarity(resources, source.rarity)?)
    } else {
        None
    };
    let level = level as u16;
    // `materialize_effect_sequence_candidate`: the stage-one record the save
    // must receive, validated against the solver preview.
    let (install_record, installed_preview) = materialize_certified_install_record(
        &resources.index,
        playthrough,
        grace_map,
        &template,
        source.rarity,
        source.seed,
        level,
        recommended_level,
        inventory.next_generation_serial(),
        transfer_count,
    )
    .map_err(install_error)?;
    verify_materialized_preview(source, &installed_preview)?;
    if nioh3_save::inventory::account_id_from_record(&install_record) != inventory.account_id {
        return Err(HostError::rejected(
            "安装时物化记录没有绑定当前存档来源账号，已拒绝写入。",
        ));
    }
    // `materialize_ng3_certified_record`: the completed record the reveal path
    // produces. The shipped producer allocates this serial separately, so the
    // pair is never collapsed into one record.
    let (finalized, _completed) = materialize_certified_record(
        &resources.index,
        playthrough,
        grace_map,
        &template,
        source.rarity,
        source.seed,
        level,
        recommended_level,
        inventory.next_generation_serial(),
        transfer_count,
    )
    .map_err(install_error)?;
    let effects = record_effects(finalized.as_bytes())?;
    Ok(export_candidate(
        context_digest,
        u64::from(level),
        finalized.displayed_seed(),
        Some(playthrough),
        finalized.rarity(),
        STAGE_FINAL_RECORD,
        finalized.as_bytes(),
        Some(install_record.as_bytes()),
        &effects,
    ))
}

/// `materialize_effect_sequence_candidate`'s preview/solver agreement checks.
fn verify_materialized_preview(
    source: &TransferredCandidate,
    sequence: &nioh3_domain::record::ScrollRecord,
) -> Result<(), HostError> {
    let materialized: Vec<(u32, i64, u32, u32, u32, u32)> = sequence
        .effects
        .iter()
        .map(|effect| {
            let metadata = u32::from(effect.roll_percent)
                | (u32::from(effect.category_and_flags) << 8)
                | (u32::from(effect.effect_flags) << 16);
            (
                effect.effect_id,
                i64::from(effect.resolved_value),
                metadata,
                u32::from(effect.prefix_word),
                effect.tail_0,
                effect.tail_1,
            )
        })
        .collect();
    let expected: Vec<(u32, i64, u32, u32, u32, u32)> = source
        .effects
        .iter()
        .map(|effect| {
            (
                effect.effect_id,
                effect.value,
                effect.metadata,
                effect.prefix,
                effect.tail_0,
                effect.tail_1,
            )
        })
        .collect();
    let count = expected.len();
    if materialized.iter().take(count).copied().collect::<Vec<_>>() != expected {
        return Err(HostError::rejected(
            "安装记录的揭露后结果与求解器预览不一致，已拒绝写入",
        ));
    }
    if materialized
        .iter()
        .skip(count)
        .any(|slot| slot.0 != nioh3_domain::record::EMPTY_EFFECT_ID)
    {
        return Err(HostError::rejected(
            "安装时物化记录出现预览之外的额外词条，已拒绝写入",
        ));
    }
    Ok(())
}

/// `models.ScrollCandidate.from_record`'s seven decoded slots.
fn record_effects(record: &[u8]) -> Result<Vec<TransferredEffect>, HostError> {
    if record.len() != RECORD_BYTES {
        return Err(HostError::rejected("record must be exactly 0xE8 bytes"));
    }
    let mut effects = Vec::with_capacity(EFFECT_SLOT_COUNT);
    for index in 0..EFFECT_SLOT_COUNT {
        let start = EFFECT_SLOT_BASE + index * EFFECT_SLOT_STRIDE;
        let word = |offset: usize| {
            u32::from_le_bytes([
                record[start + offset],
                record[start + offset + 1],
                record[start + offset + 2],
                record[start + offset + 3],
            ])
        };
        effects.push(TransferredEffect {
            slot: (index + 1) as u32,
            prefix: word(0),
            effect_id: word(4),
            value: i64::from(word(8)),
            metadata: word(0x0C),
            tail_0: word(0x10),
            tail_1: word(0x14),
            roll_percent: None,
        });
    }
    Ok(effects)
}

/// `candidate_transfer.export_candidate`.
#[allow(clippy::too_many_arguments)]
fn export_candidate(
    context_digest: &str,
    level: u64,
    seed: u32,
    playthrough: Option<u8>,
    rarity: u8,
    stage: &'static str,
    record: &[u8],
    installation_record: Option<&[u8]>,
    effects: &[TransferredEffect],
) -> Value {
    let candidate_id = candidate_identity(
        context_digest,
        seed,
        playthrough,
        rarity,
        stage,
        record,
        installation_record,
        effects,
    );
    json!({
        "candidate_id": candidate_id,
        "context_digest": context_digest,
        "level": level,
        "seed": seed,
        "playthrough": playthrough,
        "rarity": rarity,
        "record_stage": stage,
        "record_hex": hex(record),
        "installation_record_hex": installation_record.map(hex),
        "effects": effects
            .iter()
            .map(|effect| json!({
                "slot": effect.slot,
                "effect_id": effect.effect_id,
                "value": effect.value,
                "metadata": effect.metadata,
                "prefix": effect.prefix,
                "tail_0": effect.tail_0,
                "tail_1": effect.tail_1,
                "roll_percent": effect.roll_percent,
            }))
            .collect::<Vec<_>>(),
    })
}

/// `core_services.candidate_identity`, byte for byte.
///
/// The digest streams the context digest, the seed, playthrough, rarity, the
/// record stage, both record buffers and every `<7I>` effect tuple in order.
#[allow(clippy::too_many_arguments)]
fn candidate_identity(
    context_digest: &str,
    seed: u32,
    playthrough: Option<u8>,
    rarity: u8,
    stage: &str,
    record: &[u8],
    installation_record: Option<&[u8]>,
    effects: &[TransferredEffect],
) -> String {
    let mut digest = Sha256::new();
    digest.update(context_digest.as_bytes());
    digest.update(seed.to_le_bytes());
    digest.update(i32::from(playthrough.unwrap_or(0)).to_le_bytes());
    digest.update(i32::from(rarity).to_le_bytes());
    digest.update(stage.as_bytes());
    digest.update(record);
    digest.update(installation_record.unwrap_or(&[]));
    for effect in effects {
        for word in [
            effect.slot,
            effect.effect_id,
            effect.value as u32,
            effect.metadata,
            effect.prefix,
            effect.tail_0,
            effect.tail_1,
        ] {
            digest.update(word.to_le_bytes());
        }
    }
    let bytes = digest.finalize();
    hex(bytes.as_slice())
}

/// `cache_application.grace_map_cache_path`.
pub(crate) fn grace_map_cache_path(
    state_root: &Path,
    save_fingerprint: &str,
    playthrough: u8,
    rarity: u8,
    generation_context_digest: &str,
) -> PathBuf {
    let digest = generation_context_digest.to_lowercase();
    let short: String = digest.chars().take(16).collect();
    state_root.join(GRACE_MAP_CACHE_DIR).join(format!(
        "{}-{short}-p{playthrough}-r{rarity}-draw1.json",
        save_fingerprint.to_lowercase()
    ))
}

/// `Path(path).read_text(encoding="utf-8")` plus `json.loads`, with the shipped
/// `FileNotFoundError` rendering for an absent cache.
fn read_json_file(path: &Path) -> Result<Value, HostError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(HostError::rejected(format!(
                "[Errno 2] No such file or directory: '{}'",
                python_path_string(path)
            )))
        }
        Err(error) => {
            return Err(HostError::rejected(format!(
                "{}: {error}",
                python_path_string(path)
            )))
        }
    };
    serde_json::from_str(&text).map_err(|error| HostError::rejected(error.to_string()))
}

/// `grace_map.grace_map_to_cache_payload`.
pub(crate) fn grace_map_to_cache_payload(
    mapping: &worker_grace_map::GraceOutputMap,
    context_fingerprint: &str,
    generation_context_digest: &str,
) -> Result<Value, HostError> {
    let fingerprint = context_fingerprint.trim().to_lowercase();
    if !is_sha256_hex(&fingerprint) {
        return Err(HostError::rejected(
            "context fingerprint must be a 64-character SHA-256 hex string",
        ));
    }
    let digest = generation_context_digest.trim().to_lowercase();
    if !is_sha256_hex(&digest) {
        return Err(HostError::rejected(
            "generation context digest must be a 64-character SHA-256 hex string",
        ));
    }
    let ranges: Vec<Value> = mapping
        .ranges
        .iter()
        .map(|range| {
            json!({
                "start": range.start,
                "end": range.end,
                "grace_id": format!("0x{:08X}", range.grace_id),
            })
        })
        .collect();
    Ok(json!({
        "schema": worker_grace_map::GRACE_MAP_CACHE_SCHEMA,
        "context_fingerprint": fingerprint,
        "generation_context_digest": digest,
        "game_version": worker_grace_map::EXPECTED_GAME_VERSION,
        "record_type": format!("0x{:04X}", mapping.record_type),
        "rarity": mapping.rarity,
        "playthrough": mapping.playthrough,
        "effect_slot": mapping.effect_slot,
        "draw_index": 1,
        "ranges": ranges,
    }))
}

fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Python `json.dumps(value)` with its default `, ` and `: ` separators.
///
/// Every published nested JSON string on this surface is produced by
/// `json.dumps`, so the separators belong to the value the broker compares.
fn python_json(value: &Value) -> String {
    let mut buffer = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, PythonJsonFormatter);
    if serde::Serialize::serialize(value, &mut serializer).is_err() {
        return String::new();
    }
    String::from_utf8(buffer).unwrap_or_default()
}

/// The JSON encoder whose only deviation from the compact form is Python's
/// default item and key separators.
struct PythonJsonFormatter;

impl serde_json::ser::Formatter for PythonJsonFormatter {
    fn begin_array_value<W>(&mut self, writer: &mut W, first: bool) -> std::io::Result<()>
    where
        W: ?Sized + std::io::Write,
    {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_key<W>(&mut self, writer: &mut W, first: bool) -> std::io::Result<()>
    where
        W: ?Sized + std::io::Write,
    {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_value<W>(&mut self, writer: &mut W) -> std::io::Result<()>
    where
        W: ?Sized + std::io::Write,
    {
        writer.write_all(b": ")
    }
}

fn read_save_bytes(path: &Path) -> Result<Vec<u8>, HostError> {
    let io_error = |error| HostError::rejected(format!("{}: {error}", path.display()));
    let file = std::fs::File::open(path).map_err(io_error)?;
    let length = file.metadata().map_err(io_error)?.len();
    read_save_container(path, file, length)
}

/// Reject unsupported metadata before allocation or hashing. Read at most one
/// byte past that exact length so a growing file cannot evade the boundary.
fn read_save_container(
    path: &Path,
    reader: impl std::io::Read,
    length: u64,
) -> Result<Vec<u8>, HostError> {
    use std::io::Read;

    let expected = usize::try_from(length).map_err(|_| {
        HostError::rejected(format!(
            "Save container is too large to read: {length} bytes"
        ))
    })?;
    if !matches!(expected, USER_CONTAINER_BYTES | SYSTEM_CONTAINER_BYTES) {
        return Err(HostError::from_save(SaveReadError::ContainerLength {
            actual: expected,
        }));
    }
    let mut bytes = Vec::with_capacity(expected + 1);
    reader
        .take(length + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| HostError::rejected(format!("{}: {error}", path.display())))?;
    if bytes.len() != expected {
        return Err(HostError::rejected(format!(
            "Save changed while reading: expected {expected:#x} bytes, read {:#x}; reload the save",
            bytes.len(),
        )));
    }
    Ok(bytes)
}

use nioh3_data::state_settings::{validate_data_root, SETTINGS_FILENAME, SETTINGS_SCHEMA};
/// `app_settings.default_state_root`'s directory name under LocalAppData.
const STATE_ROOT_DIR: &str = "Nioh3ScrollGenerator";

/// `app_settings.default_state_root(fallback_root=...)`.
fn default_state_root(fallback_root: &Path) -> PathBuf {
    let local = std::env::var("LOCALAPPDATA")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let base = match local {
        Some(value) => PathBuf::from(value),
        None => fallback_root.to_path_buf(),
    };
    base.join(STATE_ROOT_DIR)
}

/// `savegame.discover_save_paths()`'s root: the per-user game save directory.
///
/// `None` when `LOCALAPPDATA` is unset, which is the shipped "no discoverable
/// save" case rather than a state-root substitute.
fn shipped_savedata_root() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())?;
    Some(
        PathBuf::from(local)
            .join("KoeiTecmo")
            .join("NIOH3")
            .join("Savedata"),
    )
}

/// `app_settings.save_data_root`: validate, create, and persist the pointer.
fn write_data_root(selected: &Path, settings_root: &Path) -> Result<PathBuf, HostError> {
    validate_data_root(selected).map_err(|error| HostError::rejected(error.to_string()))?;
    std::fs::create_dir_all(selected)
        .map_err(|error| HostError::rejected(format!("{}: {error}", selected.display())))?;
    let resolved = resolve_soft(selected);
    let pointer = settings_root.join(SETTINGS_FILENAME);
    if let Some(parent) = pointer.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| HostError::rejected(format!("{}: {error}", parent.display())))?;
    }
    // Mirrors `json.dumps(payload, ensure_ascii=False, indent=2) + "\n"`.
    let payload = json!({
        "schema": SETTINGS_SCHEMA,
        "data_root": python_path_string(&resolved),
        "update_channel": "stable",
    });
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(&payload)
            .map_err(|error| HostError::rejected(error.to_string()))?
    );
    let temporary = pointer.with_extension("json.tmp");
    std::fs::write(&temporary, text)
        .map_err(|error| HostError::rejected(format!("{}: {error}", temporary.display())))?;
    std::fs::rename(&temporary, &pointer)
        .map_err(|error| HostError::rejected(format!("{}: {error}", pointer.display())))?;
    Ok(resolved)
}

/// `Path.resolve()` without requiring existence, with the verbatim prefix
/// removed so the rendered path matches Python on Windows.
fn resolve_soft(path: &Path) -> PathBuf {
    match path.canonicalize() {
        Ok(canonical) => {
            let text = canonical.to_string_lossy();
            match text.strip_prefix(r"\\?\") {
                Some(stripped) if !stripped.starts_with(r"UNC\") => PathBuf::from(stripped),
                Some(_) => canonical,
                None => canonical,
            }
        }
        Err(_) => path.to_path_buf(),
    }
}

/// `Path.resolve(strict=True)`, then the `\\?\` verbatim prefix removed so the
/// rendered path matches Python's `str(Path)` on Windows.
fn resolve_strict(path: &Path) -> Result<PathBuf, HostError> {
    let canonical = path
        .canonicalize()
        .map_err(|error| HostError::rejected(format!("{}: {error}", path.display())))?;
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(stripped) => Ok(PathBuf::from(stripped)),
        None => Ok(canonical),
    }
}

fn save_id_for(path: &Path) -> String {
    sha256_bytes(python_path_string(path).to_lowercase().as_bytes())
}

fn python_path_string(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn sha256_file(path: &Path) -> Result<String, HostError> {
    // `savegame.sha256_file` returns uppercase hex, and every
    // `source_sha256`/`reviewed_source_sha256` on the wire carries that casing.
    Ok(sha256_bytes(&read_save_bytes(path)?).to_uppercase())
}

fn sha256_bytes(bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(bytes);
    format!("{:x}", digest.finalize())
}

fn new_snapshot_id() -> String {
    let mut digest = Sha256::new();
    digest.update(std::process::id().to_le_bytes());
    digest.update(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
            .to_le_bytes(),
    );
    let bytes = digest.finalize();
    let mut rendered = String::with_capacity(32);
    for byte in bytes.iter().take(16) {
        rendered.push_str(&format!("{byte:02x}"));
    }
    rendered
}

fn hex(bytes: &[u8]) -> String {
    let mut rendered = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        rendered.push_str(&format!("{byte:02x}"));
    }
    rendered
}

pub(crate) fn unhex(text: &str) -> Result<Vec<u8>, HostError> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn test_save_application(state: PathBuf) -> Result<SaveApplication, HostError> {
        let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let context = nioh3_worker::context::LegacyGenerationContext {
            product_version: String::new(),
            game_profile: String::new(),
            resources_digest: String::new(),
            algorithm_version: String::new(),
            policy_version: String::new(),
            seed_accelerator_abi: None,
            seed_accelerator_build_id: None,
            context_digest: String::new(),
        };
        SaveApplication::new(
            state,
            &resources,
            EngineContext::LegacyTest(Box::new(context)),
        )
    }

    #[test]
    fn commit_marks_only_proven_pre_intent_failures() -> Result<(), Box<dyn std::error::Error>> {
        use std::fs;
        let root = std::env::temp_dir().join(format!("nioh3-intent-{}", new_snapshot_id()));
        let path = root.join("123/SAVEDATA00/SAVEDATA.BIN");
        fs::create_dir_all(path.parent().ok_or("save parent")?)?;
        let save_id = "c".repeat(32);
        for scenario in ["digest", "directory", "temporary", "publish", "core"] {
            let bytes = if scenario == "temporary" {
                let mut plain = vec![0; nioh3_save::USER_SAVE_BYTES];
                plain[..nioh3_save::USER_SAVE_MAGIC.len()]
                    .copy_from_slice(nioh3_save::USER_SAVE_MAGIC);
                nioh3_save::patch_user_checksum(&mut plain)?;
                nioh3_save::encrypt_container(&plain)?
            } else {
                vec![0x42; SYSTEM_CONTAINER_BYTES]
            };
            fs::write(&path, &bytes)?;
            let mut app = test_save_application(root.join(scenario))?;
            app.saves.insert(save_id.clone(), path.clone());
            let source = sha256_file(&path)?;
            let plan = app
                .host()
                .without_quiescence_delay()
                .plan_edit(&path, &source, vec![])?;
            let id = plan.plan_id.clone();
            app.plan_payload(&save_id, &source, "edit", plan, json!({}));
            let ledger = app.ledger_dir();
            let intent = ledger.join(format!("{id}.json"));
            match scenario {
                "digest" => fs::remove_file(&path)?,
                "directory" => {
                    fs::create_dir_all(&app.state_root)?;
                    fs::write(&ledger, b"occupied by a file")?;
                }
                "temporary" => fs::create_dir_all(ledger.join(format!("{id}.tmp")))?,
                "publish" => fs::create_dir_all(&intent)?,
                // An invalid synthetic container reaches the core only after intent.
                "core" => {}
                _ => return Err("unknown scenario".into()),
            }
            let error = app.commit(&id).err().ok_or("expected a commit refusal")?;
            let pre_intent = matches!(scenario, "digest" | "directory" | "temporary");
            assert_eq!(
                error.job_code() == SAVE_PRE_INTENT_REFUSED,
                pre_intent,
                "{scenario}"
            );
            let desktop_error = format!("{}: {}", error.job_code(), error.message);
            assert_eq!(
                desktop_error.starts_with("SAVE_PRE_INTENT_REFUSED: "),
                pre_intent
            );
            assert!(!app.plans.contains_key(&id));
            assert_eq!(intent.is_file(), scenario == "core");
            if pre_intent {
                assert!(!app.backup_root().exists());
                assert!(app.host().receipt(&id)?.is_none());
            }
            if scenario == "core" {
                assert_eq!(app.operation(&id, false)?["commit_status"], "not_committed");
            }
            if scenario != "digest" {
                assert_eq!(fs::read(&path)?, bytes);
            }
            if matches!(scenario, "temporary" | "publish") {
                let retry = app.commit(&id).err().ok_or("expected a consumed plan")?;
                assert_ne!(retry.job_code(), SAVE_PRE_INTENT_REFUSED);
            }
            if scenario == "temporary" {
                fs::remove_dir(ledger.join(format!("{id}.tmp")))?;
                let fresh = app.inventory(&save_id)?;
                assert_eq!(fresh["source_sha256"], source);
                let snapshot = fresh["snapshot_id"].as_str().ok_or("snapshot")?;
                let next = app.prepare_edit(&save_id, snapshot, &json!([]))?;
                assert_ne!(next["plan_id"], id);
                assert_eq!(next["source_sha256"], fresh["source_sha256"]);
                assert!(app
                    .plans
                    .contains_key(next["plan_id"].as_str().ok_or("new plan")?));
            }
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn missing_restore_core_cannot_settle_from_main_alone() -> Result<(), Box<dyn std::error::Error>>
    {
        use std::fs;
        let root =
            std::env::temp_dir().join(format!("nioh3-partial-restore-{}", new_snapshot_id()));
        let path = root.join("123/SAVEDATA00/SAVEDATA.BIN");
        fs::create_dir_all(path.parent().ok_or("parent")?)?;
        fs::write(&path, b"unchanged-main")?;
        fs::write(path.with_file_name("BACKUP.BIN"), b"replacement")?;
        let mut app = test_save_application(root.join("state"))?;
        fs::create_dir_all(app.ledger_dir())?;
        for started in [false, true] {
            let id = new_snapshot_id();
            let host = app.host();
            let checkpoint = format!("fixture-{id}");
            if started {
                fs::create_dir_all(host.backup_root().join(&checkpoint))?;
            }
            let intent = json!({"operation_id":id,"save_id":"fixture","commit_status":"executing","warning":null,
                "details":{"kind":"restore","backup_id":"source","save_path":python_path_string(&path),
                "reviewed_source_sha256":sha256_bytes(b"unchanged-main")}});
            fs::write(
                app.ledger_dir().join(format!("{id}.json")),
                intent.to_string(),
            )?;
            let observed = app.operation(&id, false)?;
            assert_eq!(
                observed["commit_status"],
                if started { "unknown" } else { "not_committed" }
            );
            assert_eq!(host.backup_dependencies()?.requires("source"), started);
            if started {
                assert!(host.backup_dependencies()?.requires(&checkpoint));
                assert_eq!(app.operation(&id, true)?["commit_status"], "acknowledged");
                assert!(!host.backup_dependencies()?.requires("source"));
            }
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn settlement_projects_the_same_terminal_facts_as_a_direct_commit(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::fs;
        let root = std::env::temp_dir().join(format!("nioh3-settle-{}", new_snapshot_id()));
        let path = root.join("123/SAVEDATA00/SAVEDATA.BIN");
        fs::create_dir_all(path.parent().ok_or("save parent")?)?;
        let mut app = test_save_application(root.join("state"))?;
        let core_dir = app.transaction_root.join("v2-operations");
        fs::create_dir_all(&core_dir)?;
        let reviewed = sha256_bytes(b"source").to_ascii_uppercase();
        let installed = sha256_bytes(b"installed");
        for (bytes, terminal, acknowledge) in [
            (b"installed".as_slice(), ReceiptOutcome::Committed, false),
            (b"source".as_slice(), ReceiptOutcome::NotCommitted, false),
            (b"external".as_slice(), ReceiptOutcome::Acknowledged, true),
        ] {
            fs::write(&path, bytes)?;
            let id = new_snapshot_id();
            let mut core = OperationReceipt {
                operation_id: id.clone(),
                kind: "edit".to_owned(),
                outcome: if terminal == ReceiptOutcome::Committed {
                    ReceiptOutcome::Uncertain
                } else {
                    ReceiptOutcome::Pending
                },
                candidate_sha256: Some(installed.clone()),
                installed_sha256: None,
                backup_id: Some(format!("backup-{id}")),
                message: Some("earlier inconclusive readback".to_owned()),
            };
            fs::write(
                core_dir.join(format!("{id}.json")),
                serde_json::to_vec(&core)?,
            )?;
            let mut direct = json!({
                "operation_id": id,
                "save_id": "fixture",
                "commit_status": "unknown",
                "warning": "stale uncertainty",
                "details": {
                    "save_path": python_path_string(&path),
                    "reviewed_source_sha256": reviewed,
                    "core_outcome": "uncertain",
                    "backup_id": "stale",
                    "installed_sha256": "stale"
                }
            });
            app.write_ledger(&id, &direct, LedgerWrite::Terminal)?;
            if acknowledge {
                let unknown = app.operation(&id, false)?;
                assert_eq!(unknown["commit_status"], "unknown");
                assert!(unknown["details"].get("installed_sha256").is_none());
            }
            let result = app.operation(&id, acknowledge)?;
            core.outcome = terminal;
            core.installed_sha256 =
                (terminal == ReceiptOutcome::Committed).then(|| installed.clone());
            core.message = None;
            project_core_receipt(&mut direct, &core);
            assert_eq!(result["commit_status"], direct["commit_status"]);
            assert_eq!(result["details"]["core_outcome"], terminal.label());
            if terminal == ReceiptOutcome::Committed {
                assert_eq!(result["details"]["installed_sha256"], installed);
            } else {
                assert!(result["details"].get("installed_sha256").is_none());
            }
            assert_eq!(result["details"]["backup_id"], json!(core.backup_id));
            for key in [
                "reviewed_source_sha256",
                "installed_sha256",
                "backup_id",
                "core_outcome",
            ] {
                assert_eq!(result["details"][key], direct["details"][key], "{key}");
            }
            if acknowledge {
                assert_eq!(result["details"]["resolution"], "acknowledged");
                assert!(result["warning"].is_string());
            } else {
                assert_eq!(result["details"]["resolution"], "proven");
                assert!(result["details"]["resolution_message"].is_string());
                assert_eq!(result["warning"], Value::Null);
            }
            let persisted: Value =
                serde_json::from_slice(&fs::read(app.ledger_dir().join(format!("{id}.json")))?)?;
            assert_eq!(persisted, result);
            assert_eq!(fs::read(&path)?, bytes);
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn relocated_save_worker_writes_the_original_settings_pointer() {
        let root = std::env::temp_dir().join(format!("nioh3-save-roots-{}", std::process::id()));
        let profile = root.join("a");
        let first = root.join("b");
        let second = root.join("c");
        let open = |root| {
            test_save_application(root)
                .unwrap()
                .with_settings_root(profile.clone())
        };
        let initial = open(profile.clone());
        assert_eq!(initial.backup_root(), profile.join("backups"));
        assert!(nioh3_data::state_settings::read_data_root(&profile).is_err());
        assert_eq!(
            initial.data_directory("set", first.to_str()).unwrap()["restart_required"],
            true,
        );
        let active = nioh3_data::state_settings::read_data_root(&profile).unwrap();
        assert_eq!(active, first);
        let relocated = open(active.clone());
        assert_eq!(relocated.backup_root(), active.join("backups"));
        relocated.data_directory("set", second.to_str()).unwrap();
        assert!(!active.join(SETTINGS_FILENAME).exists());
        assert_eq!(
            nioh3_data::state_settings::read_data_root(&profile).unwrap(),
            second,
        );
        assert!(relocated.data_directory("set", Some("relative")).is_err());
        assert_eq!(
            nioh3_data::state_settings::read_data_root(&profile).unwrap(),
            second,
        );
        relocated.data_directory("reset", None).unwrap();
        assert_eq!(
            nioh3_data::state_settings::read_data_root(&profile).unwrap(),
            profile
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    struct CountedReader<'a> {
        remaining: usize,
        consumed: &'a std::cell::Cell<usize>,
    }

    impl std::io::Read for CountedReader<'_> {
        fn read(&mut self, target: &mut [u8]) -> std::io::Result<usize> {
            let count = self.remaining.min(target.len());
            target[..count].fill(0x5A);
            self.remaining -= count;
            self.consumed.set(self.consumed.get() + count);
            Ok(count)
        }
    }

    #[test]
    fn save_file_rejects_unsupported_metadata_without_reading() {
        for length in [
            0,
            SYSTEM_CONTAINER_BYTES - 1,
            SYSTEM_CONTAINER_BYTES + 1,
            USER_CONTAINER_BYTES - 1,
            USER_CONTAINER_BYTES + 1,
            16 * 1024 * 1024,
        ] {
            let consumed = std::cell::Cell::new(0);
            let reader = CountedReader {
                remaining: 4096,
                consumed: &consumed,
            };
            let result = read_save_container(Path::new("SAVEDATA.BIN"), reader, length as u64);
            assert_eq!(
                result,
                Err(HostError::from_save(SaveReadError::ContainerLength {
                    actual: length,
                })),
            );
            assert_eq!(consumed.get(), 0, "invalid length must precede any read");
        }
    }

    #[test]
    fn save_file_accepts_both_exact_container_lengths() {
        for length in [USER_CONTAINER_BYTES, SYSTEM_CONTAINER_BYTES] {
            let consumed = std::cell::Cell::new(0);
            let reader = CountedReader {
                remaining: length,
                consumed: &consumed,
            };
            let result = read_save_container(Path::new("SAVEDATA.BIN"), reader, length as u64);
            assert!(result.is_ok(), "{result:?}");
            if let Ok(bytes) = result {
                assert_eq!(bytes.len(), length);
                assert!(bytes.iter().all(|byte| *byte == 0x5A));
            }
            assert_eq!(consumed.get(), length);
        }
    }

    #[test]
    fn save_file_bounds_growth_after_metadata_to_one_extra_byte() {
        for length in [USER_CONTAINER_BYTES, SYSTEM_CONTAINER_BYTES] {
            let consumed = std::cell::Cell::new(0);
            // The stream is finite even if the bound regresses: this is never
            // an unbounded allocation or a race against a writer thread.
            let reader = CountedReader {
                remaining: length + 4096,
                consumed: &consumed,
            };
            let result = read_save_container(Path::new("SAVEDATA.BIN"), reader, length as u64);
            assert!(
                matches!(result, Err(error) if error.message.starts_with("Save changed while reading:")),
            );
            assert_eq!(consumed.get(), length + 1, "growth must not read to EOF");
        }
    }

    #[test]
    fn save_file_refuses_shrinkage_even_to_another_shipped_size() {
        let consumed = std::cell::Cell::new(0);
        let reader = CountedReader {
            remaining: SYSTEM_CONTAINER_BYTES,
            consumed: &consumed,
        };
        let result = read_save_container(
            Path::new("SAVEDATA.BIN"),
            reader,
            USER_CONTAINER_BYTES as u64,
        );
        assert!(
            matches!(result, Err(error) if error.message.starts_with("Save changed while reading:")),
        );
        assert_eq!(consumed.get(), SYSTEM_CONTAINER_BYTES);
    }

    fn effect_sequence_candidate(playthrough: Option<u8>) -> TransferredCandidate {
        TransferredCandidate {
            seed: 0x1234_5678,
            playthrough,
            rarity: 4,
            stage: STAGE_EFFECT_SEQUENCE_ONLY,
            record: Vec::new(),
            installation_record: None,
            effects: vec![TransferredEffect {
                slot: 1,
                effect_id: 0x100,
                value: 5,
                metadata: 0,
                prefix: 0,
                tail_0: 0,
                tail_1: 0,
                roll_percent: Some(5),
            }],
        }
    }

    /// The unmaterializable effect-sequence refusal is the shipped Chinese text,
    /// and it is a `CANDIDATE_NOT_INSTALLABLE` job failure.
    #[test]
    fn the_effect_sequence_refusal_is_the_shipped_text_verbatim() {
        assert_eq!(
            EFFECT_SEQUENCE_REFUSAL,
            "当前候选只包含离线词条序列，而且该周目/稀有度尚未通过完整记录原生一致性门禁，\
暂不允许写入。"
        );
        // A sequence that names no playthrough cannot be bound to a template.
        let refused = effect_sequence_candidate(None);
        assert_eq!(
            install_blocker(&refused).as_deref(),
            Some(EFFECT_SEQUENCE_REFUSAL)
        );
        let failure = require_installable(&refused)
            .err()
            .unwrap_or_else(|| HostError::rejected("an unknown playthrough must be refused"));
        assert_eq!(failure.job_code(), "CANDIDATE_NOT_INSTALLABLE");
        assert_eq!(failure.message, EFFECT_SEQUENCE_REFUSAL);
        // Playthroughs 1 to 3 match the native generator, so they pass the same
        // gate: the refusal above comes from the materialization eligibility
        // and not from a blanket rejection.
        for playthrough in 1..=3 {
            assert!(install_blocker(&effect_sequence_candidate(Some(playthrough))).is_none());
        }
    }

    /// The non-materializing branch refuses any other recommended level.
    #[test]
    fn the_recommended_level_branch_refuses() {
        let mut record = vec![0u8; RECORD_BYTES];
        record[0..2].copy_from_slice(&0xE604u16.to_le_bytes());
        record[0x10..0x12].copy_from_slice(&183u16.to_le_bytes());
        assert!(recommended_level_guard(&record, 183).is_ok());
        let failure = recommended_level_guard(&record, 180)
            .err()
            .unwrap_or_else(|| HostError::rejected("a different level must be refused"));
        assert_eq!(
            failure.message,
            "Regenerate candidate with the selected recommended level"
        );
        assert_eq!(failure.job_code(), "OPERATION_FAILED");
        // `read_local_scroll_header`'s own guards run first.
        let failure = recommended_level_guard(&[], 183)
            .err()
            .unwrap_or_else(|| HostError::rejected("a short record must be refused"));
        assert_eq!(failure.message, "record must be exactly 0xE8 bytes");
        let mut foreign = record.clone();
        foreign[0..2].copy_from_slice(&0x1234u16.to_le_bytes());
        let failure = recommended_level_guard(&foreign, 183)
            .err()
            .unwrap_or_else(|| HostError::rejected("an unmapped record must be refused"));
        assert_eq!(failure.message, "record type 0x1234 is not a mapped scroll");
    }
}
