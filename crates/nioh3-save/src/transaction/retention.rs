//! Read-only listing and last-moment recycle authorization share the same
//! authoritative operation records. Never infer ownership from a UI page.
use super::*;
use std::collections::BTreeSet;

pub struct BackupDependencies {
    sources: BTreeSet<String>,
    restores: BTreeSet<String>,
}

impl BackupDependencies {
    pub fn requires_listing(&self, row: &crate::backup::ListedBackup) -> bool {
        self.requires(&row.entry.backup_id)
            || (row.entry.action == "pre-restore-checkpoint"
                && row
                    .operation_id
                    .as_ref()
                    .is_some_and(|id| self.restores.contains(id)))
    }

    fn include(&mut self, receipt: OperationReceipt) {
        if receipt.outcome.is_unresolved() {
            if let Some(id) = receipt.backup_id {
                self.sources.insert(id.to_ascii_lowercase());
            }
            if receipt.kind == PlanKind::Restore.label() {
                self.restores.insert(receipt.operation_id);
            }
        }
    }

    /// Restore receipts name source A. The writer creates B with an operation
    /// suffix before recording intent, even if its journal later disappears.
    pub fn requires(&self, id: &str) -> bool {
        self.sources.contains(&id.to_ascii_lowercase())
            || id
                .rsplit_once('-')
                .is_some_and(|(_, op)| self.restores.contains(&op.to_ascii_lowercase()))
    }
}

impl SaveTransactionHost {
    /// Either public entry point must protect both historical layouts.
    pub fn for_backup_management(state_root: &Path) -> Self {
        Self::new(state_root)
    }

    pub(super) fn lock_backup_root(&self) -> Result<fs::File, SaveReadError> {
        fs::create_dir_all(self.backup_root()).map_err(|e| SaveReadError::Io {
            path: self.backup_root().display().to_string(),
            message: e.to_string(),
        })?;
        lock_directory(self.backup_root())
    }

    /// Checkpoint material is created before the core pending record. It
    /// rules out automatic pre-intent settlement if the latter disappears.
    pub fn restore_not_started(&self, id: &str) -> Result<bool, SaveReadError> {
        if !is_operation_id(id) || self.replacement_intent(id)?.is_some() {
            return Ok(false);
        }
        Ok(self.restore_checkpoint(id)?.is_none())
    }

    pub(super) fn restore_checkpoint(&self, id: &str) -> Result<Option<String>, SaveReadError> {
        let io = |e: std::io::Error| SaveReadError::Io {
            path: self.backup_root().display().to_string(),
            message: e.to_string(),
        };
        let entries = match fs::read_dir(self.backup_root()) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(e)),
        };
        let mut found = None;
        let suffix = format!("-{id}");
        for entry in entries {
            let entry = entry.map_err(io)?;
            if !entry.file_type().map_err(io)?.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(&suffix)
                || fs::read(entry.path().join("backup-manifest.json"))
                    .ok()
                    .and_then(|bytes| {
                        serde_json::from_slice::<crate::backup::BackupManifest>(&bytes).ok()
                    })
                    .is_some_and(|m| m.operation_id == id && m.action == "pre-restore-checkpoint")
            {
                if found.is_some() || !is_safe_component(&name) {
                    return Err(SaveReadError::BackupRequired);
                }
                found = Some(name);
            }
        }
        Ok(found)
    }

    pub fn backup_dependencies(&self) -> Result<BackupDependencies, SaveReadError> {
        let mut pins = BackupDependencies {
            sources: BTreeSet::new(),
            restores: BTreeSet::new(),
        };
        let Some(root) = self.backup_root.parent().filter(|p| {
            crate::backup::backups_root(p) == self.backup_root
                && (self.state_root == *p || self.state_root == p.join("protected-internal"))
        }) else {
            for r in self.authoritative_receipts()? {
                pins.include(r);
            }
            return Ok(pins);
        };
        let private = Self::new(&root.join("protected-internal"));
        let mut core = BTreeSet::new();
        for r in private.authoritative_receipts()? {
            core.insert(r.operation_id.clone());
            pins.include(r);
        }
        // A standalone CLI core and desktop projections can coexist in the
        // public directory. Only a validated core record decides an outcome.
        let public = Self::new(root);
        for op in public.receipt_operation_ids()? {
            let path = public.receipt_dir().join(format!("{op}.json"));
            let bytes = fs::read(&path).map_err(|_| SaveReadError::BackupRequired)?;
            let item: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|_| SaveReadError::BackupRequired)?;
            if item["operation_id"] != op {
                return Err(SaveReadError::BackupRequired);
            }
            if item.get("outcome").is_some() {
                let receipt: OperationReceipt =
                    serde_json::from_value(item).map_err(|_| SaveReadError::BackupRequired)?;
                validate_receipt(&receipt)?;
                pins.include(receipt);
                continue;
            }
            if !item["save_id"].is_string() || !item["details"].is_object() {
                return Err(SaveReadError::BackupRequired);
            }
            match item["commit_status"].as_str() {
                Some("committed" | "committed_with_warning" | "not_committed" | "acknowledged") => {
                    continue
                }
                Some("executing" | "unknown") => {}
                _ => return Err(SaveReadError::BackupRequired),
            }
            if core.contains(&op) || item["details"]["kind"] != "restore" {
                continue;
            }
            // The private ledger may be lost. Protect a known source or
            // reconstruct its name from the older checkpoint journal.
            let mut source = item["details"]["backup_id"].as_str().map(str::to_owned);
            if source.is_none() {
                if let Some(id) = self.restore_checkpoint(&op)? {
                    let path = self.backup_dir(&id).join("restore-journal.json");
                    let bytes = fs::read(path).map_err(|_| SaveReadError::BackupRequired)?;
                    let journal: serde_json::Value = serde_json::from_slice(&bytes)
                        .map_err(|_| SaveReadError::BackupRequired)?;
                    if journal["operation_id"] != op {
                        return Err(SaveReadError::BackupRequired);
                    }
                    source = Some(
                        journal["source_backup_directory"]
                            .as_str()
                            .ok_or(SaveReadError::BackupRequired)?
                            .to_owned(),
                    );
                }
            }
            if let Some(id) = source {
                if !is_safe_component(&id) {
                    return Err(SaveReadError::BackupRequired);
                }
                pins.sources.insert(id.to_ascii_lowercase());
            }
            pins.restores.insert(op);
        }
        Ok(pins)
    }

    pub fn recycle_backups(
        &self,
        state_root: &Path,
        save: &Path,
        ids: &[String],
        installed: bool,
    ) -> Result<(), SaveReadError> {
        self.recycle_with(
            state_root,
            save,
            ids,
            installed,
            crate::backup::recycle_verified_directory,
        )
    }

    pub(super) fn recycle_with(
        &self,
        state_root: &Path,
        save: &Path,
        ids: &[String],
        installed: bool,
        mut recycle: impl FnMut(&Path, &str) -> Result<(), SaveReadError>,
    ) -> Result<(), SaveReadError> {
        if ids.is_empty()
            || path_identity(&crate::backup::backups_root(state_root))
                != path_identity(self.backup_root())
        {
            return Err(SaveReadError::InvalidTransform {
                message: "Select backups belonging to this save".to_owned(),
            });
        }
        // Same order as commit and settlement, including in another host.
        let _commit = COMMIT_SERIALIZER.lock().map_err(|_| SaveReadError::Io {
            path: self.state_root.display().to_string(),
            message: "the save commit serializer is poisoned".to_owned(),
        })?;
        let _lock = lock_save_directory(save)?;
        let _shared = lock_directory(self.backup_root())?;
        let required = self
            .backup_dependencies()
            .map_err(|_| SaveReadError::BackupRequired)?;
        let account = crate::paths::account_id_from_save_path(save)?;
        let slot = crate::paths::save_slot_index_from_path(save)?;
        let page = crate::backup::backup_page(state_root, account, slot, installed)?;
        let mut seen = BTreeSet::new();
        let mut pending = Vec::new();
        for id in ids {
            if !seen.insert(id) {
                continue;
            }
            if required.requires(id) {
                return Err(SaveReadError::BackupRequired);
            }
            if page
                .iter()
                .any(|b| b.entry.backup_id == *id && required.requires_listing(b))
            {
                return Err(SaveReadError::BackupRequired);
            }
            if !page.iter().any(|b| b.entry.backup_id == *id) {
                return Err(SaveReadError::InvalidTransform {
                    message: "Select backups belonging to this save".to_owned(),
                });
            }
            crate::backup::validated_backup_directory(state_root, id)?;
            pending.push(id);
        }
        for id in pending {
            recycle(state_root, id)?;
        }
        Ok(())
    }
}
