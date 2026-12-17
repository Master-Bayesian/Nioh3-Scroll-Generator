//! Shared only by tests. Explicitly configured inputs must be usable.
use std::path::{Path, PathBuf};

pub fn input(key: &str, fallback: Option<&str>) -> Option<PathBuf> {
    let configured = std::env::var_os(key);
    let strict = std::env::var_os("NIOH3_REQUIRE_PC30001_TESTS").is_some_and(|v| v == "1");
    assert!(!strict || configured.is_some(), "missing {key}");
    let path = configured
        .as_deref()
        .map(Path::new)
        .or_else(|| fallback.map(Path::new));
    if let Some(file) = path.filter(|p| p.is_file()) {
        return Some(file.to_owned());
    }
    assert!(configured.is_none(), "invalid {key}: {path:?}");
    eprintln!("Skipping optional installed test without {key}");
    None
}

pub fn game() -> Option<PathBuf> {
    input(
        "NIOH3_PC30001_EXECUTABLE",
        Some("D:/Steam/steamapps/common/Nioh3/Nioh3.exe"),
    )
}
