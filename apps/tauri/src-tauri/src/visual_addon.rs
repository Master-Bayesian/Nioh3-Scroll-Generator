//! Studio-owned ReShade add-on files and the opt-in native SDR control bridge.
mod live;
mod settings;
mod transaction;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tauri_plugin_dialog::DialogExt;
use transaction::{Plan, Store};

const DXGI: &str = "dxgi.dll";
const ADDON: &str = "renodx-nioh3-sdr.addon64";
const FILE_LIMIT: u64 = 128 * 1024 * 1024;
const RUNNING: &str = "GAME_RUNNING_CLOSE_REQUIRED";

fn invalid(code: &str) -> String {
    code.into()
}
fn io(error: impl std::fmt::Display) -> String {
    format!("VISUAL_IO_FAILED: {error}")
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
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

fn pe_export(bytes: &[u8], expected: &[u8]) -> bool {
    fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
        Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
    }
    fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
    }
    let read = || {
        (bytes.get(..2)? == b"MZ").then_some(())?;
        let pe = u32_at(bytes, 0x3c)?;
        (bytes.get(pe..pe + 4)? == b"PE\0\0").then_some(())?;
        (u16_at(bytes, pe + 4)? == 0x8664).then_some(())?;
        (u16_at(bytes, pe + 22)? & 0x2000 != 0).then_some(())?;
        let count = u16_at(bytes, pe + 6)? as usize;
        let optional = pe + 24;
        let optional_size = u16_at(bytes, pe + 20)? as usize;
        (optional_size >= 120 && u16_at(bytes, optional)? == 0x20b).then_some(())?;
        let sections = optional + optional_size;
        let offset = |rva: usize| {
            (0..count).find_map(|index| {
                let section = sections + index * 40;
                let start = u32_at(bytes, section + 12)?;
                let delta = rva.checked_sub(start)?;
                (delta < u32_at(bytes, section + 16)?)
                    .then_some(u32_at(bytes, section + 20)? + delta)
            })
        };
        let exports = offset(u32_at(bytes, optional + 112)?)?;
        let names = offset(u32_at(bytes, exports + 32)?)?;
        let names_count = u32_at(bytes, exports + 24)?.min(bytes.len() / 4);
        Some((0..names_count).any(|index| {
            u32_at(bytes, names + index * 4)
                .and_then(offset)
                .is_some_and(|name| {
                    bytes.get(name..name + expected.len()) == Some(expected)
                        && bytes.get(name + expected.len()) == Some(&0)
                })
        }))
    };
    read().unwrap_or(false)
}

fn reshade(bytes: &[u8]) -> bool {
    pe_export(bytes, b"ReShadeRegisterAddon")
}
fn addon(bytes: &[u8]) -> bool {
    pe_export(bytes, b"NAME") && pe_export(bytes, b"DESCRIPTION")
}

#[derive(Serialize)]
#[serde(tag = "status")]
enum DxgiStatus {
    Missing,
    Reshade { sha256: String },
    UnknownNonReshade { sha256: String },
}
impl DxgiStatus {
    fn new(current: Option<&[u8]>) -> Self {
        match current {
            None => Self::Missing,
            Some(bytes) if reshade(bytes) => Self::Reshade {
                sha256: digest(bytes),
            },
            Some(bytes) => Self::UnknownNonReshade {
                sha256: digest(bytes),
            },
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "status")]
enum AddonStatus {
    Missing,
    Installed { sha256: String, managed: bool },
}

#[derive(Serialize, Deserialize)]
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

#[derive(Debug, Deserialize)]
struct Download {
    url: String,
    sha256: String,
}

#[derive(Deserialize, Default)]
struct InstallOptions {
    #[serde(default)]
    import_reshade: bool,
    #[serde(default)]
    import_addon: bool,
    download: Option<Download>,
    confirm_replace_unknown_dxgi: Option<String>,
    #[serde(default)]
    move_other_addons: Vec<OtherAddon>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Request {
    Inspect,
    LiveStatus,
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
    let source = request_options(&request);
    let mut dxgi = None;
    let mut sdr = None;
    if let Some(options) = source {
        stopped()?;
        if options.import_addon && options.download.is_some() {
            return Err(invalid("VISUAL_REQUEST_INVALID"));
        }
        if options.import_reshade {
            let Some(bytes) = pick(app, "ReShade64.dll / dxgi.dll", "dll")? else {
                return Ok(Value::Null);
            };
            if !reshade(&bytes) {
                return Err(invalid("VISUAL_RESHADE_INVALID"));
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
    tokio::task::spawn_blocking(move || run(&profile, &root, request, dxgi, sdr))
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

async fn download_asset(source: &Download) -> Result<Vec<u8>, String> {
    let url = reqwest::Url::parse(&source.url).map_err(|_| invalid("VISUAL_DOWNLOAD_INVALID"))?;
    if !release_url(&url)
        || source.sha256.len() != 64
        || !source.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(invalid("VISUAL_DOWNLOAD_INVALID"));
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            if attempt.previous().len() <= 2
                && url.scheme() == "https"
                && matches!(
                    url.host_str(),
                    Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(io)?;
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(io)?
        .error_for_status()
        .map_err(io)?;
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|size| size > FILE_LIMIT)
    {
        return Err(invalid("VISUAL_DOWNLOAD_INVALID"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(io)? {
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
    } else if !matches!(dxgi_status, DxgiStatus::Reshade { .. }) {
        return Err(invalid("VISUAL_RESHADE_REQUIRED"));
    }
    let current = read_file(&game.join(ADDON), FILE_LIMIT)?;
    if let Some(bytes) = sdr {
        plans.push(Plan {
            name: ADDON.into(),
            expected: current.as_deref().map(digest),
            bytes: Some(bytes),
        });
    } else if current.is_none() {
        return Err(invalid("VISUAL_ADDON_REQUIRED"));
    }
    let others = other_addons(game)?;
    if others.len() != options.move_other_addons.len()
        || others.iter().any(|other| {
            !options
                .move_other_addons
                .iter()
                .any(|consent| consent.name == other.name && consent.sha256 == other.sha256)
        })
    {
        return Err(invalid("VISUAL_OTHER_ADDONS_CONSENT"));
    }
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
) -> Result<Value, String> {
    let install = crate::game_install::inspect(profile)?;
    let executable = install["executable"].as_str().map(PathBuf::from);
    let Some(executable) = executable else {
        if matches!(request, Request::Inspect | Request::LiveStatus) {
            return Ok(
                json!({ "game_dir": null, "game_running": !pids()?.is_empty(), "settings": settings::Settings::preset(settings::Preset::One) }),
            );
        }
        return Err(invalid("VISUAL_GAME_DIR_REQUIRED"));
    };
    let executable = fs::canonicalize(executable).map_err(io)?;
    let game = executable
        .parent()
        .ok_or_else(|| invalid("VISUAL_GAME_DIR_REQUIRED"))?;
    if matches!(request, Request::LiveStatus) {
        return live_status(&executable, None);
    }
    let store = Store::open(game.to_owned(), root)?;
    match request {
        Request::Inspect | Request::LiveStatus => {}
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
            let mut result = live_status(&executable, Some(&words))?;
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
            let mut result = live_status(&executable, Some(&words))?;
            result["settings"] = json!(settings);
            result["settings_invalid"] = json!(false);
            return Ok(result);
        }
    }
    inspect(&store, &executable)
}

fn live_status(
    executable: &Path,
    payload: Option<&[u32; settings::WORD_COUNT]>,
) -> Result<Value, String> {
    let pids = match pids() {
        Ok(ids) => ids,
        Err(_) if payload.is_some() => {
            return Ok(json!({"live_published": false, "live_acknowledged": false}))
        }
        Err(error) => return Err(error),
    };
    let live_published = payload.is_some_and(|words| live::publish(executable, &pids, words));
    Ok(json!({
        "game_running": !pids.is_empty(),
        "live_published": live_published,
        "live_acknowledged": live::acknowledged(executable, &pids),
    }))
}

fn inspect(store: &Store, executable: &Path) -> Result<Value, String> {
    let game = &store.game;
    let pids = pids()?;
    let dxgi = read_file(&game.join(DXGI), FILE_LIMIT)?;
    let active = store.active()?;
    let sdr = match read_file(&game.join(ADDON), FILE_LIMIT)? {
        None => AddonStatus::Missing,
        Some(bytes) => {
            let sha256 = digest(&bytes);
            let managed = active
                .as_ref()
                .and_then(|manifest| store.managed_hash(manifest, ADDON))
                .as_ref()
                == Some(&sha256);
            AddonStatus::Installed { sha256, managed }
        }
    };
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
        "live_acknowledged": live::acknowledged(executable, &pids),
    }))
}

#[cfg(test)]
mod tests;
