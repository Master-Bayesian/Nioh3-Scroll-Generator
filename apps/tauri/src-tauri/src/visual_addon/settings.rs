use super::{
    changed, digest, discard_verified, file_id, invalid, io, move_verified, open_read, revision,
    stream_file, Revision, FILE_LIMIT,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::{fs::File, io::Write};

pub(super) const NAME: &str = "renodx-nioh3-sdr-studio.json";
pub(super) const WORD_COUNT: usize = 22;
pub(super) const VERSION: u32 = 1;
const PRESET_ONE: &str = include_str!("../../../../../packages/renodx-nioh3-sdr/preset-1.json");

// ShaderInjectData after its packed flag word. Units are shader units.
const RANGES: [(f32, f32); WORD_COUNT - 1] = [
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 2.),
    (0.75, 1.25),
    (0., 2.),
    (0., 2.),
    (0., 2.),
    (0., 2.),
    (0., 2.),
    (0., 1.),
    (0., 1.),
    (0., 64.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    version: u32,
    groups: [bool; 6],
    tone_map: u8,
    emissive_red: u8,
    perceptual_grain: bool,
    values: [f32; WORD_COUNT - 1],
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Preset {
    One,
    Off,
}

impl Settings {
    pub(super) fn preset(preset: Preset) -> Self {
        let mut value: Self = serde_json::from_str(PRESET_ONE).expect("embedded RenoDX preset");
        if matches!(preset, Preset::Off) {
            value.groups.fill(false);
        }
        value
    }

    pub(super) fn apply(&mut self, preset: Preset) {
        match preset {
            Preset::One => *self = Self::preset(Preset::One),
            Preset::Off => self.groups.fill(false),
        }
    }

    pub(super) fn words(&self) -> Result<[u32; WORD_COUNT], String> {
        if self.version != VERSION
            || self.tone_map > 5
            || self.emissive_red > 3
            || self
                .values
                .iter()
                .zip(RANGES)
                .any(|(value, (min, max))| !(min..=max).contains(value))
        {
            return Err(invalid("VISUAL_SETTINGS_INVALID"));
        }
        let mut words = [0; WORD_COUNT];
        words[0] = self
            .groups
            .iter()
            .enumerate()
            .fold(0, |mask, (bit, enabled)| {
                mask | (u32::from(*enabled) << bit)
            })
            | (u32::from(self.perceptual_grain) << 7)
            | (u32::from(self.emissive_red) << 8)
            | (u32::from(self.tone_map) << 10);
        for (word, value) in words[1..].iter_mut().zip(self.values) {
            *word = value.to_bits();
        }
        Ok(words)
    }
}

const SETTINGS_LIMIT: u64 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    Missing,
    Valid,
    Invalid,
    Oversized,
    Unreadable,
}

#[derive(Clone, Serialize)]
pub(super) struct Inspection {
    pub status: Status,
    pub revision: Option<Revision>,
    #[serde(skip)]
    pub value: Option<Settings>,
}

impl Inspection {
    pub fn invalid(&self) -> bool {
        matches!(
            self.status,
            Status::Invalid | Status::Oversized | Status::Unreadable
        )
    }

    pub fn reset_supported(&self) -> bool {
        // A missing file is created without replacement. Every existing
        // file, including invalid or oversized JSON, needs a verified revision.
        self.status == Status::Missing || self.revision.is_some()
    }

    pub fn displayed(&self) -> Settings {
        self.value
            .clone()
            .unwrap_or_else(|| Settings::preset(Preset::One))
    }
}

pub(super) fn inspect(game: &Path) -> Inspection {
    let read = || -> Result<Inspection, String> {
        let Some(mut file) = open_read(&game.join(NAME))? else {
            return Ok(Inspection {
                status: Status::Missing,
                revision: None,
                value: None,
            });
        };
        if file.metadata().map_err(io)?.len() > SETTINGS_LIMIT {
            return Ok(Inspection {
                status: Status::Oversized,
                revision: stream_file(&mut file, FILE_LIMIT, &mut std::io::sink()).ok(),
                value: None,
            });
        }
        let mut bytes = Vec::new();
        let rev = stream_file(&mut file, SETTINGS_LIMIT, &mut bytes)?;
        let value = serde_json::from_slice::<Settings>(&bytes)
            .ok()
            .filter(|s| s.words().is_ok());
        Ok(Inspection {
            status: if value.is_some() {
                Status::Valid
            } else {
                Status::Invalid
            },
            revision: Some(rev),
            value,
        })
    };
    read().unwrap_or(Inspection {
        status: Status::Unreadable,
        revision: None,
        value: None,
    })
}

#[cfg(windows)]
fn replace_with_backup(path: &Path, temp: &Path, backup: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;

    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (path, temp, backup) = (wide(path), wide(temp), wide(backup));
    // SAFETY: The three NUL-terminated UTF-16 buffers outlive the synchronous
    // call. Use default flags and null reserved arguments. The staged file
    // has already been synced (REPLACEFILE_WRITE_THROUGH is unsupported).
    let replaced = unsafe {
        ReplaceFileW(
            path.as_ptr(),
            temp.as_ptr(),
            backup.as_ptr(),
            0,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if replaced == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn replace_with_backup(path: &Path, temp: &Path, backup: &Path) -> std::io::Result<()> {
    std::fs::hard_link(path, backup)?;
    std::fs::rename(temp, path)
}

// Keep the old object open against writes and verify the actual displaced
// object, not just the file that happened to be present before publication.
pub(super) fn replace_existing(
    path: &Path,
    temp: &Path,
    backup: &Path,
    old: &Revision,
    staged: &Revision,
) -> Result<(), String> {
    let mut held = open_read(path)?.ok_or_else(changed)?;
    if &stream_file(&mut held, FILE_LIMIT, &mut std::io::sink())? != old
        || revision(temp, SETTINGS_LIMIT)?.as_ref() != Some(staged)
        || revision(backup, FILE_LIMIT)?.is_some()
    {
        return Err(changed());
    }
    if let Err(error) = replace_with_backup(path, temp, backup) {
        // ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 can leave the old object at
        // backup. Restore only that verified object into an empty slot.
        if matches!(path.try_exists(), Ok(false)) {
            let _ = move_verified(backup, path, old);
        }
        return Err(io(error));
    }
    if revision(backup, FILE_LIMIT)?.as_ref() != Some(old)
        || revision(path, SETTINGS_LIMIT)?.as_ref() != Some(staged)
    {
        return Err(changed());
    }
    Ok(())
}

// Only an explicit Preset One action may replace recoverable malformed JSON.
// The displaced file remains alongside the original under a unique .bak name.
pub(super) fn save_checked(
    game: &Path,
    settings: &Settings,
    expected: &Inspection,
    reset: bool,
) -> Result<[u32; WORD_COUNT], String> {
    let words = settings.words()?;
    if expected.invalid() && (!reset || !expected.reset_supported()) {
        return Err(invalid("VISUAL_SETTINGS_INVALID"));
    }
    let bytes = serde_json::to_vec_pretty(settings).map_err(io)?;
    let path = game.join(NAME);
    let id = uuid::Uuid::new_v4();
    let temp = game.join(format!(".nioh3-{id}.tmp"));
    let backup = game.join(format!("{NAME}.{id}.bak"));
    let mut file = File::create_new(&temp).map_err(io)?;
    let staged_id = file_id(&file)?;
    let written = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(err) = written {
        if let Ok(Some(partial)) = revision(&temp, SETTINGS_LIMIT) {
            if partial.id == staged_id {
                let _ = discard_verified(&temp, &partial);
            }
        }
        return Err(io(err));
    }
    let staged = revision(&temp, SETTINGS_LIMIT)?.ok_or_else(changed)?;
    if staged.id != staged_id || staged.sha256 != digest(&bytes) {
        return Err(changed());
    }
    let write = || {
        match &expected.revision {
            Some(old) => {
                replace_existing(&path, &temp, &backup, old, &staged)?;
                if !expected.invalid() {
                    let _ = discard_verified(&backup, old);
                }
            }
            None if expected.status == Status::Missing => move_verified(&temp, &path, &staged)?,
            None => return Err(invalid("VISUAL_SETTINGS_INVALID")),
        }
        Ok(words)
    };
    let result = write();
    if result.is_err() {
        let _ = discard_verified(&temp, &staged);
    }
    result
}

pub(super) fn initialize(game: &Path, expected: &Inspection) -> Result<(), String> {
    match expected.status {
        Status::Missing => {
            save_checked(game, &Settings::preset(Preset::One), expected, false).map(|_| ())
        }
        Status::Valid => Ok(()),
        Status::Invalid | Status::Oversized | Status::Unreadable => {
            Err(invalid("VISUAL_SETTINGS_INVALID"))
        }
    }
}

#[cfg(test)]
pub(super) fn load(game: &Path) -> Result<Option<Settings>, String> {
    let current = inspect(game);
    if current.invalid() {
        return Err(invalid("VISUAL_SETTINGS_INVALID"));
    }
    Ok(current.value)
}

#[cfg(test)]
pub(super) fn save(game: &Path, settings: &Settings) -> Result<[u32; WORD_COUNT], String> {
    save_checked(game, settings, &inspect(game), false)
}
