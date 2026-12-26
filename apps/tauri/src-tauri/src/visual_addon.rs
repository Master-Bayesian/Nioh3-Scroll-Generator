//! Studio-owned ReShade add-on files and the opt-in native SDR control bridge.
mod hdr;
mod install_source;
mod live;
mod settings;
mod transaction;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, Weak},
};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::{watch, Mutex as AsyncMutex, OwnedMutexGuard};
use transaction::{Plan, Recovery, Store};

const DXGI: &str = "dxgi.dll";
const ADDON: &str = "renodx-nioh3-sdr.addon64";
const FILE_LIMIT: u64 = 128 * 1024 * 1024;
const RUNNING: &str = "GAME_RUNNING_CLOSE_REQUIRED";

const RESHADE_LIMITED_MARKERS: [&[u8]; 2] = [
    b"Skipped loading add-on from '%s' because this build of ReShade has only limited add-on functionality.",
    b"Failed to register an event because only limited add-on functionality is available!",
];
const RESHADE_FULL_ADDON_MARKERS: [&[u8]; 2] = [
    b"Loading add-on from '%s' ...",
    b"No add-on was registered by '%s'. Unloading again ...",
];

fn invalid(code: &str) -> String {
    code.into()
}
fn io(error: impl std::fmt::Display) -> String {
    format!("VISUAL_IO_FAILED: {error}")
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    let Some(&first) = needle.first() else {
        return true;
    };
    let Some(last_start) = haystack.len().checked_sub(needle.len()) else {
        return false;
    };
    let mut pos = 0;
    while pos <= last_start {
        let Some(rel) = haystack[pos..=last_start].iter().position(|&b| b == first) else {
            return false;
        };
        let idx = pos + rel;
        if &haystack[idx..idx + needle.len()] == needle {
            return true;
        }
        pos = idx + 1;
    }
    false
}

fn changed() -> String {
    invalid("VISUAL_FILES_CHANGED")
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct FileId(String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Revision {
    id: FileId,
    len: u64,
    modified: std::time::SystemTime,
    sha256: String,
}

#[cfg(windows)]
fn file_id(file: &File) -> Result<FileId, String> {
    use std::os::windows::fs::MetadataExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileIdInfo, GetFileInformationByHandleEx, FILE_ID_INFO,
    };
    if file.metadata().map_err(io)?.file_attributes() & 0x400 != 0 {
        return Err(invalid("VISUAL_FILE_INVALID"));
    }
    let mut info = FILE_ID_INFO::default();
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            std::ptr::from_mut(&mut info).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    } == 0
    {
        return Err(io(std::io::Error::last_os_error()));
    }
    Ok(FileId(format!(
        "{:016x}{:032x}",
        info.VolumeSerialNumber,
        u128::from_le_bytes(info.FileId.Identifier)
    )))
}

#[cfg(unix)]
fn file_id(file: &File) -> Result<FileId, String> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata().map_err(io)?;
    Ok(FileId(format!("{:024x}{:024x}", meta.dev(), meta.ino())))
}

fn reject_links(path: &Path) -> Result<(), String> {
    for part in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        let meta = match fs::symlink_metadata(part) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(io(err)),
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(invalid("VISUAL_FILE_INVALID"));
            }
        }
        if meta.file_type().is_symlink() {
            return Err(invalid("VISUAL_FILE_INVALID"));
        }
    }
    Ok(())
}

fn hold_directory(path: &Path) -> Result<File, String> {
    reject_links(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        options
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
    }
    let file = options.open(path).map_err(io)?;
    if !file.metadata().map_err(io)?.is_dir() {
        return Err(invalid("VISUAL_FILE_INVALID"));
    }
    Ok(file)
}

fn open_read(path: &Path) -> Result<Option<File>, String> {
    reject_links(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
        };
        // Keep the inspected object open and deny concurrent writers through verification.
        options
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }
    match options.open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io(error)),
    }
}

fn stream_file(file: &mut File, limit: u64, out: &mut impl Write) -> Result<Revision, String> {
    let meta = file.metadata().map_err(io)?;
    if !meta.is_file() || meta.len() > limit {
        return Err(invalid("VISUAL_FILE_INVALID"));
    }
    let id = file_id(file)?;
    let modified = meta.modified().map_err(io)?;
    let mut sha = Sha256::new();
    let mut buf = [0u8; 32 * 1024];
    let mut len = 0;
    loop {
        let n = file.read(&mut buf).map_err(io)?;
        if n == 0 {
            break;
        }
        len += n as u64;
        if len > limit {
            return Err(invalid("VISUAL_FILE_INVALID"));
        }
        sha.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(io)?;
    }
    if len != meta.len() || file.metadata().and_then(|m| m.modified()).map_err(io)? != modified {
        return Err(changed());
    }
    Ok(Revision {
        id,
        len,
        modified,
        sha256: format!("{:x}", sha.finalize()),
    })
}

fn revision(path: &Path, limit: u64) -> Result<Option<Revision>, String> {
    open_read(path)?
        .map(|mut file| stream_file(&mut file, limit, &mut std::io::sink()))
        .transpose()
}

fn read_versioned(path: &Path, limit: u64) -> Result<Option<(Revision, Vec<u8>)>, String> {
    let Some(mut file) = open_read(path)? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    let rev = stream_file(&mut file, limit, &mut bytes)?;
    Ok(Some((rev, bytes)))
}

fn read_file(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    Ok(read_versioned(path, limit)?.map(|(_, bytes)| bytes))
}

// This helper is reserved for Studio's locked internal metadata. Settings
// have a separate replacement protocol that verifies the displaced object.
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let replace = revision(path, FILE_LIMIT)?.is_some();
    let temp = path.with_file_name(format!(".nioh3-{}.tmp", uuid::Uuid::new_v4()));
    let mut file = File::create_new(&temp).map_err(io)?;
    let identity = file_id(&file)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.map_err(io).and_then(|()| {
        if !revision(&temp, FILE_LIMIT)?
            .is_some_and(|rev| rev.id == identity && rev.sha256 == digest(bytes))
        {
            return Err(invalid("VISUAL_HASH_MISMATCH"));
        }
        durable_rename(&temp, path, replace).map_err(io)
    });
    if result.is_err() {
        if let Ok(Some(rev)) = revision(&temp, FILE_LIMIT) {
            if rev.id == identity {
                let _ = discard_verified(&temp, &rev);
            }
        }
    }
    result
}

#[cfg(windows)]
fn durable_rename(old: &Path, new: &Path, replace: bool) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let old: Vec<_> = old.as_os_str().encode_wide().chain([0]).collect();
    let new: Vec<_> = new.as_os_str().encode_wide().chain([0]).collect();
    let flags = if replace {
        MOVEFILE_WRITE_THROUGH | MOVEFILE_REPLACE_EXISTING
    } else {
        MOVEFILE_WRITE_THROUGH
    };
    let ok = unsafe { MoveFileExW(old.as_ptr(), new.as_ptr(), flags) };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn durable_rename(old: &Path, new: &Path, replace: bool) -> std::io::Result<()> {
    if replace {
        return fs::rename(old, new);
    }
    fs::hard_link(old, new)?;
    fs::remove_file(old)
}

fn move_verified(old: &Path, new: &Path, expected: &Revision) -> Result<(), String> {
    let mut held = open_read(old)?.ok_or_else(changed)?;
    if &stream_file(&mut held, FILE_LIMIT, &mut std::io::sink())? != expected {
        return Err(changed());
    }
    durable_rename(old, new, false).map_err(|err| {
        if err.kind() == std::io::ErrorKind::AlreadyExists {
            changed()
        } else {
            io(err)
        }
    })?;
    if !matches!(revision(new, FILE_LIMIT), Ok(Some(ref actual)) if actual == expected) {
        // Restore the exact displaced object only into an empty slot. If
        // another writer already filled it, retain both objects for recovery.
        let _ = durable_rename(new, old, false);
        return Err(changed());
    }
    Ok(())
}

// Cleanup must never delete a replacement that arrived after inspection.
fn discard_verified(path: &Path, expected: &Revision) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::{
            Foundation::GENERIC_READ,
            Storage::FileSystem::{
                FileDispositionInfo, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_INFO,
                FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
            },
        };
        let mut file = OpenOptions::new()
            .read(true)
            .access_mode(GENERIC_READ | DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ)
            .open(path)
            .map_err(io)?;
        if &stream_file(&mut file, FILE_LIMIT, &mut std::io::sink())? != expected {
            return Err(changed());
        }
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        if unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::from_ref(&info).cast(),
                std::mem::size_of_val(&info) as u32,
            )
        } == 0
        {
            return Err(io(std::io::Error::last_os_error()));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        if revision(path, FILE_LIMIT)?.as_ref() != Some(expected) {
            return Err(changed());
        }
        fs::remove_file(path).map_err(io)
    }
}

fn u16_le(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

struct Section<'a> {
    rva: usize,
    end: usize,
    raw: std::ops::Range<usize>,
    data: &'a [u8],
    executable: bool,
}

struct Pe<'a> {
    sections: Vec<Section<'a>>,
    directories: &'a [u8],
    base: u64,
}

impl<'a> Pe<'a> {
    fn parse(bytes: &'a [u8]) -> Option<Self> {
        (bytes.starts_with(b"MZ") && bytes.len() as u64 <= FILE_LIMIT).then_some(())?;
        let pe = u32_le(bytes, 0x3c)? as usize;
        (pe >= 64 && bytes.get(pe..pe + 4)? == b"PE\0\0").then_some(())?;
        (u16_le(bytes, pe + 4)? == 0x8664 && u16_le(bytes, pe + 22)? & 0x2000 != 0).then_some(())?;
        let count = usize::from(u16_le(bytes, pe + 6)?);
        (1..=96).contains(&count).then_some(())?;
        let opt = pe + 24;
        let table = opt + usize::from(u16_le(bytes, pe + 20)?);
        let optional = bytes.get(opt..table)?;
        (u16_le(optional, 0)? == 0x20b).then_some(())?;
        let dirs = u32_le(optional, 108)? as usize;
        (1..=16).contains(&dirs).then_some(())?;
        let directories = optional.get(112..112 + dirs * 8)?;
        let image_size = u32_le(optional, 56)? as usize;
        let headers = u32_le(optional, 60)? as usize;
        (headers >= table + count * 40 && headers <= bytes.len() && headers <= image_size)
            .then_some(())?;
        let base = u64::from_le_bytes(optional.get(24..32)?.try_into().ok()?);
        let mut sections = Vec::with_capacity(count);
        for header in bytes.get(table..table + count * 40)?.as_chunks::<40>().0 {
            let size = u32_le(header, 8)? as usize;
            let rva = u32_le(header, 12)? as usize;
            let len = u32_le(header, 16)? as usize;
            let offset = u32_le(header, 20)? as usize;
            let end = rva.checked_add(size.max(len))?;
            if rva < headers || size == 0 || end > image_size || (len != 0 && offset < headers) {
                return None;
            }
            let raw = offset..offset.checked_add(len)?;
            let data = bytes.get(raw.clone())?.get(..size.min(len))?;
            sections.push(Section {
                rva,
                end,
                raw,
                data,
                executable: u32_le(header, 36)? & 0x2000_0000 != 0,
            });
        }
        sections.sort_unstable_by_key(|s| s.raw.start);
        let mut last = 0;
        for section in sections.iter().filter(|s| !s.raw.is_empty()) {
            if section.raw.start < last {
                return None;
            }
            last = section.raw.end;
        }
        sections.sort_unstable_by_key(|s| s.rva);
        if sections.windows(2).any(|s| s[0].end > s[1].rva) {
            return None;
        }
        Some(Self {
            sections,
            directories,
            base,
        })
    }

    fn section(&self, rva: usize) -> Option<&Section<'a>> {
        let index = self.sections.partition_point(|s| s.rva <= rva);
        self.sections.get(index.checked_sub(1)?)
    }

    fn mapped(&self, rva: usize) -> Option<&'a [u8]> {
        let section = self.section(rva)?;
        section.data.get(rva - section.rva..)
    }

    fn directory(&self, index: usize) -> Option<(usize, &'a [u8])> {
        let rva = u32_le(self.directories, index * 8)? as usize;
        let size = u32_le(self.directories, index * 8 + 4)? as usize;
        Some((rva, self.mapped(rva)?.get(..size)?))
    }

    fn export(&self, expected: &[u8], data_export: Option<&[u8]>) -> Option<()> {
        const MAX_EXPORTS: usize = 8192;
        let (start, dir) = self.directory(0)?;
        let functions = u32_le(dir, 20)? as usize;
        let names = u32_le(dir, 24)? as usize;
        if !(1..=MAX_EXPORTS).contains(&functions) || !(1..=MAX_EXPORTS).contains(&names) {
            return None;
        }
        let table = |field, len| self.mapped(u32_le(dir, field)? as usize)?.get(..len);
        let addresses = table(28, functions * 4)?;
        let strings = table(32, names * 4)?;
        let ordinals = table(36, names * 2)?;
        let mut found = None;
        for index in 0..names {
            let string = self.mapped(u32_le(strings, index * 4)? as usize)?;
            let length = string.iter().take(1024).position(|&v| v == 0)?;
            let ordinal = usize::from(u16_le(ordinals, index * 2)?);
            let rva = u32_le(addresses, ordinal * 4)? as usize;
            if &string[..length] != expected {
                continue;
            }
            // Forwarders, null slots, duplicates and non-file-backed targets
            // are not evidence of a callable entry point or a data pointer.
            if found.is_some() || rva == 0 || (start..start + dir.len()).contains(&rva) {
                return None;
            }
            let target = self.mapped(rva)?;
            if let Some(text) = data_export {
                let address = u64::from_le_bytes(target.get(..8)?.try_into().ok()?);
                let text_rva = u32::try_from(address.checked_sub(self.base)?).ok()?;
                let text_bytes = self.mapped(text_rva as usize)?;
                if !text_bytes.starts_with(text) || text_bytes.get(text.len()) != Some(&0) {
                    return None;
                }
            } else if !self.section(rva)?.executable || target.is_empty() {
                return None;
            }
            found = Some(());
        }
        found
    }

    fn marker_count(&self, markers: &[&[u8]]) -> usize {
        markers
            .iter()
            .filter(|marker| {
                self.sections
                    .iter()
                    .any(|section| contains_subslice(section.data, marker))
            })
            .count()
    }

    // Walk RT_VERSION -> one ID -> one language. An ambiguous or malformed
    // resource suppresses the optional badge, never authorizes a replacement.
    fn file_version(&self) -> Option<String> {
        let (root, resource) = self.directory(2)?;
        let child = |at: usize, expected: Option<u32>, directory: bool| {
            let count =
                usize::from(u16_le(resource, at + 12)?) + usize::from(u16_le(resource, at + 14)?);
            if count > 256 || (expected.is_none() && count != 1) {
                return None;
            }
            let mut result = None;
            for entry in resource
                .get(at + 16..at + 16 + count * 8)?
                .as_chunks::<8>()
                .0
            {
                if expected.is_some_and(|id| u32_le(entry, 0) != Some(id)) {
                    continue;
                }
                let offset = u32_le(entry, 4)?;
                if result.is_some() || (offset >> 31 == 1) != directory {
                    return None;
                }
                result = Some((offset & 0x7fff_ffff) as usize);
            }
            result
        };
        let ty = child(0, Some(16), true)?;
        let id = child(ty, None, true)?;
        let data = child(id, None, false)?;
        let offset = (u32_le(resource, data)? as usize).checked_sub(root)?;
        let size = u32_le(resource, data + 4)? as usize;
        resource.get(data..data + 16)?;
        let info = resource.get(offset..offset.checked_add(size)?)?;
        let info = info.get(..usize::from(u16_le(info, 0)?))?;
        if u16_le(info, 2)? != 52 || u16_le(info, 4)? != 0 {
            return None;
        }
        for (i, unit) in "VS_VERSION_INFO\0".encode_utf16().enumerate() {
            if u16_le(info, 6 + 2 * i)? != unit {
                return None;
            }
        }
        let fixed = info.get(40..92)?;
        if u32_le(fixed, 0)? != 0xFEEF_04BD || u32_le(fixed, 4)? != 0x0001_0000 {
            return None;
        }
        let ms = u32_le(fixed, 8)?;
        let ls = u32_le(fixed, 12)?;
        Some(format!(
            "{}.{}.{}.{}",
            ms >> 16,
            ms & 0xffff,
            ls >> 16,
            ls & 0xffff
        ))
    }
}

#[cfg(test)]
fn reshade(bytes: &[u8]) -> bool {
    Pe::parse(bytes)
        .and_then(|pe| pe.export(b"ReShadeRegisterAddon", None))
        .is_some()
}

fn addon(bytes: &[u8]) -> bool {
    let Some(pe) = Pe::parse(bytes) else {
        return false;
    };
    pe.export(b"NAME", Some(b"RenoDX for Nioh 3 SDR")).is_some()
        && pe
            .export(b"DESCRIPTION", Some(b"Nioh 3 Studio native SDR controls"))
            .is_some()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status")]
enum DxgiStatus {
    Missing,
    ReshadeAddon {
        sha256: String,
        version: Option<String>,
    },
    ReshadeStandard {
        sha256: String,
        version: Option<String>,
    },
    ReshadeUnknownFlavor {
        sha256: String,
        version: Option<String>,
    },
    UnknownNonReshade {
        sha256: String,
    },
}
impl DxgiStatus {
    fn new(current: Option<&[u8]>) -> Self {
        let Some(bytes) = current else {
            return Self::Missing;
        };
        let sha256 = digest(bytes);
        let Some(pe) = Pe::parse(bytes) else {
            return Self::UnknownNonReshade { sha256 };
        };
        if pe.export(b"ReShadeRegisterAddon", None).is_none() {
            return Self::UnknownNonReshade { sha256 };
        }
        let version = pe.file_version();
        match (
            pe.marker_count(&RESHADE_LIMITED_MARKERS),
            pe.marker_count(&RESHADE_FULL_ADDON_MARKERS),
        ) {
            (2, 0) => Self::ReshadeStandard { sha256, version },
            (0, 2) => Self::ReshadeAddon { sha256, version },
            _ => Self::ReshadeUnknownFlavor { sha256, version },
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "status")]
enum AddonStatus {
    Missing,
    Installed { sha256: String, managed: bool },
    Unrecognized { sha256: String },
}
impl AddonStatus {
    fn new(current: Option<&[u8]>, managed_hash: Option<&str>) -> Self {
        match current {
            None => Self::Missing,
            Some(bytes) if addon(bytes) => {
                let sha256 = digest(bytes);
                let managed = managed_hash == Some(sha256.as_str());
                Self::Installed { sha256, managed }
            }
            Some(bytes) => Self::Unrecognized {
                sha256: digest(bytes),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct OtherAddon {
    name: String,
    sha256: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum LoaderConflict {
    CustomPath,
    Disabled,
    InvalidConfig,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum LoaderSetting {
    BasePath,
    BasePathOverride,
    AddonPath,
    DisabledAddons,
    #[serde(rename = "reshade_ini")]
    ReShadeIni,
}

#[derive(Default, Debug, PartialEq, Eq, Serialize)]
struct Loader {
    conflict: Option<LoaderConflict>,
    setting: Option<LoaderSetting>,
    addon_path: Option<String>,
    local_revision: Option<Revision>,
    global_revision: Option<Revision>,
    override_digest: Option<String>,
    base_id: Option<FileId>,
    addon_id: Option<FileId>,
}

#[derive(Default)]
struct Ini {
    base: Vec<Vec<u8>>,
    addon: Vec<Vec<u8>>,
    disabled: Vec<Vec<u8>>,
}

// ReShade 6.9.1 ini_file::load uses byte strings, case-sensitive keys and
// append-only lists. Bare keys and empty assignments add no elements.
fn parse_ini(bytes: &[u8]) -> Result<Ini, LoaderSetting> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes.contains(&0) {
        return Err(LoaderSetting::ReShadeIni);
    }
    let mut ini = Ini::default();
    let mut section: &[u8] = b"";
    for raw in bytes.split(|&b| b == b'\n') {
        let line = raw.trim_ascii();
        if line.is_empty() || matches!(line[0], b'/' | b';' | b'#') {
            continue;
        }
        if line[0] == b'[' {
            section = line.split(|&b| b == b']').next().unwrap_or_default();
            while matches!(section.first().copied(), Some(b'[' | b' ' | b'\t')) {
                section = &section[1..];
            }
            section = section.trim_ascii_end();
            continue;
        }
        let Some(equal) = line.iter().position(|&b| b == b'=') else {
            continue;
        };
        let values = match (section, line[..equal].trim_ascii()) {
            (b"INSTALL", b"BasePath") => &mut ini.base,
            (b"ADDON", b"AddonPath") => &mut ini.addon,
            (b"ADDON", b"DisabledAddons") => &mut ini.disabled,
            _ => continue,
        };
        let value = line[equal + 1..].trim_ascii();
        if value.is_empty() {
            continue;
        }
        let mut element = Vec::new();
        let mut iter = value.iter().copied().peekable();
        while let Some(byte) = iter.next() {
            if byte == b',' && iter.next_if_eq(&b',').is_none() {
                values.push(std::mem::take(&mut element));
            } else {
                element.push(byte);
            }
        }
        values.push(element);
    }
    Ok(ini)
}

fn read_ini(dir: &Path, revision: &mut Option<Revision>) -> Result<Ini, LoaderSetting> {
    match read_versioned(&dir.join("ReShade.ini"), 1024 * 1024) {
        Ok(None) => Ok(Ini::default()),
        Ok(Some((rev, bytes))) => {
            *revision = Some(rev);
            parse_ini(&bytes)
        }
        Err(_) => Err(LoaderSetting::ReShadeIni),
    }
}

fn scalar(values: &[Vec<u8>], setting: LoaderSetting) -> Result<Option<&str>, LoaderSetting> {
    values
        .first()
        .map(|bytes| std::str::from_utf8(bytes).map_err(|_| setting))
        .transpose()
}

fn loader_path(base: &Path, value: &str) -> PathBuf {
    #[cfg(not(windows))]
    let value = value.replace('\\', "/");
    // Normalize dot components even on canonical Windows verbatim paths.
    base.join(value).components().collect()
}

// ReShade expands environment macros for BasePath, but never for AddonPath.
// Keep expansions private, non-recursive and within Windows path limits.
fn expand_base(mut value: &str, setting: LoaderSetting) -> Result<String, LoaderSetting> {
    let mut expanded = String::new();
    while let Some((left, rest)) = value.split_once('%') {
        let Some((expression, tail)) = rest.split_once('%') else {
            break;
        };
        expanded.push_str(left);
        if expression.is_empty() {
            expanded.push('%');
        } else {
            let (name, format) = expression
                .split_once(':')
                .map_or((expression, None), |(name, format)| (name, Some(format)));
            let variable = std::env::var_os(name).unwrap_or_default();
            let text = variable.to_str().filter(|s| s.len() < 511).ok_or(setting)?;
            match format {
                Some(format) => expanded.push_str(&format.replacen('$', text, 1)),
                None => expanded.push_str(text),
            }
        }
        if expanded.len() > 4 * 32767 {
            return Err(setting);
        }
        value = tail;
    }
    expanded.push_str(value);
    Ok(expanded)
}

fn existing_base(
    game: &Path,
    value: &str,
    setting: LoaderSetting,
) -> Result<Option<PathBuf>, LoaderSetting> {
    if value.is_empty() {
        return Ok(None);
    }
    let literal = expand_base(value, setting)?;
    match loader_path(game, &literal).canonicalize() {
        Ok(path) => Ok(fs::metadata(&path)
            .map_err(|_| setting)?
            .is_dir()
            .then_some(path)),
        Err(err)
            if matches!(
                err.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(_) => Err(setting),
    }
}

fn directory_identity(dir: &Path) -> Result<FileId, String> {
    file_id(&hold_directory(dir)?)
}

impl Loader {
    fn resolve(&mut self, game: &Path, env: Option<&std::ffi::OsStr>) -> Result<(), LoaderSetting> {
        use LoaderSetting::{AddonPath, BasePath, BasePathOverride, DisabledAddons, ReShadeIni};
        let local = read_ini(game, &mut self.local_revision)?;
        let game_id = directory_identity(game).map_err(|_| ReShadeIni)?;
        // get_base_path tries the executable-side INI first. Only a missing
        // or nonexistent directory falls through to the environment.
        let configured = scalar(&local.base, BasePath)?.unwrap_or_default();
        let (base, source) = if let Some(path) = existing_base(game, configured, BasePath)? {
            (path, BasePath)
        } else {
            self.override_digest = env.map(|s| digest(s.as_encoded_bytes()));
            let value = env.unwrap_or_default().to_str().ok_or(BasePathOverride)?;
            let path = existing_base(game, value, BasePathOverride)?;
            (path.unwrap_or_else(|| game.to_owned()), BasePathOverride)
        };
        let base_id = directory_identity(&base).map_err(|_| source)?;
        let external = base_id != game_id;
        self.base_id = Some(base_id);
        let global = if external {
            // Only read the redirected configuration. Never inventory or
            // mutate the contents of an external add-on directory.
            self.conflict = Some(LoaderConflict::CustomPath);
            self.setting = Some(source);
            read_ini(&base, &mut self.global_revision)?
        } else {
            self.global_revision = self.local_revision.clone();
            local
        };
        let path = scalar(&global.addon, AddonPath)?;
        self.addon_path = path.map(str::to_owned);
        let root = loader_path(&base, path.unwrap_or_default());
        self.addon_id = root
            .canonicalize()
            .ok()
            .and_then(|p| directory_identity(&p).ok());
        if external {
            return Ok(());
        }
        if self.addon_id.as_ref() != Some(&game_id) {
            self.conflict = Some(LoaderConflict::CustomPath);
            self.setting = Some(AddonPath);
            return Ok(());
        }
        for item in global.disabled {
            // Enumeration skips any matching qualified filename. Without
            // '@', registration checks the exact exported name only. Compare
            // raw bytes like ReShade 6.9.1 so unrelated GBK names do not block.
            let disabled = match item.iter().position(|&b| b == b'@') {
                Some(at) => &item[at + 1..] == ADDON.as_bytes(),
                None => item.as_slice() == b"RenoDX for Nioh 3 SDR",
            };
            if disabled {
                self.conflict = Some(LoaderConflict::Disabled);
                self.setting = Some(DisabledAddons);
                break;
            }
        }
        Ok(())
    }
}

fn loader_with_override(game: &Path, env: Option<&std::ffi::OsStr>) -> Loader {
    let mut loader = Loader::default();
    if let Err(setting) = loader.resolve(game, env) {
        loader.conflict.get_or_insert(LoaderConflict::InvalidConfig);
        loader.setting.get_or_insert(setting);
    }
    loader
}

fn loader_config(game: &Path) -> Loader {
    loader_with_override(
        game,
        std::env::var_os("RESHADE_BASE_PATH_OVERRIDE").as_deref(),
    )
}

fn addon_inventory(game: &Path) -> Result<Vec<(String, Revision)>, String> {
    scan_addons(game, &mut Vec::new())
}

fn scan_addons(game: &Path, blocked: &mut Vec<String>) -> Result<Vec<(String, Revision)>, String> {
    let mut found = Vec::new();
    let mut total = 0;
    let mut names = std::collections::BTreeSet::new();
    for entry in fs::read_dir(game).map_err(io)? {
        let entry = entry.map_err(io)?;
        let file_name = entry.file_name();
        if !matches!(
            Path::new(&file_name)
                .extension()
                .and_then(|ext| ext.to_str()),
            Some("addon" | "addon64")
        ) {
            continue;
        }
        let name = file_name
            .into_string()
            .map_err(|_| invalid("VISUAL_FILE_INVALID"))?;
        let lower = name.to_lowercase();
        if lower == ADDON {
            continue;
        }
        if found.len() >= transaction::MAX_FILES - 2 || !names.insert(lower) {
            blocked.push(name);
            return Err(invalid("VISUAL_FILE_INVALID"));
        }
        let rev = transaction::checked_name(&name)
            .and_then(|()| {
                revision(
                    &entry.path(),
                    FILE_LIMIT.min(transaction::MAX_TOTAL - total),
                )
            })
            .and_then(|rev| rev.ok_or_else(changed))
            .inspect_err(|_| blocked.push(name.clone()))?;
        total += rev.len;
        found.push((name, rev));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

fn public_addons(others: &[(String, Revision)]) -> Vec<OtherAddon> {
    others
        .iter()
        .map(|(name, rev)| OtherAddon {
            name: name.clone(),
            sha256: rev.sha256.clone(),
        })
        .collect()
}

#[cfg(test)]
fn other_addons(game: &Path) -> Result<Vec<OtherAddon>, String> {
    Ok(public_addons(&addon_inventory(game)?))
}

#[derive(Serialize)]
struct Inventory {
    dxgi: Option<Revision>,
    addon: Option<Revision>,
    others: Vec<(String, Revision)>,
    loader: Loader,
    settings: settings::Inspection,
}

impl Inventory {
    fn read(game: &Path) -> Result<Self, String> {
        Self::read_tracked(game, &mut Vec::new())
    }

    fn read_tracked(game: &Path, blocked: &mut Vec<String>) -> Result<Self, String> {
        let mut component = |name: &str| {
            revision(&game.join(name), FILE_LIMIT).inspect_err(|_| blocked.push(name.to_owned()))
        };
        let dxgi = component(DXGI)?;
        let addon = component(ADDON)?;
        let others = scan_addons(game, blocked)?;
        let total = dxgi
            .iter()
            .chain(&addon)
            .chain(others.iter().map(|(_, rev)| rev))
            .map(|rev| rev.len)
            .sum::<u64>();
        if total > transaction::MAX_TOTAL {
            return Err(invalid("VISUAL_FILE_INVALID"));
        }
        Ok(Self {
            dxgi,
            addon,
            others,
            loader: loader_config(game),
            settings: settings::inspect(game),
        })
    }

    fn classify(
        &self,
        game: &Path,
        managed_hash: Option<&str>,
    ) -> Result<(DxgiStatus, AddonStatus), String> {
        let bytes = |name: &str, expected: &Option<Revision>| {
            let read = read_versioned(&game.join(name), FILE_LIMIT)?;
            if read.as_ref().map(|(rev, _)| rev) != expected.as_ref() {
                return Err(changed());
            }
            Ok(read.map(|(_, bytes)| bytes))
        };
        let dxgi = DxgiStatus::new(bytes(DXGI, &self.dxgi)?.as_deref());
        let addon = AddonStatus::new(bytes(ADDON, &self.addon)?.as_deref(), managed_hash);
        Ok((dxgi, addon))
    }

    fn consent(&self, options: &InstallOptions) -> Result<(), String> {
        if self.loader.conflict.is_some() {
            return Err(invalid("VISUAL_LOADER_CONFLICT"));
        }
        verify_other_addons_consent(&public_addons(&self.others), &options.move_other_addons)
    }

    fn guard(
        &self,
        game: &Path,
        after_removals: bool,
        write_dxgi: bool,
        write_addon: bool,
    ) -> Result<(), String> {
        let loader = loader_config(game);
        if loader.conflict.is_some() || loader != self.loader {
            return Err(changed());
        }
        let others = addon_inventory(game)?;
        if (after_removals && !others.is_empty()) || (!after_removals && others != self.others) {
            return Err(changed());
        }
        if (!after_removals || !write_dxgi) && revision(&game.join(DXGI), FILE_LIMIT)? != self.dxgi
        {
            return Err(changed());
        }
        if (!after_removals || !write_addon)
            && revision(&game.join(ADDON), FILE_LIMIT)? != self.addon
        {
            return Err(changed());
        }
        let current = settings::inspect(game);
        if current.status != self.settings.status || current.revision != self.settings.revision {
            return Err(changed());
        }
        Ok(())
    }
}

#[cfg(windows)]
fn pids() -> Result<Vec<u32>, String> {
    live::process_ids()
}

#[cfg(not(windows))]
fn pids() -> Result<Vec<u32>, String> {
    nioh3_runtime::discover_process_ids(nioh3_runtime::GAME_IMAGE_NAME)
        .map_err(|_| invalid("VISUAL_GAME_STATE_UNKNOWN"))
}

fn require_stopped(pids: &[u32]) -> Result<(), String> {
    if pids.is_empty() {
        Ok(())
    } else {
        Err(invalid(RUNNING))
    }
}

fn stopped() -> Result<(), String> {
    require_stopped(&pids()?)
}

#[derive(Clone, Debug, Deserialize)]
struct Download {
    url: String,
    sha256: String,
}

#[derive(Clone, Deserialize, Default)]
struct InstallOptions {
    #[serde(default)]
    import_reshade: bool,
    #[serde(default)]
    import_addon: bool,
    download: Option<Download>,
    confirm_replace_unknown_dxgi: Option<String>,
    confirm_replace_unknown_addon: Option<String>,
    #[serde(default)]
    move_other_addons: Vec<OtherAddon>,
}

#[derive(Clone, Deserialize, Default)]
struct QuickInstallOptions {
    #[serde(default)]
    force_update_reshade: bool,
    #[serde(default)]
    force_update_addon: bool,
    confirm_replace_unknown_dxgi: Option<String>,
    confirm_replace_unknown_addon: Option<String>,
    #[serde(default)]
    move_other_addons: Vec<OtherAddon>,
}

impl QuickInstallOptions {
    fn as_install_options(&self) -> InstallOptions {
        InstallOptions {
            import_reshade: false,
            import_addon: false,
            download: None,
            confirm_replace_unknown_dxgi: self.confirm_replace_unknown_dxgi.clone(),
            confirm_replace_unknown_addon: self.confirm_replace_unknown_addon.clone(),
            move_other_addons: self.move_other_addons.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct QuickInstallPreflight {
    need_reshade: bool,
    need_addon: bool,
}

fn verify_other_addons_consent(
    others: &[OtherAddon],
    consented: &[OtherAddon],
) -> Result<(), String> {
    if others.len() != consented.len() || consented.len() > transaction::MAX_FILES {
        return Err(invalid("VISUAL_OTHER_ADDONS_CONSENT"));
    }
    let index: HashMap<_, _> = consented
        .iter()
        .map(|row| (row.name.as_str(), row.sha256.as_str()))
        .collect();
    if index.len() != consented.len()
        || others
            .iter()
            .any(|row| index.get(row.name.as_str()).copied() != Some(row.sha256.as_str()))
    {
        return Err(invalid("VISUAL_OTHER_ADDONS_CONSENT"));
    }
    Ok(())
}

fn require_dxgi_consent(status: &DxgiStatus, consent: Option<&String>) -> Result<(), String> {
    if let DxgiStatus::UnknownNonReshade { sha256 }
    | DxgiStatus::ReshadeUnknownFlavor { sha256, .. } = status
    {
        if consent != Some(sha256) {
            return Err(invalid("VISUAL_CONFIRM_DXGI"));
        }
    }
    Ok(())
}

fn require_addon_consent(
    status: &AddonStatus,
    consent: Option<&String>,
    incoming: &str,
) -> Result<(), String> {
    let review = match status {
        AddonStatus::Unrecognized { sha256 } => Some(sha256),
        AddonStatus::Installed {
            sha256,
            managed: false,
        } if !sha256.eq_ignore_ascii_case(incoming)
            && !sha256.eq_ignore_ascii_case(install_source::RENODX_MANIFEST.sha256) =>
        {
            Some(sha256)
        }
        AddonStatus::Missing | AddonStatus::Installed { .. } => None,
    };
    if review.is_some() && review != consent {
        return Err(invalid("VISUAL_CONFIRM_ADDON"));
    }
    Ok(())
}

fn quick_plan(
    files: &Inventory,
    dxgi: &DxgiStatus,
    addon: &AddonStatus,
    options: &QuickInstallOptions,
    reshade: &install_source::ReshadeManifest,
    renodx: &install_source::RenodxManifest,
) -> Result<QuickInstallPreflight, String> {
    require_dxgi_consent(dxgi, options.confirm_replace_unknown_dxgi.as_ref())?;
    require_addon_consent(
        addon,
        options.confirm_replace_unknown_addon.as_ref(),
        renodx.sha256,
    )?;
    files.consent(&options.as_install_options())?;
    let need_reshade = match dxgi {
        DxgiStatus::ReshadeAddon { sha256, .. } => {
            options.force_update_reshade && !sha256.eq_ignore_ascii_case(reshade.dll_sha256)
        }
        DxgiStatus::Missing
        | DxgiStatus::ReshadeStandard { .. }
        | DxgiStatus::ReshadeUnknownFlavor { .. }
        | DxgiStatus::UnknownNonReshade { .. } => true,
    };
    let need_addon = match addon {
        AddonStatus::Installed { sha256, .. } => {
            options.force_update_addon || !sha256.eq_ignore_ascii_case(renodx.sha256)
        }
        AddonStatus::Missing | AddonStatus::Unrecognized { .. } => true,
    };
    Ok(QuickInstallPreflight {
        need_reshade,
        need_addon,
    })
}

fn install_plans(
    files: &Inventory,
    current: &(DxgiStatus, AddonStatus),
    options: &InstallOptions,
    dxgi: Option<Vec<u8>>,
    sdr: Option<Vec<u8>>,
) -> Result<Vec<Plan>, String> {
    if dxgi.is_some() {
        require_dxgi_consent(&current.0, options.confirm_replace_unknown_dxgi.as_ref())?;
    } else if !matches!(current.0, DxgiStatus::ReshadeAddon { .. }) {
        return Err(invalid("VISUAL_RESHADE_REQUIRED"));
    }
    if let Some(bytes) = &sdr {
        require_addon_consent(
            &current.1,
            options.confirm_replace_unknown_addon.as_ref(),
            &digest(bytes),
        )?;
    } else if !matches!(current.1, AddonStatus::Installed { .. }) {
        return Err(invalid("VISUAL_ADDON_REQUIRED"));
    }
    files.consent(options)?;
    // Remove only the exact consented inventory before enabling Full.
    let mut plans: Vec<_> = files
        .others
        .iter()
        .map(|(name, rev)| Plan {
            name: name.clone(),
            expected: Some(rev.clone()),
            bytes: None,
        })
        .collect();
    if let Some(bytes) = sdr {
        plans.push(Plan {
            name: ADDON.into(),
            expected: files.addon.clone(),
            bytes: Some(bytes),
        });
    }
    if let Some(bytes) = dxgi {
        plans.push(Plan {
            name: DXGI.into(),
            expected: files.dxgi.clone(),
            bytes: Some(bytes),
        });
    }
    Ok(plans)
}

fn ensure_reshade_tutorial_skipped(game: &Path) -> std::io::Result<()> {
    use std::io::Write;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(game.join("ReShade.ini"))
    {
        Ok(mut file) => {
            file.write_all(b"[OVERLAY]\r\nTutorialProgress=4\r\n")?;
            file.sync_all()
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(err) => Err(err),
    }
}

fn commit_install(
    store: &Store,
    files: &Inventory,
    plans: Vec<Plan>,
    quick: bool,
    check_stopped: &impl Fn() -> Result<(), String>,
) -> Result<transaction::Receipt, String> {
    let changes = |name: &str| {
        plans.iter().any(|p| {
            p.name == name
                && p.bytes.as_deref().map(digest) != p.expected.as_ref().map(|r| r.sha256.clone())
        })
    };
    let (write_dxgi, write_addon) = (changes(DXGI), changes(ADDON));
    let mut receipt = store.apply_checked(
        plans,
        false,
        quick && files.settings.status != settings::Status::Valid,
        check_stopped,
        &|after| files.guard(&store.game, after, write_dxgi, write_addon),
    )?;
    if quick {
        // Best-effort non-managed convenience init so first-time users never
        // see ReShade's English tutorial banner. Existing ReShade.ini files
        // are never touched, and uninstall leaves ReShade.ini user-managed.
        let _ = ensure_reshade_tutorial_skipped(&store.game);
    }
    // The durable commit already includes the outstanding initialization.
    // A failed retry leaves active ownership and the Restore action intact.
    if quick
        && receipt.settings_pending
        && settings::initialize(&store.game, &files.settings).is_ok()
    {
        if let Ok(done) = store.settings_done() {
            receipt = done;
        }
    }
    Ok(receipt)
}

#[derive(Clone, Deserialize)]
struct VisualAddonRequest {
    #[serde(default)]
    inspection_token: Option<String>,
    #[serde(flatten)]
    action: Request,
}

#[derive(Serialize)]
struct VisualAddonInspection {
    inspection_token: String,
    #[serde(flatten)]
    fields: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Target {
    executable: PathBuf,
    executable_id: FileId,
    len: u64,
    modified: std::time::SystemTime,
    directory: FileId,
    profile: PathBuf,
    selection: Option<Revision>,
    version: String,
}

impl Target {
    fn resolve(profile: &Path) -> Result<Option<Self>, String> {
        let selection = profile.join("game-install.json");
        let before = revision(&selection, 16384)?;
        let install = crate::game_install::inspect(profile)?;
        let Some(path) = install["executable"].as_str() else {
            return Ok(None);
        };
        let version = install["file_version"]
            .as_str()
            .filter(|_| install["identity_error"].is_null())
            .ok_or_else(|| invalid("VISUAL_GAME_DIR_REQUIRED"))?;
        let target = Self::capture(profile, Path::new(path), version)?;
        if target.selection != before {
            return Err(changed());
        }
        Ok(Some(target))
    }

    fn capture(profile: &Path, path: &Path, version: &str) -> Result<Self, String> {
        reject_links(path)?;
        let executable = path.canonicalize().map_err(io)?;
        let game = executable.parent().ok_or_else(changed)?;
        let file = open_read(&executable)?.ok_or_else(changed)?;
        let meta = file.metadata().map_err(io)?;
        if !meta.is_file()
            || !executable.file_name().is_some_and(|name| {
                name.to_string_lossy()
                    .eq_ignore_ascii_case(nioh3_runtime::GAME_IMAGE_NAME)
            })
        {
            return Err(invalid("VISUAL_GAME_DIR_REQUIRED"));
        }
        Ok(Self {
            directory: file_id(&hold_directory(game)?)?,
            executable,
            executable_id: file_id(&file)?,
            len: meta.len(),
            modified: meta.modified().map_err(io)?,
            version: version.into(),
            profile: profile.canonicalize().map_err(io)?,
            selection: revision(&profile.join("game-install.json"), 16384)?,
        })
    }

    fn open(&self, root: &Path) -> Result<Store, String> {
        let game = self.executable.parent().ok_or_else(changed)?;
        let store = Store::open_profile(game.to_owned(), &self.profile, root)?;
        if self.directory != store.directory || Self::resolve(&self.profile)?.as_ref() != Some(self)
        {
            return Err(changed());
        }
        Ok(store)
    }
}

fn token(target: &Target, store: &Store, files: &Inventory) -> Result<String, String> {
    Ok(digest(
        &serde_json::to_vec(&(target, store.revision()?, files)).map_err(io)?,
    ))
}

fn verify_token(supplied: Option<&str>, actual: &str) -> Result<(), String> {
    if supplied != Some(actual) {
        return Err(changed());
    }
    Ok(())
}

fn recovery_token(target: &Target, store: &Store) -> Result<String, String> {
    // Binding deliberately excludes volatile public files. Each reversal
    // independently verifies the recorded before/after image and identity.
    Ok(digest(
        &serde_json::to_vec(&("recover", target, store.revision()?)).map_err(io)?,
    ))
}

impl VisualAddonRequest {
    fn require_binding(&self) -> Result<(), String> {
        match self.action {
            Request::Inspect | Request::LiveStatus | Request::Recover => Ok(()),
            Request::QuickInstall { .. }
            | Request::Install { .. }
            | Request::Update { .. }
            | Request::Uninstall
            | Request::SaveSettings { .. }
            | Request::ApplyPreset { .. } => self
                .inspection_token
                .as_deref()
                .filter(|token| install_source::is_valid_sha256_hex(token))
                .map(|_| ())
                .ok_or_else(changed),
        }
    }
}

#[derive(Default)]
struct Sources {
    dxgi: Option<Vec<u8>>,
    sdr: Option<Vec<u8>>,
}

struct Prepared {
    token: String,
    sources: Sources,
    download: Option<QuickInstallPreflight>,
}

fn preflight(
    target: &Target,
    root: &Path,
    request: &VisualAddonRequest,
) -> Result<Prepared, String> {
    request.require_binding()?;
    stopped()?;
    let store = target.open(root)?;
    if store.receipt()?.pending_recovery {
        return Err(invalid("VISUAL_RECOVERY_REQUIRED"));
    }
    let files = Inventory::read(&store.game)?;
    let token = token(target, &store, &files)?;
    verify_token(request.inspection_token.as_deref(), &token)?;
    let active = store.active()?;
    let drift = store.drift(active.as_ref())?;
    if !drift.modified.is_empty() {
        return Err(changed());
    }
    let mut sources = Sources::default();
    let download = if let Request::QuickInstall { options } = &request.action {
        let managed = active.as_ref().and_then(|m| store.managed_hash(m, ADDON));
        let (dxgi, addon) = files.classify(&store.game, managed)?;
        let mut plan = quick_plan(
            &files,
            &dxgi,
            &addon,
            options,
            &install_source::RESHADE_MANIFEST,
            &install_source::RENODX_MANIFEST,
        )?;
        if let Some(manifest) = &active {
            for name in drift.missing {
                if name.eq_ignore_ascii_case(DXGI) && !options.force_update_reshade {
                    sources.dxgi = Some(store.repair_bytes(manifest, DXGI)?);
                    plan.need_reshade = false;
                } else if name.eq_ignore_ascii_case(ADDON) && !options.force_update_addon {
                    sources.sdr = Some(store.repair_bytes(manifest, ADDON)?);
                    plan.need_addon = false;
                }
            }
        }
        Some(plan)
    } else {
        let options =
            request_options(&request.action).ok_or_else(|| invalid("VISUAL_REQUEST_INVALID"))?;
        files.consent(options)?;
        None
    };
    Ok(Prepared {
        token,
        sources,
        download,
    })
}

#[derive(Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Request {
    Inspect,
    LiveStatus,
    QuickInstall {
        #[serde(flatten)]
        options: QuickInstallOptions,
    },
    Install {
        #[serde(flatten)]
        options: InstallOptions,
    },
    Update {
        #[serde(flatten)]
        options: InstallOptions,
    },
    Uninstall,
    Recover,
    SaveSettings {
        settings: settings::Settings,
    },
    ApplyPreset {
        preset: settings::Preset,
    },
}

#[derive(Clone, Copy, Default)]
struct Activity {
    closing: bool,
    active: usize,
}

struct VisualOperations {
    activity: watch::Sender<Activity>,
    targets: Mutex<HashMap<Option<FileId>, Weak<AsyncMutex<()>>>>,
}

impl Default for VisualOperations {
    fn default() -> Self {
        Self {
            activity: watch::channel(Activity::default()).0,
            targets: Mutex::default(),
        }
    }
}

struct Operation(watch::Sender<Activity>);

struct Reservation {
    operation: Arc<Operation>,
    _guard: OwnedMutexGuard<()>,
}

impl VisualOperations {
    fn enter(&self) -> Result<Arc<Operation>, String> {
        let admitted = self.activity.send_if_modified(|state| {
            if state.closing {
                return false;
            }
            state.active += 1;
            true
        });
        if !admitted {
            return Err(invalid("APPLICATION_CLOSING"));
        }
        Ok(Arc::new(Operation(self.activity.clone())))
    }

    async fn reserve(
        &self,
        operation: Arc<Operation>,
        directory: Option<FileId>,
    ) -> Result<Arc<Reservation>, String> {
        let queue = {
            let mut targets = self.targets.lock().unwrap_or_else(|e| e.into_inner());
            targets.retain(|_, queue| queue.strong_count() > 0);
            let slot = targets.entry(directory).or_default();
            slot.upgrade().unwrap_or_else(|| {
                let queue = Arc::new(AsyncMutex::new(()));
                *slot = Arc::downgrade(&queue);
                queue
            })
        };
        let guard = operation.cancellable(queue.lock_owned()).await?;
        Ok(Arc::new(Reservation {
            operation,
            _guard: guard,
        }))
    }

    async fn shutdown(&self) -> bool {
        let mut listener = self.activity.subscribe();
        self.activity.send_modify(|state| state.closing = true);
        let idle = listener.wait_for(|state| state.active == 0).await;
        idle.is_ok()
    }

    fn reopen(&self) {
        self.activity.send_modify(|state| state.closing = false);
    }
}

impl Operation {
    fn ensure_open(&self) -> Result<(), String> {
        if self.0.borrow().closing {
            return Err(invalid("APPLICATION_CLOSING"));
        }
        Ok(())
    }

    async fn cancellable<T>(
        &self,
        future: impl std::future::Future<Output = T>,
    ) -> Result<T, String> {
        let mut listener = self.0.subscribe();
        tokio::select! {
            biased;
            _ = listener.wait_for(|state| state.closing) => Err(invalid("APPLICATION_CLOSING")),
            result = future => Ok(result),
        }
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        self.0.send_modify(|state| state.active -= 1);
    }
}

fn operations() -> &'static VisualOperations {
    static OPERATIONS: OnceLock<VisualOperations> = OnceLock::new();
    OPERATIONS.get_or_init(VisualOperations::default)
}

pub(crate) async fn shutdown() -> bool {
    operations().shutdown().await
}

pub(crate) fn reopen() {
    operations().reopen();
}

pub(crate) async fn request(
    app: &tauri::AppHandle,
    profile: &Path,
    root: &Path,
    value: Value,
) -> Result<Value, String> {
    let request: VisualAddonRequest =
        serde_json::from_value(value).map_err(|_| invalid("VISUAL_REQUEST_INVALID"))?;
    request.require_binding()?;
    let active = operations().enter()?;
    let profile = profile.to_owned();
    let root = root.to_owned();
    let resolving = active.clone();
    let selection = profile.clone();
    let resolved = tokio::task::spawn_blocking(move || {
        resolving.ensure_open()?;
        Target::resolve(&selection)
    })
    .await
    .map_err(io)?;
    if request.inspection_token.is_some() && !matches!(resolved, Ok(Some(_))) {
        return Err(changed());
    }
    let target = resolved?;
    let key = target.as_ref().map(|target| target.directory.clone());
    // All polls and writes for one physical directory share the same FIFO.
    // The reservation spans source selection, but no OS lock survives preflight.
    let reservation = operations().reserve(active, key).await?;
    let mut sources = Sources::default();
    let mut captured = None;

    if matches!(
        request.action,
        Request::QuickInstall { .. } | Request::Install { .. } | Request::Update { .. }
    ) {
        let selected = target.clone().ok_or_else(changed)?;
        let root_check = root.clone();
        let for_check = request.clone();
        let checking = reservation.clone();
        let prepared = tokio::task::spawn_blocking(move || {
            checking.operation.ensure_open()?;
            preflight(&selected, &root_check, &for_check)
        })
        .await
        .map_err(io)??;
        captured = Some(prepared.token.clone());
        let Some(selected) = reservation
            .operation
            .cancellable(select_sources(app, &request.action, prepared, &reservation))
            .await??
        else {
            return Ok(Value::Null);
        };
        sources = selected;
    }
    tokio::task::spawn_blocking(move || {
        // Keep the reservation in the worker even if the caller disconnects.
        // After admission to run(), shutdown drains the entire durable operation.
        validate_sources(&sources)?;
        reservation.operation.ensure_open()?;
        run(&profile, &root, request, sources, captured, target)
    })
    .await
    .map_err(io)?
}

async fn select_sources(
    app: &tauri::AppHandle,
    action: &Request,
    prepared: Prepared,
    reservation: &Arc<Reservation>,
) -> Result<Option<Sources>, String> {
    let mut sources = prepared.sources;
    if let Some(plan) = prepared.download {
        match (plan.need_reshade, plan.need_addon) {
            (true, true) => {
                let (dxgi, sdr) = tokio::try_join!(
                    install_source::download_reshade_addon(&install_source::RESHADE_MANIFEST),
                    install_source::download_pinned_renodx(&install_source::RENODX_MANIFEST),
                )?;
                sources.dxgi = Some(dxgi);
                sources.sdr = Some(sdr);
            }
            (true, false) => {
                sources.dxgi = Some(
                    install_source::download_reshade_addon(&install_source::RESHADE_MANIFEST)
                        .await?,
                )
            }
            (false, true) => {
                sources.sdr = Some(
                    install_source::download_pinned_renodx(&install_source::RENODX_MANIFEST)
                        .await?,
                )
            }
            (false, false) => {}
        }
    } else if let Some(options) = request_options(action) {
        if options.import_addon && options.download.is_some() {
            return Err(invalid("VISUAL_REQUEST_INVALID"));
        }
        if options.import_reshade {
            sources.dxgi = pick(app, "ReShade64.dll / dxgi.dll", "dll", reservation).await?;
            if sources.dxgi.is_none() {
                return Ok(None);
            }
        }
        if options.import_addon {
            sources.sdr = pick(app, "RenoDX SDR add-on", "addon64", reservation).await?;
            if sources.sdr.is_none() {
                return Ok(None);
            }
        } else if let Some(download) = &options.download {
            sources.sdr = Some(download_asset(download).await?);
        }
    }
    Ok(Some(sources))
}

fn validate_sources(sources: &Sources) -> Result<(), String> {
    // Parse all local/imported payloads before taking the commit lock.
    if let Some(bytes) = &sources.dxgi {
        match DxgiStatus::new(Some(bytes)) {
            DxgiStatus::ReshadeAddon { .. } => {}
            DxgiStatus::ReshadeStandard { .. } => {
                return Err(invalid("VISUAL_RESHADE_STANDARD_UNSUPPORTED"))
            }
            DxgiStatus::Missing
            | DxgiStatus::ReshadeUnknownFlavor { .. }
            | DxgiStatus::UnknownNonReshade { .. } => {
                return Err(invalid("VISUAL_RESHADE_INVALID"));
            }
        }
    }
    if sources.sdr.as_deref().is_some_and(|bytes| !addon(bytes)) {
        return Err(invalid("VISUAL_ADDON_INVALID"));
    }
    Ok(())
}

fn request_options(request: &Request) -> Option<&InstallOptions> {
    match request {
        Request::Install { options } | Request::Update { options } => Some(options),
        _ => None,
    }
}

async fn pick(
    app: &tauri::AppHandle,
    label: &str,
    extension: &str,
    reservation: &Arc<Reservation>,
) -> Result<Option<Vec<u8>>, String> {
    // A cancelled receiver discards a late native selection. No blocking
    // worker or file handle waits for the user to dismiss the dialog.
    let (send, receive) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .add_filter(label, &[extension])
        .pick_file(move |path| {
            let _ = send.send(path);
        });
    let Some(selected) = receive.await.map_err(io)? else {
        return Ok(None);
    };
    let path = selected.into_path().map_err(io)?;
    if !path
        .extension()
        .and_then(|part| part.to_str())
        .is_some_and(|part| part.eq_ignore_ascii_case(extension))
    {
        return Err(invalid("VISUAL_FILE_INVALID"));
    }
    let reading = reservation.clone();
    tokio::task::spawn_blocking(move || {
        reading.operation.ensure_open()?;
        read_file(&path, FILE_LIMIT)?
            .map(Some)
            .ok_or_else(|| invalid("VISUAL_FILE_INVALID"))
    })
    .await
    .map_err(io)?
}

fn release_url(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some("github.com")
        && url.username().is_empty() && url.password().is_none()
        && url.port().is_none() && url.query().is_none() && url.fragment().is_none()
        && url.path_segments().is_some_and(|parts| {
            let path: Vec<_> = parts.collect();
            matches!(&path[..], ["Master-Bayesian", "Nioh3-Scroll-Generator", "releases", "download", tag, file]
                if tag.starts_with("renodx-") && file.starts_with("renodx-nioh3-sdr") && file.ends_with(".addon64"))
        })
}

fn https_without_credentials_or_port(raw: &str) -> Option<reqwest::Url> {
    // URL parsing normalizes away an explicit HTTPS default port and empty userinfo.
    let (scheme, rest) = raw.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    (scheme.eq_ignore_ascii_case("https")
        && !authority.is_empty()
        && !authority.contains(['@', ':', '\\'])
        && !raw
            .bytes()
            .any(|byte| byte.is_ascii_control() || byte == b' '))
    .then_some(())?;
    reqwest::Url::parse(raw).ok()
}

fn asset_redirect(location: &str) -> Option<reqwest::Url> {
    let url = https_without_credentials_or_port(location)?;
    matches!(
        url.host_str(),
        Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
    )
    .then_some(url)
}

async fn download_asset(source: &Download) -> Result<Vec<u8>, String> {
    let url = https_without_credentials_or_port(&source.url)
        .ok_or_else(|| invalid("VISUAL_DOWNLOAD_INVALID"))?;
    if !release_url(&url) || !install_source::is_valid_sha256_hex(&source.sha256) {
        return Err(invalid("VISUAL_DOWNLOAD_INVALID"));
    }
    let bytes = install_source::fetch_bounded(
        url,
        2,
        asset_redirect,
        FILE_LIMIT,
        "VISUAL_ADDON_RELEASE_UNAVAILABLE",
        "VISUAL_DOWNLOAD_INVALID",
    )
    .await?;
    install_source::verify_downloaded_addon(&bytes, &source.sha256)?;
    Ok(bytes)
}

// The live mutex protects only the latest IPC expectation. PE parsing, scans,
// display queries and downloads never run in this critical section.
fn with_latest<T>(executable: &Path, update: impl FnOnce(&mut live::LatestPublish) -> T) -> T {
    static LIVE: OnceLock<Mutex<HashMap<PathBuf, live::LatestPublish>>> = OnceLock::new();
    let mut tracked = LIVE
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    update(tracked.entry(executable.to_owned()).or_default())
}

fn recover_checked(
    store: &Store,
    target: &Target,
    supplied: Option<&str>,
    check_stopped: &impl Fn() -> Result<(), String>,
) -> Result<transaction::Receipt, String> {
    if supplied.is_some() {
        verify_token(supplied, &recovery_token(target, store)?)?;
    }
    check_stopped()?;
    store.recover(check_stopped)
}

fn run(
    profile: &Path,
    root: &Path,
    request: VisualAddonRequest,
    sources: Sources,
    captured: Option<String>,
    target: Option<Target>,
) -> Result<Value, String> {
    request.require_binding()?;
    let supplied = request.inspection_token.as_deref();
    let Some(target) = target else {
        if matches!(request.action, Request::Inspect | Request::LiveStatus) {
            return Ok(json!({
                "game_dir": null, "inspection_token": "unavailable",
                "game_running": !pids()?.is_empty(),
                "settings": settings::Settings::preset(settings::Preset::One),
                "hdr": hdr::detect(), "manifests": install_source::manifests_json(),
            }));
        }
        return Err(invalid("VISUAL_GAME_DIR_REQUIRED"));
    };
    let executable = &target.executable;
    if matches!(request.action, Request::LiveStatus) && supplied.is_none() {
        let ids = pids()?;
        return Ok(with_latest(executable, |latest| {
            live_status(executable, &ids, latest)
        }));
    }
    let store = target.open(root)?;
    let game = &store.game;
    let confirm_target = || {
        if Target::resolve(profile)?.as_ref() != Some(&target) {
            return Err(changed());
        }
        Ok(())
    };
    let check_stopped = || {
        confirm_target()?;
        stopped()
    };
    if matches!(request.action, Request::Recover) {
        let receipt = recover_checked(&store, &target, supplied, &check_stopped)?;
        let refreshed = confirm_target()
            .and_then(|()| Inventory::read(game))
            .and_then(|files| inspect(&store, &target, &files));
        return Ok(committed(receipt, refreshed));
    }
    if store.receipt()?.pending_recovery {
        return match request.action {
            Request::Inspect => pending_inspection(&store, &target, supplied, !pids()?.is_empty()),
            Request::LiveStatus => {
                verify_token(supplied, &recovery_token(&target, &store)?)?;
                let ids = pids()?;
                Ok(with_latest(executable, |latest| {
                    live_status(executable, &ids, latest)
                }))
            }
            _ => Err(invalid("VISUAL_RECOVERY_REQUIRED")),
        };
    }
    let files = Inventory::read(game)?;
    let actual = token(&target, &store, &files)?;
    if supplied.is_some() || !matches!(request.action, Request::Inspect | Request::LiveStatus) {
        verify_token(supplied, &actual)?;
    }
    if let Some(initial) = &captured {
        verify_token(Some(initial), &actual)?;
    }
    let mut saved = None;
    let receipt = match &request.action {
        Request::Inspect => return inspect(&store, &target, &files),
        Request::LiveStatus => {
            let ids = pids()?;
            return Ok(with_latest(executable, |latest| {
                live_status(executable, &ids, latest)
            }));
        }
        Request::QuickInstall { .. } | Request::Install { .. } | Request::Update { .. } => {
            if captured.is_none() {
                return Err(changed());
            }
            let (options, quick) = match &request.action {
                Request::QuickInstall { options } => (options.as_install_options(), true),
                Request::Install { options } | Request::Update { options } => {
                    (options.clone(), false)
                }
                _ => return Err(invalid("VISUAL_REQUEST_INVALID")),
            };
            let active = store.active()?;
            if !store.drift(active.as_ref())?.modified.is_empty() {
                return Err(changed());
            }
            let managed = active.as_ref().and_then(|m| store.managed_hash(m, ADDON));
            let current = files.classify(game, managed)?;
            let plans = install_plans(&files, &current, &options, sources.dxgi, sources.sdr)?;
            commit_install(&store, &files, plans, quick, &check_stopped)?
        }
        Request::Uninstall => store.uninstall(&check_stopped)?,
        Request::Recover => unreachable!("recovery is handled before inventory"),
        Request::SaveSettings { .. } | Request::ApplyPreset { .. } => {
            let (settings, reset) = match &request.action {
                Request::SaveSettings { settings } => (settings.clone(), false),
                Request::ApplyPreset { preset } => {
                    let mut settings = files.settings.displayed();
                    settings.apply(*preset);
                    (settings, matches!(preset, settings::Preset::One))
                }
                _ => return Err(invalid("VISUAL_REQUEST_INVALID")),
            };
            let previous = store.receipt()?;
            confirm_target()?;
            let words = settings::save_checked(game, &settings, &files.settings, reset)?;
            saved = Some((
                settings,
                with_latest(executable, |latest| {
                    publish_saved(executable, latest, &words)
                }),
            ));
            store.settings_done().unwrap_or(previous)
        }
    };
    // No fallible refresh may turn a durable commit into an ordinary error.
    let refreshed = (|| {
        confirm_target()?;
        let after = Inventory::read(game)?;
        if let Some((settings, mut status)) = saved {
            if after.settings.value.as_ref() != Some(&settings)
                || after.dxgi != files.dxgi
                || after.addon != files.addon
                || after.others != files.others
                || after.loader != files.loader
            {
                return Err(changed());
            }
            status["settings"] = json!(settings);
            status["settings_invalid"] = json!(false);
            status["settings_reset_supported"] = json!(after.settings.reset_supported());
            status["settings_status"] = json!(after.settings.status);
            status["inspection_token"] = json!(token(&target, &store, &after)?);
            Ok(status)
        } else {
            inspect(&store, &target, &after)
        }
    })();
    Ok(committed(receipt, refreshed))
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Committed,
    CommittedSettingsPending,
    CommittedInspectionPending,
}

fn committed(receipt: transaction::Receipt, refreshed: Result<Value, String>) -> Value {
    let inspection_pending = refreshed.is_err();
    let mut value = refreshed.unwrap_or_else(|_| {
        json!({
            "inspection_token": "refresh_required",
            "game_running": true,
        })
    });
    let outcome = if inspection_pending {
        Outcome::CommittedInspectionPending
    } else if receipt.settings_pending {
        Outcome::CommittedSettingsPending
    } else {
        Outcome::Committed
    };
    value["outcome"] = json!(outcome);
    value["active_backup"] = json!(receipt.active_backup);
    value["pending_recovery"] = json!(receipt.pending_recovery);
    value["settings_pending"] = json!(receipt.settings_pending);
    value["inspection_pending"] = json!(inspection_pending);
    value
}

fn publish_saved(
    executable: &Path,
    latest: &mut live::LatestPublish,
    words: &[u32; settings::WORD_COUNT],
) -> Value {
    match pids() {
        Ok(ids) => {
            latest.record(live::publish(executable, &ids, words));
            live_status(executable, &ids, latest)
        }
        Err(_) => {
            latest.record(None);
            json!({ "live_sync": live::Status::SavedOnly })
        }
    }
}

fn live_status(executable: &Path, pids: &[u32], latest: &live::LatestPublish) -> Value {
    json!({
        "game_running": !pids.is_empty(),
        "live_sync": latest.status(|expected| live::acknowledged(executable, pids, expected)),
    })
}

fn pending_inspection(
    store: &Store,
    target: &Target,
    supplied: Option<&str>,
    running: bool,
) -> Result<Value, String> {
    let (legacy, mut blocked) = match store.recovery_status()? {
        Recovery::Idle => return Err(changed()),
        Recovery::LegacyUnbound => (true, Vec::new()),
        Recovery::Bound { blocked } => (false, blocked),
    };
    let binding = if legacy {
        "unavailable".to_owned()
    } else {
        recovery_token(target, store)?
    };
    if supplied.is_some() {
        verify_token(supplied, &binding)?;
    }
    let receipt = store.receipt()?;
    let mut view = if legacy {
        None
    } else {
        Inventory::read_tracked(&store.game, &mut blocked)
            .and_then(|files| inspect(store, target, &files))
            .ok()
    }
    .unwrap_or_else(|| {
        json!({
            "game_dir": store.game.to_string_lossy().trim_start_matches(r"\\?\"),
            "game_running": running,
            "active_backup": receipt.active_backup,
            "pending_recovery": true,
            "settings_pending": receipt.settings_pending,
            "recovery_only": true,
        })
    });
    blocked.sort();
    blocked.dedup();
    view["inspection_token"] = json!(binding);
    view["recovery_blocked_files"] = json!(blocked);
    view["legacy_pending_unbound"] = json!(legacy);
    Ok(view)
}

fn inspect(store: &Store, target: &Target, files: &Inventory) -> Result<Value, String> {
    let game = &store.game;
    let pids = pids()?;
    let active = store.active()?;
    let managed = active
        .as_ref()
        .and_then(|manifest| store.managed_hash(manifest, ADDON));
    let (dxgi, addon) = files.classify(game, managed)?;
    let drift = store.drift(active.as_ref())?;
    let receipt = store.receipt()?;
    let live = with_latest(&target.executable, |latest| {
        latest.status(|expected| live::acknowledged(&target.executable, &pids, expected))
    });
    serde_json::to_value(VisualAddonInspection {
        inspection_token: if receipt.pending_recovery {
            recovery_token(target, store)?
        } else {
            token(target, store, files)?
        },
        fields: json!({
            "game_dir": game.to_string_lossy().trim_start_matches(r"\\?\"),
            "game_running": !pids.is_empty(),
            "dxgi": dxgi,
            "addon": addon,
            "other_addons": public_addons(&files.others),
            "loader_conflict": files.loader.conflict,
            "loader_conflict_setting": files.loader.setting,
            "addon_path": files.loader.addon_path,
            "active_backup": receipt.active_backup,
            "pending_recovery": receipt.pending_recovery,
            "recovery_only": false,
            "recovery_blocked_files": [],
            "legacy_pending_unbound": false,
            "managed_missing": drift.missing,
            "managed_modified": drift.modified,
            "settings_pending": receipt.settings_pending,
            "settings_status": files.settings.status,
            "settings_invalid": files.settings.invalid(),
            "settings_reset_supported": files.settings.reset_supported(),
            "settings": files.settings.displayed(),
            "live_sync": live,
            "hdr": hdr::detect(),
            "manifests": install_source::manifests_json(),
        }),
    })
    .map_err(io)
}

#[cfg(test)]
mod tests;
