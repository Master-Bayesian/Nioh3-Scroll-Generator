//! PC 3.00.01 adds verified catalog and inventory capabilities to the original
//! Studio. Identifying an installation never grants generation or live writes.
#[cfg(not(test))]
use crate::game_version::{discover_game_executable, FileVersionReader, WindowsFileVersionReader};
use nioh3_pc30001::{Catalog, Locale};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

struct Installation {
    executable: PathBuf,
    version: String,
}

impl Installation {
    fn verified(
        executable: PathBuf,
        version: crate::game_version::GameFileVersion,
    ) -> Option<Self> {
        if version.tuple().0 != 3 {
            return None;
        }
        nioh3_data::r4_resource_dir_for_file_version(version.tuple()).ok()?;
        Some(Self {
            executable,
            version: version.dotted(),
        })
    }
}

static SELECTED: OnceLock<Option<Installation>> = OnceLock::new();
pub fn installed() -> Option<&'static Path> {
    Some(&SELECTED.get()?.as_ref()?.executable)
}
pub fn installed_version() -> Option<&'static str> {
    Some(&SELECTED.get()?.as_ref()?.version)
}
pub struct Binding {
    executable: PathBuf,
    encounter_build: bool,
}

impl Binding {
    fn from_installation(installation: &Installation) -> Self {
        Self {
            executable: installation.executable.clone(),
            encounter_build: installation.version == "3.1.1.0",
        }
    }
    pub fn for_install(data: &Path) -> Option<Arc<Self>> {
        #[cfg(test)]
        {
            let _ = data;
            None
        }
        #[cfg(not(test))]
        {
            let path = SELECTED.get_or_init(|| {
                // Isolated debug acceptance uses a PC2 synthetic container. Only
                // the explicit two-worker PC2 profile may opt out of discovery.
                #[cfg(debug_assertions)]
                if std::env::var_os("NIOH3_SYNTHETIC_PC2").as_deref()
                    == Some(std::ffi::OsStr::new("1"))
                    && std::env::var_os("NIOH3_TAURI_TEST_ROOT").as_deref()
                        == Some(data.as_os_str())
                    && std::env::var_os("NIOH3_TAURI_PACKAGE_ROOT").is_none()
                    && [
                        "NIOH3_RUST_SEARCH_GAME_FILE_VERSION",
                        "NIOH3_RUST_PROTECTED_GAME_FILE_VERSION",
                    ]
                    .iter()
                    .all(|k| std::env::var(k).as_deref() == Ok("2.0.2.0"))
                    && matches!(crate::game_install::selected(data), Ok(None))
                {
                    return None;
                }
                let path = match crate::game_install::selected(data).ok()? {
                    Some(path) => path,
                    None => discover_game_executable().ok()?,
                };
                let version = WindowsFileVersionReader.read(&path).ok()?;
                Installation::verified(path, version)
            });
            path.as_ref().map(Self::from_installation).map(Arc::new)
        }
    }
    pub async fn catalog(&self, value: Value) -> Result<Value, String> {
        let locale: Locale = serde_json::from_value(value).map_err(|_| "INVALID_LOCALE")?;
        let executable = self.executable.clone();
        let encounter_build = self.encounter_build;
        tauri::async_runtime::spawn_blocking(move || {
            let catalog = Catalog::load(&executable, locale)
                .map_err(|error| crate::worker::catalog_error(&error))?;
            let mut result = serde_json::to_value(&catalog).map_err(|e| e.to_string())?;
            if matches!(catalog.locale, Locale::Chinese) {
                let resources = nioh3_pc30001::Resources::load(&executable)
                    .map_err(|error| crate::worker::catalog_error(&error))?;
                result["encounter_available"] =
                    json!(resources.exact_tables_match && encounter_build);
                let keys: std::collections::BTreeSet<_> = [
                    nioh3_pc30001::Revision::Original,
                    nioh3_pc30001::Revision::Expanded,
                ]
                .into_iter()
                .flat_map(|rev| resources.roster(rev))
                .map(|row| u32::from_le_bytes(row[4..8].try_into().unwrap()))
                .filter(|id| {
                    resources.wraith_gate(nioh3_pc30001::resources::EnemyDatabase::Alternate, *id)
                })
                .collect();
                result["possessed_keys"] = json!(keys);
            }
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

#[test]
fn equipment_unlock_operations_are_public() {
    for method in [
        "save.equipment_unlock_preview",
        "save.prepare_equipment_unlock_all",
        "runtime.equipment_unlock_preview",
        "runtime.equipment_unlock_all",
    ] {
        assert!(allowed(
            "operations:execute",
            &serde_json::json!({"method":method,"params":{}})
        ));
        assert!(!allowed(
            "operations:execute",
            &serde_json::json!({"method":method})
        ));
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
        | "review:export-loadout"
        | "review:reveal-exported-loadout"
        | "review:game-installation"
        | "review:visual-addon"
        | "review:live-batch-history"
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
        | "telemetry:status"
        | "telemetry:set-enabled"
        | "telemetry:ping"
        | "operations:resign"
        | "operations:select"
        | "core:handshake"
        | "core:catalog"
        | "core:feasibility"
        | "core:recommended-level"
        | "core:start"
        | "core:current"
        | "core:snapshot"
        | "core:cancel"
        | "core:restart"
        | "review:retain"
        | "review:preview"
        | "review:prepare-cart"
        | "review:auxiliary"
        | "operations:install"
        | "operations:live-add"
        | "operations:prepare-count"
        | "operations:prepare-scroll-edit"
        | "operations:bind-cache" => true,
        "operations:execute" => value["method"].as_str().is_some_and(|m| {
            if matches!(
                m,
                "save.loadout_index"
                    | "runtime.loadout_index"
                    | "save.loadout_detail"
                    | "runtime.loadout_detail"
                    | "save.loadout_review"
                    | "save.prepare_loadout_items"
                    | "save.prepare_loadout_preset"
                    | "save.prepare_loadout_equip"
                    | "save.equipment_unlock_preview"
                    | "save.equipment_collection"
                    | "runtime.equipment_collection"
                    | "save.equipment_batch_review"
                    | "runtime.equipment_batch_review"
                    | "save.prepare_equipment_batch"
                    | "runtime.apply_equipment_batch"
                    | "runtime.equipment_batch_status"
                    | "save.prepare_equipment_unlock_all"
                    | "runtime.equipment_unlock_preview"
                    | "runtime.equipment_unlock_all"
            ) {
                return value["params"].is_object();
            }
            if m.contains("loadout") {
                return false;
            }
            if m.starts_with("runtime.title_progress_") || m.starts_with("save.title_progress_") {
                return matches!(
                    m,
                    "runtime.title_progress_snapshot"
                        | "runtime.title_progress_edit"
                        | "runtime.title_progress_status"
                        | "runtime.title_progress_recover"
                );
            }
            (m.starts_with("save.") && m != "save.prepare_resign")
                || (m.starts_with("runtime.")
                    && !matches!(
                        m,
                        "runtime.generate" | "runtime.search" | "runtime.capture_grace"
                    ))
                || m == "catalog.import_names"
        }),
        "operations:current" => value == "save" || value == "runtime",
        "operations:snapshot" | "operations:cancel" => {
            value["role"] == "save" || value["role"] == "runtime"
        }
        "operations:generate" | "operations:native-search" | "operations:capture-grace" => false,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn installation_preserves_only_supported_pc3_builds() {
        let select = |raw| {
            super::Installation::verified(
                "Nioh3.exe".into(),
                crate::game_version::GameFileVersion::parse(raw).unwrap(),
            )
        };
        for version in ["3.0.1.0", "3.0.2.0", "3.1.1.0"] {
            let selected = select(version).unwrap();
            assert_eq!(selected.version, version);
            assert_eq!(
                Binding::from_installation(&selected).encounter_build,
                version == "3.1.1.0"
            );
            assert_eq!(selected.executable, std::path::Path::new("Nioh3.exe"));
        }
        for version in ["2.0.2.0", "3.0.3.0", "3.0.2.1"] {
            assert!(select(version).is_none());
        }
    }

    use super::*;
    #[test]
    fn adapted_channels_only() {
        for method in [
            "save.inventory",
            "save.skill_capacity",
            "runtime.character_edit",
            "runtime.prestige_snapshot",
            "runtime.title_progress_status",
            "runtime.prestige_status",
            "runtime.prestige_recover",
            "runtime.title_progress_edit",
            "runtime.title_progress_recover",
            "runtime.prestige_edit",
            "runtime.player_resources",
            "runtime.player_status",
            "runtime.player_recover",
            "runtime.player_edit",
            "runtime.shura_jade_snapshot",
            "runtime.shura_jade_status",
            "runtime.shura_jade_recover",
            "runtime.shura_jade_edit",
            "save.shura_jade_snapshot",
            "save.shura_jade_prepare",
            "runtime.skill_capacity_markers",
            "catalog.import_names",
        ] {
            assert!(allowed("operations:execute", &json!({"method":method})));
        }
        for method in [
            "save.prepare_resign",
            "runtime.title_progress_bulk",
            "save.title_progress_edit",
            "catalog.unknown",
            "runtime.generate",
            "runtime.search",
            "runtime.capture_grace",
        ] {
            assert!(!allowed("operations:execute", &json!({"method":method})));
        }
        for role in ["save", "runtime"] {
            assert!(allowed("operations:current", &json!(role)));
            assert!(allowed("operations:snapshot", &json!({"role":role})));
        }
        for name in [
            "core:start",
            "review:preview",
            "review:visual-addon",
            "review:export-loadout",
            "review:live-batch-history",
            "review:reveal-exported-loadout",
            "operations:install",
            "operations:live-add",
            "operations:resign",
        ] {
            assert!(allowed(name, &Value::Null));
        }
        for name in [
            "operations:generate",
            "operations:native-search",
            "operations:capture-grace",
            "pc30001:request",
        ] {
            assert!(!allowed(name, &Value::Null));
        }
    }

    #[tokio::test]
    async fn installed_catalog_locales_have_matching_scroll_ids() {
        let Some(path) = crate::pc30001_test_input::game() else {
            return;
        };
        use crate::game_version::{FileVersionReader, WindowsFileVersionReader};
        let version = WindowsFileVersionReader
            .read(&path)
            .map(|v| v.dotted())
            .unwrap_or_default();
        let binding = Binding::from_installation(&Installation {
            executable: path,
            version: version.clone(),
        });
        let mut previous = None;
        for locale in ["zh-CN", "en-US", "ja-JP"] {
            let catalog = binding.catalog(json!(locale)).await.unwrap();
            assert_eq!(catalog["encounter_roles"].as_object().unwrap().len(), 554);
            assert_eq!(catalog["encounter_extras"].as_object().unwrap().len(), 541);
            assert_eq!(catalog["items"].as_object().unwrap().len(), 3785);
            assert_eq!(catalog["effects"].as_object().unwrap().len(), 3997);
            for kind in [0xdd82, 0xd523] {
                let row = &catalog["items"][kind.to_string()];
                assert_eq!(row["placeholder"], false);
                assert!(!row["name"].as_str().unwrap().is_empty());
            }
            if locale == "zh-CN" {
                assert_eq!(catalog["encounter_available"], version == "3.1.1.0");
                assert!(!catalog["possessed_keys"].as_array().unwrap().is_empty());
            }
            let ids = ["rules", "enemies"].map(|k| {
                catalog[k]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v["id"].as_u64().unwrap())
                    .collect::<Vec<_>>()
            });
            assert!(ids.iter().all(|keys| !keys.is_empty()));
            if let Some(old) = previous {
                assert_eq!(old, ids);
            }
            previous = Some(ids);
        }
    }

    #[test]
    fn installed_hell_skill_coverage() {
        let Some(path) = crate::pc30001_test_input::game() else {
            return;
        };
        let resources = nioh3_pc30001::Resources::load(Path::new(&path)).unwrap();
        let names: Value =
            serde_json::from_str(include_str!("../../../workshop/hell-skill-names.json")).unwrap();
        let ids: Vec<_> = resources
            .hell_martial_skills()
            .map(|row| row.skill)
            .collect();
        assert_eq!(ids.len(), 43);
        let missing: Vec<_> = ids
            .into_iter()
            .filter(|id| !names["skills"][id.to_string()].is_string())
            .collect();
        assert!(missing.is_empty(), "Missing skill IDs {missing:?}");
    }
}
