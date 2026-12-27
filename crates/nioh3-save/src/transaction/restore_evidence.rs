//! A restore's write set is the selected source. A rollback checkpoint may
//! contain extra files, or omit a companion that did not previously exist.
use super::*;
use crate::backup::BackupManifest;

#[derive(PartialEq, Eq)]
pub(super) enum RestoreProof {
    Before,
    After,
    Equivalent,
    Unresolved,
}

impl RestoreProof {
    pub(super) fn evaluate(fence: &TargetFence) -> Self {
        if !fence.target_identified || fence.roles.is_empty() {
            return Self::Unresolved;
        }
        let (mut before, mut after) = (true, true);
        for role in &fence.roles {
            match role.state {
                RoleGeneration::Unchanged => {}
                RoleGeneration::Checkpoint | RoleGeneration::AbsentBefore => after = false,
                RoleGeneration::Source => before = false,
                RoleGeneration::Unknown | RoleGeneration::External | RoleGeneration::Missing => {
                    return Self::Unresolved
                }
            }
        }
        match (before, after) {
            (true, false) => Self::Before,
            (false, true) => Self::After,
            (true, true) => Self::Equivalent,
            (false, false) => Self::Unresolved,
        }
    }
}

#[derive(Deserialize)]
struct Journal {
    schema: String,
    operation_id: String,
    steam_account_id: u64,
    save_slot_index: u8,
    source_backup_directory: String,
    source_manifest_sha256: String,
    rollback_checkpoint_directory: String,
    targets: Vec<String>,
    role_results: Vec<JournalRow>,
}

#[derive(Deserialize)]
struct JournalRow {
    role: String,
    target_path: PathBuf,
    target_existed_before: bool,
    target_before_sha256: Option<String>,
    source_sha256: String,
    #[serde(default)]
    replacement_started: bool,
}

enum Preimage {
    Present(String),
    Absent,
    Unknown,
}

struct Expected {
    role: SaveRole,
    path: PathBuf,
    source: String,
    before: Preimage,
    started: bool,
}

struct Targets {
    account: u64,
    slot: u8,
    files: Vec<Expected>,
}

fn target_path(main: &Path, role: SaveRole) -> Option<PathBuf> {
    related_save_paths(main)
        .into_iter()
        .find_map(|(r, p)| (r == role).then_some(p))
}

fn checked_main(main: &Path, account: u64, slot: u8) -> bool {
    crate::paths::account_id_from_save_path(main).ok() == Some(account)
        && crate::paths::save_slot_index_from_path(main).ok() == Some(slot)
        && main
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(std::ffi::OsStr::new("SAVEDATA.BIN")))
}

fn matches_digest(left: &str, right: &str) -> bool {
    is_sha256(left) && left.eq_ignore_ascii_case(right)
}

impl Targets {
    fn from_journal(
        j: Journal,
        receipt: &OperationReceipt,
        directory: &str,
        source: (&BackupManifest, &str),
        checkpoint: &BackupManifest,
    ) -> Option<Self> {
        if j.schema != "nioh3-save-restore-journal/v1"
            || j.operation_id != receipt.operation_id
            || j.rollback_checkpoint_directory != directory
            || receipt.backup_id.as_deref() != Some(j.source_backup_directory.as_str())
            || !is_sha256(&j.source_manifest_sha256)
            || j.targets.len() != j.role_results.len()
            || j.targets.len() > 3
        {
            return None;
        }
        let account = j.steam_account_id;
        let slot = j.save_slot_index;
        let main = j
            .role_results
            .iter()
            .find(|r| r.role == SaveRole::Main.label())?
            .target_path
            .clone();
        if !checked_main(&main, account, slot) {
            return None;
        }
        let (a, digest) = source;
        if !matches_digest(digest, &j.source_manifest_sha256)
            || a.steam_account_id != account
            || a.save_slot_index != slot
            || a.backup_files.len() != j.targets.len()
            || checkpoint.operation_id != receipt.operation_id
            || checkpoint.action != "pre-restore-checkpoint"
            || checkpoint.steam_account_id != account
            || checkpoint.save_slot_index != slot
        {
            return None;
        }
        let mut files = Vec::new();
        for row in j.role_results {
            let role = SaveRole::from_label(&row.role)?;
            let path = target_path(&main, role)?;
            if j.targets.iter().filter(|name| **name == row.role).count() != 1
                || files.iter().any(|f: &Expected| f.role == role)
                || path_identity(&path) != path_identity(&row.target_path)
                || !is_sha256(&row.source_sha256)
            {
                return None;
            }
            let file = a.backup_files.iter().find(|r| r.source_role == row.role)?;
            if !matches_digest(&row.source_sha256, &file.sha256) {
                return None;
            }
            let before = match (row.target_existed_before, row.target_before_sha256) {
                (true, Some(hash)) if is_sha256(&hash) => Preimage::Present(hash),
                (false, hash)
                    if role != SaveRole::Main && hash.as_deref().is_none_or(str::is_empty) =>
                {
                    Preimage::Absent
                }
                _ => return None,
            };
            {
                let mut matches = checkpoint
                    .backup_files
                    .iter()
                    .filter(|r| r.source_role == row.role);
                match (&before, matches.next()) {
                    (Preimage::Absent, None) => {}
                    (Preimage::Present(hash), Some(old))
                        if matches_digest(hash, &old.sha256)
                            && path_identity(&path)
                                == path_identity(Path::new(&old.source_path))
                            && matches.next().is_none() => {}
                    _ => return None,
                }
            }
            files.push(Expected {
                role,
                path,
                source: row.source_sha256,
                before,
                started: row.replacement_started,
            });
        }
        Some(Self {
            account,
            slot,
            files,
        })
    }

    fn from_manifests(
        host: &SaveTransactionHost,
        receipt: &OperationReceipt,
        id: &str,
        b: &BackupManifest,
    ) -> Option<Self> {
        if b.operation_id != receipt.operation_id || b.action != "pre-restore-checkpoint" {
            return None;
        }
        let account = b.steam_account_id;
        let slot = b.save_slot_index;
        let main = Path::new(
            &b.backup_files
                .iter()
                .find(|f| f.source_role == SaveRole::Main.label())?
                .source_path,
        );
        if !checked_main(main, account, slot) {
            return None;
        }
        crate::backup::verify_checkpoint(host.backup_root(), id, b).ok()?;
        let a = crate::backup::authenticate_restore_source(
            host.backup_root(),
            receipt.backup_id.as_deref()?,
            main,
        )
        .ok()?;
        let mut files = Vec::new();
        // Never infer absence from omission in a bundle. Only the journal
        // recorded the existence bit before the first replacement.
        for file in a.identity.files {
            let role = file.role;
            let path = target_path(main, role)?;
            let mut matches = b
                .backup_files
                .iter()
                .filter(|f| f.source_role == role.label());
            let before = match matches.next() {
                Some(f)
                    if matches.next().is_none()
                        && is_sha256(&f.sha256)
                        && path_identity(&path) == path_identity(Path::new(&f.source_path)) =>
                {
                    Preimage::Present(f.sha256.clone())
                }
                None => Preimage::Unknown,
                _ => return None,
            };
            files.push(Expected {
                role,
                path,
                source: file.sha256,
                before,
                started: false,
            });
        }
        Some(Self {
            account,
            slot,
            files,
        })
    }

    fn observe(&self) -> Result<Vec<TargetRoleState>, SaveReadError> {
        self.files
            .iter()
            .map(|file| {
                let current = read_digest_if_present(file.role, &file.path)?;
                let checkpoint = match &file.before {
                    Preimage::Present(d) => Some(d.clone()),
                    Preimage::Absent | Preimage::Unknown => None,
                };
                let state = match &file.before {
                    Preimage::Unknown => RoleGeneration::Unknown,
                    Preimage::Absent if current.is_none() => RoleGeneration::AbsentBefore,
                    Preimage::Present(_) | Preimage::Absent => classify_role_state(
                        current.as_deref(),
                        Some(&file.source),
                        checkpoint.as_deref(),
                    ),
                };
                Ok(TargetRoleState {
                    role: file.role.label().to_owned(),
                    target_path: file.path.display().to_string(),
                    state,
                    current_sha256: current,
                    source_sha256: Some(file.source.clone()),
                    checkpoint_sha256: checkpoint,
                    replacement_started: file.started,
                })
            })
            .collect()
    }
}

impl SaveTransactionHost {
    /// Both journal and checkpoint belong to the directory written by this
    /// operation. A damaged journal must not silently switch to the fallback.
    fn restore_targets(&self, receipt: &OperationReceipt) -> Option<Targets> {
        let mut found = None;
        let suffix = format!("-{}", receipt.operation_id);
        for entry in fs::read_dir(self.backup_root()).ok()? {
            let entry = entry.ok()?;
            let id = entry.file_name().to_str()?.to_owned();
            if !id.ends_with(&suffix) {
                continue;
            }
            if found.is_some() || !entry.file_type().ok()?.is_dir() || !is_safe_component(&id) {
                return None;
            }
            found = Some(id);
        }
        let id = found?;
        let dir = self.backup_dir(&id);
        let b = read_manifest(&dir)?;
        match fs::read(dir.join("restore-journal.json")) {
            Ok(bytes) => {
                let journal = serde_json::from_slice::<Journal>(&bytes).ok()?;
                let (a, digest) = read_manifest(&self.backup_dir(receipt.backup_id.as_deref()?))??;
                Targets::from_journal(journal, receipt, &id, (&a, &digest), &b?.0)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Targets::from_manifests(self, receipt, &id, &b?.0)
            }
            Err(_) => None,
        }
    }

    /// A damaged source is insufficient for settlement. A verified rollback
    /// still identifies a conservative path set, including shared system data.
    fn checkpoint_scope(&self, receipt: &OperationReceipt) -> Option<Vec<PathBuf>> {
        let id = self.restore_checkpoint(&receipt.operation_id).ok()??;
        let dir = self.backup_dir(&id);
        let (b, _) = read_manifest(&dir)??;
        if b.operation_id != receipt.operation_id || b.action != "pre-restore-checkpoint" {
            return None;
        }
        crate::backup::verify_checkpoint(self.backup_root(), &id, &b).ok()?;
        let main = Path::new(
            &b.backup_files
                .iter()
                .find(|f| f.source_role == SaveRole::Main.label())?
                .source_path,
        );
        if !checked_main(main, b.steam_account_id, b.save_slot_index) {
            return None;
        }
        let paths = related_save_paths(main);
        let journal: Journal =
            serde_json::from_slice(&fs::read(dir.join("restore-journal.json")).ok()?).ok()?;
        if journal.operation_id != receipt.operation_id
            || journal.steam_account_id != b.steam_account_id
            || journal.save_slot_index != b.save_slot_index
            || journal.rollback_checkpoint_directory != id
            || !journal
                .role_results
                .iter()
                .any(|r| r.role == SaveRole::Main.label())
            || !journal.role_results.iter().all(|row| {
                paths.iter().any(|(role, path)| {
                    row.role == role.label()
                        && path_identity(&row.target_path) == path_identity(path)
                })
            })
        {
            return None;
        }
        Some(paths.into_iter().map(|(_, p)| p).collect())
    }

    pub(super) fn restore_fence(
        &self,
        receipt: &OperationReceipt,
        requested: &[PathBuf],
    ) -> Result<Option<TargetFence>, SaveReadError> {
        let targets = self.restore_targets(receipt).filter(|t| {
            t.files.iter().any(|f| {
                f.role == SaveRole::Main
                    && receipt
                        .candidate_sha256
                        .as_deref()
                        .is_none_or(|d| matches_digest(&f.source, d))
            })
        });
        let mut roles = Vec::new();
        if let Some(verified) = &targets {
            let paths = verified
                .files
                .iter()
                .map(|f| f.path.clone())
                .collect::<Vec<_>>();
            if !paths_overlap(&paths, requested) {
                return Ok(None);
            }
            roles = verified.observe()?;
        } else if self
            .checkpoint_scope(receipt)
            .is_some_and(|paths| !paths_overlap(&paths, requested))
        {
            return Ok(None);
        }
        Ok(Some(TargetFence {
            operation_id: receipt.operation_id.clone(),
            kind: receipt.kind.clone(),
            outcome: receipt.outcome,
            backup_id: receipt.backup_id.clone(),
            account_id: targets.as_ref().map(|t| t.account),
            save_slot_index: targets.as_ref().map(|t| t.slot),
            target_identified: targets.is_some(),
            roles,
        }))
    }
}

// No journal alone can establish that its target list is complete.
fn read_manifest(directory: &Path) -> Option<Option<(BackupManifest, String)>> {
    match fs::read(directory.join("backup-manifest.json")) {
        Ok(bytes) => {
            let manifest = serde_json::from_slice::<BackupManifest>(&bytes).ok()?;
            crate::backup::validate_manifest_header(&manifest).ok()?;
            Some(Some((manifest, sha256_hex(&bytes))))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(None),
        Err(_) => None,
    }
}
