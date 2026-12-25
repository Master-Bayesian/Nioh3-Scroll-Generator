use super::*;

struct Fixture {
    store: Store,
    _cleanup: Cleanup,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::var_os("NIOH3_BUILD_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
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

fn pe_with_export_marker_and_version(
    export: &[u8],
    marker: Option<&[u8]>,
    version: Option<(u16, u16, u16, u16)>,
) -> Vec<u8> {
    let mut data = pe_with_export(export);
    if let Some(marker) = marker {
        data[0x300..0x300 + marker.len()].copy_from_slice(marker);
    }
    if let Some((a, b, c, d)) = version {
        // Add a second section `.rsrc` at 0x400..0x500 carrying VS_FIXEDFILEINFO.
        data[0x46..0x48].copy_from_slice(&2_u16.to_le_bytes());
        let sec2 = 0xd0 + 40;
        data[sec2..sec2 + 8].copy_from_slice(b".rsrc\0\0\0");
        data[sec2 + 12..sec2 + 16].copy_from_slice(&0x2000_u32.to_le_bytes());
        data[sec2 + 16..sec2 + 20].copy_from_slice(&0x100_u32.to_le_bytes());
        data[sec2 + 20..sec2 + 24].copy_from_slice(&0x400_u32.to_le_bytes());
        data.resize(0x500, 0);
        let at = 0x420;
        data[at..at + 4].copy_from_slice(&0xFEEF_04BD_u32.to_le_bytes());
        data[at + 4..at + 8].copy_from_slice(&0x0001_0000_u32.to_le_bytes());
        let ms = (u32::from(a) << 16) | u32::from(b);
        let ls = (u32::from(c) << 16) | u32::from(d);
        data[at + 8..at + 12].copy_from_slice(&ms.to_le_bytes());
        data[at + 12..at + 16].copy_from_slice(&ls.to_le_bytes());
    }
    data
}

fn pe_reshade_addon() -> Vec<u8> {
    pe_with_export_marker_and_version(
        b"ReShadeRegisterAddon",
        Some(RESHADE_FULL_ADDON_MARKERS[0]),
        Some((6, 9, 1, 2251)),
    )
}

fn pe_reshade_standard() -> Vec<u8> {
    pe_with_export_marker_and_version(
        b"ReShadeRegisterAddon",
        Some(RESHADE_LIMITED_MARKERS[0]),
        Some((6, 9, 1, 2253)),
    )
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

fn build_synthetic_sfx(prefix: &[u8], entries: &[(&str, &[u8])], trailing: &[u8]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(prefix);
    let mut cursor = std::io::Cursor::new(buf);
    cursor.set_position(prefix.len() as u64);
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap();
    }
    let mut out = cursor.into_inner();
    out.extend_from_slice(trailing);
    out
}

#[test]
fn addon_requires_package_strings_and_explicit_replacement_consent() {
    let fixture = Fixture::new();
    fixture.put(DXGI, &pe_reshade_addon());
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
    let Some(path) = std::env::var_os("NIOH3_TEST_RENODX_ADDON").map(PathBuf::from) else {
        return;
    };
    if path.is_file() {
        let bytes = fs::read(path).unwrap();
        assert_eq!(digest(&bytes), install_source::RENODX_MANIFEST.sha256);
        assert!(matches!(
            AddonStatus::new(Some(&bytes), None),
            AddonStatus::Installed { .. }
        ));
    }
}

#[test]
fn dxgi_classifies_full_addon_standard_unknown_flavor_and_non_reshade() {
    assert!(matches!(DxgiStatus::new(None), DxgiStatus::Missing));
    assert!(matches!(
        DxgiStatus::new(Some(b"ReShadeRegisterAddon")),
        DxgiStatus::UnknownNonReshade { .. }
    ));

    let full = pe_reshade_addon();
    assert!(matches!(
        DxgiStatus::new(Some(&full)),
        DxgiStatus::ReshadeAddon { ref version, .. } if version.as_deref() == Some("6.9.1.2251")
    ));

    let standard = pe_reshade_standard();
    assert!(reshade(&standard)); // exports alone cannot distinguish standard from addon
    assert!(matches!(
        DxgiStatus::new(Some(&standard)),
        DxgiStatus::ReshadeStandard { ref version, .. } if version.as_deref() == Some("6.9.1.2253")
    ));

    let unknown_flavor = pe_with_export(b"ReShadeRegisterAddon");
    assert!(matches!(
        DxgiStatus::new(Some(&unknown_flavor)),
        DxgiStatus::ReshadeUnknownFlavor { version: None, .. }
    ));

    for end in 0..0x264 {
        assert!(!reshade(&unknown_flavor[..end]));
    }
}

#[test]
fn real_reshade_sfx_probe_when_present() {
    if let Some(addon_path) = std::env::var_os("NIOH3_TEST_RESHADE_ADDON_EXE").map(PathBuf::from) {
        if addon_path.is_file() {
            let setup_bytes = fs::read(&addon_path).unwrap();
            assert_eq!(
                digest(&setup_bytes),
                install_source::RESHADE_MANIFEST.setup_sha256
            );
            let dll = install_source::extract_reshade64_from_sfx(
                &setup_bytes,
                install_source::RESHADE_MANIFEST.dll_entry,
                install_source::RESHADE_MANIFEST.dll_sha256,
            )
            .unwrap();
            assert_eq!(digest(&dll), install_source::RESHADE_MANIFEST.dll_sha256);
            assert!(matches!(
                DxgiStatus::new(Some(&dll)),
                DxgiStatus::ReshadeAddon { ref version, .. } if version.as_deref() == Some("6.9.1.2251")
            ));
        }
    }

    if let Some(std_path) = std::env::var_os("NIOH3_TEST_RESHADE_STD_EXE").map(PathBuf::from) {
        if std_path.is_file() {
            let setup_bytes = fs::read(&std_path).unwrap();
            let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&setup_bytes)).unwrap();
            let mut dll = Vec::new();
            archive
                .by_name("ReShade64.dll")
                .unwrap()
                .read_to_end(&mut dll)
                .unwrap();
            assert!(matches!(
                DxgiStatus::new(Some(&dll)),
                DxgiStatus::ReshadeStandard { ref version, .. } if version.as_deref() == Some("6.9.1.2253")
            ));
            assert_eq!(
                install_source::extract_reshade64_from_sfx(
                    &setup_bytes,
                    "ReShade64.dll",
                    &digest(&dll)
                )
                .unwrap_err(),
                "VISUAL_RESHADE_ARCHIVE_INVALID"
            );
        }
    }
}

#[test]
fn sfx_extractor_validates_bounds_zip_slip_duplicates_and_flavor() {
    let dll = pe_reshade_addon();
    let dll_sha = digest(&dll);
    let prefix = b"MZ_FAKE_PE_STUB_PADDING_0123456789";
    let trailing = b"AUTHENTICODE_SIGNATURE_TRAILER_0123456789";

    let valid_sfx = build_synthetic_sfx(
        prefix,
        &[
            ("ReShade32.dll", b"ignore32"),
            ("ReShade64.json", b"{}"),
            ("ReShade64.dll", &dll),
        ],
        trailing,
    );
    let extracted =
        install_source::extract_reshade64_from_sfx(&valid_sfx, "ReShade64.dll", &dll_sha).unwrap();
    assert_eq!(extracted, dll);

    // Wrong hash fails with VISUAL_HASH_MISMATCH.
    assert_eq!(
        install_source::extract_reshade64_from_sfx(&valid_sfx, "ReShade64.dll", &"0".repeat(64))
            .unwrap_err(),
        "VISUAL_HASH_MISMATCH"
    );

    // Zip-slip entry rejected.
    let slip_sfx = build_synthetic_sfx(prefix, &[("../ReShade64.dll", &dll)], trailing);
    assert_eq!(
        install_source::extract_reshade64_from_sfx(&slip_sfx, "ReShade64.dll", &dll_sha)
            .unwrap_err(),
        "VISUAL_RESHADE_ARCHIVE_INVALID"
    );

    // Missing ReShade64.dll rejected.
    let missing_sfx = build_synthetic_sfx(prefix, &[("ReShade32.dll", &dll)], trailing);
    assert_eq!(
        install_source::extract_reshade64_from_sfx(&missing_sfx, "ReShade64.dll", &dll_sha)
            .unwrap_err(),
        "VISUAL_RESHADE_ARCHIVE_INVALID"
    );

    // >32 entries rejected.
    let mut many_entries: Vec<(String, Vec<u8>)> = (0..33)
        .map(|i| (format!("extra-{i}.json"), b"{}".to_vec()))
        .collect();
    many_entries.push(("ReShade64.dll".into(), dll.clone()));
    let borrowed: Vec<(&str, &[u8])> = many_entries
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    let too_many = build_synthetic_sfx(prefix, &borrowed, trailing);
    assert_eq!(
        install_source::extract_reshade64_from_sfx(&too_many, "ReShade64.dll", &dll_sha)
            .unwrap_err(),
        "VISUAL_RESHADE_ARCHIVE_INVALID"
    );

    // Standard ReShade DLL inside SFX rejected.
    let standard = pe_reshade_standard();
    let standard_sfx = build_synthetic_sfx(prefix, &[("ReShade64.dll", &standard)], trailing);
    assert_eq!(
        install_source::extract_reshade64_from_sfx(
            &standard_sfx,
            "ReShade64.dll",
            &digest(&standard)
        )
        .unwrap_err(),
        "VISUAL_RESHADE_ARCHIVE_INVALID"
    );

    // Corrupted bytes rejected.
    assert_eq!(
        install_source::extract_reshade64_from_sfx(b"not a zip archive", "ReShade64.dll", &dll_sha)
            .unwrap_err(),
        "VISUAL_RESHADE_ARCHIVE_INVALID"
    );
}

#[test]
fn reshade_origin_url_and_manifest_invariants() {
    assert!(install_source::reshade_origin_url(install_source::RESHADE_MANIFEST.url).is_some());
    assert!(install_source::is_valid_sha256_hex(
        install_source::RESHADE_MANIFEST.setup_sha256
    ));
    assert!(install_source::is_valid_sha256_hex(
        install_source::RESHADE_MANIFEST.dll_sha256
    ));
    assert!(release_url(
        &reqwest::Url::parse(install_source::RENODX_MANIFEST.url).unwrap()
    ));
    assert!(install_source::is_valid_sha256_hex(
        install_source::RENODX_MANIFEST.sha256
    ));

    for (raw, accepted) in [
        (
            "https://reshade.me/downloads/ReShade_Setup_6.9.1_Addon.exe",
            true,
        ),
        (
            "https://reshade.me/downloads/ReShade_Setup_6.9.1.exe",
            false,
        ),
        (
            "http://reshade.me/downloads/ReShade_Setup_6.9.1_Addon.exe",
            false,
        ),
        (
            "https://reshade.me:443/downloads/ReShade_Setup_6.9.1_Addon.exe",
            false,
        ),
        (
            "https://user@reshade.me/downloads/ReShade_Setup_6.9.1_Addon.exe",
            false,
        ),
        (
            "https://reshade.me/downloads/ReShade_Setup_6.9.1_Addon.exe?foo=1",
            false,
        ),
        (
            "https://evil.example/downloads/ReShade_Setup_6.9.1_Addon.exe",
            false,
        ),
    ] {
        assert_eq!(
            install_source::reshade_origin_url(raw).is_some(),
            accepted,
            "{raw}"
        );
    }
}

#[tokio::test]
async fn fetch_bounded_enforces_redirects_status_and_size_caps() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");

    let server = tokio::spawn(async move {
        for _ in 0..8 {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut req_buf = [0u8; 1024];
            let n = socket.read(&mut req_buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&req_buf[..n]);
            let path = req
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let response = match path {
                "/ok" => b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello"
                    .to_vec(),
                "/redir1" => format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://{addr}/ok\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .into_bytes(),
                "/redir2" => format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://{addr}/redir1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .into_bytes(),
                "/evil" => {
                    b"HTTP/1.1 302 Found\r\nLocation: https://evil.example/a\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_vec()
                }
                "/404" => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_vec(),
                "/big" => b"HTTP/1.1 200 OK\r\nContent-Length: 16\r\nConnection: close\r\n\r\n0123456789abcdef"
                    .to_vec(),
                _ => b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_vec(),
            };
            let _ = socket.write_all(&response).await;
        }
    });

    let allow_local = |loc: &str| {
        let u = reqwest::Url::parse(loc).ok()?;
        (u.host_str() == Some("127.0.0.1") && u.port() == Some(addr.port())).then_some(u)
    };

    // 1. Direct 200 OK
    let got = install_source::fetch_bounded(
        reqwest::Url::parse(&format!("{base}/ok")).unwrap(),
        1,
        allow_local,
        64,
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
    )
    .await
    .unwrap();
    assert_eq!(got, b"hello");

    // 2. Single allowed redirect succeeds
    let got = install_source::fetch_bounded(
        reqwest::Url::parse(&format!("{base}/redir1")).unwrap(),
        1,
        allow_local,
        64,
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
    )
    .await
    .unwrap();
    assert_eq!(got, b"hello");

    // 3. >1 redirect rejected when max_redirects == 1
    let err = install_source::fetch_bounded(
        reqwest::Url::parse(&format!("{base}/redir2")).unwrap(),
        1,
        allow_local,
        64,
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
    )
    .await
    .unwrap_err();
    assert_eq!(err, "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE");

    // 4. Cross-origin redirect rejected
    let err = install_source::fetch_bounded(
        reqwest::Url::parse(&format!("{base}/evil")).unwrap(),
        2,
        allow_local,
        64,
        "VISUAL_ADDON_RELEASE_UNAVAILABLE",
        "VISUAL_DOWNLOAD_INVALID",
    )
    .await
    .unwrap_err();
    assert_eq!(err, "VISUAL_DOWNLOAD_INVALID");

    // 5. HTTP 404 -> unavailable_code
    let err = install_source::fetch_bounded(
        reqwest::Url::parse(&format!("{base}/404")).unwrap(),
        1,
        allow_local,
        64,
        "VISUAL_ADDON_RELEASE_UNAVAILABLE",
        "VISUAL_DOWNLOAD_INVALID",
    )
    .await
    .unwrap_err();
    assert_eq!(err, "VISUAL_ADDON_RELEASE_UNAVAILABLE");

    // 6. Oversized body rejected before reading past cap
    let err = install_source::fetch_bounded(
        reqwest::Url::parse(&format!("{base}/big")).unwrap(),
        1,
        allow_local,
        8,
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
    )
    .await
    .unwrap_err();
    assert_eq!(err, "VISUAL_FILE_INVALID");

    let _ = server.await;
}

#[tokio::test]
async fn unpinned_renodx_manifest_fails_closed() {
    let unpinned = install_source::RenodxManifest {
        tag: "renodx-1.3.0",
        url: install_source::RENODX_MANIFEST.url,
        sha256: "",
        license: "MIT / GPL-3.0",
    };
    assert_eq!(
        install_source::download_pinned_renodx(&unpinned)
            .await
            .unwrap_err(),
        "VISUAL_ADDON_RELEASE_UNAVAILABLE"
    );
}

#[test]
fn quick_install_clean_standard_upgrade_conflicts_and_preset_one() {
    let reshade_addon = pe_reshade_addon();
    let reshade_std = pe_reshade_standard();
    let valid_addon = pe_with_addon_strings(
        b"RenoDX for Nioh 3 SDR",
        b"Nioh 3 Studio native SDR controls",
    );
    let allow = || Ok(());

    // 1. Clean game dir -> installs ONLY dxgi.dll, renodx-nioh3-sdr.addon64, and Preset 1 json.
    let clean = Fixture::new();
    let pre = preflight_quick_install(
        &clean.store.game,
        &QuickInstallOptions::default(),
        &install_source::RESHADE_MANIFEST,
        &install_source::RENODX_MANIFEST,
    )
    .unwrap();
    assert!(pre.need_reshade && pre.need_addon && pre.addon_was_missing);
    apply_quick_install_commit(
        &clean.store,
        &QuickInstallOptions::default(),
        Some(reshade_addon.clone()),
        Some(valid_addon.clone()),
        pre.addon_was_missing,
        &allow,
    )
    .unwrap();
    let mut files: Vec<String> = fs::read_dir(&clean.store.game)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(
        files,
        vec![
            "dxgi.dll".to_string(),
            "renodx-nioh3-sdr-studio.json".to_string(),
            "renodx-nioh3-sdr.addon64".to_string(),
        ]
    );
    assert_eq!(
        settings::load(&clean.store.game).unwrap().unwrap(),
        settings::Settings::preset(settings::Preset::One)
    );

    // 2. Pre-existing valid custom settings are preserved on repair/update,
    //    while corrupted settings are automatically reset to Preset 1.
    let mut custom_val =
        serde_json::to_value(settings::Settings::preset(settings::Preset::One)).unwrap();
    custom_val["values"][0] = json!(0.75);
    let custom: settings::Settings = serde_json::from_value(custom_val).unwrap();
    settings::save(&clean.store.game, &custom).unwrap();
    let mut addon_v2 = valid_addon.clone();
    addon_v2.push(7);
    apply_quick_install_commit(
        &clean.store,
        &QuickInstallOptions::default(),
        None,
        Some(addon_v2.clone()),
        false,
        &allow,
    )
    .unwrap();
    assert_eq!(settings::load(&clean.store.game).unwrap().unwrap(), custom);
    clean.put("renodx-nioh3-sdr-studio.json", b"{corrupt json");
    assert!(settings::load(&clean.store.game).is_err());
    apply_quick_install_commit(
        &clean.store,
        &QuickInstallOptions::default(),
        None,
        Some(valid_addon.clone()),
        false,
        &allow,
    )
    .unwrap();
    assert_eq!(
        settings::load(&clean.store.game).unwrap().unwrap(),
        settings::Settings::preset(settings::Preset::One)
    );

    // 3. ReshadeStandard is auto-upgraded without extra unknown-dxgi checkbox,
    //    and uninstall restores exact original standard DLL bytes.
    let std_fix = Fixture::new();
    std_fix.put(DXGI, &reshade_std);
    let pre = preflight_quick_install(
        &std_fix.store.game,
        &QuickInstallOptions::default(),
        &install_source::RESHADE_MANIFEST,
        &install_source::RENODX_MANIFEST,
    )
    .unwrap();
    assert!(pre.need_reshade && pre.need_addon);
    apply_quick_install_commit(
        &std_fix.store,
        &QuickInstallOptions::default(),
        Some(reshade_addon.clone()),
        Some(valid_addon.clone()),
        pre.addon_was_missing,
        &allow,
    )
    .unwrap();
    assert_eq!(std_fix.get(DXGI).as_deref(), Some(reshade_addon.as_slice()));
    std_fix.store.uninstall(&allow).unwrap();
    assert_eq!(std_fix.get(DXGI).as_deref(), Some(reshade_std.as_slice()));
    assert!(std_fix.get(ADDON).is_none());

    // 4. Preflight rejects real conflicts BEFORE any download.
    let conflict = Fixture::new();
    conflict.put(DXGI, b"special-k-proxy");
    conflict.put(ADDON, b"unrecognized-addon");
    conflict.put("other.addon64", b"other");
    let mut opts = QuickInstallOptions::default();
    assert_eq!(
        preflight_quick_install(
            &conflict.store.game,
            &opts,
            &install_source::RESHADE_MANIFEST,
            &install_source::RENODX_MANIFEST,
        )
        .unwrap_err(),
        "VISUAL_CONFIRM_DXGI"
    );
    opts.confirm_replace_unknown_dxgi = Some(digest(b"special-k-proxy"));
    assert_eq!(
        preflight_quick_install(
            &conflict.store.game,
            &opts,
            &install_source::RESHADE_MANIFEST,
            &install_source::RENODX_MANIFEST,
        )
        .unwrap_err(),
        "VISUAL_CONFIRM_ADDON"
    );
    opts.confirm_replace_unknown_addon = Some(digest(b"unrecognized-addon"));
    assert_eq!(
        preflight_quick_install(
            &conflict.store.game,
            &opts,
            &install_source::RESHADE_MANIFEST,
            &install_source::RENODX_MANIFEST,
        )
        .unwrap_err(),
        "VISUAL_OTHER_ADDONS_CONSENT"
    );
    opts.move_other_addons = other_addons(&conflict.store.game).unwrap();
    let pre = preflight_quick_install(
        &conflict.store.game,
        &opts,
        &install_source::RESHADE_MANIFEST,
        &install_source::RENODX_MANIFEST,
    )
    .unwrap();
    assert!(pre.need_reshade && pre.need_addon);
    apply_quick_install_commit(
        &conflict.store,
        &opts,
        Some(reshade_addon),
        Some(valid_addon),
        pre.addon_was_missing,
        &allow,
    )
    .unwrap();
    conflict.store.uninstall(&allow).unwrap();
    assert_eq!(conflict.get(DXGI).unwrap(), b"special-k-proxy");
    assert_eq!(conflict.get(ADDON).unwrap(), b"unrecognized-addon");
    assert_eq!(conflict.get("other.addon64").unwrap(), b"other");

    // 5. Running game blocks commit with GAME_RUNNING_CLOSE_REQUIRED.
    let running = || require_stopped(&[99]);
    assert_eq!(
        apply_quick_install_commit(
            &clean.store,
            &QuickInstallOptions::default(),
            None,
            None,
            false,
            &running,
        )
        .unwrap_err(),
        RUNNING
    );

    // 6. Pending half-applied ReshadeAddon recovers BEFORE preflight so need_reshade is true.
    let recovering = Fixture::new();
    let reshade_addon_bytes = pe_reshade_addon();
    let half_applied_hash = digest(&reshade_addon_bytes);
    recovering.put(DXGI, &reshade_addon_bytes);
    let game_id = digest(
        recovering
            .store
            .game
            .to_string_lossy()
            .to_lowercase()
            .as_bytes(),
    );
    let state_path = recovering
        ._cleanup
        .0
        .join("visual-addon")
        .join("games")
        .join(format!("{game_id}.json"));
    let pending_json = serde_json::json!({
        "active_backup": null,
        "pending": {
            "id": "0".repeat(51),
            "changes": [{
                "name": DXGI,
                "before": null,
                "after": {
                    "backup": "0".repeat(51),
                    "sha256": half_applied_hash,
                }
            }]
        }
    });
    fs::write(state_path, serde_json::to_vec(&pending_json).unwrap()).unwrap();
    assert!(recovering.store.pending().unwrap());
    // Without recovery, preflight sees the half-applied ReshadeAddon and skips download.
    let stale_pre = preflight_quick_install(
        &recovering.store.game,
        &QuickInstallOptions::default(),
        &install_source::RESHADE_MANIFEST,
        &install_source::RENODX_MANIFEST,
    )
    .unwrap();
    assert!(!stale_pre.need_reshade);
    // Running recover before preflight rolls back dxgi.dll so preflight requests Reshade.
    recovering.store.recover(&allow).unwrap();
    assert!(recovering.get(DXGI).is_none());
    let recovered_pre = preflight_quick_install(
        &recovering.store.game,
        &QuickInstallOptions::default(),
        &install_source::RESHADE_MANIFEST,
        &install_source::RENODX_MANIFEST,
    )
    .unwrap();
    assert!(recovered_pre.need_reshade && recovered_pre.need_addon);
}

#[test]
fn pe_file_version_reads_fixed_info_at_exact_end_of_rsrc() {
    let mut data = pe_with_export(b"ReShadeRegisterAddon");
    data[0x46..0x48].copy_from_slice(&2_u16.to_le_bytes());
    let sec2 = 0xd0 + 40;
    data[sec2..sec2 + 8].copy_from_slice(b".rsrc\0\0\0");
    data[sec2 + 12..sec2 + 16].copy_from_slice(&0x2000_u32.to_le_bytes());
    data[sec2 + 16..sec2 + 20].copy_from_slice(&52_u32.to_le_bytes());
    data[sec2 + 20..sec2 + 24].copy_from_slice(&0x400_u32.to_le_bytes());
    data.resize(0x400 + 52, 0);
    let at = 0x400;
    data[at..at + 4].copy_from_slice(&0xFEEF_04BD_u32.to_le_bytes());
    data[at + 4..at + 8].copy_from_slice(&0x0001_0000_u32.to_le_bytes());
    data[at + 8..at + 12].copy_from_slice(&((6u32 << 16) | 9u32).to_le_bytes());
    data[at + 12..at + 16].copy_from_slice(&((1u32 << 16) | 2251u32).to_le_bytes());
    assert_eq!(pe_file_version(&data).as_deref(), Some("6.9.1.2251"));
}

#[test]
fn hdr_classifiers_and_config_xml_parser() {
    // Win11 24H2 v2 mode: 0=SDR, 1=WCG (ACM), 2=HDR.
    assert!(!hdr::hdr_from_v2_mode(0));
    assert!(!hdr::hdr_from_v2_mode(1));
    assert!(hdr::hdr_from_v2_mode(2));

    // Legacy v1 flags: bit 1=enabled, bit 2=wideColorEnforced (WCG).
    assert!(!hdr::hdr_from_v1_flags(0x1));
    assert!(hdr::hdr_from_v1_flags(0x3));
    assert!(!hdr::hdr_from_v1_flags(0x7));
    assert!(!hdr::hdr_from_v1_flags(0x0));

    let sample_off = r#"<?xml version="1.0" encoding="utf-8" ?>
<settings>
    <HDR>OFF</HDR>
    <HDR_MAX_LUMINANCE>500</HDR_MAX_LUMINANCE>
</settings>"#;
    assert_eq!(
        hdr::parse_nioh3_config_hdr(sample_off),
        hdr::HdrState::Disabled
    );
    assert_eq!(
        hdr::parse_nioh3_config_hdr(&sample_off.replace("<HDR>OFF</HDR>", "<HDR>ON</HDR>")),
        hdr::HdrState::Enabled
    );
    assert_eq!(
        hdr::parse_nioh3_config_hdr("<settings><HDR> on </HDR></settings>"),
        hdr::HdrState::Enabled
    );
    assert_eq!(
        hdr::parse_nioh3_config_hdr(
            "<settings><HDR_MAX_LUMINANCE>500</HDR_MAX_LUMINANCE></settings>"
        ),
        hdr::HdrState::Unknown
    );
    assert_eq!(
        hdr::parse_nioh3_config_hdr("<settings><HDR>ON</HDR><HDR>OFF</HDR></settings>"),
        hdr::HdrState::Unknown
    );
    assert_eq!(
        hdr::parse_nioh3_config_hdr("<settings><HDR>AUTO</HDR></settings>"),
        hdr::HdrState::Unknown
    );

    // Primary path takes precedence over secondary fallback; >64 KiB rejected fail-open.
    let fixture = Fixture::new();
    let primary = fixture.store.game.join("primary-config.xml");
    let fallback = fixture.store.game.join("fallback-config.xml");
    fs::write(&fallback, "<settings><HDR>ON</HDR></settings>").unwrap();
    let (state, used) = hdr::detect_game_hdr_from_paths(&[primary.clone(), fallback.clone()]);
    assert_eq!(state, hdr::HdrState::Enabled);
    assert_eq!(used.as_deref(), Some(fallback.to_string_lossy().as_ref()));

    fs::write(&primary, sample_off).unwrap();
    let (state, used) = hdr::detect_game_hdr_from_paths(&[primary.clone(), fallback]);
    assert_eq!(state, hdr::HdrState::Disabled);
    assert_eq!(used.as_deref(), Some(primary.to_string_lossy().as_ref()));

    fs::write(&primary, vec![b' '; 65 * 1024]).unwrap();
    let (state, used) = hdr::detect_game_hdr_from_paths(&[primary]);
    assert_eq!(state, hdr::HdrState::Unknown);
    assert!(used.is_none());
}

#[test]
fn install_requires_exact_conflict_consent() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    let reshade = pe_reshade_addon();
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
    let reshade = pe_reshade_addon();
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
