//! The data directory pointer shared by the desktop host and save worker.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const SETTINGS_SCHEMA: &str = "nioh3-scroll-generator-settings/v1";
pub const SETTINGS_FILENAME: &str = "settings.json";

pub fn validate_data_root(path: &Path) -> io::Result<()> {
    if !path.is_absolute()
        || path
            .as_os_str()
            .to_string_lossy()
            .chars()
            .any(char::is_control)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "data_root must be an absolute path without control characters",
        ));
    }
    Ok(())
}

pub fn read_data_root(settings_root: &Path) -> io::Result<PathBuf> {
    let settings: serde_json::Value =
        serde_json::from_slice(&fs::read(settings_root.join(SETTINGS_FILENAME))?)?;
    let path = settings
        .get("data_root")
        .and_then(serde_json::Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "settings.json has no data_root string",
            )
        })?;
    validate_data_root(&path)?;
    Ok(path)
}
