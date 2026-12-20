use super::*;

struct Fixture {
    store: Store,
    _cleanup: Cleanup,
}
impl Fixture {
    fn new() -> Self {
        let root = PathBuf::from(std::env::var_os("NIOH3_BUILD_ROOT").unwrap_or_else(|| {
            if cfg!(windows) && Path::new(r"D:\Nioh3_v080_deliverables").is_dir() {
                r"D:\Nioh3_v080_deliverables".into()
            } else {
                std::env::temp_dir().into_os_string()
            }
        }))
        .join("tmp")
        .join(format!("visual-addon-{}", uuid::Uuid::new_v4()));
        let game = root.join("game");
        fs::create_dir_all(&game).unwrap();
        let store = Store::open(game, &root).unwrap();
        Self {
            store,
            _cleanup: Cleanup(root),
        }
    }
    fn put(&self, name: &str, bytes: &[u8]) {
        fs::write(self.store.game.join(name), bytes).unwrap();
    }
    fn get(&self, name: &str) -> Option<Vec<u8>> {
        read_file(&self.store.game.join(name), FILE_LIMIT).unwrap()
    }
}
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pe_with_export(name: &[u8]) -> Vec<u8> {
    let mut data = vec![0u8; 0x400];
    data[..2].copy_from_slice(b"MZ");
    data[0x3c..0x40].copy_from_slice(&0x40_u32.to_le_bytes());
    data[0x40..0x44].copy_from_slice(b"PE\0\0");
    for (offset, value) in [
        (0x44, 0x8664_u16),
        (0x46, 1),
        (0x54, 120),
        (0x56, 0x2000),
        (0x58, 0x20b),
    ] {
        data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, value) in [
        (0xc8, 0x1000_u32),
        (0xdc, 0x1000),
        (0xe0, 0x200),
        (0xe4, 0x200),
        (0x218, 1),
        (0x220, 0x1040),
        (0x240, 0x1050),
    ] {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    data[0x250..0x250 + name.len()].copy_from_slice(name);
    data
}

#[test]
fn dxgi_uses_pe_exports_and_rejects_truncated_files() {
    assert!(matches!(DxgiStatus::new(None), DxgiStatus::Missing));
    assert!(matches!(
        DxgiStatus::new(Some(b"ReShadeRegisterAddon")),
        DxgiStatus::UnknownNonReshade { .. }
    ));
    let binary = pe_with_export(b"ReShadeRegisterAddon");
    assert!(matches!(
        DxgiStatus::new(Some(&binary)),
        DxgiStatus::Reshade { .. }
    ));
    for end in 0..0x264 {
        assert!(!reshade(&binary[..end]));
    }
}

#[test]
fn install_requires_exact_conflict_consent() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    let reshade = pe_with_export(b"ReShadeRegisterAddon");
    fixture.put(DXGI, b"original proxy");
    fixture.put("custom.addon64", b"other");
    let mut options = InstallOptions::default();
    let plan = |options: &InstallOptions| {
        plan_install(game, options, Some(reshade.clone()), Some(b"sdr".to_vec()))
    };
    assert_eq!(plan(&options).err().unwrap(), "VISUAL_CONFIRM_DXGI");
    options.confirm_replace_unknown_dxgi = Some(digest(b"original proxy"));
    assert_eq!(plan(&options).err().unwrap(), "VISUAL_OTHER_ADDONS_CONSENT");
    options.move_other_addons = other_addons(game).unwrap();
    fixture.put("custom.addon64", b"changed");
    assert_eq!(plan(&options).err().unwrap(), "VISUAL_OTHER_ADDONS_CONSENT");
    options.move_other_addons = other_addons(game).unwrap();
    assert_eq!(plan(&options).unwrap().len(), 3);
    assert_eq!(fixture.get("custom.addon64").unwrap(), b"changed");
}

#[test]
fn manifest_restores_originals_after_update_and_protects_modified_files() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    let game = &store.game;
    fixture.put(DXGI, b"unknown");
    fixture.put("custom.addon64", b"keep");
    fixture.put("ReShade.ini", b"user settings");
    let reshade = pe_with_export(b"ReShadeRegisterAddon");
    let options = InstallOptions {
        confirm_replace_unknown_dxgi: Some(digest(b"unknown")),
        move_other_addons: other_addons(game).unwrap(),
        ..Default::default()
    };
    let allow = || Ok(());
    store
        .apply(
            plan_install(game, &options, Some(reshade.clone()), Some(b"v1".to_vec())).unwrap(),
            false,
            &allow,
        )
        .unwrap();
    assert_eq!(fixture.get(DXGI), Some(reshade));
    assert!(fixture.get("custom.addon64").is_none());
    assert!(store.active().unwrap().is_some());
    store
        .apply(
            plan_install(game, &InstallOptions::default(), None, Some(b"v2".to_vec())).unwrap(),
            false,
            &allow,
        )
        .unwrap();
    fixture.put(ADDON, b"manual replacement");
    assert!(store
        .uninstall(&allow)
        .unwrap_err()
        .starts_with("VISUAL_FILES_CHANGED"));
    assert_eq!(fixture.get(ADDON).unwrap(), b"manual replacement");
    assert!(fixture.get("custom.addon64").is_none());
    fixture.put(ADDON, b"v2");
    store.uninstall(&allow).unwrap();
    assert_eq!(fixture.get(DXGI).unwrap(), b"unknown");
    assert_eq!(fixture.get("custom.addon64").unwrap(), b"keep");
    assert_eq!(fixture.get("ReShade.ini").unwrap(), b"user settings");
    assert!(fixture.get(ADDON).is_none());
    assert!(store.active().unwrap().is_none());
}

#[test]
fn failure_after_first_rename_rolls_back_and_running_game_blocks_mutation() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    let plans = || {
        vec![
            Plan {
                name: DXGI.into(),
                expected: None,
                bytes: Some(b"proxy".to_vec()),
            },
            Plan {
                name: ADDON.into(),
                expected: None,
                bytes: Some(b"addon".to_vec()),
            },
        ]
    };
    let running = || require_stopped(&[42]);
    assert_eq!(store.apply(plans(), false, &running).unwrap_err(), RUNNING);
    assert_eq!(store.uninstall(&running).unwrap_err(), RUNNING);
    assert!(fixture.get(DXGI).is_none());
    let calls = std::cell::Cell::new(0);
    let fail_once = || {
        calls.set(calls.get() + 1);
        if calls.get() == 3 {
            assert_eq!(fixture.get(DXGI).unwrap(), b"proxy");
            return Err(invalid(RUNNING));
        }
        Ok(())
    };
    assert_eq!(
        store.apply(plans(), false, &fail_once).unwrap_err(),
        RUNNING
    );
    assert!(fixture.get(DXGI).is_none() && fixture.get(ADDON).is_none());
    assert!(!store.pending().unwrap());
    assert!(store.active().unwrap().is_none());
}

#[test]
fn settings_persist_flags_and_shader_words_and_off_keeps_sliders() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    let mut value = settings::Settings::preset(settings::Preset::One);
    let preset = settings::save(game, &value).unwrap();
    assert_eq!(settings::load(game).unwrap().unwrap(), value);
    assert_eq!(preset[0] & 63, 63);
    value.apply(settings::Preset::Off);
    let off = settings::save(game, &value).unwrap();
    assert_eq!(off[0] & 63, 0);
    assert_eq!(off[1..], preset[1..]);
    assert_eq!(settings::load(game).unwrap().unwrap(), value);
    let mut malformed = serde_json::to_value(&value).unwrap();
    malformed["values"][2] = json!(-1);
    let rejected: settings::Settings = serde_json::from_value(malformed).unwrap();
    assert_eq!(
        settings::save(game, &rejected).unwrap_err(),
        "VISUAL_SETTINGS_INVALID"
    );
}

#[test]
fn verified_asset_urls_are_scoped_to_renodx_releases() {
    let prefix = "https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download";
    for (url, expected) in [
        (
            format!("{prefix}/renodx-1.0/renodx-nioh3-sdr.addon64"),
            true,
        ),
        (format!("{prefix}/v1.0/renodx-nioh3-sdr.addon64"), false),
        (format!("{prefix}/renodx-1.0/unrelated.addon64"), false),
        (
            format!("{prefix}/renodx-1.0/renodx-nioh3-sdr.addon64?x=x"),
            false,
        ),
    ] {
        assert_eq!(release_url(&reqwest::Url::parse(&url).unwrap()), expected);
    }
}
