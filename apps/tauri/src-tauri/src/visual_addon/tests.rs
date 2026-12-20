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

fn pe_with_addon_strings(name: &[u8], description: &[u8]) -> Vec<u8> {
    let mut data = pe_with_export(b"NAME");
    let base = 0x1_8000_0000_u64;
    data[0x70..0x78].copy_from_slice(&base.to_le_bytes());
    for (offset, value) in [
        (0xcc, 0x80_u32),
        (0x214, 2),
        (0x218, 2),
        (0x21c, 0x1060),
        (0x224, 0x1070),
        (0x244, 0x10f0),
        (0x260, 0x1080),
        (0x264, 0x1088),
    ] {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    data[0x2f0..0x2fb].copy_from_slice(b"DESCRIPTION");
    data[0x272..0x274].copy_from_slice(&1_u16.to_le_bytes());
    data[0x280..0x288].copy_from_slice(&(base + 0x1090).to_le_bytes());
    data[0x288..0x290].copy_from_slice(&(base + 0x10c0).to_le_bytes());
    data[0x290..0x290 + name.len()].copy_from_slice(name);
    data[0x2c0..0x2c0 + description.len()].copy_from_slice(description);
    data
}

#[test]
fn addon_requires_package_strings_and_explicit_replacement_consent() {
    let fixture = Fixture::new();
    fixture.put(DXGI, &pe_with_export(b"ReShadeRegisterAddon"));
    let valid = pe_with_addon_strings(
        b"RenoDX for Nioh 3 SDR",
        b"Nioh 3 Studio native SDR controls",
    );
    let unrelated = pe_with_addon_strings(b"Another add-on", b"Unrelated graphics controls");
    assert!(pe_export(&unrelated, b"NAME", None));
    assert!(pe_export(&unrelated, b"DESCRIPTION", None));
    assert!(matches!(
        AddonStatus::new(Some(&valid), None),
        AddonStatus::Installed { .. }
    ));
    for current in [&[][..], &unrelated] {
        let sha256 = digest(current);
        assert!(matches!(
            AddonStatus::new(Some(current), Some(&sha256)),
            AddonStatus::Unrecognized { sha256: hash } if hash == sha256
        ));
        fixture.put(ADDON, current);
        let game = &fixture.store.game;
        assert_eq!(
            plan_install(game, &InstallOptions::default(), None, Some(valid.clone()))
                .err()
                .unwrap(),
            "VISUAL_CONFIRM_ADDON"
        );
        assert_eq!(
            plan_install(game, &InstallOptions::default(), None, None)
                .err()
                .unwrap(),
            "VISUAL_ADDON_REQUIRED"
        );
        let options = InstallOptions {
            confirm_replace_unknown_addon: Some(sha256),
            ..Default::default()
        };
        let plans = plan_install(game, &options, None, Some(valid.clone())).unwrap();
        fixture.store.apply(plans, false, &|| Ok(())).unwrap();
        assert_eq!(fixture.get(ADDON).as_deref(), Some(valid.as_slice()));
        fixture.store.uninstall(&|| Ok(())).unwrap();
        assert_eq!(fixture.get(ADDON).as_deref(), Some(current));
    }
}

#[test]
fn verifies_external_addon_when_requested() {
    if let Some(path) = std::env::var_os("NIOH3_TEST_RENODX_ADDON") {
        let bytes = fs::read(path).unwrap();
        assert!(matches!(
            AddonStatus::new(Some(&bytes), None),
            AddonStatus::Installed { .. }
        ));
    }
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
    let v1 = pe_with_addon_strings(
        b"RenoDX for Nioh 3 SDR",
        b"Nioh 3 Studio native SDR controls",
    );
    let mut v2 = v1.clone();
    v2.push(2);
    store
        .apply(
            plan_install(game, &options, Some(reshade.clone()), Some(v1)).unwrap(),
            false,
            &allow,
        )
        .unwrap();
    assert_eq!(fixture.get(DXGI), Some(reshade));
    assert!(fixture.get("custom.addon64").is_none());
    assert!(store.active().unwrap().is_some());
    store
        .apply(
            plan_install(game, &InstallOptions::default(), None, Some(v2.clone())).unwrap(),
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
    fixture.put(ADDON, &v2);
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
    assert!(
        https_without_credentials_or_port(&prefix.replace("github.com", "github.com:443"))
            .is_none()
    );
}

#[test]
fn asset_redirect_checks_raw_authority_before_url_normalization() {
    for (location, accepted) in [
        (
            "https://release-assets.githubusercontent.com/file?signature=abc",
            true,
        ),
        ("https://objects.githubusercontent.com/file", true),
        (
            "https://release-assets.githubusercontent.com:443/file",
            false,
        ),
        (
            "https://release-assets.githubusercontent.com:444/file",
            false,
        ),
        ("https://@objects.githubusercontent.com/file", false),
        (
            "https://user:pass@objects.githubusercontent.com/file",
            false,
        ),
        (
            "https://objects.githubusercontent.com.example.com/file",
            false,
        ),
        ("http://objects.githubusercontent.com/file", false),
    ] {
        assert_eq!(asset_redirect(location).is_some(), accepted, "{location}");
    }
}
