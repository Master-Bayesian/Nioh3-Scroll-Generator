//! Local map packs for the schematic skill-capacity map.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::Mutex,
};

use turbojpeg::{Colorspace, Decompressor, Image, PixelFormat};

const MAX_DIMENSION: usize = 4096;
const MAX_DECODED_BYTES: usize = 4 * MAX_DIMENSION * MAX_DIMENSION;
const MAP_LIMIT: u64 = 8 * 1024 * 1024;
const ERA_NAMES: [&str; 5] = ["sengoku", "heian", "bakumatsu", "edo", "shimabara"];
static IMPORT: Mutex<()> = Mutex::new(());

fn is_plain_file(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    metadata.is_file() && !metadata.file_type().is_symlink()
}

fn bounded_read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    if !is_plain_file(&fs::symlink_metadata(path)?) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected a plain file",
        ));
    }
    let file = options.open(path)?;
    if !is_plain_file(&file.metadata()?) {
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
    let invalid = || "SKILL_CAPACITY_MAP_INVALID_IMAGE".to_owned();
    let mut decoder = Decompressor::new().map_err(|_| invalid())?;
    // TurboJPEG treats premature entropy markers and other decode warnings as errors.
    decoder
        .set_max_memory(Some(128 * 1024 * 1024))
        .map_err(|_| invalid())?;
    decoder.set_scan_limit(100).map_err(|_| invalid())?;
    let header = decoder.read_header(bytes).map_err(|_| invalid())?;
    let (width, height) = (header.width, header.height);
    if !(1..=MAX_DIMENSION).contains(&width) || !(1..=MAX_DIMENSION).contains(&height) {
        return Err(invalid());
    }
    let format = match header.colorspace {
        Colorspace::CMYK | Colorspace::YCCK => PixelFormat::CMYK,
        _ => PixelFormat::RGB,
    };
    let pitch = width * format.size();
    let size = pitch * height;
    if size > MAX_DECODED_BYTES {
        return Err(invalid());
    }
    let mut pixels = vec![0; size];
    decoder
        .decompress(
            bytes,
            Image {
                pixels: pixels.as_mut_slice(),
                width,
                pitch,
                height,
                format,
            },
        )
        .map_err(|_| invalid())
}

fn publish_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let written = output.write_all(bytes).and_then(|()| output.sync_all());
    drop(output);
    let result = written.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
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
        if bounded_read(&path, MAP_LIMIT).is_ok_and(|existing| existing == bytes) {
            continue;
        }
        publish_file(&path, &bytes).map_err(|error| error.to_string())?;
    }
    publish_file(&root.join("manifest.json"), manifest.to_string().as_bytes())
        .map_err(|error| error.to_string())?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Fixture(PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn digest(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    // A 32×32 grayscale baseline JPEG with sixteen all-zero blocks.
    fn tiny_jpeg() -> Vec<u8> {
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
        jpeg.extend([1; 64]);
        jpeg.extend([0xff, 0xc0, 0, 11, 8, 0, 32, 0, 32, 1, 1, 0x11, 0]);
        jpeg.extend([0xff, 0xc4, 0, 38]);
        for table in [0, 0x10] {
            jpeg.extend([table, 1]);
            jpeg.extend([0; 16]);
        }
        jpeg.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, 0, 0, 0, 0, 0xff, 0xd9]);
        jpeg
    }

    #[test]
    fn rejects_mismatched_non_jpeg_and_oversized_assets() {
        let mut jpeg = tiny_jpeg();
        assert!(verify(&jpeg, &digest(&jpeg)).is_ok());
        assert!(verify(&jpeg, &"a".repeat(64)).is_err());
        assert!(verify(b"<html/>", &digest(b"<html/>")).is_err());
        jpeg[78..80].copy_from_slice(&4097_u16.to_be_bytes());
        assert!(verify(&jpeg, &digest(&jpeg)).is_err());
        assert!(image(Path::new("."), "../outside").is_err());
    }

    #[test]
    fn rejects_truncated_pack_with_matching_digest_and_preserves_active_pack(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let build_root = std::env::var_os("NIOH3_BUILD_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"D:\Nioh3_v080_deliverables"));
        let fixture = Fixture(
            build_root
                .join("temp")
                .join(format!("map-pack-{}", uuid::Uuid::new_v4())),
        );
        let pack = fixture.0.join("pack");
        let state = fixture.0.join("state");
        fs::create_dir_all(&pack)?;
        let jpeg = tiny_jpeg();
        let active_path = state.join("maps/manifest.json");
        let mut manifest = json!({"version":1,"sha256":{}});
        for era in ERA_NAMES {
            fs::write(pack.join(format!("{era}.jpg")), &jpeg)?;
            manifest["sha256"][era] = json!(digest(&jpeg));
        }
        fs::write(pack.join("manifest.json"), manifest.to_string())?;
        import(&state, &pack)?;
        let active_manifest = fs::read(&active_path)?;
        let working_image = image(&state, "shimabara")?;
        assert!(working_image["image"].is_string());

        let mut truncated = jpeg[..jpeg.len() - 4].to_vec();
        truncated.extend([0xff, 0xd9]);
        fs::write(pack.join("shimabara.jpg"), &truncated)?;
        manifest["sha256"]["shimabara"] = json!(digest(&truncated));
        fs::write(pack.join("manifest.json"), manifest.to_string())?;

        assert_eq!(
            import(&state, &pack).err().as_deref(),
            Some("SKILL_CAPACITY_MAP_INVALID_IMAGE")
        );
        assert_eq!(fs::read(active_path)?, active_manifest);
        assert_eq!(image(&state, "shimabara")?, working_image);
        Ok(())
    }
}
