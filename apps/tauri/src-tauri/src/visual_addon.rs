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
    sync::{Mutex, OnceLock},
    time::Duration,
};
use tauri_plugin_dialog::DialogExt;
use transaction::{Plan, Store};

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

fn read_file(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io(error)),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(invalid("VISUAL_FILE_INVALID"));
        }
    }
    if !metadata.is_file() || metadata.len() > limit {
        return Err(invalid("VISUAL_FILE_INVALID"));
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(io)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 > limit {
        return Err(invalid("VISUAL_FILE_INVALID"));
    }
    Ok(Some(bytes))
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic_write_checked(path, bytes, || Ok(()))
}

fn atomic_write_checked(
    path: &Path,
    bytes: &[u8],
    before_rename: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let temp = path.with_file_name(format!(".nioh3-{}.tmp", uuid::Uuid::new_v4()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(io)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.map_err(io).and_then(|()| {
        if read_file(&temp, FILE_LIMIT)?.as_deref().map(digest) != Some(digest(bytes)) {
            return Err(invalid("VISUAL_HASH_MISMATCH"));
        }
        before_rename()?;
        durable_rename(&temp, path).map_err(io)
    });
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(windows)]
fn durable_rename(old: &Path, new: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let old: Vec<_> = old.as_os_str().encode_wide().chain([0]).collect();
    let new: Vec<_> = new.as_os_str().encode_wide().chain([0]).collect();
    let ok = unsafe {
        MoveFileExW(
            old.as_ptr(),
            new.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn durable_rename(old: &Path, new: &Path) -> std::io::Result<()> {
    fs::rename(old, new)
}

fn u16_le(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn pe_export(bytes: &[u8], expected: &[u8], text: Option<&[u8]>) -> bool {
    let u32_at = |at: usize| u32_le(bytes, at).map(|v| v as usize);
    let read = || {
        (bytes.get(..2)? == b"MZ").then_some(())?;
        let pe = u32_at(0x3c)?;
        (bytes.get(pe..pe + 4)? == b"PE\0\0").then_some(())?;
        (u16_le(bytes, pe + 4)? == 0x8664).then_some(())?;
        (u16_le(bytes, pe + 22)? & 0x2000 != 0).then_some(())?;
        let count = u16_le(bytes, pe + 6)? as usize;
        let optional = pe + 24;
        let optional_size = u16_le(bytes, pe + 20)? as usize;
        (optional_size >= 120 && u16_le(bytes, optional)? == 0x20b).then_some(())?;
        let sections = optional + optional_size;
        let offset = |rva: usize| {
            (0..count).find_map(|index| {
                let section = sections + index * 40;
                let start = u32_at(section + 12)?;
                let delta = rva.checked_sub(start)?;
                (delta < u32_at(section + 16)?).then_some(u32_at(section + 20)? + delta)
            })
        };
        let matches_string = |at: usize, expected: &[u8]| {
            bytes.get(at..at + expected.len()) == Some(expected)
                && bytes.get(at + expected.len()) == Some(&0)
        };
        let export_rva = u32_at(optional + 112)?;
        let exports = offset(export_rva)?;
        let names = u32_at(exports + 32)?;
        let names_count = u32_at(exports + 24)?.min(bytes.len() / 4);
        let index = (0..names_count).find(|index| {
            offset(names + index * 4)
                .and_then(u32_at)
                .and_then(offset)
                .is_some_and(|name| matches_string(name, expected))
        })?;
        let Some(text) = text else { return Some(true) };

        // These data exports hold pointers. The on-disk pointers are preferred-base
        // virtual addresses, so resolve them through the file's section table.
        let ordinals = u32_at(exports + 36)?;
        let ordinal = usize::from(u16_le(bytes, offset(ordinals + index * 2)?)?);
        (ordinal < u32_at(exports + 20)?).then_some(())?;
        let functions = u32_at(exports + 28)?;
        let pointer_rva = u32_at(offset(functions + ordinal * 4)?)?;
        let export_size = u32_at(optional + 116)?;
        (pointer_rva != 0 && !((export_rva..export_rva + export_size).contains(&pointer_rva)))
            .then_some(())?;
        let u64_at = |at: usize| Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?));
        let pointer = u64_at(offset(pointer_rva)?)?;
        let base = u64_at(optional + 24)?;
        let text_rva = u32::try_from(pointer.checked_sub(base)?).ok()?;
        Some(matches_string(offset(text_rva as usize)?, text))
    };
    read().unwrap_or(false)
}

/// Extract the `VS_FIXEDFILEINFO` `FileVersion` (`"a.b.c.d"`) strictly from the
/// PE `.rsrc` section without loading the DLL or scanning executable code.
fn pe_file_version(bytes: &[u8]) -> Option<String> {
    (bytes.get(..2)? == b"MZ").then_some(())?;
    let pe = u32_le(bytes, 0x3c)? as usize;
    (bytes.get(pe..pe + 4)? == b"PE\0\0").then_some(())?;
    (u16_le(bytes, pe + 4)? == 0x8664).then_some(())?;
    let count = u16_le(bytes, pe + 6)? as usize;
    let optional = pe + 24;
    let optional_size = u16_le(bytes, pe + 20)? as usize;
    (optional_size >= 120 && u16_le(bytes, optional)? == 0x20b).then_some(())?;
    let sections = optional + optional_size;
    let rsrc = (0..count).find_map(|index| {
        let section = sections.checked_add(index.checked_mul(40)?)?;
        let name = bytes.get(section..section + 8)?;
        if name != b".rsrc\0\0\0" {
            return None;
        }
        let raw_size = u32_le(bytes, section + 16)? as usize;
        let raw_ptr = u32_le(bytes, section + 20)? as usize;
        bytes.get(raw_ptr..raw_ptr.checked_add(raw_size)?)
    })?;
    const FIXED_INFO_MAGIC: [u8; 4] = 0xFEEF_04BD_u32.to_le_bytes();
    const FIXED_INFO_STRUC_VERSION: u32 = 0x0001_0000;
    let mut pos = 0usize;
    while pos + 52 <= rsrc.len() {
        let Some(rel) = rsrc[pos..rsrc.len() - 48]
            .windows(4)
            .position(|window| window == FIXED_INFO_MAGIC)
        else {
            break;
        };
        let at = pos + rel;
        if u32_le(rsrc, at + 4) == Some(FIXED_INFO_STRUC_VERSION) {
            let ms = u32_le(rsrc, at + 8)?;
            let ls = u32_le(rsrc, at + 12)?;
            return Some(format!(
                "{}.{}.{}.{}",
                ms >> 16,
                ms & 0xffff,
                ls >> 16,
                ls & 0xffff
            ));
        }
        pos = at + 4;
    }
    None
}

fn reshade(bytes: &[u8]) -> bool {
    pe_export(bytes, b"ReShadeRegisterAddon", None)
}
fn addon(bytes: &[u8]) -> bool {
    pe_export(bytes, b"NAME", Some(b"RenoDX for Nioh 3 SDR"))
        && pe_export(
            bytes,
            b"DESCRIPTION",
            Some(b"Nioh 3 Studio native SDR controls"),
        )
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
        if !reshade(bytes) {
            return Self::UnknownNonReshade { sha256 };
        }
        let version = pe_file_version(bytes);
        if RESHADE_LIMITED_MARKERS
            .iter()
            .any(|marker| contains_subslice(bytes, marker))
        {
            return Self::ReshadeStandard { sha256, version };
        }
        if RESHADE_FULL_ADDON_MARKERS
            .iter()
            .any(|marker| contains_subslice(bytes, marker))
            || sha256.eq_ignore_ascii_case(install_source::RESHADE_MANIFEST.dll_sha256)
        {
            return Self::ReshadeAddon { sha256, version };
        }
        Self::ReshadeUnknownFlavor { sha256, version }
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

fn other_addons(game: &Path) -> Result<Vec<OtherAddon>, String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(game).map_err(io)? {
        let entry = entry.map_err(io)?;
        let name = entry.file_name().into_string().map_err(io_name)?;
        if !name.to_ascii_lowercase().ends_with(".addon64") || name.eq_ignore_ascii_case(ADDON) {
            continue;
        }
        transaction::checked_name(&name)?;
        let bytes =
            read_file(&entry.path(), FILE_LIMIT)?.ok_or_else(|| invalid("VISUAL_FILES_CHANGED"))?;
        found.push(OtherAddon {
            name,
            sha256: digest(&bytes),
        });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

fn io_name(_: std::ffi::OsString) -> String {
    invalid("VISUAL_FILE_INVALID")
}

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
    addon_was_missing: bool,
}

fn verify_other_addons_consent(
    others: &[OtherAddon],
    consented: &[OtherAddon],
) -> Result<(), String> {
    if others.len() != consented.len()
        || others.iter().any(|other| {
            !consented
                .iter()
                .any(|consent| consent.name == other.name && consent.sha256 == other.sha256)
        })
    {
        return Err(invalid("VISUAL_OTHER_ADDONS_CONSENT"));
    }
    Ok(())
}

fn preflight_quick_install(
    game: &Path,
    options: &QuickInstallOptions,
    reshade_manifest: &install_source::ReshadeManifest,
    renodx_manifest: &install_source::RenodxManifest,
) -> Result<QuickInstallPreflight, String> {
    let current_dxgi = read_file(&game.join(DXGI), FILE_LIMIT)?;
    let dxgi_status = DxgiStatus::new(current_dxgi.as_deref());
    if let DxgiStatus::UnknownNonReshade { sha256 } = &dxgi_status {
        if options.confirm_replace_unknown_dxgi.as_ref() != Some(sha256) {
            return Err(invalid("VISUAL_CONFIRM_DXGI"));
        }
    }

    let current_addon = read_file(&game.join(ADDON), FILE_LIMIT)?;
    let addon_status = AddonStatus::new(current_addon.as_deref(), None);
    if let AddonStatus::Unrecognized { sha256 } = &addon_status {
        if options.confirm_replace_unknown_addon.as_ref() != Some(sha256) {
            return Err(invalid("VISUAL_CONFIRM_ADDON"));
        }
    }

    let others = other_addons(game)?;
    verify_other_addons_consent(&others, &options.move_other_addons)?;

    let need_reshade = match &dxgi_status {
        DxgiStatus::ReshadeAddon { sha256, .. } => {
            options.force_update_reshade
                && !sha256.eq_ignore_ascii_case(reshade_manifest.dll_sha256)
        }
        DxgiStatus::Missing
        | DxgiStatus::ReshadeStandard { .. }
        | DxgiStatus::ReshadeUnknownFlavor { .. }
        | DxgiStatus::UnknownNonReshade { .. } => true,
    };

    let need_addon = match &addon_status {
        AddonStatus::Installed { sha256, .. } => {
            options.force_update_addon
                || (install_source::is_valid_sha256_hex(renodx_manifest.sha256)
                    && !sha256.eq_ignore_ascii_case(renodx_manifest.sha256))
        }
        AddonStatus::Missing | AddonStatus::Unrecognized { .. } => true,
    };

    Ok(QuickInstallPreflight {
        need_reshade,
        need_addon,
        addon_was_missing: matches!(addon_status, AddonStatus::Missing),
    })
}

fn apply_quick_install_commit(
    store: &Store,
    options: &QuickInstallOptions,
    dxgi: Option<Vec<u8>>,
    sdr: Option<Vec<u8>>,
    addon_was_missing: bool,
    check_stopped: &impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    check_stopped()?;
    store.recover(check_stopped)?;
    let install_options = options.as_install_options();
    let plans = plan_install(&store.game, &install_options, dxgi, sdr)?;
    store.apply(plans, false, check_stopped)?;
    let loaded = settings::load(&store.game);
    let should_apply_preset_one =
        addon_was_missing || loaded.is_err() || matches!(loaded, Ok(None));
    if should_apply_preset_one {
        let preset_one = settings::Settings::preset(settings::Preset::One);
        settings::save(&store.game, &preset_one)?;
    }
    Ok(())
}

#[derive(Deserialize)]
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

pub(crate) async fn request(
    app: &tauri::AppHandle,
    profile: &Path,
    root: &Path,
    value: Value,
) -> Result<Value, String> {
    let request: Request =
        serde_json::from_value(value).map_err(|_| invalid("VISUAL_REQUEST_INVALID"))?;
    let mut dxgi = None;
    let mut sdr = None;
    let mut quick_addon_was_missing = false;

    if let Request::QuickInstall { options } = &request {
        let profile_check = profile.to_owned();
        let root_check = root.to_owned();
        let options_check = options.clone();
        let preflight = tokio::task::spawn_blocking(move || {
            stopped()?;
            let install = crate::game_install::inspect(&profile_check)?;
            let executable = install["executable"]
                .as_str()
                .map(PathBuf::from)
                .ok_or_else(|| invalid("VISUAL_GAME_DIR_REQUIRED"))?;
            let executable = fs::canonicalize(executable).map_err(io)?;
            let game = executable
                .parent()
                .ok_or_else(|| invalid("VISUAL_GAME_DIR_REQUIRED"))?;
            let store = Store::open(game.to_owned(), &root_check)?;
            store.recover(&stopped)?;
            preflight_quick_install(
                game,
                &options_check,
                &install_source::RESHADE_MANIFEST,
                &install_source::RENODX_MANIFEST,
            )
        })
        .await
        .map_err(io)??;

        quick_addon_was_missing = preflight.addon_was_missing;
        match (preflight.need_reshade, preflight.need_addon) {
            (true, true) => {
                let (reshade_bytes, addon_bytes) = tokio::try_join!(
                    install_source::download_reshade_addon(&install_source::RESHADE_MANIFEST),
                    install_source::download_pinned_renodx(&install_source::RENODX_MANIFEST),
                )?;
                dxgi = Some(reshade_bytes);
                sdr = Some(addon_bytes);
            }
            (true, false) => {
                dxgi = Some(
                    install_source::download_reshade_addon(&install_source::RESHADE_MANIFEST)
                        .await?,
                );
            }
            (false, true) => {
                sdr = Some(
                    install_source::download_pinned_renodx(&install_source::RENODX_MANIFEST)
                        .await?,
                );
            }
            (false, false) => {}
        }
    } else if let Some(options) = request_options(&request) {
        stopped()?;
        if options.import_addon && options.download.is_some() {
            return Err(invalid("VISUAL_REQUEST_INVALID"));
        }
        if options.import_reshade {
            let Some(bytes) = pick(app, "ReShade64.dll / dxgi.dll", "dll")? else {
                return Ok(Value::Null);
            };
            match DxgiStatus::new(Some(&bytes)) {
                DxgiStatus::ReshadeAddon { .. } => {}
                DxgiStatus::ReshadeStandard { .. } => {
                    return Err(invalid("VISUAL_RESHADE_STANDARD_UNSUPPORTED"));
                }
                DxgiStatus::Missing
                | DxgiStatus::ReshadeUnknownFlavor { .. }
                | DxgiStatus::UnknownNonReshade { .. } => {
                    return Err(invalid("VISUAL_RESHADE_INVALID"));
                }
            }
            dxgi = Some(bytes);
        }
        if options.import_addon {
            let Some(bytes) = pick(app, "RenoDX SDR add-on", "addon64")? else {
                return Ok(Value::Null);
            };
            sdr = Some(bytes);
        } else if let Some(download) = &options.download {
            sdr = Some(download_asset(download).await?);
        }
        if sdr.as_deref().is_some_and(|bytes| !addon(bytes)) {
            return Err(invalid("VISUAL_ADDON_INVALID"));
        }
    }
    let profile = profile.to_owned();
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || {
        run(&profile, &root, request, dxgi, sdr, quick_addon_was_missing)
    })
    .await
    .map_err(io)?
}

fn request_options(request: &Request) -> Option<&InstallOptions> {
    match request {
        Request::Install { options } | Request::Update { options } => Some(options),
        _ => None,
    }
}

fn pick(app: &tauri::AppHandle, label: &str, extension: &str) -> Result<Option<Vec<u8>>, String> {
    let Some(selected) = app
        .dialog()
        .file()
        .add_filter(label, &[extension])
        .blocking_pick_file()
    else {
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
    read_file(&path, FILE_LIMIT)?
        .map(Some)
        .ok_or_else(|| invalid("VISUAL_FILE_INVALID"))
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
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("Nioh3Studio")
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| invalid("VISUAL_NETWORK_FAILED"))?;
    let mut url = url;
    let mut redirects = 0;
    let mut response = loop {
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|_| invalid("VISUAL_NETWORK_FAILED"))?;
        if !response.status().is_redirection() {
            if !response.status().is_success() {
                return Err(invalid("VISUAL_ADDON_RELEASE_UNAVAILABLE"));
            }
            break response;
        }
        if redirects == 2 || !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Err(invalid("VISUAL_DOWNLOAD_INVALID"));
        }
        url = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|header| header.to_str().ok())
            .and_then(asset_redirect)
            .ok_or_else(|| invalid("VISUAL_DOWNLOAD_INVALID"))?;
        redirects += 1;
    };
    if response
        .content_length()
        .is_some_and(|size| size > FILE_LIMIT)
    {
        return Err(invalid("VISUAL_DOWNLOAD_INVALID"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| invalid("VISUAL_NETWORK_FAILED"))?
    {
        if (bytes.len() + chunk.len()) as u64 > FILE_LIMIT {
            return Err(invalid("VISUAL_FILE_INVALID"));
        }
        bytes.extend_from_slice(&chunk);
    }
    if !digest(&bytes).eq_ignore_ascii_case(&source.sha256) {
        return Err(invalid("VISUAL_HASH_MISMATCH"));
    }
    Ok(bytes)
}

fn plan_install(
    game: &Path,
    options: &InstallOptions,
    dxgi: Option<Vec<u8>>,
    sdr: Option<Vec<u8>>,
) -> Result<Vec<Plan>, String> {
    let current = read_file(&game.join(DXGI), FILE_LIMIT)?;
    let dxgi_status = DxgiStatus::new(current.as_deref());
    let mut plans = Vec::new();
    if let Some(bytes) = dxgi {
        if let DxgiStatus::UnknownNonReshade { sha256 } = &dxgi_status {
            if options.confirm_replace_unknown_dxgi.as_ref() != Some(sha256) {
                return Err(invalid("VISUAL_CONFIRM_DXGI"));
            }
        }
        plans.push(Plan {
            name: DXGI.into(),
            expected: current.as_deref().map(digest),
            bytes: Some(bytes),
        });
    } else if !matches!(dxgi_status, DxgiStatus::ReshadeAddon { .. }) {
        return Err(invalid("VISUAL_RESHADE_REQUIRED"));
    }
    let current = read_file(&game.join(ADDON), FILE_LIMIT)?;
    let status = AddonStatus::new(current.as_deref(), None);
    if let Some(bytes) = sdr {
        if let AddonStatus::Unrecognized { sha256 } = &status {
            if options.confirm_replace_unknown_addon.as_ref() != Some(sha256) {
                return Err(invalid("VISUAL_CONFIRM_ADDON"));
            }
        }
        plans.push(Plan {
            name: ADDON.into(),
            expected: current.as_deref().map(digest),
            bytes: Some(bytes),
        });
    } else if !matches!(status, AddonStatus::Installed { .. }) {
        return Err(invalid("VISUAL_ADDON_REQUIRED"));
    }
    let others = other_addons(game)?;
    verify_other_addons_consent(&others, &options.move_other_addons)?;
    plans.extend(others.into_iter().map(|file| Plan {
        name: file.name,
        expected: Some(file.sha256),
        bytes: None,
    }));
    Ok(plans)
}

fn run(
    profile: &Path,
    root: &Path,
    request: Request,
    dxgi: Option<Vec<u8>>,
    sdr: Option<Vec<u8>>,
    quick_addon_was_missing: bool,
) -> Result<Value, String> {
    let install = crate::game_install::inspect(profile)?;
    let executable = install["executable"].as_str().map(PathBuf::from);
    let Some(executable) = executable else {
        if matches!(request, Request::Inspect | Request::LiveStatus) {
            return Ok(json!({
                "game_dir": null,
                "game_running": !pids()?.is_empty(),
                "settings": settings::Settings::preset(settings::Preset::One),
                "hdr": hdr::detect(),
                "manifests": install_source::manifests_json(),
            }));
        }
        return Err(invalid("VISUAL_GAME_DIR_REQUIRED"));
    };
    let executable = fs::canonicalize(executable).map_err(io)?;
    let game = executable
        .parent()
        .ok_or_else(|| invalid("VISUAL_GAME_DIR_REQUIRED"))?;
    // Keep disk save, publish, and status reads ordered even across concurrent IPC calls.
    static LIVE: OnceLock<Mutex<HashMap<PathBuf, live::LatestPublish>>> = OnceLock::new();
    let mut tracked = LIVE.get_or_init(Mutex::default).lock().map_err(io)?;
    let latest = tracked.entry(executable.clone()).or_default();
    if matches!(request, Request::LiveStatus) {
        return Ok(live_status(&executable, &pids()?, latest));
    }
    let store = Store::open(game.to_owned(), root)?;
    match request {
        Request::Inspect | Request::LiveStatus => {}
        Request::QuickInstall { options } => {
            apply_quick_install_commit(
                &store,
                &options,
                dxgi,
                sdr,
                quick_addon_was_missing,
                &stopped,
            )?;
        }
        Request::Install { options } | Request::Update { options } => {
            stopped()?;
            store.recover(&stopped)?;
            let plans = plan_install(game, &options, dxgi, sdr)?;
            store.apply(plans, false, &stopped)?;
        }
        Request::Uninstall => store.uninstall(&stopped)?,
        Request::Recover => store.recover(&stopped)?,
        Request::SaveSettings { settings } => {
            let words = settings::save(game, &settings)?;
            let mut result = publish_saved(&executable, latest, &words);
            result["settings"] = json!(settings);
            result["settings_invalid"] = json!(false);
            return Ok(result);
        }
        Request::ApplyPreset { preset } => {
            let mut settings = match preset {
                settings::Preset::One => settings::Settings::preset(settings::Preset::One),
                settings::Preset::Off => settings::load(game)?
                    .unwrap_or_else(|| settings::Settings::preset(settings::Preset::One)),
            };
            settings.apply(preset);
            let words = settings::save(game, &settings)?;
            let mut result = publish_saved(&executable, latest, &words);
            result["settings"] = json!(settings);
            result["settings_invalid"] = json!(false);
            return Ok(result);
        }
    }
    inspect(&store, &executable, latest)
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

fn inspect(
    store: &Store,
    executable: &Path,
    latest: &live::LatestPublish,
) -> Result<Value, String> {
    let game = &store.game;
    let pids = pids()?;
    let dxgi = read_file(&game.join(DXGI), FILE_LIMIT)?;
    let active = store.active()?;
    let current = read_file(&game.join(ADDON), FILE_LIMIT)?;
    let managed_hash = active
        .as_ref()
        .and_then(|manifest| store.managed_hash(manifest, ADDON));
    let sdr = AddonStatus::new(current.as_deref(), managed_hash.as_deref());
    let loaded = settings::load(game);
    Ok(json!({
        "game_dir": game.to_string_lossy().trim_start_matches(r"\\?\"),
        "game_running": !pids.is_empty(),
        "dxgi": DxgiStatus::new(dxgi.as_deref()),
        "addon": sdr,
        "other_addons": other_addons(game)?,
        "active_backup": active.map(|manifest| manifest.id),
        "pending_recovery": store.pending()?,
        "settings_invalid": loaded.is_err(),
        "settings": loaded.ok().flatten().unwrap_or_else(|| settings::Settings::preset(settings::Preset::One)),
        "live_sync": latest.status(|expected| live::acknowledged(executable, &pids, expected)),
        "hdr": hdr::detect(),
        "manifests": install_source::manifests_json(),
    }))
}

#[cfg(test)]
mod tests;
