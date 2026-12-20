use super::{atomic_write, atomic_write_checked, digest, invalid, io, read_file, FILE_LIMIT};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Snapshot {
    backup: String,
    sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Change {
    name: String,
    before: Option<Snapshot>,
    after: Option<Snapshot>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Manifest {
    pub(super) id: String,
    pub(super) game_dir: PathBuf,
    // Original baseline and current installed state for each managed file.
    entries: Vec<Change>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Pending {
    id: String,
    changes: Vec<Change>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    active_backup: Option<String>,
    pending: Option<Pending>,
}

pub(super) struct Store {
    pub(super) game: PathBuf,
    root: PathBuf,
    state_path: PathBuf,
    _lock: fs::File,
}

pub(super) struct Plan {
    pub(super) name: String,
    pub(super) expected: Option<String>,
    pub(super) bytes: Option<Vec<u8>>,
}

pub(super) fn checked_name(name: &str) -> Result<(), String> {
    let path = Path::new(name);
    if !matches!(
        path.components().next(),
        Some(std::path::Component::Normal(_))
    ) || path.file_name().and_then(|part| part.to_str()) != Some(name)
        || name.contains(['/', '\\', ':'])
        || name.ends_with(['.', ' '])
        || !(name.eq_ignore_ascii_case(super::DXGI)
            || name.to_ascii_lowercase().ends_with(".addon64"))
    {
        return Err(invalid("VISUAL_FILE_INVALID"));
    }
    Ok(())
}

impl Store {
    pub(super) fn open(game: PathBuf, root: &Path) -> Result<Self, String> {
        let root = root.join("visual-addon");
        let game_id = digest(game.to_string_lossy().to_lowercase().as_bytes());
        let indexes = root.join("games");
        fs::create_dir_all(&indexes).map_err(io)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let lock = options
            .open(indexes.join(format!("{game_id}.lock")))
            .map_err(io)?;
        Ok(Self {
            game,
            state_path: indexes.join(format!("{game_id}.json")),
            root,
            _lock: lock,
        })
    }

    fn backup(&self, id: &str) -> Result<PathBuf, String> {
        if id.len() != 51
            || !id.bytes().all(|byte| {
                byte.is_ascii_digit()
                    || (b'a'..=b'f').contains(&byte)
                    || byte == b'-'
                    || byte == b'T'
            })
        {
            return Err(invalid("VISUAL_RECOVERY_REQUIRED"));
        }
        Ok(self.root.join("backups").join(id))
    }

    fn state(&self) -> Result<State, String> {
        read_file(&self.state_path, 1024 * 1024)?
            .map(|bytes| serde_json::from_slice(&bytes).map_err(io))
            .unwrap_or_else(|| Ok(State::default()))
    }

    fn write_state(&self, state: &State) -> Result<(), String> {
        atomic_write(
            &self.state_path,
            &serde_json::to_vec_pretty(state).map_err(io)?,
        )
    }

    pub(super) fn pending(&self) -> Result<bool, String> {
        Ok(self.state()?.pending.is_some())
    }

    pub(super) fn active(&self) -> Result<Option<Manifest>, String> {
        let Some(id) = self.state()?.active_backup else {
            return Ok(None);
        };
        let path = self.backup(&id)?.join("manifest.json");
        let bytes =
            read_file(&path, 1024 * 1024)?.ok_or_else(|| invalid("VISUAL_RECOVERY_REQUIRED"))?;
        let manifest: Manifest = serde_json::from_slice(&bytes).map_err(io)?;
        if manifest.game_dir != self.game || manifest.id != id {
            return Err(invalid("VISUAL_RECOVERY_REQUIRED"));
        }
        for entry in &manifest.entries {
            checked_name(&entry.name)?;
        }
        Ok(Some(manifest))
    }

    pub(super) fn managed_hash(&self, manifest: &Manifest, name: &str) -> Option<String> {
        manifest
            .entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
            .and_then(|entry| entry.after.as_ref().map(|snapshot| snapshot.sha256.clone()))
    }

    fn read_snapshot(&self, name: &str, snapshot: &Snapshot) -> Result<Vec<u8>, String> {
        checked_name(name)?;
        let path = self.backup(&snapshot.backup)?.join(name);
        let bytes =
            read_file(&path, FILE_LIMIT)?.ok_or_else(|| invalid("VISUAL_RECOVERY_REQUIRED"))?;
        if digest(&bytes) != snapshot.sha256 {
            return Err(invalid("VISUAL_RECOVERY_REQUIRED"));
        }
        Ok(bytes)
    }

    fn copy_snapshot(&self, id: &str, name: &str, bytes: &[u8]) -> Result<Snapshot, String> {
        checked_name(name)?;
        let folder = self.backup(id)?;
        fs::create_dir_all(&folder).map_err(io)?;
        atomic_write(&folder.join(name), bytes)?;
        Ok(Snapshot {
            backup: id.into(),
            sha256: digest(bytes),
        })
    }

    fn verify_baseline(
        &self,
        name: &str,
        current: Option<&[u8]>,
        expected: Option<&str>,
    ) -> Result<(), String> {
        checked_name(name)?;
        if current.map(digest).as_deref() != expected {
            return Err(format!("VISUAL_FILES_CHANGED: {name}"));
        }
        Ok(())
    }

    fn replace(
        &self,
        change: &Change,
        rollback: bool,
        check_stopped: &impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        let (before, after) = if rollback {
            (&change.after, &change.before)
        } else {
            (&change.before, &change.after)
        };
        checked_name(&change.name)?;
        let path = self.game.join(&change.name);
        let current = read_file(&path, FILE_LIMIT)?;
        let hash = current.as_deref().map(digest);
        if hash.as_ref() == after.as_ref().map(|value| &value.sha256) {
            return Ok(());
        }
        self.verify_baseline(
            &change.name,
            current.as_deref(),
            before.as_ref().map(|value| value.sha256.as_str()),
        )?;
        let verify_before_mutation = || {
            let current = read_file(&path, FILE_LIMIT)?;
            self.verify_baseline(
                &change.name,
                current.as_deref(),
                before.as_ref().map(|value| value.sha256.as_str()),
            )?;
            check_stopped()
        };
        match after {
            Some(snapshot) => atomic_write_checked(
                &path,
                &self.read_snapshot(&change.name, snapshot)?,
                verify_before_mutation,
            )?,
            None => {
                verify_before_mutation()?;
                fs::remove_file(&path).map_err(io)?;
            }
        }
        let result = read_file(&path, FILE_LIMIT)?;
        self.verify_baseline(
            &change.name,
            result.as_deref(),
            after.as_ref().map(|value| value.sha256.as_str()),
        )
    }

    pub(super) fn recover(
        &self,
        check_stopped: &impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut state = self.state()?;
        if let Some(pending) = &state.pending {
            check_stopped()?;
            for change in pending.changes.iter().rev() {
                self.replace(change, true, check_stopped)
                    .map_err(|error| format!("VISUAL_RECOVERY_REQUIRED: {error}"))?;
            }
            state.pending = None;
            self.write_state(&state)?;
        }
        Ok(())
    }

    pub(super) fn apply(
        &self,
        plans: Vec<Plan>,
        uninstall: bool,
        check_stopped: &impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        check_stopped()?;
        self.recover(check_stopped)?;
        let mut state = self.state()?;
        let mut entries: BTreeMap<_, _> = self
            .active()?
            .into_iter()
            .flat_map(|manifest| manifest.entries)
            .map(|entry| (entry.name.to_ascii_lowercase(), entry))
            .collect();
        let id = format!(
            "{}-{}",
            chrono::Utc::now().format("%Y%m%dT%H%M%S%3f"),
            uuid::Uuid::new_v4().simple()
        );
        let original_id = id.clone();
        let incoming_id = format!(
            "{}-{}",
            chrono::Utc::now().format("%Y%m%dT%H%M%S%3f"),
            uuid::Uuid::new_v4().simple()
        );
        let mut changes = Vec::new();
        for plan in plans {
            checked_name(&plan.name)?;
            let key = plan.name.to_ascii_lowercase();
            let old = entries.get(&key);
            let current = read_file(&self.game.join(&plan.name), FILE_LIMIT)?;
            self.verify_baseline(&plan.name, current.as_deref(), plan.expected.as_deref())?;
            if let Some(entry) = old {
                self.verify_baseline(
                    &plan.name,
                    current.as_deref(),
                    entry.after.as_ref().map(|s| s.sha256.as_str()),
                )?;
            }
            let before = current
                .as_deref()
                .map(|bytes| self.copy_snapshot(&original_id, &plan.name, bytes))
                .transpose()?;
            let after = plan
                .bytes
                .as_deref()
                .map(|bytes| self.copy_snapshot(&incoming_id, &plan.name, bytes))
                .transpose()?;
            if !uninstall {
                entries.insert(
                    key,
                    Change {
                        name: plan.name.clone(),
                        before: old.map_or_else(|| before.clone(), |entry| entry.before.clone()),
                        after: after.clone(),
                    },
                );
            }
            changes.push(Change {
                name: plan.name,
                before,
                after,
            });
        }
        if changes.is_empty() {
            return Ok(());
        }
        let folder = self.backup(&id)?;
        fs::create_dir_all(&folder).map_err(io)?;
        let manifest = Manifest {
            id: id.clone(),
            game_dir: self.game.clone(),
            entries: entries.into_values().collect(),
        };
        atomic_write(
            &folder.join("manifest.json"),
            &serde_json::to_vec_pretty(&manifest).map_err(io)?,
        )?;

        state.pending = Some(Pending {
            id: id.clone(),
            changes,
        });
        self.write_state(&state)?;
        let result = (|| {
            for change in &state.pending.as_ref().expect("pending transaction").changes {
                self.replace(change, false, check_stopped)?;
            }
            state.pending = None;
            state.active_backup = (!uninstall).then_some(id);
            self.write_state(&state)
        })();
        if let Err(error) = result {
            self.recover(check_stopped)?;
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn uninstall(
        &self,
        check_stopped: &impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        check_stopped()?;
        self.recover(check_stopped)?;
        let Some(manifest) = self.active()? else {
            return Ok(());
        };
        let mut plans = Vec::new();
        for entry in manifest.entries {
            let bytes = entry
                .before
                .as_ref()
                .map(|snapshot| self.read_snapshot(&entry.name, snapshot))
                .transpose()?;
            plans.push(Plan {
                name: entry.name,
                expected: entry.after.map(|snapshot| snapshot.sha256),
                bytes,
            });
        }
        self.apply(plans, true, check_stopped)
    }
}
