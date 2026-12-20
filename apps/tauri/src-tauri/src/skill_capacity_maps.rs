//! Local map packs for the schematic skill-capacity map.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
    sync::Mutex,
};

const MAP_LIMIT: u64 = 8 * 1024 * 1024;
const ERA_NAMES: [&str; 5] = ["sengoku", "heian", "bakumatsu", "edo", "shimabara"];
static IMPORT: Mutex<()> = Mutex::new(());

fn bounded_read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected a file",
        ));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "File exceeds map-pack limit",
        ));
    }
    Ok(bytes)
}

fn verify(bytes: &[u8], digest: &str) -> Result<(), String> {
    if !bytes.starts_with(&[0xff, 0xd8, 0xff])
        || !bytes.ends_with(&[0xff, 0xd9])
        || !format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(digest)
    {
        return Err("SKILL_CAPACITY_MAP_INVALID_IMAGE".to_owned());
    }
    Ok(())
}

fn digest_at(manifest: &Value, era: &str) -> Result<String, String> {
    manifest["sha256"][era]
        .as_str()
        .filter(|s| s.len() == 64 && s.as_bytes().iter().all(u8::is_ascii_hexdigit))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| "SKILL_CAPACITY_MAP_INVALID_MANIFEST".to_owned())
}

fn parse_manifest(path: &Path) -> Result<Value, String> {
    let bytes = bounded_read(path, 4096).map_err(|error| error.to_string())?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if value["version"] != 1 {
        return Err("SKILL_CAPACITY_MAP_INVALID_MANIFEST".into());
    }
    Ok(value)
}

/// Import only fixed filenames from the chosen folder. Publish the active
/// manifest after all five images have passed validation and reached disk.
pub fn import(state_root: &Path, folder: &Path) -> Result<Value, String> {
    let _guard = IMPORT
        .lock()
        .map_err(|_| "SKILL_CAPACITY_MAP_IMPORT_LOCK")?;
    let manifest = parse_manifest(&folder.join("manifest.json"))?;
    let mut maps = Vec::with_capacity(ERA_NAMES.len());
    for era in ERA_NAMES {
        let digest = digest_at(&manifest, era)?;
        let bytes = bounded_read(&folder.join(format!("{era}.jpg")), MAP_LIMIT)
            .map_err(|error| error.to_string())?;
        verify(&bytes, &digest)?;
        maps.push((digest, bytes));
    }
    let root = state_root.join("maps");
    let images = root.join("images");
    fs::create_dir_all(&images).map_err(|error| error.to_string())?;
    for (digest, bytes) in maps {
        let path = images.join(format!("{digest}.jpg"));
        if let Ok(existing) = bounded_read(&path, MAP_LIMIT) {
            if verify(&existing, &digest).is_ok() {
                continue;
            }
        }
        let temporary = images.join(format!("{digest}.tmp"));
        use std::io::Write as _;
        let mut output = File::create(&temporary).map_err(|error| error.to_string())?;
        output
            .write_all(&bytes)
            .and_then(|()| output.sync_all())
            .map_err(|error| error.to_string())?;
        drop(output);
        fs::rename(temporary, path).map_err(|error| error.to_string())?;
    }
    crate::storage::write_json(&root.join("manifest.json"), &manifest)?;
    Ok(json!({"imported":true}))
}

pub fn image(state_root: &Path, era: &str) -> Result<Value, String> {
    if !ERA_NAMES.contains(&era) {
        return Err("SKILL_CAPACITY_MAP_INVALID_ERA".into());
    }
    let root = state_root.join("maps");
    let manifest_path = root.join("manifest.json");
    if !manifest_path.exists() {
        return Ok(json!({"image":null}));
    }
    let manifest = parse_manifest(&manifest_path)?;
    let digest = digest_at(&manifest, era)?;
    let bytes = bounded_read(
        &root.join("images").join(format!("{digest}.jpg")),
        MAP_LIMIT,
    )
    .map_err(|error| error.to_string())?;
    verify(&bytes, &digest)?;
    Ok(json!({"image":format!("data:image/jpeg;base64,{}", STANDARD.encode(&bytes))}))
}

#[test]
fn rejects_a_mismatched_or_non_jpeg_asset_and_invalid_era() {
    let jpeg = [0xff, 0xd8, 0xff, 0x00, 0xff, 0xd9];
    assert!(verify(&jpeg, &format!("{:x}", Sha256::digest(jpeg))).is_ok());
    assert!(verify(&jpeg, &"a".repeat(64)).is_err());
    assert!(verify(b"<html/>", &format!("{:x}", Sha256::digest(b"<html/>"))).is_err());
    assert!(image(Path::new("."), "../outside").is_err());
}
