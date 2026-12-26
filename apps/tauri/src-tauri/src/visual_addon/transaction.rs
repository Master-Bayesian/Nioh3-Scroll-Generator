use super::{
    atomic_write, changed, digest, discard_verified, file_id, hold_directory, invalid, io,
    move_verified, open_read, read_file, reject_links, revision, stream_file, FileId, Revision,
    FILE_LIMIT,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};

const RECORD_LIMIT: u64 = 1024 * 1024;
pub(super) const MAX_FILES: usize = 256;
pub(super) const MAX_TOTAL: u64 = 512 * 1024 * 1024;

fn recovery() -> String {
    invalid("VISUAL_RECOVERY_REQUIRED")
}

fn budget() -> String {
    invalid("VISUAL_FILE_INVALID")
}

pub(super) fn bounded_json<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    let bytes = serde_json::to_vec(value).map_err(io)?;
    if bytes.len() as u64 >= RECORD_LIMIT {
        return Err(budget());
    }
    Ok(bytes)
}

pub(super) fn add_size(total: u64, file_len: u64) -> Result<u64, String> {
    if file_len > FILE_LIMIT || total > MAX_TOTAL.saturating_sub(file_len) {
        return Err(budget());
    }
    Ok(total + file_len)
}

fn new_id() -> String {
    format!(
        "{}-{}",
        chrono::Utc::now().format("%Y%m%dT%H%M%S%3f"),
        uuid::Uuid::new_v4().simple()
    )
}

fn valid_id(id: &str) -> bool {
    id.len() == 51
        && id.bytes().enumerate().all(|(index, b)| match index {
            8 => b == b'T',
            18 => b == b'-',
            0..=7 | 9..=17 => b.is_ascii_digit(),
            _ => b.is_ascii_hexdigit(),
        })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Snapshot {
    backup: String,
    sha256: String,
    // Legacy active manifests have only the hash. New entries additionally
    // bind the installed object, including same-hash external replacements.
    #[serde(default)]
    identity: Option<FileId>,
}

impl Snapshot {
    fn matches(&self, rev: &Revision) -> bool {
        self.sha256 == rev.sha256 && self.identity.as_ref().is_none_or(|id| *id == rev.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Change {
    name: String,
    before: Option<Snapshot>,
    after: Option<Snapshot>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Transaction {
    directory: FileId,
    previous: Option<String>,
    previous_sha256: Option<String>,
    incoming: String,
    uninstall: bool,
    changes: Vec<Change>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Manifest {
    pub(super) id: String,
    pub(super) game_dir: PathBuf,
    // Only this cumulative baseline is used for uninstall. The transaction
    // records this particular update's before/after pairs for crash recovery.
    entries: Vec<Change>,
    #[serde(default)]
    transaction: Option<Transaction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Planned,
    Intent,
    Applied,
    Reverted,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pending {
    id: String,
    #[serde(default)]
    game_dir: PathBuf,
    #[serde(default)]
    manifest_sha256: String,
    #[serde(default)]
    phases: Vec<Phase>,
    // v0.8.26 recorded changes directly, with no target or manifest binding.
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "changes")]
    legacy_changes: Option<Vec<Change>>,
}

impl Pending {
    fn legacy_unbound(&self) -> bool {
        self.legacy_changes.is_some()
            && self.game_dir.as_os_str().is_empty()
            && self.manifest_sha256.is_empty()
            && self.phases.is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Staging {
    id: String,
    game_dir: PathBuf,
    directory: FileId,
    incoming: String,
    changes: Vec<Change>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
enum Ownership {
    #[default]
    Bound,
    Retired,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    ownership: Ownership,
    active_backup: Option<String>,
    #[serde(default)]
    active_sha256: Option<String>,
    pending: Option<Pending>,
    #[serde(default)]
    staging: Option<Staging>,
    // Only an abandoned, never-promoted stage can reach this idle cleanup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orphans: Option<Staging>,
    #[serde(default)]
    cleanup: Option<Pending>,
    #[serde(default)]
    settings_pending: bool,
}

pub(super) enum Recovery {
    Idle,
    LegacyUnbound,
    Bound { blocked: Vec<String> },
}

enum Reversal {
    Untouched,
    Restore {
        current: Option<Revision>,
        displaced: Option<Revision>,
    },
}

#[derive(Clone, Debug, Default, Serialize)]
pub(super) struct Receipt {
    pub active_backup: Option<String>,
    pub pending_recovery: bool,
    pub settings_pending: bool,
}

impl State {
    fn receipt(&self) -> Receipt {
        Receipt {
            active_backup: self.active_backup.clone(),
            pending_recovery: self.pending.is_some()
                || self.staging.is_some()
                || self.cleanup.is_some()
                || self.orphans.is_some(),
            settings_pending: self.settings_pending,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Owner {
    #[serde(default)]
    ownership: Ownership,
    game_dir: PathBuf,
    directory: FileId,
    root: PathBuf,
    root_id: FileId,
}

pub(super) struct Store {
    pub(super) game: PathBuf,
    pub(super) directory: FileId,
    root: PathBuf,
    state_path: PathBuf,
    owner_path: PathBuf,
    _directory: File,
    root_handle: File,
    _lock: File,
    #[cfg(test)]
    pub(super) fail_state_write: std::cell::Cell<Option<usize>>,
}

pub(super) struct Plan {
    pub(super) name: String,
    pub(super) expected: Option<Revision>,
    pub(super) bytes: Option<Vec<u8>>,
}

pub(super) fn checked_name(name: &str) -> Result<(), String> {
    let path = Path::new(name);
    let lower = name.to_ascii_lowercase();
    if !matches!(
        path.components().next(),
        Some(std::path::Component::Normal(_))
    ) || path.file_name().and_then(|part| part.to_str()) != Some(name)
        || name.contains(['/', '\\', ':', '\0'])
        || name.ends_with(['.', ' '])
        || name.encode_utf16().count() > 255
        || !(lower == super::DXGI || lower.ends_with(".addon") || lower.ends_with(".addon64"))
    {
        return Err(budget());
    }
    Ok(())
}

fn validate_changes(changes: &[Change]) -> Result<(), String> {
    let mut names = BTreeSet::new();
    if changes.len() > MAX_FILES {
        return Err(budget());
    }
    for entry in changes {
        checked_name(&entry.name)?;
        if !names.insert(entry.name.to_lowercase()) {
            return Err(recovery());
        }
        for image in entry.before.iter().chain(&entry.after) {
            if !valid_id(&image.backup)
                || !super::install_source::is_valid_sha256_hex(&image.sha256)
                || image.identity.as_ref().is_some_and(|id| {
                    id.0.len() != 48 || !id.0.bytes().all(|c| c.is_ascii_hexdigit())
                })
            {
                return Err(recovery());
            }
        }
    }
    Ok(())
}

fn merged_entries(active: Option<&Manifest>, tx: &Transaction) -> Result<Vec<Change>, String> {
    let mut entries: BTreeMap<_, _> = active
        .into_iter()
        .flat_map(|m| &m.entries)
        .map(|entry| (entry.name.to_lowercase(), entry.clone()))
        .collect();
    for change in &tx.changes {
        let key = change.name.to_lowercase();
        let old = entries.get(&key);
        if let Some(entry) = old {
            if let Some(before) = &change.before {
                let installed = entry.after.as_ref().ok_or_else(recovery)?;
                if before.sha256 != installed.sha256
                    || (installed.identity.is_some() && before.identity != installed.identity)
                {
                    return Err(recovery());
                }
            }
        }
        if tx.uninstall {
            let old = old.ok_or_else(recovery)?;
            if old.before.as_ref().map(|s| (&s.backup, &s.sha256))
                != change.after.as_ref().map(|s| (&s.backup, &s.sha256))
            {
                return Err(recovery());
            }
            entries.remove(&key);
        } else {
            if change
                .after
                .as_ref()
                .is_some_and(|after| after.backup != tx.incoming)
            {
                return Err(recovery());
            }
            let baseline = old.map_or_else(|| change.before.clone(), |entry| entry.before.clone());
            entries.insert(
                key,
                Change {
                    name: change.name.clone(),
                    before: baseline,
                    after: change.after.clone(),
                },
            );
        }
    }
    let merged: Vec<_> = entries.into_values().collect();
    validate_changes(&merged)?;
    Ok(merged)
}

impl Store {
    #[cfg(test)]
    pub(super) fn open(game: PathBuf, root: &Path) -> Result<Self, String> {
        Self::open_profile(game, root, root)
    }

    pub(super) fn open_profile(game: PathBuf, profile: &Path, data: &Path) -> Result<Self, String> {
        reject_links(&game)?;
        let game = game.canonicalize().map_err(io)?;
        let held = hold_directory(&game)?;
        let directory = file_id(&held)?;
        let key = digest(game.to_string_lossy().to_lowercase().as_bytes());
        // A profile-stable lock and pointer prevent a change of data folder
        // from silently creating a second history. Never recreate a lost owner.
        let indexes = profile.join("visual-addon").join("games");
        reject_links(&indexes)?;
        fs::create_dir_all(&indexes).map_err(io)?;
        let owner_path = indexes.join(format!("{key}.owner.json"));
        let lock_path = indexes.join(format!("{key}.lock"));
        reject_links(&lock_path)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let lock = options.open(lock_path).map_err(io)?;
        let owner = read_file(&owner_path, RECORD_LIMIT - 1)?
            .map(|bytes| serde_json::from_slice::<Owner>(&bytes).map_err(|_| recovery()))
            .transpose()?;
        if owner.as_ref().is_some_and(|binding| {
            binding.game_dir != game
                || !binding.root.is_absolute()
                || binding.root.file_name().is_none_or(|n| n != "visual-addon")
        }) {
            return Err(recovery());
        }
        let retired = owner
            .as_ref()
            .is_some_and(|o| o.ownership == Ownership::Retired);
        let bound = owner.as_ref().filter(|_| !retired);
        let root = if let Some(binding) = bound {
            if binding.directory != directory {
                return Err(recovery());
            }
            binding.root.clone()
        } else {
            let root = data.join("visual-addon");
            reject_links(&root)?;
            let legacy = indexes.join(format!("{key}.json"));
            let current = root.join("games").join(format!("{key}.json"));
            let root = if !retired && legacy.try_exists().map_err(io)? {
                if current.try_exists().map_err(io)?
                    && legacy.canonicalize().map_err(io)? != current.canonicalize().map_err(io)?
                {
                    return Err(recovery());
                }
                profile.join("visual-addon")
            } else {
                root
            };
            reject_links(&root.join("games"))?;
            fs::create_dir_all(root.join("games")).map_err(io)?;
            root.canonicalize().map_err(io)?
        };
        let root_handle = hold_directory(&root)?;
        let state_path = root.join("games").join(format!("{key}.json"));
        reject_links(&state_path)?;
        let root_id = file_id(&root_handle)?;
        if bound.is_some_and(|binding| root_id != binding.root_id || !state_path.is_file()) {
            return Err(recovery());
        }
        let store = Self {
            game,
            directory,
            root,
            state_path,
            owner_path,
            _directory: held,
            root_handle,
            _lock: lock,
            #[cfg(test)]
            fail_state_write: std::cell::Cell::new(None),
        };
        if store.state_path.try_exists().map_err(io)? {
            let state = store.state()?;
            if retired && state.ownership != Ownership::Retired {
                // Never adopt unrelated history from a newly selected data root.
                return Err(recovery());
            }
            if state.ownership == Ownership::Retired && !retired {
                // Retry an interrupted retirement after the clean state was synced.
                store.write_owner(Ownership::Retired)?;
            } else if owner.is_none()
                && !state.pending.as_ref().is_some_and(Pending::legacy_unbound)
            {
                store.active_for(&state)?;
                store.write_owner(Ownership::Bound)?;
            }
        }
        Ok(store)
    }

    fn write_owner(&self, ownership: Ownership) -> Result<(), String> {
        let owner = Owner {
            ownership,
            game_dir: self.game.clone(),
            directory: self.directory.clone(),
            root: self.root.clone(),
            root_id: file_id(&self.root_handle)?,
        };
        atomic_write(&self.owner_path, &bounded_json(&owner)?)
    }

    fn activate(&self, state: &mut State) -> Result<(), String> {
        if state.ownership == Ownership::Retired {
            // No directory or history is adopted on inspection alone. Rebind
            // only after a complete inventory and before any staging intent.
            super::Inventory::read(&self.game)?;
            if !self.state_path.try_exists().map_err(io)? {
                atomic_write(&self.state_path, &bounded_json(state)?)?;
            }
            self.write_owner(Ownership::Bound)?;
            state.ownership = Ownership::Bound;
        }
        Ok(())
    }

    fn backup(&self, id: &str) -> Result<PathBuf, String> {
        if !valid_id(id) {
            return Err(recovery());
        }
        let dir = self.root.join("backups").join(id);
        reject_links(&dir)?;
        Ok(dir)
    }

    fn state(&self) -> Result<State, String> {
        let Some(bytes) = read_file(&self.state_path, RECORD_LIMIT - 1)? else {
            let mut state = State::default();
            if let Some(bytes) = read_file(&self.owner_path, RECORD_LIMIT - 1)? {
                let owner = serde_json::from_slice::<Owner>(&bytes).map_err(|_| recovery())?;
                if owner.ownership != Ownership::Retired || owner.game_dir != self.game {
                    return Err(recovery());
                }
                state.ownership = Ownership::Retired;
            }
            return Ok(state);
        };
        let state: State = serde_json::from_slice(&bytes).map_err(|_| recovery())?;
        if state.pending.is_some() as u8
            + state.staging.is_some() as u8
            + state.cleanup.is_some() as u8
            + state.orphans.is_some() as u8
            > 1
            || (state.active_backup.is_none() && state.active_sha256.is_some())
            || (state.ownership == Ownership::Retired
                && (state.active_backup.is_some()
                    || state.receipt().pending_recovery
                    || state.settings_pending))
        {
            return Err(recovery());
        }
        Ok(state)
    }

    fn write_state(&self, state: &State) -> Result<(), String> {
        #[cfg(test)]
        if let Some(remaining) = self.fail_state_write.get() {
            self.fail_state_write.set(remaining.checked_sub(1));
            if remaining == 0 {
                return Err(invalid("VISUAL_IO_FAILED"));
            }
        }
        reject_links(&self.state_path)?;
        let first = !self.owner_path.try_exists().map_err(io)?;
        atomic_write(&self.state_path, &bounded_json(state)?)?;
        // Retire the profile pointer only after the clean state is durable.
        // An interrupted publication is replayed on the next verified open.
        if first || state.ownership == Ownership::Retired {
            self.write_owner(state.ownership)?;
        }
        Ok(())
    }

    pub(super) fn receipt(&self) -> Result<Receipt, String> {
        Ok(self.state()?.receipt())
    }

    pub(super) fn revision(&self) -> Result<String, String> {
        let state = self.state()?;
        let legacy_hash = match (&state.active_backup, &state.active_sha256) {
            (Some(id), None) => {
                let path = self.backup(id)?.join("manifest.json");
                Some(
                    revision(&path, RECORD_LIMIT - 1)?
                        .ok_or_else(recovery)?
                        .sha256,
                )
            }
            _ => None,
        };
        let root_id = file_id(&self.root_handle)?;
        let owner = revision(&self.owner_path, RECORD_LIMIT - 1)?;
        Ok(digest(
            &serde_json::to_vec(&(&self.root, root_id, owner, state, legacy_hash)).map_err(io)?,
        ))
    }

    #[cfg(test)]
    pub(super) fn pending(&self) -> Result<bool, String> {
        Ok(self.receipt()?.pending_recovery)
    }

    fn manifest(&self, id: &str, hash: Option<&str>) -> Result<Manifest, String> {
        let path = self.backup(id)?.join("manifest.json");
        let bytes = read_file(&path, RECORD_LIMIT - 1)?.ok_or_else(recovery)?;
        if hash.is_some_and(|expected| digest(&bytes) != expected) {
            return Err(recovery());
        }
        let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|_| recovery())?;
        if manifest.game_dir != self.game || manifest.id != id {
            return Err(recovery());
        }
        validate_changes(&manifest.entries)?;
        if let Some(tx) = &manifest.transaction {
            if tx.directory != self.directory
                || !valid_id(&tx.incoming)
                || tx.incoming == id
                || tx.changes.is_empty()
            {
                return Err(recovery());
            }
            validate_changes(&tx.changes)?;
            for change in &tx.changes {
                if change
                    .before
                    .as_ref()
                    .is_some_and(|s| s.backup != id || s.identity.is_none())
                    || change.after.as_ref().is_some_and(|s| s.identity.is_none())
                {
                    return Err(recovery());
                }
            }
        }
        Ok(manifest)
    }

    fn active_for(&self, state: &State) -> Result<Option<Manifest>, String> {
        state
            .active_backup
            .as_deref()
            .map(|id| self.manifest(id, state.active_sha256.as_deref()))
            .transpose()
    }

    pub(super) fn active(&self) -> Result<Option<Manifest>, String> {
        self.active_for(&self.state()?)
    }

    pub(super) fn managed_hash<'a>(&self, manifest: &'a Manifest, name: &str) -> Option<&'a str> {
        manifest
            .entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
            .and_then(|entry| entry.after.as_ref().map(|s| s.sha256.as_str()))
    }

    pub(super) fn drift(&self, active: Option<&Manifest>) -> Result<Drift, String> {
        let mut result = Drift::default();
        let mut bytes = 0;
        for entry in active.into_iter().flat_map(|m| &m.entries) {
            let current = revision(
                &self.game.join(&entry.name),
                FILE_LIMIT.min(MAX_TOTAL - bytes),
            )?;
            bytes += current.as_ref().map_or(0, |r| r.len);
            match (&entry.after, current) {
                (None, None) => {}
                (Some(expected), Some(ref rev)) if expected.matches(rev) => {}
                (Some(_), None) => result.missing.push(entry.name.clone()),
                _ => result.modified.push(entry.name.clone()),
            }
        }
        Ok(result)
    }

    pub(super) fn repair_bytes(&self, active: &Manifest, name: &str) -> Result<Vec<u8>, String> {
        let snapshot = active
            .entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
            .and_then(|entry| entry.after.as_ref())
            .ok_or_else(recovery)?;
        let mut bytes = Vec::new();
        self.stream_snapshot(name, snapshot, &mut bytes, FILE_LIMIT)?;
        Ok(bytes)
    }

    fn stream_snapshot(
        &self,
        name: &str,
        snapshot: &Snapshot,
        out: &mut impl Write,
        limit: u64,
    ) -> Result<u64, String> {
        checked_name(name)?;
        let path = self.backup(&snapshot.backup)?.join(name);
        let mut file = open_read(&path)?.ok_or_else(recovery)?;
        let rev = stream_file(&mut file, limit.min(FILE_LIMIT), out)?;
        if rev.sha256 != snapshot.sha256 {
            return Err(recovery());
        }
        Ok(rev.len)
    }

    fn scratch(&self, id: &str, index: usize, suffix: &str) -> PathBuf {
        self.game.join(format!(".nioh3-{id}-{index}.{suffix}"))
    }

    fn bound_transaction(&self, pending: &Pending) -> Result<Transaction, String> {
        if pending.legacy_changes.is_some()
            || pending.game_dir != self.game
            || pending.manifest_sha256.len() != 64
        {
            return Err(recovery());
        }
        let manifest = self.manifest(&pending.id, Some(&pending.manifest_sha256))?;
        let tx = manifest.transaction.ok_or_else(recovery)?;
        if tx.changes.len() != pending.phases.len() || tx.previous.as_ref() == Some(&pending.id) {
            return Err(recovery());
        }
        let previous = tx
            .previous
            .as_deref()
            .map(|id| self.manifest(id, tx.previous_sha256.as_deref()))
            .transpose()?;
        if merged_entries(previous.as_ref(), &tx)? != manifest.entries {
            return Err(recovery());
        }
        // Validate every path before the first restore, not only the first row.
        for (index, change) in tx.changes.iter().enumerate() {
            reject_links(&self.game.join(&change.name))?;
            for suffix in ["tmp", "old", "undo"] {
                reject_links(&self.scratch(&pending.id, index, suffix))?;
            }
            for snapshot in change.before.iter().chain(&change.after) {
                reject_links(&self.backup(&snapshot.backup)?.join(&change.name))?;
            }
        }
        Ok(tx)
    }

    fn discard(&self, path: &Path, image: &Snapshot) -> Result<(), String> {
        if let Some(rev) = revision(path, FILE_LIMIT)? {
            if image.identity.is_none() || !image.matches(&rev) {
                return Err(recovery());
            }
            discard_verified(path, &rev)?;
        }
        Ok(())
    }

    fn validate_staging(&self, staging: &Staging) -> Result<(), String> {
        if staging.game_dir != self.game
            || staging.directory != self.directory
            || !valid_id(&staging.id)
            || !valid_id(&staging.incoming)
            || staging.id == staging.incoming
        {
            return Err(recovery());
        }
        validate_changes(&staging.changes)
    }

    fn clean_idle(&self, state: &mut State) -> Result<(), String> {
        let Some(orphan) = &state.orphans else {
            return Ok(());
        };
        self.validate_staging(orphan)?;
        if state.pending.is_some()
            || state.staging.is_some()
            || state.cleanup.is_some()
            || state.active_backup.as_ref() == Some(&orphan.id)
        {
            return Err(recovery());
        }
        // MAX_FILES is enforced by validate_staging. Never walk a backup
        // tree or delete a file by pattern. A partial object must also match
        // a prefix of the verified source, not just an old filesystem ID.
        let mut scratch_budget = MAX_TOTAL;
        let mut source_budget = MAX_TOTAL;
        for (index, change) in orphan.changes.iter().enumerate() {
            let Some(image) = &change.after else { continue };
            let Some(identity) = &image.identity else {
                continue;
            };
            let path = self.scratch(&orphan.id, index, "tmp");
            let Some(rev) = revision(&path, FILE_LIMIT.min(scratch_budget))? else {
                continue;
            };
            scratch_budget -= rev.len;
            if identity != &rev.id {
                continue;
            }
            if rev.len != 0 && !image.matches(&rev) {
                let mut source = Vec::new();
                source_budget -=
                    self.stream_snapshot(&change.name, image, &mut source, source_budget)?;
                if rev.len >= source.len() as u64
                    || digest(&source[..rev.len as usize]) != rev.sha256
                {
                    continue;
                }
            }
            discard_verified(&path, &rev)?;
        }
        state.orphans = None;
        self.write_state(state)
    }

    fn clean(&self, state: &mut State) -> Result<(), String> {
        if let Some(staging) = &state.staging {
            self.validate_staging(staging)?;
            // Persist the ownership proof across a crash before idle cleanup.
            state.orphans = state.staging.take();
            self.write_state(state)?;
        }
        if let Some(done) = &state.cleanup {
            let tx = self.bound_transaction(done)?;
            let committed = done.phases.iter().all(|p| *p == Phase::Applied);
            let reverted = done.phases.iter().all(|p| *p == Phase::Reverted);
            if !(committed || reverted)
                || (reverted && tx.previous != state.active_backup)
                || (committed && state.active_backup != (!tx.uninstall).then(|| done.id.clone()))
            {
                return Err(recovery());
            }
            for (index, change) in tx.changes.iter().enumerate() {
                if let Some(image) = &change.after {
                    for suffix in ["tmp", "undo"] {
                        self.discard(&self.scratch(&done.id, index, suffix), image)?;
                    }
                }
                if let Some(image) = &change.before {
                    self.discard(&self.scratch(&done.id, index, "old"), image)?;
                }
            }
            let done = state.cleanup.take();
            if committed && tx.uninstall {
                state.ownership = Ownership::Retired;
            }
            if let Err(err) = self.write_state(state) {
                state.ownership = Ownership::Bound;
                state.cleanup = done;
                return Err(err);
            }
        }
        self.clean_idle(state)
    }

    // Replace(f): quarantine the exact before object first. Every publication
    // is a no-replace move, even if arriving bytes match our staged hash.
    fn replace(
        &self,
        id: &str,
        index: usize,
        change: &Change,
        check_stopped: &impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        let path = self.game.join(&change.name);
        if let Some(before) = &change.before {
            let current = verified(&path, Some(before))?.ok_or_else(changed)?;
            check_stopped()?;
            move_verified(&path, &self.scratch(id, index, "old"), &current)?;
        }
        if let Some(after) = &change.after {
            let temp = self.scratch(id, index, "tmp");
            let staged = verified(&temp, Some(after))?.ok_or_else(changed)?;
            check_stopped()?;
            move_verified(&temp, &path, &staged)?;
        }
        verified(&path, change.after.as_ref())?;
        Ok(())
    }

    fn reversal(
        &self,
        pending: &Pending,
        index: usize,
        change: &Change,
    ) -> Result<Reversal, String> {
        let phase = pending.phases[index];
        match phase {
            Phase::Planned | Phase::Reverted => return Ok(Reversal::Untouched),
            Phase::Intent | Phase::Applied => {}
        }
        let path = self.game.join(&change.name);
        let old = self.scratch(&pending.id, index, "old");
        let undo = self.scratch(&pending.id, index, "undo");
        let staged = self.scratch(&pending.id, index, "tmp");
        // A failed first move leaves the staged file and no quarantine.
        // Nothing at the public path is ours, even if hashes are identical.
        if phase == Phase::Intent
            && !old.try_exists().map_err(io)?
            && (change.before.is_some() || staged.try_exists().map_err(io)?)
        {
            return Ok(Reversal::Untouched);
        }
        let current = revision(&path, FILE_LIMIT)?;
        if matches_image(current.as_ref(), change.before.as_ref()) {
            return Ok(Reversal::Untouched);
        }
        let displaced = verified(&old, change.before.as_ref())?;
        if current.as_ref().is_some_and(|rev| {
            !change
                .after
                .as_ref()
                .is_some_and(|after| after.matches(rev))
        }) || (current.is_some() && undo.try_exists().map_err(io)?)
        {
            return Err(changed());
        }
        Ok(Reversal::Restore { current, displaced })
    }

    pub(super) fn recovery_status(&self) -> Result<Recovery, String> {
        let state = self.state()?;
        let mut blocked = Vec::new();
        if let Some(pending) = &state.pending {
            if pending.legacy_unbound() {
                return Ok(Recovery::LegacyUnbound);
            }
            let tx = self.bound_transaction(pending)?;
            if tx.previous != state.active_backup || tx.previous_sha256 != state.active_sha256 {
                return Err(recovery());
            }
            for (index, change) in tx.changes.iter().enumerate() {
                if self.reversal(pending, index, change).is_err() {
                    blocked.push(change.name.clone());
                }
            }
        } else if let Some(done) = &state.cleanup {
            self.bound_transaction(done)?;
        } else if let Some(staging) = state.staging.as_ref().or(state.orphans.as_ref()) {
            self.validate_staging(staging)?;
        } else {
            return Ok(Recovery::Idle);
        }
        Ok(Recovery::Bound { blocked })
    }

    fn reverse(
        &self,
        pending: &Pending,
        index: usize,
        change: &Change,
        check_stopped: &impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        let Reversal::Restore { current, displaced } = self.reversal(pending, index, change)?
        else {
            return Ok(());
        };
        let path = self.game.join(&change.name);
        let old = self.scratch(&pending.id, index, "old");
        let undo = self.scratch(&pending.id, index, "undo");
        if let Some(current) = current {
            check_stopped()?;
            move_verified(&path, &undo, &current)?;
        }
        if let Some(rev) = displaced {
            check_stopped()?;
            move_verified(&old, &path, &rev)?;
        }
        verified(&path, change.before.as_ref())?;
        Ok(())
    }

    // RollbackComplete: a sharing violation or external change on one entry
    // must not strand independent Studio mutations on later recovery passes.
    pub(super) fn recover(
        &self,
        check_stopped: &impl Fn() -> Result<(), String>,
    ) -> Result<Receipt, String> {
        let mut state = self.state()?;
        self.clean(&mut state)?;
        if let Some(pending) = &state.pending {
            check_stopped()?;
            let tx = self.bound_transaction(pending)?;
            if tx.previous != state.active_backup || tx.previous_sha256 != state.active_sha256 {
                return Err(recovery());
            }
            let mut unresolved = false;
            for (index, change) in tx.changes.iter().enumerate().rev() {
                let pending = state.pending.as_ref().ok_or_else(recovery)?;
                if pending.phases[index] == Phase::Reverted {
                    continue;
                }
                if self.reverse(pending, index, change, check_stopped).is_err() {
                    unresolved = true;
                    continue;
                }
                state.pending.as_mut().ok_or_else(recovery)?.phases[index] = Phase::Reverted;
                // A failed checkpoint does not invalidate the durable intent.
                // Keep reversing independent entries. Replay is identity-based.
                if self.write_state(&state).is_err() {
                    unresolved = true;
                }
            }
            if unresolved {
                return Err(recovery());
            }
            state.cleanup = state.pending.take();
            self.write_state(&state)?;
            self.clean(&mut state)?;
        }
        Ok(state.receipt())
    }

    pub(super) fn settings_done(&self) -> Result<Receipt, String> {
        let mut state = self.state()?;
        if state.settings_pending {
            state.settings_pending = false;
            self.write_state(&state)?;
        }
        Ok(state.receipt())
    }

    fn prepare(
        &self,
        plans: &[Plan],
        state: &State,
        active: Option<&Manifest>,
        uninstall: bool,
    ) -> Result<Staging, String> {
        let id = new_id();
        let incoming = new_id();
        let mut total = 0;
        let mut names = BTreeSet::new();
        let mut changes = Vec::new();
        let managed: BTreeMap<_, _> = active
            .into_iter()
            .flat_map(|m| &m.entries)
            .map(|entry| (entry.name.to_lowercase(), entry))
            .collect();
        if plans.len() > MAX_FILES {
            return Err(budget());
        }
        for plan in plans {
            checked_name(&plan.name)?;
            let key = plan.name.to_lowercase();
            if !names.insert(key.clone()) {
                return Err(recovery());
            }
            let current = revision(
                &self.game.join(&plan.name),
                FILE_LIMIT.min(MAX_TOTAL - total),
            )?;
            if current != plan.expected {
                return Err(changed());
            }
            let old = managed.get(&key).copied();
            if let Some(entry) = old {
                if current.is_some() && !matches_image(current.as_ref(), entry.after.as_ref()) {
                    return Err(changed());
                }
            }
            let before = current.map(|rev| {
                total += rev.len;
                Snapshot {
                    backup: id.clone(),
                    sha256: rev.sha256,
                    identity: Some(rev.id),
                }
            });
            let after = if uninstall {
                let original = old.ok_or_else(recovery)?.before.clone();
                if let Some(snapshot) = &original {
                    total += self.stream_snapshot(
                        &plan.name,
                        snapshot,
                        &mut std::io::sink(),
                        MAX_TOTAL - total,
                    )?;
                }
                original.map(|snapshot| Snapshot {
                    identity: None,
                    ..snapshot
                })
            } else if let Some(bytes) = &plan.bytes {
                total = add_size(total, bytes.len() as u64)?;
                Some(Snapshot {
                    backup: incoming.clone(),
                    sha256: digest(bytes),
                    identity: None,
                })
            } else {
                None
            };
            if before.as_ref().map(|s| &s.sha256) == after.as_ref().map(|s| &s.sha256) {
                continue;
            }
            changes.push(Change {
                name: plan.name.clone(),
                before,
                after,
            });
        }
        let staging = Staging {
            id,
            incoming,
            game_dir: self.game.clone(),
            directory: self.directory.clone(),
            changes,
        };
        // Reserve every future identity and the longest journal phase before
        // writing even a staging file. Recheck exact encoded records on write.
        let mut largest = staging.clone();
        for change in &mut largest.changes {
            if let Some(after) = &mut change.after {
                after.identity = Some(FileId("0".repeat(48)));
            }
        }
        let mut check = state.clone();
        check.staging = Some(largest.clone());
        bounded_json(&check)?;
        let manifest = self.make_manifest(state, active, &largest, uninstall)?;
        bounded_json(&manifest)?;
        if !uninstall {
            // Updates may accumulate baselines over time. Ensure a future
            // uninstall can read the full history within the same budget.
            let by_name: BTreeMap<_, _> = plans.iter().map(|p| (p.name.as_str(), p)).collect();
            let mut restore_size = 0;
            for entry in &manifest.entries {
                for snapshot in entry.before.iter().chain(&entry.after) {
                    let len = if snapshot.backup == staging.id {
                        by_name
                            .get(entry.name.as_str())
                            .and_then(|p| p.expected.as_ref())
                            .map(|r| r.len)
                            .ok_or_else(recovery)?
                    } else if snapshot.backup == staging.incoming {
                        by_name
                            .get(entry.name.as_str())
                            .and_then(|p| p.bytes.as_ref())
                            .map(|b| b.len() as u64)
                            .ok_or_else(recovery)?
                    } else {
                        let path = self.backup(&snapshot.backup)?.join(&entry.name);
                        open_read(&path)?
                            .ok_or_else(recovery)?
                            .metadata()
                            .map_err(io)?
                            .len()
                    };
                    restore_size = add_size(restore_size, len)?;
                }
            }
        }
        check.staging = None;
        let pending = Pending {
            id: largest.id,
            game_dir: self.game.clone(),
            manifest_sha256: "0".repeat(64),
            phases: vec![Phase::Reverted; staging.changes.len()],
            legacy_changes: None,
        };
        check.pending = Some(pending.clone());
        bounded_json(&check)?;
        check.pending = None;
        check.cleanup = Some(pending.clone());
        check.active_backup = Some(pending.id);
        check.active_sha256 = Some(pending.manifest_sha256);
        bounded_json(&check)?;
        Ok(staging)
    }

    fn make_manifest(
        &self,
        state: &State,
        active: Option<&Manifest>,
        staging: &Staging,
        uninstall: bool,
    ) -> Result<Manifest, String> {
        let tx = Transaction {
            directory: self.directory.clone(),
            previous: state.active_backup.clone(),
            previous_sha256: state.active_sha256.clone(),
            incoming: staging.incoming.clone(),
            uninstall,
            changes: staging.changes.clone(),
        };
        let entries = merged_entries(active, &tx)?;
        Ok(Manifest {
            id: staging.id.clone(),
            game_dir: self.game.clone(),
            entries,
            transaction: Some(tx),
        })
    }

    fn stage(&self, plans: &[Plan], state: &mut State, uninstall: bool) -> Result<(), String> {
        let staging = state.staging.as_ref().ok_or_else(recovery)?;
        let folder = self.backup(&staging.id)?;
        let incoming = self.backup(&staging.incoming)?;
        fs::create_dir_all(self.root.join("backups")).map_err(io)?;
        fs::create_dir(&folder).map_err(io)?;
        if !uninstall {
            fs::create_dir(&incoming).map_err(io)?;
        }
        let sources: BTreeMap<_, _> = plans
            .iter()
            .map(|plan| (plan.name.as_str(), plan))
            .collect();
        let mut total = 0;
        let count = staging.changes.len();
        for index in 0..count {
            let staging = state.staging.as_ref().ok_or_else(recovery)?;
            let change = &staging.changes[index];
            let plan = sources.get(change.name.as_str()).ok_or_else(recovery)?;
            if let Some(image) = &change.before {
                let mut file = open_read(&self.game.join(&change.name))?.ok_or_else(changed)?;
                let mut copy = File::create_new(folder.join(&change.name)).map_err(io)?;
                let rev = stream_file(&mut file, FILE_LIMIT.min(MAX_TOTAL - total), &mut copy)?;
                if Some(&rev) != plan.expected.as_ref() || !image.matches(&rev) {
                    return Err(changed());
                }
                total += rev.len;
                copy.sync_all().map_err(io)?;
                drop(copy);
                self.stream_snapshot(&change.name, image, &mut std::io::sink(), rev.len)?;
            }
            let Some(image) = &change.after else { continue };
            if !uninstall {
                let mut copy = File::create_new(incoming.join(&change.name)).map_err(io)?;
                copy.write_all(plan.bytes.as_deref().ok_or_else(recovery)?)
                    .map_err(io)?;
                copy.sync_all().map_err(io)?;
            }
            let temp = self.scratch(&staging.id, index, "tmp");
            let mut file = File::create_new(&temp).map_err(io)?;
            let identity = file_id(&file)?;
            let image = image.clone();
            // Record the identity before copying the payload. A crash before
            // Intent is recoverable without granting ownership of a public file.
            state.staging.as_mut().ok_or_else(recovery)?.changes[index]
                .after
                .as_mut()
                .ok_or_else(recovery)?
                .identity = Some(identity.clone());
            if let Err(err) = self.write_state(state) {
                drop(file);
                if let Ok(Some(empty)) = revision(&temp, 0) {
                    if empty.id == identity {
                        let _ = discard_verified(&temp, &empty);
                    }
                }
                return Err(err);
            }
            total += self.stream_snapshot(&plan.name, &image, &mut file, MAX_TOTAL - total)?;
            file.sync_all().map_err(io)?;
            drop(file);
            let staged = revision(&temp, FILE_LIMIT)?.ok_or_else(changed)?;
            if staged.id != identity || staged.sha256 != image.sha256 {
                return Err(changed());
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn apply(
        &self,
        plans: Vec<Plan>,
        uninstall: bool,
        check_stopped: &impl Fn() -> Result<(), String>,
    ) -> Result<Receipt, String> {
        self.apply_checked(plans, uninstall, false, check_stopped, &|_| Ok(()))
    }

    pub(super) fn apply_checked(
        &self,
        plans: Vec<Plan>,
        uninstall: bool,
        initialize: bool,
        check_stopped: &impl Fn() -> Result<(), String>,
        guard: &impl Fn(bool) -> Result<(), String>,
    ) -> Result<Receipt, String> {
        check_stopped()?;
        let mut state = self.state()?;
        if state.pending.is_some() || state.staging.is_some() {
            return Err(recovery());
        }
        self.clean(&mut state)?;
        let active = self.active_for(&state)?;
        let staging = self.prepare(&plans, &state, active.as_ref(), uninstall)?;
        let settings_pending = !uninstall && (initialize || state.settings_pending);
        if staging.changes.is_empty() {
            check_stopped()?;
            guard(false)?;
            if uninstall || settings_pending != state.settings_pending {
                if uninstall {
                    state.active_backup = None;
                    state.active_sha256 = None;
                    state.ownership = Ownership::Retired;
                } else {
                    self.activate(&mut state)?;
                }
                state.settings_pending = settings_pending;
                self.write_state(&state)?;
            }
            return Ok(state.receipt());
        }
        self.activate(&mut state)?;
        state.staging = Some(staging);
        self.write_state(&state)?;
        let result = (|| {
            self.stage(&plans, &mut state, uninstall)?;
            let staging = state.staging.take().ok_or_else(recovery)?;
            let manifest = self.make_manifest(&state, active.as_ref(), &staging, uninstall)?;
            let bytes = bounded_json(&manifest)?;
            let hash = digest(&bytes);
            let id = staging.id;
            let path = self.backup(&id)?.join("manifest.json");
            let mut file = File::create_new(&path).map_err(io)?;
            file.write_all(&bytes)
                .and_then(|()| file.sync_all())
                .map_err(io)?;
            drop(file);
            state.pending = Some(Pending {
                id: id.clone(),
                game_dir: self.game.clone(),
                manifest_sha256: hash.clone(),
                phases: vec![Phase::Planned; staging.changes.len()],
                legacy_changes: None,
            });
            self.write_state(&state)?;
            let tx = self.bound_transaction(state.pending.as_ref().ok_or_else(recovery)?)?;
            guard(false)?;
            for (index, change) in tx.changes.iter().enumerate() {
                // Prepare -> Intent -> Applied. A crash between either move and
                // the next journal write is resolved by staged file identities.
                state.pending.as_mut().ok_or_else(recovery)?.phases[index] = Phase::Intent;
                self.write_state(&state)?;
                if !uninstall && change.name.eq_ignore_ascii_case(super::DXGI) {
                    guard(true)?;
                }
                self.replace(&id, index, change, check_stopped)?;
                state.pending.as_mut().ok_or_else(recovery)?.phases[index] = Phase::Applied;
                self.write_state(&state)?;
            }
            check_stopped()?;
            // Close the final PID-check window: verify both the publication
            // and quarantine, then pin their handles through the index commit.
            let mut held = Vec::new();
            for (index, change) in tx.changes.iter().enumerate() {
                for (path, image) in [
                    (self.game.join(&change.name), change.after.as_ref()),
                    (self.scratch(&id, index, "old"), change.before.as_ref()),
                ] {
                    if let Some(file) = pin_verified(&path, image)? {
                        held.push(file);
                    }
                }
            }
            // Re-read the effective loader configuration after the final
            // process check, with both displaced and published objects pinned.
            guard(true)?;
            // Commit publishes ownership and the cleanup record atomically.
            state.cleanup = state.pending.take();
            state.active_backup = (!uninstall).then_some(id);
            state.active_sha256 = (!uninstall).then_some(hash);
            state.settings_pending = settings_pending;
            let committed = self.write_state(&state);
            drop(held);
            committed
        })();
        if let Err(error) = result {
            self.recover(check_stopped)?;
            return Err(error);
        }
        // Failure here is retried under the lock. Never report a committed
        // installation as uncommitted because a cleanup operation failed.
        if self.clean(&mut state).is_err() {
            let mut receipt = state.receipt();
            receipt.pending_recovery = true;
            return Ok(receipt);
        }
        Ok(state.receipt())
    }

    pub(super) fn uninstall(
        &self,
        check_stopped: &impl Fn() -> Result<(), String>,
    ) -> Result<Receipt, String> {
        check_stopped()?;
        if self.receipt()?.pending_recovery {
            return Err(recovery());
        }
        let Some(manifest) = self.active()? else {
            return self.receipt();
        };
        let mut plans = Vec::new();
        let mut total = 0;
        for entry in manifest.entries {
            let expected = revision(
                &self.game.join(&entry.name),
                FILE_LIMIT.min(MAX_TOTAL - total),
            )?;
            total += expected.as_ref().map_or(0, |rev| rev.len);
            if expected.is_some() && !matches_image(expected.as_ref(), entry.after.as_ref()) {
                return Err(changed());
            }
            // Missing managed files may already equal the original absence.
            // Restore any original directly from its verified snapshot.
            plans.push(Plan {
                name: entry.name,
                expected,
                bytes: None,
            });
        }
        self.apply_checked(plans, true, false, check_stopped, &|_| Ok(()))
    }
}

#[derive(Debug, Default, Serialize)]
pub(super) struct Drift {
    pub missing: Vec<String>,
    pub modified: Vec<String>,
}

fn matches_image(actual: Option<&Revision>, expected: Option<&Snapshot>) -> bool {
    match (actual, expected) {
        (None, None) => true,
        (Some(rev), Some(image)) => image.matches(rev),
        _ => false,
    }
}

fn verified(path: &Path, expected: Option<&Snapshot>) -> Result<Option<Revision>, String> {
    let current = revision(path, FILE_LIMIT)?;
    if !matches_image(current.as_ref(), expected) {
        return Err(changed());
    }
    Ok(current)
}

fn pin_verified(path: &Path, image: Option<&Snapshot>) -> Result<Option<File>, String> {
    let Some(expected) = image else {
        verified(path, None)?;
        return Ok(None);
    };
    reject_links(path)?;
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        };
        options
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ);
    }
    let mut file = options.open(path).map_err(io)?;
    if !expected.matches(&stream_file(&mut file, FILE_LIMIT, &mut std::io::sink())?) {
        return Err(changed());
    }
    Ok(Some(file))
}
