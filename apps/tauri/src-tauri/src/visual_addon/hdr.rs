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
    pub queried_displays: u32,
    pub indeterminate_displays: u32,
    pub hdr_displays: u32,
    pub config_path: Option<String>,
}

/// Windows 11 24H2+ `DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2`
/// `activeColorMode`: `0 = SDR`, `1 = WCG (Auto Color Management)`, `2 = HDR`.
pub(super) fn hdr_from_v2_mode(active_color_mode: i32) -> HdrState {
    match active_color_mode {
        0 | 1 => HdrState::Disabled,
        DISPLAYCONFIG_ADVANCED_COLOR_MODE_HDR => HdrState::Enabled,
        _ => HdrState::Unknown,
    }
}

/// Legacy `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO` (`type = 9`) bitfield:
/// bit 1 (`0x2`) = `advancedColorEnabled`, bit 2 (`0x4`) = `wideColorEnforced`.
pub(super) fn hdr_from_v1_flags(value: u32) -> bool {
    (value & 0x2) != 0 && (value & 0x4) == 0
}

#[derive(Default)]
pub(super) struct Coverage {
    pub active: u32,
    pub queried: u32,
    pub indeterminate: u32,
    pub hdr: u32,
}

impl Coverage {
    pub fn record(&mut self, result: Option<HdrState>) {
        self.active += 1;
        self.queried += u32::from(result.is_some());
        match result {
            Some(HdrState::Enabled) => self.hdr += 1,
            Some(HdrState::Disabled) => {}
            Some(HdrState::Unknown) | None => self.indeterminate += 1,
        }
    }

    pub fn state(&self) -> HdrState {
        if self.hdr > 0 {
            HdrState::Enabled
        } else if self.active != 0 && self.queried == self.active && self.indeterminate == 0 {
            HdrState::Disabled
        } else {
            HdrState::Unknown
        }
    }
}

fn xml_name<'a>(rest: &mut &'a str) -> Option<&'a str> {
    let len = rest
        .bytes()
        .take_while(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        .count();
    let (name, tail) = rest.split_at(len);
    let first = *name.as_bytes().first()?;
    if !first.is_ascii_alphabetic() && first != b'_' {
        return None;
    }
    *rest = tail;
    Some(name)
}

fn xml_space(text: &str) -> &str {
    text.trim_start_matches([' ', '\t', '\r', '\n'])
}

// Consume only quoted attributes. No namespaces, entity resolution, processing
// instructions or DTDs are needed for the game's settings document.
fn attributes(rest: &mut &str, declaration: Option<bool>) -> Option<bool> {
    let mut names = Vec::new();
    loop {
        let trimmed = xml_space(rest);
        let separator = trimmed.len() < rest.len();
        if declaration.is_some() {
            if let Some(tail) = trimmed.strip_prefix("?>") {
                *rest = tail;
                return names.contains(&"version").then_some(false);
            }
        } else if let Some(tail) = trimmed.strip_prefix("/>") {
            *rest = tail;
            return Some(true);
        } else if let Some(tail) = trimmed.strip_prefix('>') {
            *rest = tail;
            return Some(false);
        }
        if !separator || names.len() >= 32 {
            return None;
        }
        *rest = trimmed;
        let key = xml_name(rest)?;
        if key == "xmlns" || names.contains(&key) {
            return None;
        }
        names.push(key);
        *rest = xml_space(xml_space(rest).strip_prefix('=')?);
        let quote = rest.chars().next().filter(|&c| matches!(c, '\'' | '"'))?;
        let (value, tail) = rest[1..].split_once(quote)?;
        if value.contains(['<', '&']) {
            return None;
        }
        if let Some(utf16) = declaration {
            match key {
                "version" if names.len() == 1 && value == "1.0" => {}
                "standalone" if matches!(value, "yes" | "no") => {}
                "encoding" if !utf16 && value.eq_ignore_ascii_case("utf-8") => {}
                "encoding"
                    if utf16
                        && (value.eq_ignore_ascii_case("utf-16")
                            || value.eq_ignore_ascii_case("utf-16le")) => {}
                _ => return None,
            }
        }
        *rest = tail;
    }
}

fn parse_document(mut rest: &str, utf16: bool) -> Option<HdrState> {
    if rest.len() as u64 > CONFIG_LIMIT
        || rest
            .chars()
            .any(|c| c < ' ' && !matches!(c, '\t' | '\n' | '\r'))
    {
        return None;
    }
    if let Some(tail) = rest.strip_prefix("<?xml") {
        rest = tail;
        attributes(&mut rest, Some(utf16))?;
    }
    let mut stack: Vec<&str> = Vec::new();
    let mut root_seen = false;
    let mut found = false;
    let mut value = String::new();
    while !rest.is_empty() {
        if let Some(comment) = rest.strip_prefix("<!--") {
            let (body, tail) = comment.split_once("-->")?;
            if body.contains("--") || body.ends_with('-') {
                return None;
            }
            rest = tail;
        } else if let Some(data) = rest.strip_prefix("<![CDATA[") {
            if stack.is_empty() || stack.as_slice() == ["settings", "HDR"] {
                return None;
            }
            rest = data.split_once("]]>")?.1;
        } else if let Some(tail) = rest.strip_prefix("</") {
            rest = tail;
            if stack.pop()? != xml_name(&mut rest)? {
                return None;
            }
            rest = xml_space(rest).strip_prefix('>')?;
        } else if let Some(tail) = rest.strip_prefix('<') {
            rest = tail;
            let name = xml_name(&mut rest)?;
            if stack.len() >= 32 || stack.as_slice() == ["settings", "HDR"] {
                return None;
            }
            if stack.is_empty() {
                if root_seen || name != "settings" {
                    return None;
                }
                root_seen = true;
            }
            if name == "HDR" {
                if found || stack.as_slice() != ["settings"] {
                    return None;
                }
                found = true;
            }
            if !attributes(&mut rest, None)? {
                stack.push(name);
            }
        } else {
            let (text, tail) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
            if text.contains('&')
                || text.contains("]]>")
                || (stack.is_empty() && !xml_space(text).is_empty())
            {
                return None;
            }
            if stack.as_slice() == ["settings", "HDR"] {
                value.push_str(text);
            }
            rest = tail;
        }
    }
    if !stack.is_empty() || !found {
        return None;
    }
    match value.trim().to_ascii_uppercase().as_str() {
        "ON" => Some(HdrState::Enabled),
        "OFF" => Some(HdrState::Disabled),
        _ => None,
    }
}

pub(super) fn parse_nioh3_config_hdr(xml: &str) -> HdrState {
    parse_document(xml.strip_prefix('\u{feff}').unwrap_or(xml), false).unwrap_or(HdrState::Unknown)
}

fn decode_config(bytes: &[u8]) -> Option<HdrState> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(b"<\0") {
        let raw = bytes.strip_prefix(&[0xff, 0xfe]).unwrap_or(bytes);
        let (pairs, []) = raw.as_chunks::<2>() else {
            return None;
        };
        let words: Vec<_> = pairs.iter().copied().map(u16::from_le_bytes).collect();
        return parse_document(&String::from_utf16(&words).ok()?, true);
    }
    Some(parse_nioh3_config_hdr(std::str::from_utf8(bytes).ok()?))
}

#[cfg(windows)]
fn detect_windows_hdr() -> Coverage {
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
    const _: () = {
        use std::mem::{offset_of, size_of};
        assert!(size_of::<DISPLAYCONFIG_DEVICE_INFO_HEADER>() == 20);
        assert!(size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() == 32);
        assert!(offset_of!(DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, header) == 0);
        assert!(size_of::<DisplayConfigGetAdvancedColorInfo2>() == 36);
        assert!(offset_of!(DisplayConfigGetAdvancedColorInfo2, header) == 0);
        assert!(offset_of!(DisplayConfigGetAdvancedColorInfo2, active_color_mode) == 32);
    };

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
            return Coverage::default();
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
            return Coverage::default();
        }
    }
    if !ok {
        return Coverage::default();
    }

    let mut coverage = Coverage::default();
    for path in &paths {
        if path.targetInfo.targetAvailable == 0 {
            coverage.record(None);
            continue;
        }
        let mut info2: DisplayConfigGetAdvancedColorInfo2 = unsafe { std::mem::zeroed() };
        info2.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2;
        info2.header.size = std::mem::size_of::<DisplayConfigGetAdvancedColorInfo2>() as u32;
        info2.header.adapterId = path.targetInfo.adapterId;
        info2.header.id = path.targetInfo.id;
        // Windows fills the entire packet, starting with its offset-zero header.
        let rc2 = unsafe { DisplayConfigGetDeviceInfo(std::ptr::from_mut(&mut info2).cast()) };
        if rc2 == 0 {
            coverage.record(Some(hdr_from_v2_mode(info2.active_color_mode)));
            continue;
        }

        let mut info1: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = unsafe { std::mem::zeroed() };
        info1.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        info1.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        info1.header.adapterId = path.targetInfo.adapterId;
        info1.header.id = path.targetInfo.id;
        let rc1 = unsafe { DisplayConfigGetDeviceInfo(std::ptr::from_mut(&mut info1).cast()) };
        coverage.record((rc1 == 0).then(|| {
            if hdr_from_v1_flags(unsafe { info1.Anonymous.value }) {
                HdrState::Enabled
            } else {
                HdrState::Disabled
            }
        }));
    }
    coverage
}

#[cfg(not(windows))]
fn detect_windows_hdr() -> Coverage {
    Coverage::default()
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
        let path_str = path.to_string_lossy().into_owned();
        match read_file(path, CONFIG_LIMIT) {
            Ok(None) => continue,
            Ok(Some(bytes)) => {
                return (
                    decode_config(&bytes).unwrap_or(HdrState::Unknown),
                    Some(path_str),
                )
            }
            Err(_) => return (HdrState::Unknown, Some(path_str)),
        }
    }
    (HdrState::Unknown, None)
}

pub(super) fn detect() -> HdrStatus {
    let coverage = detect_windows_hdr();
    let (game, config_path) = detect_game_hdr_from_paths(&config_candidates());
    HdrStatus {
        windows: coverage.state(),
        game,
        active_displays: coverage.active,
        queried_displays: coverage.queried,
        indeterminate_displays: coverage.indeterminate,
        hdr_displays: coverage.hdr,
        config_path,
    }
}
