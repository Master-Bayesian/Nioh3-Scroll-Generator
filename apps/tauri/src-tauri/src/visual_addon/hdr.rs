//! Read-only HDR detection for Windows displays and Nioh 3 `config.xml`.
//! Advisory and strictly fail-open: never blocks install, update, or uninstall.
use super::read_file;
use serde::Serialize;
use std::path::PathBuf;

const CONFIG_LIMIT: u64 = 64 * 1024;
const DISPLAYCONFIG_ADVANCED_COLOR_MODE_HDR: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum HdrState {
    Enabled,
    Disabled,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct HdrStatus {
    pub windows: HdrState,
    pub game: HdrState,
    pub active_displays: u32,
    pub hdr_displays: u32,
    pub config_path: Option<String>,
}

/// Windows 11 24H2+ `DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2`
/// `activeColorMode`: `0 = SDR`, `1 = WCG (Auto Color Management)`, `2 = HDR`.
pub(super) fn hdr_from_v2_mode(active_color_mode: i32) -> bool {
    active_color_mode == DISPLAYCONFIG_ADVANCED_COLOR_MODE_HDR
}

/// Legacy `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO` (`type = 9`) bitfield:
/// bit 1 (`0x2`) = `advancedColorEnabled`, bit 2 (`0x4`) = `wideColorEnforced`.
pub(super) fn hdr_from_v1_flags(value: u32) -> bool {
    (value & 0x2) != 0 && (value & 0x4) == 0
}

/// Deterministic read-only parser for Nioh 3 `config.xml` `<HDR>` tag.
/// Requires exactly one `<HDR>...</HDR>` element; ignores `<HDR_MAX_LUMINANCE>`.
pub(super) fn parse_nioh3_config_hdr(xml: &str) -> HdrState {
    let mut matches = xml.match_indices("<HDR>");
    let Some((start, _)) = matches.next() else {
        return HdrState::Unknown;
    };
    if matches.next().is_some() {
        return HdrState::Unknown;
    }
    let after = &xml[start + "<HDR>".len()..];
    let Some(end) = after.find("</HDR>") else {
        return HdrState::Unknown;
    };
    let value = after[..end].trim();
    if value.eq_ignore_ascii_case("ON") {
        HdrState::Enabled
    } else if value.eq_ignore_ascii_case("OFF") {
        HdrState::Disabled
    } else {
        HdrState::Unknown
    }
}

#[cfg(windows)]
fn detect_windows_hdr() -> (HdrState, u32, u32) {
    use windows_sys::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
        DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_DEVICE_INFO_HEADER,
        DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
        QDC_ONLY_ACTIVE_PATHS,
    };
    use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;

    const DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2: i32 = 15;

    #[repr(C)]
    struct DisplayConfigGetAdvancedColorInfo2 {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        value: u32,
        color_encoding: i32,
        bits_per_color_channel: u32,
        active_color_mode: i32,
    }
    const _: () = assert!(std::mem::size_of::<DisplayConfigGetAdvancedColorInfo2>() == 36);

    let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = Vec::new();
    let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = Vec::new();
    let mut ok = false;
    for _ in 0..3 {
        let mut path_count = 0u32;
        let mut mode_count = 0u32;
        let size_status = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if size_status != 0 || path_count == 0 {
            return (HdrState::Unknown, 0, 0);
        }
        paths.resize(path_count as usize, unsafe { std::mem::zeroed() });
        modes.resize(mode_count as usize, unsafe { std::mem::zeroed() });
        let query_status = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            )
        };
        if query_status == 0 {
            paths.truncate(path_count as usize);
            ok = true;
            break;
        }
        if query_status != ERROR_INSUFFICIENT_BUFFER {
            return (HdrState::Unknown, 0, 0);
        }
    }
    if !ok {
        return (HdrState::Unknown, 0, 0);
    }

    let mut queried = 0u32;
    let mut hdr_count = 0u32;
    for path in &paths {
        if path.targetInfo.targetAvailable == 0 {
            continue;
        }
        let mut info2: DisplayConfigGetAdvancedColorInfo2 = unsafe { std::mem::zeroed() };
        info2.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2;
        info2.header.size = std::mem::size_of::<DisplayConfigGetAdvancedColorInfo2>() as u32;
        info2.header.adapterId = path.targetInfo.adapterId;
        info2.header.id = path.targetInfo.id;
        let rc2 = unsafe {
            DisplayConfigGetDeviceInfo(&mut info2.header as *mut DISPLAYCONFIG_DEVICE_INFO_HEADER)
        };
        if rc2 == 0 {
            queried += 1;
            if hdr_from_v2_mode(info2.active_color_mode) {
                hdr_count += 1;
            }
            continue;
        }

        let mut info1: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = unsafe { std::mem::zeroed() };
        info1.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        info1.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        info1.header.adapterId = path.targetInfo.adapterId;
        info1.header.id = path.targetInfo.id;
        let rc1 = unsafe {
            DisplayConfigGetDeviceInfo(&mut info1.header as *mut DISPLAYCONFIG_DEVICE_INFO_HEADER)
        };
        if rc1 == 0 {
            queried += 1;
            let flags = unsafe { info1.Anonymous.value };
            if hdr_from_v1_flags(flags) {
                hdr_count += 1;
            }
        }
    }

    let state = if queried == 0 {
        HdrState::Unknown
    } else if hdr_count > 0 {
        HdrState::Enabled
    } else {
        HdrState::Disabled
    };
    (state, queried, hdr_count)
}

#[cfg(not(windows))]
fn detect_windows_hdr() -> (HdrState, u32, u32) {
    (HdrState::Unknown, 0, 0)
}

fn config_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        out.push(
            PathBuf::from(local)
                .join("KoeiTecmo")
                .join("NIOH3")
                .join("config.xml"),
        );
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        out.push(
            PathBuf::from(profile)
                .join("Documents")
                .join("KoeiTecmo")
                .join("NIOH3")
                .join("config.xml"),
        );
    }
    out
}

pub(super) fn detect_game_hdr_from_paths(candidates: &[PathBuf]) -> (HdrState, Option<String>) {
    for path in candidates {
        let Ok(Some(bytes)) = read_file(path, CONFIG_LIMIT) else {
            continue;
        };
        let path_str = path.to_string_lossy().into_owned();
        let Ok(text) = std::str::from_utf8(&bytes) else {
            return (HdrState::Unknown, Some(path_str));
        };
        return (parse_nioh3_config_hdr(text), Some(path_str));
    }
    (HdrState::Unknown, None)
}

pub(super) fn detect() -> HdrStatus {
    let (windows, active_displays, hdr_displays) = detect_windows_hdr();
    let (game, config_path) = detect_game_hdr_from_paths(&config_candidates());
    HdrStatus {
        windows,
        game,
        active_displays,
        hdr_displays,
        config_path,
    }
}
