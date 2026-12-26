//! Pinned official upstream install sources, strict redirect validation, and
//! bounded ReShade SFX ZIP extraction (zero shader/effect packs).
use super::{
    addon, asset_redirect, digest, https_without_credentials_or_port, invalid, release_url, u16_le,
    u32_le, DxgiStatus,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    io::{Cursor, Read},
    path::Path,
    time::Duration,
};

pub(super) const RESHADE_DOWNLOAD_LIMIT: u64 = 32 * 1024 * 1024;
pub(super) const RENODX_DOWNLOAD_LIMIT: u64 = 16 * 1024 * 1024;
const MAX_SFX_ENTRIES: usize = 32;

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct ReshadeManifest {
    pub version: &'static str,
    pub file_version: &'static str,
    pub url: &'static str,
    pub setup_sha256: &'static str,
    pub dll_entry: &'static str,
    pub dll_sha256: &'static str,
    pub license: &'static str,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct RenodxManifest {
    pub tag: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub license: &'static str,
}

pub(super) const RESHADE_MANIFEST: ReshadeManifest = ReshadeManifest {
    version: "6.9.1",
    file_version: "6.9.1.2251",
    url: "https://reshade.me/downloads/ReShade_Setup_6.9.1_Addon.exe",
    setup_sha256: "bbc176d567b1c4f68b91f1362fb24f3f607104a494f431d99427c2d819551f5a",
    dll_entry: "ReShade64.dll",
    dll_sha256: "df86e94e6ed75c8cc19866a33064ca6467e6122f8bcdb595f8d234241540852b",
    license: "BSD-3-Clause",
};

pub(super) const RENODX_MANIFEST: RenodxManifest = RenodxManifest {
    tag: "renodx-1.3.0",
    url: "https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/renodx-1.3.0/renodx-nioh3-sdr.addon64",
    sha256: "974521dde47c510a5c96f10da62a0cfab28626de9ba88718b206f99b3ed07351",
    license: "MIT / GPL-3.0",
};

pub(super) fn manifests_json() -> Value {
    json!({
        "reshade": {
            "version": RESHADE_MANIFEST.version,
            "file_version": RESHADE_MANIFEST.file_version,
            "dll_sha256": RESHADE_MANIFEST.dll_sha256,
            "license": RESHADE_MANIFEST.license,
        },
        "renodx": {
            "tag": RENODX_MANIFEST.tag,
            "sha256": RENODX_MANIFEST.sha256,
            "license": RENODX_MANIFEST.license,
        }
    })
}

pub(super) fn is_valid_sha256_hex(raw: &str) -> bool {
    raw.len() == 64 && raw.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Strict official `reshade.me` full add-on installer URL validator:
/// `https://reshade.me/downloads/ReShade_Setup_<ver>_Addon.exe`, no credentials,
/// custom port, query string, or fragment.
pub(super) fn reshade_origin_url(raw: &str) -> Option<reqwest::Url> {
    let url = https_without_credentials_or_port(raw)?;
    (url.scheme() == "https"
        && url.host_str() == Some("reshade.me")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path_segments().is_some_and(|parts| {
            let path: Vec<_> = parts.collect();
            matches!(&path[..], ["downloads", file]
                if file.starts_with("ReShade_Setup_") && file.ends_with("_Addon.exe"))
        }))
    .then_some(url)
}

// zip 2.x consolidates names before exposing the archive. Inspect the physical
// directory first, including the entry count and any SFX-relative offset.
// Official setups use a single disk and classic ZIP with a possible signed tail.
fn raw_directory(setup: &[u8], target: &[u8]) -> Option<usize> {
    if setup.len() as u64 > RESHADE_DOWNLOAD_LIMIT {
        return None;
    }
    let start = setup.len().saturating_sub(1024 * 1024);
    let end = start
        + setup
            .get(start..)?
            .windows(4)
            .rposition(|w| w == b"PK\x05\x06")?;
    let count = usize::from(u16_le(setup, end + 10)?);
    if !(1..=MAX_SFX_ENTRIES).contains(&count)
        || u32_le(setup, end + 4)? != 0
        || usize::from(u16_le(setup, end + 8)?) != count
        || end + 22 + usize::from(u16_le(setup, end + 20)?) > setup.len()
    {
        return None;
    }
    let directory = end.checked_sub(u32_le(setup, end + 12)? as usize)?;
    let base = directory.checked_sub(u32_le(setup, end + 16)? as usize)?;
    let mut cursor = directory;
    let mut names = BTreeSet::new();
    let mut found = false;
    for _ in 0..count {
        let header = setup.get(cursor..cursor + 46)?;
        if !header.starts_with(b"PK\x01\x02") || u16_le(header, 34)? != 0 {
            return None;
        }
        let len = usize::from(u16_le(header, 28)?);
        let local = base.checked_add(u32_le(header, 42)? as usize)?;
        cursor += 46;
        let name = setup.get(cursor..cursor + len)?;
        if len == 0
            || len > 1024
            || !names.insert(name.to_ascii_lowercase())
            || local + 30 + len > directory
            || setup.get(local..local + 4)? != b"PK\x03\x04"
            || usize::from(u16_le(setup, local + 26)?) != len
            || setup.get(local + 30..local + 30 + len)? != name
        {
            return None;
        }
        found |= name == target;
        cursor += len + usize::from(u16_le(header, 30)?) + usize::from(u16_le(header, 32)?);
        if cursor > end {
            return None;
        }
    }
    (found && cursor == end).then_some(count)
}

/// Extract ONLY the exact flat `entry_name` (e.g. `"ReShade64.dll"`) from the
/// official ReShade SFX ZIP installer, verifying archive bounds, SHA-256, and
/// full add-on PE classification. Zero shader/effect packs are ever extracted.
pub(super) fn extract_reshade64_from_sfx(
    setup_bytes: &[u8],
    entry_name: &str,
    expected_dll_sha256: &str,
) -> Result<Vec<u8>, String> {
    if !is_valid_sha256_hex(expected_dll_sha256) {
        return Err(invalid("VISUAL_RESHADE_ARCHIVE_INVALID"));
    }
    let count = raw_directory(setup_bytes, entry_name.as_bytes())
        .ok_or_else(|| invalid("VISUAL_RESHADE_ARCHIVE_INVALID"))?;
    let mut archive = zip::ZipArchive::new(Cursor::new(setup_bytes))
        .map_err(|_| invalid("VISUAL_RESHADE_ARCHIVE_INVALID"))?;
    if archive.len() != count {
        return Err(invalid("VISUAL_RESHADE_ARCHIVE_INVALID"));
    }
    let target_path = Path::new(entry_name);
    let mut matched_index: Option<usize> = None;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|_| invalid("VISUAL_RESHADE_ARCHIVE_INVALID"))?;
        if entry.name() == entry_name && entry.enclosed_name().as_deref() == Some(target_path) {
            if matched_index.is_some() {
                return Err(invalid("VISUAL_RESHADE_ARCHIVE_INVALID"));
            }
            matched_index = Some(index);
        }
    }
    let index = matched_index.ok_or_else(|| invalid("VISUAL_RESHADE_ARCHIVE_INVALID"))?;
    let entry = archive
        .by_index(index)
        .map_err(|_| invalid("VISUAL_RESHADE_ARCHIVE_INVALID"))?;
    if entry.is_dir()
        || entry.is_symlink()
        || entry.size() == 0
        || entry.size() > RESHADE_DOWNLOAD_LIMIT
    {
        return Err(invalid("VISUAL_RESHADE_ARCHIVE_INVALID"));
    }
    let mut dll_bytes = Vec::with_capacity(entry.size().min(RESHADE_DOWNLOAD_LIMIT) as usize);
    let size = entry.size();
    entry
        .take(RESHADE_DOWNLOAD_LIMIT + 1)
        .read_to_end(&mut dll_bytes)
        .map_err(|_| invalid("VISUAL_RESHADE_ARCHIVE_INVALID"))?;
    if dll_bytes.len() as u64 != size {
        return Err(invalid("VISUAL_RESHADE_ARCHIVE_INVALID"));
    }
    if !digest(&dll_bytes).eq_ignore_ascii_case(expected_dll_sha256) {
        return Err(invalid("VISUAL_HASH_MISMATCH"));
    }
    if !matches!(
        DxgiStatus::new(Some(&dll_bytes)),
        DxgiStatus::ReshadeAddon { .. }
    ) {
        return Err(invalid("VISUAL_RESHADE_ARCHIVE_INVALID"));
    }
    Ok(dll_bytes)
}

pub(super) async fn fetch_bounded<F>(
    initial_url: reqwest::Url,
    max_redirects: u8,
    allow_redirect: F,
    max_bytes: u64,
    unavailable_code: &'static str,
    invalid_redirect_code: &'static str,
) -> Result<Vec<u8>, String>
where
    F: Fn(&str) -> Option<reqwest::Url>,
{
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("Nioh3Studio")
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| invalid("VISUAL_NETWORK_FAILED"))?;
    let mut url = initial_url;
    let mut redirects = 0u8;
    let mut response = loop {
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|_| invalid("VISUAL_NETWORK_FAILED"))?;
        if !response.status().is_redirection() {
            if !response.status().is_success() {
                return Err(invalid(unavailable_code));
            }
            break response;
        }
        if redirects >= max_redirects
            || !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308)
        {
            return Err(invalid(invalid_redirect_code));
        }
        url = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|header| header.to_str().ok())
            .and_then(&allow_redirect)
            .ok_or_else(|| invalid(invalid_redirect_code))?;
        redirects += 1;
    };
    if response
        .content_length()
        .is_some_and(|size| size > max_bytes)
    {
        return Err(invalid("VISUAL_FILE_INVALID"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| invalid("VISUAL_NETWORK_FAILED"))?
    {
        if (bytes.len() + chunk.len()) as u64 > max_bytes {
            return Err(invalid("VISUAL_FILE_INVALID"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(super) async fn download_reshade_addon(manifest: &ReshadeManifest) -> Result<Vec<u8>, String> {
    if !is_valid_sha256_hex(manifest.setup_sha256) || !is_valid_sha256_hex(manifest.dll_sha256) {
        return Err(invalid("VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE"));
    }
    let url = reshade_origin_url(manifest.url)
        .ok_or_else(|| invalid("VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE"))?;
    let setup_bytes = fetch_bounded(
        url,
        1,
        reshade_origin_url,
        RESHADE_DOWNLOAD_LIMIT,
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
    )
    .await?;
    if !digest(&setup_bytes).eq_ignore_ascii_case(manifest.setup_sha256) {
        return Err(invalid("VISUAL_HASH_MISMATCH"));
    }
    let manifest = *manifest;
    tokio::task::spawn_blocking(move || {
        extract_reshade64_from_sfx(&setup_bytes, manifest.dll_entry, manifest.dll_sha256)
    })
    .await
    .map_err(super::io)?
}

pub(super) async fn download_pinned_renodx(manifest: &RenodxManifest) -> Result<Vec<u8>, String> {
    if !is_valid_sha256_hex(manifest.sha256) {
        return Err(invalid("VISUAL_ADDON_RELEASE_UNAVAILABLE"));
    }
    let url = https_without_credentials_or_port(manifest.url)
        .filter(release_url)
        .ok_or_else(|| invalid("VISUAL_ADDON_RELEASE_UNAVAILABLE"))?;
    let bytes = fetch_bounded(
        url,
        2,
        asset_redirect,
        RENODX_DOWNLOAD_LIMIT,
        "VISUAL_ADDON_RELEASE_UNAVAILABLE",
        "VISUAL_DOWNLOAD_INVALID",
    )
    .await?;
    if !digest(&bytes).eq_ignore_ascii_case(manifest.sha256) {
        return Err(invalid("VISUAL_HASH_MISMATCH"));
    }
    if !addon(&bytes) {
        return Err(invalid("VISUAL_ADDON_INVALID"));
    }
    Ok(bytes)
}
