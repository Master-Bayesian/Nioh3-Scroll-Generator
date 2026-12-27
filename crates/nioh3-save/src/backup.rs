//! Application-owned backup bundles: manifest, listing and recycle-bin move.
//!
//! Mirrors the shipped Python surfaces in `nioh3_scroll_editor/savegame.py`:
//! `write_backup_manifest`, `list_backup_entries` and
//! `move_backup_to_recycle_bin`, plus the `SaveApplication.backups` /
//! `recycle_backups` views that filter a bundle to one account and slot.
//!
//! A backup bundle is untrusted input. Its manifest is validated against the
//! same schema, profile, account and slot rules the restore path enforces, and a
//! directory that is a link, sits outside `backups/`, or declares a foreign
//! identity is refused rather than silently listed.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::SaveReadError;
use crate::save::sha256_hex;
use crate::transaction::{is_operation_id, is_safe_component, is_sha256, SaveRole};

/// Manifest schema every application backup carries.
pub const BACKUP_MANIFEST_SCHEMA: &str = "nioh3-scroll-backup/v2";
/// Save-layout profile the manifest must declare.
pub const SAVE_SCHEMA_PROFILE: &str = "nioh3-pc-v2.00.02-v2.01/save-layout-v1";
/// Isolate new-layout checkpoints from every historical reader.
pub const PC30001_SCHEMA_PROFILE: &str = "nioh3-pc-v3.00.01/save-layout-v2";

pub fn schema_profile(layout: crate::UserLayout) -> &'static str {
    match layout {
        crate::UserLayout::Legacy => SAVE_SCHEMA_PROFILE,
        crate::UserLayout::Pc30001 => PC30001_SCHEMA_PROFILE,
    }
}

fn known_profile(profile: &str) -> bool {
    matches!(profile, SAVE_SCHEMA_PROFILE | PC30001_SCHEMA_PROFILE)
}

/// One backed-up file, mirroring the reference `backup_files` rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupFileEntry {
    pub source_role: String,
    #[serde(default)]
    pub source_path: String,
    pub backup_file: String,
    pub size: u64,
    pub sha256: String,
}

/// The identity record written before any save write, mirroring
/// `write_backup_manifest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    pub backup_manifest_schema: String,
    pub save_schema_profile: String,
    pub operation_id: String,
    pub created_at_utc: String,
    pub action: String,
    pub steam_account_id: u64,
    pub save_slot_index: u8,
    pub backup_files: Vec<BackupFileEntry>,
}

/// One authenticated role in a selected restore source bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreSourceFileIdentity {
    pub role: SaveRole,
    pub backup_file: String,
    pub size: u64,
    pub sha256: String,
}

/// The immutable identity captured when a restore source is selected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreSourceIdentity {
    pub backup_id: String,
    pub manifest_sha256: String,
    pub account_id: u64,
    pub save_slot_index: u8,
    pub files: Vec<RestoreSourceFileIdentity>,
}

/// Reauthenticated source bytes used by one commit attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedRestoreSource {
    pub identity: RestoreSourceIdentity,
    pub files: Vec<AuthenticatedRestoreFile>,
}

/// One role's bytes after manifest and content authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedRestoreFile {
    pub identity: RestoreSourceFileIdentity,
    pub bytes: Vec<u8>,
}

/// One listed backup bundle, mirroring the reference `BackupEntry` fields the
/// product surfaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupEntry {
    pub backup_id: String,
    pub action: String,
    pub account_id: Option<u64>,
    pub save_slot_index: Option<u8>,
    pub manifest_schema: Option<String>,
    pub file_count: usize,
    pub main_save_sha256: Option<String>,
}

/// Which relative name each role occupies inside a bundle.
pub const fn role_backup_file(role: crate::transaction::SaveRole) -> &'static str {
    match role {
        crate::transaction::SaveRole::Main => "SAVEDATA.BIN",
        crate::transaction::SaveRole::GameBackup => "BACKUP.BIN",
        crate::transaction::SaveRole::System => "SYSTEMSAVEDATA.BIN",
    }
}

/// The `backups` root under one state directory.
pub fn backups_root(state_root: &Path) -> PathBuf {
    state_root.join("backups")
}

/// Write one manifest, replacing the file only after its bytes reach disk.
pub fn write_backup_manifest(
    backup_directory: &Path,
    manifest: &BackupManifest,
) -> Result<PathBuf, SaveReadError> {
    fs::create_dir_all(backup_directory).map_err(|error| SaveReadError::Io {
        path: backup_directory.display().to_string(),
        message: error.to_string(),
    })?;
    let path = backup_directory.join("backup-manifest.json");
    let text = serde_json::to_string_pretty(manifest).map_err(|error| SaveReadError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    crate::transaction::write_durable(&path, text.as_bytes())?;
    Ok(path)
}

/// Re-open a freshly persisted checkpoint against the in-memory manifest
/// derived from the reviewed generation. The on-disk manifest cannot redefine
/// either the expected files or their digests.
pub(crate) fn verify_checkpoint(
    root: &Path,
    backup_id: &str,
    expected: &BackupManifest,
) -> Result<(), SaveReadError> {
    use std::io::Read;

    let directory = validated_backup_directory_at_root(root, backup_id)?;
    let path = directory.join("backup-manifest.json");
    let io_error = |error: std::io::Error| SaveReadError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    };
    let encoded = serde_json::to_vec_pretty(expected).map_err(|error| SaveReadError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    let mut persisted = Vec::with_capacity(encoded.len());
    if fs::symlink_metadata(&path).map_err(io_error)?.is_file() {
        fs::File::open(&path)
            .map_err(io_error)?
            .take(encoded.len() as u64 + 1)
            .read_to_end(&mut persisted)
            .map_err(io_error)?;
    }
    if persisted != encoded {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: "checkpoint manifest changed after writing".to_string(),
        });
    }
    for entry in &expected.backup_files {
        let role = role_from_label(&entry.source_role)?;
        crate::transaction::read_verified_bytes(
            role,
            &directory.join(role_backup_file(role)),
            entry.size,
            &entry.sha256,
        )?;
    }
    Ok(())
}

/// Read and validate one bundle's manifest.
///
/// The bundle must be a direct child of `backups/`, must not be a link, and must
/// declare the v2 schema and the current save-layout profile.
pub fn read_backup_manifest(
    state_root: &Path,
    backup_id: &str,
) -> Result<BackupManifest, SaveReadError> {
    let directory = validated_backup_directory(state_root, backup_id)?;
    let path = directory.join("backup-manifest.json");
    let text = fs::read_to_string(&path).map_err(|_| SaveReadError::TamperedRecord {
        kind: "backup manifest",
        message: format!(
            "{} has no readable backup-manifest.json",
            directory.display()
        ),
    })?;
    let manifest: BackupManifest =
        serde_json::from_str(&text).map_err(|error| SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: error.to_string(),
        })?;
    if manifest.backup_manifest_schema != BACKUP_MANIFEST_SCHEMA {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: "the manifest does not declare the v2 schema".to_string(),
        });
    }
    if !known_profile(&manifest.save_schema_profile) {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: "the manifest save-layout profile differs from this build".to_string(),
        });
    }
    Ok(manifest)
}

/// Whether a manifest records an operation id this product writes.
///
/// Offline transactions record 32 lowercase hex characters. Live checkpoints
/// (`runtime_backup.rs`) record the live operation's id: a canonical lowercase
/// UUID for live additions and equipment, or `scroll-<millis>` /
/// `count-<millis>` for whole-scroll and remaining-count edits.
pub fn is_recorded_operation_id(value: &str) -> bool {
    if is_operation_id(value) {
        return true;
    }
    let uuid = value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
        });
    let stamped = ["scroll-", "count-"].iter().any(|prefix| {
        value.strip_prefix(prefix).is_some_and(|millis| {
            (1..=20).contains(&millis.len()) && millis.bytes().all(|byte| byte.is_ascii_digit())
        })
    });
    uuid || stamped
}

/// Authenticate every role in one restore source and freeze its identity.
///
/// Restore is deliberately stricter than listing: the main save must be
/// present, each role at most once, every path must be unique and local to the
/// bundle, and the bytes must match the manifest before a plan may be issued.
/// A live checkpoint holds only the main save; restoring it replaces exactly
/// that file and leaves the game's own backup and the system save untouched,
/// which is the inverse of the main-only write it guarded.
pub fn authenticate_restore_source(
    backup_root: &Path,
    backup_id: &str,
    save_path: &Path,
) -> Result<AuthenticatedRestoreSource, SaveReadError> {
    let directory = validated_backup_directory_at_root(backup_root, backup_id)?;
    let manifest_path = directory.join("backup-manifest.json");
    let manifest_bytes = fs::read(&manifest_path).map_err(|_| SaveReadError::TamperedRecord {
        kind: "backup manifest",
        message: format!(
            "{} has no readable backup-manifest.json",
            directory.display()
        ),
    })?;
    let manifest: BackupManifest =
        serde_json::from_slice(&manifest_bytes).map_err(|error| SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: error.to_string(),
        })?;
    validate_manifest_header(&manifest)?;
    if !is_recorded_operation_id(&manifest.operation_id) {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: "the manifest operation id is not one this product records".to_string(),
        });
    }
    let account_id = crate::paths::account_id_from_save_path(save_path)?;
    let save_slot_index = crate::paths::save_slot_index_from_path(save_path)?;
    if manifest.steam_account_id != account_id || manifest.save_slot_index != save_slot_index {
        return Err(SaveReadError::PlanTargetMismatch {
            expected: format!(
                "backup account {} slot {}",
                manifest.steam_account_id, manifest.save_slot_index
            ),
            actual: format!("target account {account_id} slot {save_slot_index}"),
        });
    }

    let mut declared: Vec<(SaveRole, &BackupFileEntry)> = Vec::new();
    let mut seen_roles: Vec<SaveRole> = Vec::new();
    let mut seen_names: Vec<&str> = Vec::new();
    for entry in &manifest.backup_files {
        let role = role_from_label(&entry.source_role)?;
        if seen_roles.contains(&role) {
            return Err(SaveReadError::TamperedRecord {
                kind: "backup manifest",
                message: format!("role {} is declared more than once", entry.source_role),
            });
        }
        if !is_safe_component(&entry.backup_file)
            || seen_names.contains(&entry.backup_file.as_str())
        {
            return Err(SaveReadError::TamperedRecord {
                kind: "backup manifest",
                message: format!("backup path {:?} is unsafe or aliased", entry.backup_file),
            });
        }
        let canonical = role_backup_file(role);
        if entry.backup_file != canonical {
            return Err(SaveReadError::TamperedRecord {
                kind: "backup manifest",
                message: format!(
                    "role {} must use canonical backup path {canonical}",
                    entry.source_role
                ),
            });
        }
        if !is_sha256(&entry.sha256) {
            return Err(SaveReadError::TamperedRecord {
                kind: "backup manifest",
                message: format!("{} has an invalid SHA-256", entry.backup_file),
            });
        }
        seen_roles.push(role);
        seen_names.push(entry.backup_file.as_str());
        declared.push((role, entry));
    }
    if !seen_roles.contains(&SaveRole::Main) {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: format!(
                "the restore bundle is missing role {}",
                SaveRole::Main.label()
            ),
        });
    }

    for (role, entry) in &declared {
        crate::transaction::validate_save_length(
            *role,
            &directory.join(&entry.backup_file),
            entry.size,
        )?;
    }

    let mut files = Vec::with_capacity(declared.len());
    for role in [SaveRole::Main, SaveRole::GameBackup, SaveRole::System] {
        let Some(entry) = declared
            .iter()
            .find(|(declared_role, _)| *declared_role == role)
            .map(|(_, entry)| *entry)
        else {
            continue;
        };
        let path = directory.join(&entry.backup_file);
        let metadata = fs::symlink_metadata(&path).map_err(|error| SaveReadError::Io {
            path: path.display().to_string(),
            message: error.to_string(),
        })?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(SaveReadError::TamperedRecord {
                kind: "backup manifest",
                message: format!("{} is missing or is not a regular file", path.display()),
            });
        }
        let bytes = crate::transaction::read_save_bytes(role, &path, Some(entry.size))?;
        let digest = sha256_hex(&bytes);
        if !digest.eq_ignore_ascii_case(&entry.sha256) {
            return Err(SaveReadError::IntegrityMismatch {
                path: path.display().to_string(),
                expected: entry.sha256.to_ascii_lowercase(),
                actual: digest,
            });
        }
        if role == SaveRole::Main {
            let plaintext = crate::crypto::decrypt_container(&bytes)?;
            let source = crate::save::DecryptedSave::new(plaintext)?;
            if schema_profile(source.layout()) != manifest.save_schema_profile {
                return Err(SaveReadError::TamperedRecord {
                    kind: "restore source",
                    message: "the backup revision disagrees with its declared layout".to_owned(),
                });
            }
            // An import replaces the entire character. Restore the authenticated
            // preimage using its own layout, even if the imported file is older.
            // Account, slot, role, manifest, file hashes and revision are bound above.
        }
        files.push(AuthenticatedRestoreFile {
            identity: RestoreSourceFileIdentity {
                role,
                backup_file: entry.backup_file.clone(),
                size: entry.size,
                sha256: digest,
            },
            bytes,
        });
    }
    let identity = RestoreSourceIdentity {
        backup_id: backup_id.to_string(),
        manifest_sha256: sha256_hex(&manifest_bytes),
        account_id,
        save_slot_index,
        files: files.iter().map(|file| file.identity.clone()).collect(),
    };
    Ok(AuthenticatedRestoreSource { identity, files })
}

/// Reauthenticate a selected bundle and require the frozen identity to match.
pub fn reauthenticate_restore_source(
    backup_root: &Path,
    expected: &RestoreSourceIdentity,
    save_path: &Path,
) -> Result<AuthenticatedRestoreSource, SaveReadError> {
    let authenticated = authenticate_restore_source(backup_root, &expected.backup_id, save_path)?;
    if authenticated.identity != *expected {
        return Err(SaveReadError::TamperedRecord {
            kind: "restore source",
            message: "the selected restore bundle changed after preparation".to_string(),
        });
    }
    Ok(authenticated)
}

pub(crate) fn validate_manifest_header(manifest: &BackupManifest) -> Result<(), SaveReadError> {
    if manifest.backup_manifest_schema != BACKUP_MANIFEST_SCHEMA {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: "the manifest does not declare the v2 schema".to_string(),
        });
    }
    if !known_profile(&manifest.save_schema_profile) {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: "the manifest save-layout profile differs from this build".to_string(),
        });
    }
    Ok(())
}

fn role_from_label(label: &str) -> Result<SaveRole, SaveReadError> {
    match label {
        "main_save" => Ok(SaveRole::Main),
        "game_backup" => Ok(SaveRole::GameBackup),
        "system_save" => Ok(SaveRole::System),
        _ => Err(SaveReadError::TamperedRecord {
            kind: "backup manifest",
            message: format!("unknown restore role {label:?}"),
        }),
    }
}

/// Resolve one bundle directory, refusing links and escaped identifiers.
pub(crate) fn validated_backup_directory(
    state_root: &Path,
    backup_id: &str,
) -> Result<PathBuf, SaveReadError> {
    validated_backup_directory_at_root(&backups_root(state_root), backup_id)
}

fn validated_backup_directory_at_root(
    root: &Path,
    backup_id: &str,
) -> Result<PathBuf, SaveReadError> {
    if !is_safe_component(backup_id) {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup",
            message: format!("backup id {backup_id:?} escapes the managed backups root"),
        });
    }
    let candidate = root.join(backup_id);
    let metadata = fs::symlink_metadata(&candidate).map_err(|error| SaveReadError::Io {
        path: candidate.display().to_string(),
        message: error.to_string(),
    })?;
    if metadata.file_type().is_symlink() {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup",
            message: format!("{backup_id} is a link to another location"),
        });
    }
    if !metadata.is_dir() {
        return Err(SaveReadError::TamperedRecord {
            kind: "backup",
            message: format!("{backup_id} is not a directory"),
        });
    }
    Ok(candidate)
}

/// List the direct child bundles of `backups/`, newest name first.
///
/// Mirrors `list_backup_entries`: links and non-directories are skipped, an
/// unreadable manifest still yields an entry (with no identity), and the main
/// digest comes from the manifest when present, otherwise from the file.
pub fn list_backup_entries(state_root: &Path) -> Result<Vec<BackupEntry>, SaveReadError> {
    Ok(scan_backups(state_root, |_| true, usize::MAX)?
        .into_iter()
        .map(|listing| listing.entry)
        .collect())
}

/// Return matching validated bundles with the directory timestamp captured during enumeration.
pub fn backup_page(
    state_root: &Path,
    account: u64,
    slot: u8,
    installed: bool,
) -> Result<Vec<ListedBackup>, SaveReadError> {
    scan_backups(
        state_root,
        |manifest| {
            manifest.is_some_and(|m| {
                m.steam_account_id == account
                    && m.save_slot_index == slot
                    && (installed || m.save_schema_profile != PC30001_SCHEMA_PROFILE)
            })
        },
        256,
    )
}

/// Read-only directory evidence. Restore and recycle revalidate the selected bundle.
pub struct ListedBackup {
    pub entry: BackupEntry,
    /// Retained for dependency checks even if the directory has been renamed.
    pub operation_id: Option<String>,
    pub save_schema_profile: Option<String>,
    pub modified: Option<std::time::SystemTime>,
}

fn scan_backups(
    state_root: &Path,
    include: impl Fn(Option<&BackupManifest>) -> bool,
    limit: usize,
) -> Result<Vec<ListedBackup>, SaveReadError> {
    let root = backups_root(state_root);
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(&root).map_err(|error| SaveReadError::Io {
        path: root.display().to_string(),
        message: error.to_string(),
    })? {
        let entry = entry.map_err(|error| SaveReadError::Io {
            path: root.display().to_string(),
            message: error.to_string(),
        })?;
        let metadata = entry.metadata().map_err(|error| SaveReadError::Io {
            path: entry.path().display().to_string(),
            message: error.to_string(),
        })?;
        if metadata.is_dir() {
            names.push((
                entry.file_name().to_string_lossy().to_string(),
                metadata.modified().ok(),
            ));
        }
    }
    names.sort();
    names.reverse();
    let mut entries = Vec::with_capacity(names.len().min(limit));
    for (name, modified) in names {
        let directory = root.join(&name);
        let manifest = read_backup_manifest(state_root, &name).ok();
        if !include(manifest.as_ref()) {
            continue;
        }
        let file_count = fs::read_dir(&directory)
            .map(|iterator| {
                iterator
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().is_file())
                    .count()
            })
            .unwrap_or(0);
        let main_save_sha256 = match manifest.as_ref() {
            Some(manifest) => manifest
                .backup_files
                .iter()
                .find(|item| item.backup_file == "SAVEDATA.BIN")
                .map(|item| item.sha256.to_ascii_uppercase()),
            None => crate::transaction::read_digest_if_present(
                SaveRole::Main,
                &directory.join("SAVEDATA.BIN"),
            )
            .ok()
            .flatten()
            .map(|digest| digest.to_ascii_uppercase()),
        };
        entries.push(ListedBackup {
            operation_id: manifest.as_ref().map(|m| m.operation_id.clone()),
            entry: BackupEntry {
                backup_id: name,
                action: manifest
                    .as_ref()
                    .map(|manifest| manifest.action.clone())
                    .unwrap_or_else(|| "unknown".to_string()),
                account_id: manifest.as_ref().map(|manifest| manifest.steam_account_id),
                save_slot_index: manifest.as_ref().map(|manifest| manifest.save_slot_index),
                manifest_schema: manifest
                    .as_ref()
                    .map(|manifest| manifest.backup_manifest_schema.clone()),
                file_count,
                main_save_sha256,
            },
            save_schema_profile: manifest.map(|manifest| manifest.save_schema_profile),
            modified,
        });
        if entries.len() == limit {
            break;
        }
    }
    Ok(entries)
}

/// Backups belonging to one account and character slot.
pub fn list_backups_for(
    state_root: &Path,
    account_id: u64,
    save_slot: u8,
) -> Result<Vec<BackupEntry>, SaveReadError> {
    Ok(backup_page(state_root, account_id, save_slot, true)?
        .into_iter()
        .map(|listing| listing.entry)
        .collect())
}

/// Move one application-owned bundle to the recycle bin.
///
/// Mirrors `move_backup_to_recycle_bin`: only a validated direct child of
/// `backups/` is accepted, and on Windows the move is a shell delete with undo
/// so the bundle stays recoverable. On any other platform the operation refuses
/// rather than deleting.
pub fn move_backup_to_recycle_bin(state_root: &Path, backup_id: &str) -> Result<(), SaveReadError> {
    let manifest = read_backup_manifest(state_root, backup_id)?;
    let main = manifest
        .backup_files
        .iter()
        .find(|file| file.source_role == crate::transaction::SaveRole::Main.label())
        .ok_or(SaveReadError::BackupRequired)?;
    let path = Path::new(&main.source_path);
    if !path.is_absolute()
        || !path.is_file()
        || crate::paths::account_id_from_save_path(path)? != manifest.steam_account_id
        || crate::paths::save_slot_index_from_path(path)? != manifest.save_slot_index
    {
        return Err(SaveReadError::BackupRequired);
    }
    crate::transaction::SaveTransactionHost::for_backup_management(state_root).recycle_backups(
        state_root,
        path,
        &[backup_id.to_owned()],
        true,
    )
}

/// Only call from the locked batch after checking every selected directory.
pub(crate) fn recycle_verified_directory(
    state_root: &Path,
    backup_id: &str,
) -> Result<(), SaveReadError> {
    let directory = validated_backup_directory(state_root, backup_id)?;
    if !cfg!(windows) {
        return Err(SaveReadError::InvalidTransform {
            message: "Windows recycle-bin deletion is only available on Windows".to_string(),
        });
    }
    #[cfg(windows)]
    {
        windows_recycle(&directory)
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

#[cfg(windows)]
fn windows_recycle(directory: &Path) -> Result<(), SaveReadError> {
    use std::os::windows::ffi::OsStrExt;

    const FO_DELETE: u32 = 0x0003;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_SILENT: u16 = 0x0004;

    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: *mut core::ffi::c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut core::ffi::c_void,
        lpsz_progress_title: *const u16,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(operation: *mut ShFileOpStructW) -> i32;
    }

    let mut source: Vec<u16> = directory.as_os_str().encode_wide().collect();
    source.push(0);
    source.push(0);
    let mut operation = ShFileOpStructW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: source.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT,
        f_any_operations_aborted: 0,
        h_name_mappings: std::ptr::null_mut(),
        lpsz_progress_title: std::ptr::null(),
    };
    // SAFETY: `source` is a double-null-terminated wide buffer that outlives the
    // call, and `operation` is a correctly sized, initialized structure.
    let result = unsafe { SHFileOperationW(&mut operation) };
    if result != 0 {
        return Err(SaveReadError::Io {
            path: directory.display().to_string(),
            message: format!("Windows refused the recycle-bin move with code {result}"),
        });
    }
    if operation.f_any_operations_aborted != 0 {
        return Err(SaveReadError::Io {
            path: directory.display().to_string(),
            message: "the recycle-bin move was cancelled".to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::transaction::SaveRole;

    fn temp_root(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("nioh3-backup-{label}-{nanos}"));
        fs::create_dir_all(&root).expect("temp root");
        root
    }

    fn manifest(action: &str) -> BackupManifest {
        BackupManifest {
            backup_manifest_schema: BACKUP_MANIFEST_SCHEMA.to_string(),
            save_schema_profile: SAVE_SCHEMA_PROFILE.to_string(),
            operation_id: "a".repeat(32),
            created_at_utc: "2026-01-01T00:00:00Z".to_string(),
            action: action.to_string(),
            steam_account_id: 76561198000000000,
            save_slot_index: 3,
            backup_files: vec![BackupFileEntry {
                source_role: "main_save".to_string(),
                source_path: "virt".to_string(),
                backup_file: "SAVEDATA.BIN".to_string(),
                size: 4,
                sha256: sha256_hex(b"main").to_ascii_uppercase(),
            }],
        }
    }

    #[test]
    fn listing_reports_identity_and_filters_by_slot() {
        let root = temp_root("list");
        let bundle = backups_root(&root).join("20260101-000000");
        fs::create_dir_all(&bundle).expect("bundle");
        fs::write(bundle.join("SAVEDATA.BIN"), b"main").expect("main");
        write_backup_manifest(&bundle, &manifest("v2-local-edit")).expect("manifest");
        let entries = list_backup_entries(&root).expect("list");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].action, "v2-local-edit");
        assert_eq!(entries[0].account_id, Some(76561198000000000));
        assert_eq!(entries[0].save_slot_index, Some(3));
        assert_eq!(
            list_backups_for(&root, 76561198000000000, 3).unwrap().len(),
            1
        );
        assert_eq!(
            list_backups_for(&root, 76561198000000000, 4).unwrap().len(),
            0
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn page_filters_profiles_before_count_and_limit() {
        let root = temp_root("pages");
        let page = |installed| backup_page(&root, 76561198000000000, 3, installed).unwrap();
        assert!(page(false).is_empty());
        for index in 0..260 {
            let bundle = backups_root(&root).join(format!("bundle-{index:03}"));
            fs::create_dir_all(&bundle).unwrap();
            let mut entry = manifest("page");
            if index >= 257 {
                entry.save_schema_profile = PC30001_SCHEMA_PROFILE.to_string();
            }
            write_backup_manifest(&bundle, &entry).unwrap();
            if index == 49 {
                assert_eq!(page(false).len(), 50);
            }
        }
        let legacy = page(false);
        assert_eq!(legacy.len(), 256);
        assert_eq!(legacy[0].entry.backup_id, "bundle-256");
        assert_eq!(legacy[255].entry.backup_id, "bundle-001");
        assert_eq!(legacy[0].entry.file_count, 1);
        assert!(legacy[0].modified.is_some());
        let installed = page(true);
        assert_eq!(installed[0].entry.backup_id, "bundle-259");
        assert_eq!(
            installed[0].save_schema_profile.as_deref(),
            Some(PC30001_SCHEMA_PROFILE)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_foreign_manifest_schema_is_refused() {
        let root = temp_root("schema");
        let bundle = backups_root(&root).join("old");
        fs::create_dir_all(&bundle).expect("bundle");
        let mut value = manifest("v1");
        value.backup_manifest_schema = "nioh3-scroll-backup/v1".to_string();
        write_backup_manifest(&bundle, &value).expect("manifest");
        assert!(read_backup_manifest(&root, "old").is_err());
        // The listing still reports the bundle, with no identity.
        let entries = list_backup_entries(&root).expect("list");
        assert_eq!(entries[0].account_id, None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_escaping_backup_id_is_refused() {
        let root = temp_root("escape");
        assert!(read_backup_manifest(&root, "../elsewhere").is_err());
        assert!(read_backup_manifest(&root, "..\\elsewhere").is_err());
        assert!(move_backup_to_recycle_bin(&root, "../elsewhere").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn role_names_match_the_reference_bundle_layout() {
        assert_eq!(role_backup_file(SaveRole::Main), "SAVEDATA.BIN");
        assert_eq!(role_backup_file(SaveRole::GameBackup), "BACKUP.BIN");
        assert_eq!(role_backup_file(SaveRole::System), "SYSTEMSAVEDATA.BIN");
    }
}
