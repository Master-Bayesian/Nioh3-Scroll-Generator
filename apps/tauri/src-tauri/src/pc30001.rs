//! PC 3.00.01 adds verified catalog and inventory capabilities to the original
//! Studio. Identifying an installation never grants generation or live writes.
#[cfg(not(test))]
use crate::game_version::{discover_game_executable, FileVersionReader, WindowsFileVersionReader};
#[cfg(not(test))]
use nioh3_pc30001::VERSION;
use nioh3_pc30001::{Catalog, Locale};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

static SELECTED: OnceLock<Option<PathBuf>> = OnceLock::new();
pub fn installed() -> Option<&'static Path> {
    SELECTED.get().and_then(Option::as_deref)
}
pub struct Binding {
    executable: PathBuf,
}

impl Binding {
    pub fn for_install(data: &Path) -> Option<Arc<Self>> {
        #[cfg(test)]
        {
            let _ = data;
            None
        }
        #[cfg(not(test))]
        {
            let path = SELECTED.get_or_init(|| {
                let path = match crate::game_install::selected(data).ok()? {
                    Some(path) => path,
                    None => discover_game_executable().ok()?,
                };
                (WindowsFileVersionReader.read(&path).ok()?.dotted() == VERSION).then_some(path)
            });
            path.as_ref().map(|executable| {
                Arc::new(Self {
                    executable: executable.clone(),
                })
            })
        }
    }
    pub async fn catalog(&self, value: Value) -> Result<Value, String> {
        let locale: Locale = serde_json::from_value(value).map_err(|_| "INVALID_LOCALE")?;
        let executable = self.executable.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let catalog = Catalog::load(&executable, locale)?;
            let mut result = serde_json::to_value(&catalog).map_err(|e| e.to_string())?;
            let curve = &catalog.scrolls;
            let levels: Vec<_> = (curve.min_level..=curve.max_level)
                .map(|v| curve.displayed(v))
                .collect();
            result["levels"] =
                json!({"first":curve.min_level,"last":curve.max_level,"displayed":levels});
            Ok(result)
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

pub fn allowed(channel: &str, value: &Value) -> bool {
    match channel {
        "support:ready"
        | "support:diagnostics"
        | "support:export"
        | "support:reset"
        | "preferences:locale"
        | "preferences:set-locale"
        | "review:window"
        | "review:copy"
        | "review:game-installation"
        | "review:backup-folder"
        | "review:save-folder"
        | "review:log"
        | "review:favorites"
        | "review:release"
        | "review:copy-log"
        | "review:feedback"
        | "review:data-directory"
        | "review:update"
        | "review:link"
        | "operations:resign"
        | "operations:select" => true,
        "operations:execute" => value["method"]
            .as_str()
            .is_some_and(|m| m.starts_with("save.") && m != "save.prepare_resign"),
        "operations:current" => value == "save",
        "operations:snapshot" | "operations:cancel" => value["role"] == "save",
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_save_operations_are_forwarded() {
        assert!(allowed(
            "operations:resign",
            &json!({"save_id":"a","snapshot_id":"s"})
        ));
        for method in [
            "save.inventory",
            "save.prepare_character_edit",
            "save.commit",
            "save.operation",
        ] {
            assert!(allowed("operations:execute", &json!({"method":method})));
        }
        for method in [
            "save.prepare_resign",
            "runtime.character_edit",
            "runtime.character_snapshot",
            "catalog.import_names",
        ] {
            assert!(!allowed("operations:execute", &json!({"method":method})));
        }
        for name in [
            "core:start",
            "operations:live-add",
            "operations:install",
            "operations:prepare-count",
            "pc30001:request",
        ] {
            assert!(!allowed(name, &Value::Null));
        }
    }
}
