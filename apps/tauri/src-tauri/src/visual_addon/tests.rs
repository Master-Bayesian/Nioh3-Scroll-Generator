use super::*;

struct Fixture {
    store: Store,
    _cleanup: Cleanup,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::var_os("NIOH3_BUILD_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"D:\Nioh3_v080_deliverables"))
            .join("tmp")
            .join(format!("visual-addon-{}", uuid::Uuid::new_v4()));
        assert!(
            root.is_absolute(),
            "Set NIOH3_BUILD_ROOT to an external absolute build root"
        );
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

fn put32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

const SECTION: usize = 0x148;
const RESOURCE: usize = SECTION + 40;

fn pe_with_export(name: &[u8]) -> Vec<u8> {
    let mut data = vec![0u8; 0x400];
    data[..2].copy_from_slice(b"MZ");
    put32(&mut data, 0x3c, 0x40);
    data[0x40..0x44].copy_from_slice(b"PE\0\0");
    for (offset, value) in [
        (0x44, 0x8664_u16),
        (0x46, 1),
        (0x54, 240),
        (0x56, 0x2002),
        (0x58, 0x20b),
    ] {
        data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, value) in [
        (0x90, 0x3000),
        (0x94, 0x200),
        (0xc4, 16),
        (0xc8, 0x1000),
        (0xcc, 0x80),
        (SECTION + 8, 0x200),
        (SECTION + 12, 0x1000),
        (SECTION + 16, 0x200),
        (SECTION + 20, 0x200),
        (SECTION + 36, 0x6000_0020),
        (0x214, 1),
        (0x218, 1),
        (0x21c, 0x1030),
        (0x220, 0x1040),
        (0x224, 0x1070),
        (0x230, 0x1080),
        (0x240, 0x1050),
    ] {
        put32(&mut data, offset, value);
    }
    data[0x250..0x250 + name.len()].copy_from_slice(name);
    data[0x280] = 0xc3;
    data
}

fn pe_with_export_marker_and_version(
    export: &[u8],
    markers: &[&[u8]],
    version: Option<(u16, u16, u16, u16)>,
) -> Vec<u8> {
    let mut data = pe_with_export(export);
    let mut cursor = 0x300;
    for marker in markers {
        data[cursor..cursor + marker.len()].copy_from_slice(marker);
        cursor += marker.len() + 1;
    }
    if let Some((a, b, c, d)) = version {
        // The fixed value ends at the last mapped byte. The section name
        // deliberately differs from .rsrc and an unrelated decoy precedes it.
        data.resize(0x500, 0);
        data[0x46] = 2;
        data[RESOURCE..RESOURCE + 8].copy_from_slice(b".custom\0");
        for (at, value) in [
            (0xd8, 0x2000),
            (0xdc, 0x100),
            (RESOURCE + 8, 0x100),
            (RESOURCE + 12, 0x2000),
            (RESOURCE + 16, 0x100),
            (RESOURCE + 20, 0x400),
            (0x410, 16),
            (0x414, 0x8000_0018),
            (0x428, 1),
            (0x42c, 0x8000_0030),
            (0x440, 1033),
            (0x444, 0x48),
            (0x448, 0x20a4),
            (0x44c, 92),
            (0x458, 0xFEEF_04BD),
            (0x45c, 0x0001_0000),
            (0x4a4, 92 | (52 << 16)),
            (0x4cc, 0xFEEF_04BD),
            (0x4d0, 0x0001_0000),
            (0x4d4, (u32::from(a) << 16) | u32::from(b)),
            (0x4d8, (u32::from(c) << 16) | u32::from(d)),
        ] {
            put32(&mut data, at, value);
        }
        for dir in [0x400, 0x418, 0x430] {
            data[dir + 14] = 1;
        }
        for (i, unit) in "VS_VERSION_INFO\0".encode_utf16().enumerate() {
            data[0x4aa + i * 2..0x4ac + i * 2].copy_from_slice(&unit.to_le_bytes());
        }
    }
    data
}

fn pe_reshade_addon() -> Vec<u8> {
    pe_with_export_marker_and_version(
        b"ReShadeRegisterAddon",
        &RESHADE_FULL_ADDON_MARKERS,
        Some((6, 9, 1, 2251)),
    )
}

fn pe_reshade_standard() -> Vec<u8> {
    pe_with_export_marker_and_version(
        b"ReShadeRegisterAddon",
        &RESHADE_LIMITED_MARKERS,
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

fn preflight_quick_install(
    game: &Path,
    options: &QuickInstallOptions,
    reshade: &install_source::ReshadeManifest,
    renodx: &install_source::RenodxManifest,
) -> Result<QuickInstallPreflight, String> {
    let files = Inventory::read(game)?;
    let (dxgi, addon) = files.classify(game, None)?;
    quick_plan(&files, &dxgi, &addon, options, reshade, renodx)
}

fn plan_install(
    game: &Path,
    options: &InstallOptions,
    dxgi: Option<Vec<u8>>,
    addon: Option<Vec<u8>>,
) -> Result<Vec<Plan>, String> {
    let files = Inventory::read(game)?;
    let current = files.classify(game, None)?;
    install_plans(&files, &current, options, dxgi, addon)
}

fn apply_quick_install_commit(
    store: &Store,
    options: &QuickInstallOptions,
    dxgi: Option<Vec<u8>>,
    sdr: Option<Vec<u8>>,
    check_stopped: &impl Fn() -> Result<(), String>,
) -> Result<transaction::Receipt, String> {
    let files = Inventory::read(&store.game)?;
    let active = store.active()?;
    let managed = active.as_ref().and_then(|m| store.managed_hash(m, ADDON));
    let current = files.classify(&store.game, managed)?;
    let plans = install_plans(&files, &current, &options.as_install_options(), dxgi, sdr)?;
    commit_install(store, &files, plans, true, check_stopped)
}

fn state_path(fixture: &Fixture) -> PathBuf {
    let key = digest(
        fixture
            .store
            .game
            .to_string_lossy()
            .to_lowercase()
            .as_bytes(),
    );
    fixture
        ._cleanup
        .0
        .join("visual-addon/games")
        .join(format!("{key}.json"))
}

fn state_value(fixture: &Fixture) -> Value {
    serde_json::from_slice(&fs::read(state_path(fixture)).unwrap()).unwrap()
}

fn put_state(fixture: &Fixture, state: &Value) {
    fs::write(state_path(fixture), serde_json::to_vec(state).unwrap()).unwrap();
}

fn test_target(store: &Store) -> Target {
    Target {
        executable: store.game.join("fixture.bin"),
        executable_id: FileId("0".repeat(48)),
        len: 1,
        modified: std::time::UNIX_EPOCH,
        directory: store.directory.clone(),
        profile: store.game.clone(),
        selection: None,
        version: "fixture".into(),
    }
}

fn simple_plan(name: &str, bytes: &[u8]) -> Plan {
    Plan {
        name: name.into(),
        expected: None,
        bytes: Some(bytes.into()),
    }
}

fn sdr_image() -> Vec<u8> {
    pe_with_addon_strings(
        b"RenoDX for Nioh 3 SDR",
        b"Nioh 3 Studio native SDR controls",
    )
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
    assert!(Pe::parse(&unrelated)
        .unwrap()
        .export(b"NAME", Some(b"Another add-on"))
        .is_some());
    assert!(!addon(&unrelated));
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
    let path = std::env::var_os("NIOH3_TEST_RENODX_ADDON").map(PathBuf::from);
    let expected = usize::from(path.is_some());
    let mut executed = 0;
    if let Some(path) = path {
        assert!(path.is_file(), "Configured external fixture is missing");
        let bytes = fs::read(path).unwrap();
        assert_eq!(digest(&bytes), install_source::RENODX_MANIFEST.sha256);
        assert!(matches!(
            AddonStatus::new(Some(&bytes), None),
            AddonStatus::Installed { .. }
        ));
        executed += 1;
    }
    eprintln!("RenoDX native probes executed: {executed}/{expected}");
    assert_eq!(executed, expected);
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
    let addon = std::env::var_os("NIOH3_TEST_RESHADE_ADDON_EXE").map(PathBuf::from);
    let standard = std::env::var_os("NIOH3_TEST_RESHADE_STD_EXE").map(PathBuf::from);
    let expected = usize::from(addon.is_some()) + usize::from(standard.is_some());
    let mut executed = 0;
    if let Some(addon_path) = addon {
        assert!(
            addon_path.is_file(),
            "Configured external fixture is missing"
        );
        {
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
        executed += 1;
    }

    if let Some(std_path) = standard {
        assert!(std_path.is_file(), "Configured external fixture is missing");
        {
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
                "VISUAL_DOWNLOAD_INVALID"
            );
        }
        executed += 1;
    }
    eprintln!("ReShade native probes executed: {executed}/{expected}");
    assert_eq!(executed, expected);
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

    // Wrong hash fails with VISUAL_DOWNLOAD_INVALID.
    assert_eq!(
        install_source::extract_reshade64_from_sfx(&valid_sfx, "ReShade64.dll", &"0".repeat(64))
            .unwrap_err(),
        "VISUAL_DOWNLOAD_INVALID"
    );

    // Zip-slip entry rejected.
    let slip_sfx = build_synthetic_sfx(prefix, &[("../ReShade64.dll", &dll)], trailing);
    assert_eq!(
        install_source::extract_reshade64_from_sfx(&slip_sfx, "ReShade64.dll", &dll_sha)
            .unwrap_err(),
        "VISUAL_DOWNLOAD_INVALID"
    );

    // Missing ReShade64.dll rejected.
    let missing_sfx = build_synthetic_sfx(prefix, &[("ReShade32.dll", &dll)], trailing);
    assert_eq!(
        install_source::extract_reshade64_from_sfx(&missing_sfx, "ReShade64.dll", &dll_sha)
            .unwrap_err(),
        "VISUAL_DOWNLOAD_INVALID"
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
        "VISUAL_DOWNLOAD_INVALID"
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
        "VISUAL_DOWNLOAD_INVALID"
    );

    // Corrupted bytes rejected.
    assert_eq!(
        install_source::extract_reshade64_from_sfx(b"not a zip archive", "ReShade64.dll", &dll_sha)
            .unwrap_err(),
        "VISUAL_DOWNLOAD_INVALID"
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
        for _ in 0..9 {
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
                "/stream" => b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n0123456789abcdef".to_vec(),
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
    assert_eq!(err, "VISUAL_DOWNLOAD_INVALID");

    let err = install_source::fetch_bounded(
        reqwest::Url::parse(&format!("{base}/stream")).unwrap(),
        1,
        allow_local,
        8,
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
        "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
    )
    .await
    .unwrap_err();
    assert_eq!(err, "VISUAL_DOWNLOAD_INVALID");
    let _ = server.await;
}

#[test]
fn downloaded_artifact_errors_are_distinct_from_local_import_and_budget_errors() {
    let valid = sdr_image();
    install_source::verify_downloaded_addon(&valid, &digest(&valid)).unwrap();
    for (bytes, hash) in [
        (&valid[..], digest(b"wrong")),
        (&b"invalid"[..], digest(b"invalid")),
    ] {
        assert_eq!(
            install_source::verify_downloaded_addon(bytes, &hash).unwrap_err(),
            "VISUAL_DOWNLOAD_INVALID"
        );
    }
    assert_eq!(
        validate_sources(&Sources {
            dxgi: None,
            sdr: Some(b"invalid".to_vec())
        })
        .unwrap_err(),
        "VISUAL_ADDON_INVALID"
    );
    assert_eq!(
        transaction::add_size(0, FILE_LIMIT + 1).unwrap_err(),
        "VISUAL_FILE_INVALID"
    );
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
    assert!(pre.need_reshade && pre.need_addon);
    apply_quick_install_commit(
        &clean.store,
        &QuickInstallOptions::default(),
        Some(reshade_addon.clone()),
        Some(valid_addon.clone()),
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
            "ReShade.ini".to_string(),
            "dxgi.dll".to_string(),
            "renodx-nioh3-sdr-studio.json".to_string(),
            "renodx-nioh3-sdr.addon64".to_string(),
        ]
    );
    assert_eq!(
        clean.get("ReShade.ini").unwrap(),
        b"[OVERLAY]\r\nTutorialProgress=4\r\n"
    );
    assert_eq!(
        settings::load(&clean.store.game).unwrap().unwrap(),
        settings::Settings::preset(settings::Preset::One)
    );

    // 2. Pre-existing valid custom settings are preserved on repair/update,
    //    while corrupted settings require explicit reset and remain recoverable.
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
        &allow,
    )
    .unwrap();
    assert_eq!(settings::load(&clean.store.game).unwrap().unwrap(), custom);
    clean.put(settings::NAME, b"{corrupt json");
    assert!(settings::load(&clean.store.game).is_err());
    let partial = apply_quick_install_commit(
        &clean.store,
        &QuickInstallOptions::default(),
        None,
        Some(valid_addon.clone()),
        &allow,
    )
    .unwrap();
    assert!(partial.settings_pending && partial.active_backup.is_some());
    assert_eq!(clean.get(settings::NAME).unwrap(), b"{corrupt json");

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
            &running,
        )
        .unwrap_err(),
        RUNNING
    );
}

#[test]
fn pe_file_version_reads_fixed_info_at_exact_end_of_rsrc() {
    let mut data = pe_reshade_addon();
    assert_eq!(
        Pe::parse(&data).unwrap().file_version().as_deref(),
        Some("6.9.1.2251")
    );
    // The decoy in the resource section does not supply a badge.
    put32(&mut data, 0x410, 17);
    assert_eq!(Pe::parse(&data).unwrap().file_version(), None);
}

#[test]
fn hdr_classifiers_and_config_xml_parser() {
    // Win11 24H2 v2 mode: 0=SDR, 1=WCG (ACM), 2=HDR.
    assert_eq!(hdr::hdr_from_v2_mode(0), hdr::HdrState::Disabled);
    assert_eq!(hdr::hdr_from_v2_mode(1), hdr::HdrState::Disabled);
    assert_eq!(hdr::hdr_from_v2_mode(2), hdr::HdrState::Enabled);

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
    assert!(used.is_some());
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
            plan_install(
                game,
                &InstallOptions {
                    confirm_replace_unknown_addon: Some(digest(&fixture.get(ADDON).unwrap())),
                    ..Default::default()
                },
                None,
                Some(v2.clone()),
            )
            .unwrap(),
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

#[test]
fn mutations_require_displayed_token_and_bind_target_selection_and_inputs() {
    for action in ["inspect", "live_status", "recover"] {
        let read: VisualAddonRequest = serde_json::from_value(json!({"action":action})).unwrap();
        read.require_binding().unwrap();
    }
    let preset = settings::Settings::preset(settings::Preset::One);
    for mut raw in [
        json!({"action":"quick_install"}),
        json!({"action":"install"}),
        json!({"action":"update"}),
        json!({"action":"uninstall"}),
        json!({"action":"save_settings","settings":preset}),
        json!({"action":"apply_preset","preset":"one"}),
    ] {
        for invalid in [
            Value::Null,
            json!(""),
            json!("unavailable"),
            json!("refresh_required"),
        ] {
            raw["inspection_token"] = invalid;
            let req: VisualAddonRequest = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(req.require_binding().unwrap_err(), "VISUAL_FILES_CHANGED");
        }
        raw["inspection_token"] = json!(digest(b"target"));
        let current: VisualAddonRequest = serde_json::from_value(raw).unwrap();
        current.require_binding().unwrap();
    }
    let one = Fixture::new();
    let two = Fixture::new();
    let capture = |f: &Fixture| {
        let target =
            Target::capture(&f._cleanup.0, &f.store.game.join("Nioh3.exe"), "3.1.1.0").unwrap();
        token(&target, &f.store, &Inventory::read(&f.store.game).unwrap()).unwrap()
    };
    one.put("Nioh3.exe", b"fixture");
    two.put("Nioh3.exe", b"fixture");
    let original = capture(&one);
    assert_eq!(original.len(), 64);
    assert_eq!(
        verify_token(None, &original).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    verify_token(Some(&original), &capture(&one)).unwrap();
    assert_eq!(
        verify_token(Some(&original), &capture(&two)).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    let result = serde_json::to_value(VisualAddonInspection {
        inspection_token: original.clone(),
        fields: json!({"active_backup":"test"}),
    })
    .unwrap();
    assert_eq!(result["inspection_token"], original);
    assert_eq!(result["active_backup"], "test");

    let mut last = original;
    for name in [DXGI, ADDON, "test.addon", "ReShade.ini", settings::NAME] {
        one.put(name, b"changed");
        let next = capture(&one);
        assert_ne!(next, last);
        last = next;
    }
    fs::write(one._cleanup.0.join("game-install.json"), b"new selection").unwrap();
    assert_ne!(last, capture(&one));
    let previous = capture(&one);
    fs::rename(
        one.store.game.join("Nioh3.exe"),
        one.store.game.join("old.exe"),
    )
    .unwrap();
    one.put("Nioh3.exe", b"fixture");
    assert_ne!(previous, capture(&one));
}

#[tokio::test]
async fn same_target_poll_and_preset_serialize_without_opening_a_second_store() {
    let ops = VisualOperations::default();
    let Fixture {
        store,
        _cleanup: cleanup,
    } = Fixture::new();
    let game = store.game.clone();
    let key = Some(store.directory.clone());
    let poll = ops
        .reserve(ops.enter().unwrap(), key.clone())
        .await
        .unwrap();
    let mut write = Box::pin(ops.reserve(ops.enter().unwrap(), key));
    tokio::select! {
        biased;
        _ = &mut write => panic!("write overtook the live poll"),
        () = tokio::task::yield_now() => {}
    }
    let independent = ops
        .reserve(ops.enter().unwrap(), Some(FileId("different".into())))
        .await
        .unwrap();
    drop(independent);
    assert_eq!(settings::inspect(&game).status, settings::Status::Missing);
    drop(store);
    drop(poll);
    let admitted = write.await.unwrap();
    let writer = Store::open(game.clone(), &cleanup.0).unwrap();
    let before = settings::inspect(&writer.game);
    let off = settings::Settings::preset(settings::Preset::Off);
    settings::save_checked(&writer.game, &off, &before, false).unwrap();
    assert_eq!(settings::load(&game).unwrap(), Some(off));
    assert_eq!(fs::read_dir(&game).unwrap().count(), 1);
    drop(writer);
    drop(admitted);
    assert!(ops.shutdown().await);
}

#[tokio::test]
async fn shutdown_cancels_queued_wait_download_and_late_picker_before_mutation() {
    let ops = VisualOperations::default();
    let first = ops.reserve(ops.enter().unwrap(), None).await.unwrap();
    let waiting = ops.reserve(ops.enter().unwrap(), None);
    let (late_picker, receiver) = tokio::sync::oneshot::channel::<()>();
    let picker = ops.enter().unwrap();
    let cancel = async move {
        let result = picker.cancellable(receiver).await;
        assert_eq!(result.unwrap_err(), "APPLICATION_CLOSING");
    };
    let download = async move {
        let result = first
            .operation
            .cancellable(std::future::pending::<()>())
            .await;
        assert_eq!(result.unwrap_err(), "APPLICATION_CLOSING");
    };
    let (queued, (), (), idle) = tokio::join!(biased; waiting, download, cancel, ops.shutdown());
    assert!(matches!(queued, Err(ref err) if err == "APPLICATION_CLOSING"));
    assert!(late_picker.send(()).is_err());
    assert!(idle);
    assert!(ops.enter().is_err());
    assert!(ops.shutdown().await);
    ops.reopen();
    assert!(ops.enter().is_ok());
}

#[tokio::test]
async fn shutdown_drains_detached_settings_worker_even_if_refresh_fails() {
    let ops = VisualOperations::default();
    let fixture = Fixture::new();
    let game = fixture.store.game.clone();
    let admitted = ops
        .reserve(ops.enter().unwrap(), Some(fixture.store.directory.clone()))
        .await
        .unwrap();
    let (started, running) = tokio::sync::oneshot::channel();
    let (finish, gate) = std::sync::mpsc::channel();
    let (done, result) = tokio::sync::oneshot::channel();
    let worker = tokio::task::spawn_blocking(move || {
        admitted.operation.ensure_open().unwrap();
        started.send(()).unwrap();
        gate.recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        let one = settings::Settings::preset(settings::Preset::One);
        settings::save(&game, &one).unwrap();
        done.send(committed(transaction::Receipt::default(), Err(changed())))
            .unwrap();
        drop(admitted);
    });
    running.await.unwrap();
    drop(worker);
    let mut shutdown = Box::pin(ops.shutdown());
    tokio::select! {
        biased;
        _ = &mut shutdown => panic!("shutdown left a settings save in progress"),
        () = tokio::task::yield_now() => {}
    }
    assert!(ops.enter().is_err());
    finish.send(()).unwrap();
    assert!(shutdown.await);
    assert_eq!(
        result.await.unwrap()["outcome"],
        "committed_inspection_pending"
    );
    assert_eq!(
        settings::inspect(&fixture.store.game).status,
        settings::Status::Valid
    );
}

#[test]
fn preflight_revalidates_reused_dll_and_loader_inventory_under_lock() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    fixture.put(DXGI, &pe_reshade_addon());
    let files = Inventory::read(game).unwrap();
    let plans = install_plans(
        &files,
        &files.classify(game, None).unwrap(),
        &InstallOptions::default(),
        None,
        Some(sdr_image()),
    )
    .unwrap();
    fixture.put(DXGI, &pe_reshade_standard());
    assert_eq!(
        commit_install(&fixture.store, &files, plans, true, &|| Ok(())).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    assert!(fixture.get(ADDON).is_none());
    assert_eq!(fixture.get(DXGI).unwrap(), pe_reshade_standard());
    let files = Inventory::read(game).unwrap();
    fixture.put("arrived.addon", b"external");
    assert_eq!(
        files.guard(game, false, true, true).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    assert!(files.guard(game, true, true, true).is_err());
}

#[test]
fn final_loader_change_after_process_check_reverses_promotion() {
    let fixture = Fixture::new();
    let files = Inventory::read(&fixture.store.game).unwrap();
    let calls = std::cell::Cell::new(0);
    let redirect = || {
        calls.set(calls.get() + 1);
        if calls.get() == 3 {
            fixture.put("ReShade.ini", b"[INSTALL]\nBasePath=..\n");
        }
        Ok(())
    };
    let result = commit_install(
        &fixture.store,
        &files,
        vec![simple_plan(DXGI, &pe_reshade_addon())],
        false,
        &redirect,
    );
    assert_eq!(result.unwrap_err(), "VISUAL_FILES_CHANGED");
    assert!(fixture.get(DXGI).is_none());
    assert_eq!(
        fixture.get("ReShade.ini").unwrap(),
        b"[INSTALL]\nBasePath=..\n"
    );
    assert!(!fixture.store.pending().unwrap());
    assert!(fixture.store.active().unwrap().is_none());
}

#[test]
fn loader_checks_both_extensions_custom_roots_and_disabled_targets_read_only() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    fixture.put("A.addon", b"first");
    fixture.put("B.addon64", b"second");
    fixture.put("C.AdDoN", b"case differs");
    fixture.put("D.ADDON64", b"case differs");
    fixture.put(".addon", b"no file extension");
    fixture.put("ignore.addon32", b"not loaded");
    let others = other_addons(game).unwrap();
    assert_eq!(others.len(), 2);
    assert!(verify_other_addons_consent(&others, &[others[0].clone(), others[0].clone()]).is_err());
    assert!(verify_other_addons_consent(&others, &others[..1]).is_err());
    let options = InstallOptions {
        move_other_addons: others,
        ..Default::default()
    };
    for (entry, reason) in [
        ("AddonPath=..\\external", LoaderConflict::CustomPath),
        ("AddonPath=mods", LoaderConflict::CustomPath),
        (
            "DisabledAddons=Other,Name@renodx-nioh3-sdr.addon64",
            LoaderConflict::Disabled,
        ),
        (
            "DisabledAddons=RenoDX for Nioh 3 SDR",
            LoaderConflict::Disabled,
        ),
        (
            "DisabledAddons=@renodx-nioh3-sdr.addon64",
            LoaderConflict::Disabled,
        ),
    ] {
        let ini = format!("\u{feff}[ADDON]\r\n{entry}\r\n");
        fixture.put("ReShade.ini", ini.as_bytes());
        let files = Inventory::read(game).unwrap();
        assert_eq!(files.loader.conflict, Some(reason));
        assert_eq!(
            files.consent(&options).unwrap_err(),
            "VISUAL_LOADER_CONFLICT"
        );
        assert_eq!(fixture.get("ReShade.ini").unwrap(), ini.as_bytes());
    }
    fixture.put(
        "ReShade.ini",
        b"[OTHER]\nAddonPath=x\n[ADDON]\nAddonPath=.\\\nDisabledAddons=Other@x.addon\n",
    );
    let files = Inventory::read(game).unwrap();
    files.consent(&options).unwrap();

    // Non-UTF-8 GBK bytes outside [ADDON] must not trigger InvalidConfig.
    let mut non_utf8_ini = Vec::new();
    non_utf8_ini.extend_from_slice(b"[GENERAL]\r\nScreenshotPath=D:\\");
    non_utf8_ini.extend_from_slice(&[0xCE, 0xD2, 0xB5, 0xC4, 0xBD, 0xD8, 0xCD, 0xBC]);
    non_utf8_ini.extend_from_slice(b"\r\n[");
    non_utf8_ini.extend_from_slice(&[0xCE, 0xD2, 0xB5, 0xC4, 0xC2, 0xCB, 0xBE, 0xB5]);
    non_utf8_ini.extend_from_slice(b".fx]\r\nStrength=1.0\r\n[ADDON]\r\nAddonPath=.\\\r\n");
    fixture.put("ReShade.ini", &non_utf8_ini);
    let files = Inventory::read(game).unwrap();
    assert_eq!(files.loader.conflict, None);
    files.consent(&options).unwrap();

    // An explicit AddonPath matching the exact game directory is not a conflict.
    let canonical_game = game.canonicalize().unwrap();
    let plain_game = canonical_game
        .to_string_lossy()
        .strip_prefix(r"\\?\")
        .unwrap_or(&canonical_game.to_string_lossy())
        .to_owned();
    for explicit_path in [
        plain_game.clone(),
        format!("{plain_game}\\"),
        format!("{plain_game}\\."),
    ] {
        let ini = format!("[ADDON]\r\nAddonPath={explicit_path}\r\n");
        fixture.put("ReShade.ini", ini.as_bytes());
        let files = Inventory::read(game).unwrap();
        assert_eq!(files.loader.conflict, None, "{explicit_path}");
        files.consent(&options).unwrap();
    }
    let files = Inventory::read(game).unwrap();
    let plans = install_plans(
        &files,
        &files.classify(game, None).unwrap(),
        &options,
        Some(pe_reshade_addon()),
        Some(sdr_image()),
    )
    .unwrap();
    commit_install(&fixture.store, &files, plans, true, &|| Ok(())).unwrap();
    assert!(other_addons(game).unwrap().is_empty());
    fixture.store.uninstall(&|| Ok(())).unwrap();
    assert_eq!(other_addons(game).unwrap(), options.move_other_addons);
}

#[test]
fn loader_decodes_only_effective_keys_and_uses_first_scalar_and_all_disabled_entries() {
    let fixture = Fixture::new();
    let game = fixture._cleanup.0.join("Games,East").join("仁王三");
    fs::create_dir_all(&game).unwrap();
    let path = game.to_string_lossy().replace(',', ",,");
    assert_eq!(
        expand_base(
            "Games%%East/%NIOH3_FIXTURE:plugins%",
            LoaderSetting::BasePath
        )
        .unwrap(),
        "Games%East/plugins"
    );
    let parsed =
        parse_ini(b"[ADDON]\nAddonPath=D:\\Games,,East\\Nioh3\nAddonPath=mods,other\n").unwrap();
    assert_eq!(
        parsed.addon,
        [
            br"D:\Games,East\Nioh3".to_vec(),
            b"mods".to_vec(),
            b"other".to_vec()
        ]
    );
    for bom in ["", "\u{feff}"] {
        let mut ini = format!("{bom}[GENERAL]\nName=").into_bytes();
        ini.extend_from_slice(b"\xce\xd2\xb5\xc4\r\n[ADDON]\nOpaque=\xce\xd2\xb5\xc4\n\xff=bad\n");
        ini.extend_from_slice(b"// AddonPath=mods\n/ ignored\n;DisabledAddons=RenoDX for Nioh 3 SDR\n#comment\nBare\nAddonPath\nAddonPath=\n");
        ini.extend_from_slice(format!("AddonPath={path}\\.\r\nAddonPath=mods\n").as_bytes());
        ini.extend_from_slice(b"DisabledAddons=Other,,Name,Other@x.addon\nDisabledAddons=RenoDX for Nioh 3 SDR@old.addon64\n");
        ini.extend_from_slice(b"DisabledAddons=\xce\xd2\xb5\xc4@old.addon64\n");
        ini.extend_from_slice(
            b"DisabledAddons=renodx-nioh3-sdr.addon64,Name@RENODX-NIOH3-SDR.ADDON64\n",
        );
        fs::write(game.join("ReShade.ini"), &ini).unwrap();
        let result = loader_with_override(&game, None);
        assert_eq!(result.conflict, None, "{result:?}");
        assert_eq!(result.addon_id, Some(directory_identity(&game).unwrap()));
        assert_eq!(fs::read(game.join("ReShade.ini")).unwrap(), ini);
        let mut gbk_disabled = ini.clone();
        gbk_disabled
            .extend_from_slice(b"DisabledAddons=\xce\xd2\xb5\xc4@renodx-nioh3-sdr.addon64\n");
        fs::write(game.join("ReShade.ini"), &gbk_disabled).unwrap();
        let result = loader_with_override(&game, None);
        assert_eq!(result.conflict, Some(LoaderConflict::Disabled));
        assert_eq!(result.setting, Some(LoaderSetting::DisabledAddons));
        ini.extend_from_slice(
            b"DisabledAddons=Other,RenoDX for Nioh 3 SDR@renodx-nioh3-sdr.addon64\n",
        );
        fs::write(game.join("ReShade.ini"), ini).unwrap();
        let result = loader_with_override(&game, None);
        assert_eq!(result.conflict, Some(LoaderConflict::Disabled));
        assert_eq!(result.setting, Some(LoaderSetting::DisabledAddons));
    }
}

#[test]
fn loader_reports_the_exact_undecodable_setting_and_honors_case() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    for (bytes, setting, field) in [
        (
            &b"[INSTALL]\nBasePath=\xff"[..],
            LoaderSetting::BasePath,
            "base_path",
        ),
        (
            &b"[ADDON]\nAddonPath=\xff"[..],
            LoaderSetting::AddonPath,
            "addon_path",
        ),
        (
            &b"\xff\xfe[\0A\0"[..],
            LoaderSetting::ReShadeIni,
            "reshade_ini",
        ),
    ] {
        fixture.put("ReShade.ini", bytes);
        let loader = loader_with_override(game, None);
        assert_eq!(loader.conflict, Some(LoaderConflict::InvalidConfig));
        assert_eq!(loader.setting, Some(setting));
        assert_eq!(json!(loader.setting), field);
    }
    fixture.put(
        "ReShade.ini",
        b"[aDdOn]\nAddonPath=external\n[ADDON]\naddonpath=external\n",
    );
    assert_eq!(loader_with_override(game, None).conflict, None);
}

#[test]
fn loader_resolves_existing_base_before_environment_and_binds_redirected_ini_and_directory() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    let base = fixture._cleanup.0.join("external");
    let plugins = base.join("plugins");
    fs::create_dir_all(&plugins).unwrap();
    let second = base.join("ReShade.ini");
    fs::write(&second, b"[ADDON]\nAddonPath=plugins\n").unwrap();
    fs::write(plugins.join("external.addon"), b"leave alone").unwrap();
    fixture.put(
        "ReShade.ini",
        b"[INSTALL]\nBasePath=../external\n[ADDON]\nAddonPath=.\n",
    );
    let files = Inventory::read(game).unwrap();
    assert!(files.others.is_empty());
    assert_eq!(files.loader.setting, Some(LoaderSetting::BasePath));
    assert_eq!(files.loader.conflict, Some(LoaderConflict::CustomPath));
    assert_eq!(
        files.loader.base_id,
        Some(directory_identity(&base).unwrap())
    );
    assert_eq!(
        files.loader.addon_id,
        Some(directory_identity(&plugins).unwrap())
    );
    assert_eq!(files.loader.addon_path.as_deref(), Some("plugins"));
    assert_eq!(
        files.consent(&InstallOptions::default()).unwrap_err(),
        "VISUAL_LOADER_CONFLICT"
    );
    let target = test_target(&fixture.store);
    let before = token(&target, &fixture.store, &files).unwrap();
    fs::write(&second, b"[ADDON]\nAddonPath=plugins\n// changed\n").unwrap();
    let changed = Inventory::read(game).unwrap();
    assert_ne!(files.loader.global_revision, changed.loader.global_revision);
    assert_ne!(before, token(&target, &fixture.store, &changed).unwrap());
    assert_eq!(
        fs::read(plugins.join("external.addon")).unwrap(),
        b"leave alone"
    );

    fixture.put(
        "ReShade.ini",
        b"[INSTALL]\nBasePath=.\\\n[ADDON]\nAddonPath=.\n",
    );
    let same = loader_with_override(game, Some(base.as_os_str()));
    assert_eq!(same.conflict, None);
    assert_eq!(same.base_id, same.addon_id);
    let inspected = Inventory::read(game).unwrap();
    fixture.put("ReShade.ini", b"[INSTALL]\nBasePath=missing-directory\n");
    assert!(inspected.guard(game, true, true, true).is_err());
    let redirected = loader_with_override(game, Some(base.as_os_str()));
    assert_eq!(redirected.setting, Some(LoaderSetting::BasePathOverride));
    assert_eq!(json!(redirected.setting), "base_path_override");
    assert_eq!(
        redirected.addon_id,
        Some(directory_identity(&plugins).unwrap())
    );
    let local = loader_with_override(game, Some(game.as_os_str()));
    assert_eq!(local.conflict, None);
    assert_ne!(redirected.override_digest, local.override_digest);
    let equivalent = loader_with_override(game, Some(std::ffi::OsStr::new(".")));
    assert_eq!(local.base_id, equivalent.base_id);
    assert_ne!(local.override_digest, equivalent.override_digest);
    let absent = loader_with_override(game, Some(std::ffi::OsStr::new("missing")));
    assert_eq!(absent.conflict, None);
    let before = Inventory::read(game).unwrap();
    fs::create_dir(game.join("missing-directory")).unwrap();
    assert_eq!(
        before.guard(game, false, false, false).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
}

#[test]
fn loader_conflicts_do_not_block_local_settings_or_verified_uninstall() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    fixture
        .store
        .apply(vec![simple_plan(DXGI, b"owned")], false, &|| Ok(()))
        .unwrap();
    fixture.put("ReShade.ini", b"[ADDON]\nAddonPath=mods\n");
    let files = Inventory::read(game).unwrap();
    assert_eq!(files.loader.setting, Some(LoaderSetting::AddonPath));
    assert!(files.consent(&InstallOptions::default()).is_err());
    let off = settings::Settings::preset(settings::Preset::Off);
    settings::save_checked(game, &off, &files.settings, false).unwrap();
    fixture.store.uninstall(&|| Ok(())).unwrap();
    assert_eq!(settings::load(game).unwrap(), Some(off));
    assert!(fixture.get(DXGI).is_none());
    assert_eq!(
        fixture.get("ReShade.ini").unwrap(),
        b"[ADDON]\nAddonPath=mods\n"
    );
}

#[test]
fn preinstall_tuning_reinstall_and_stale_settings_preserve_the_last_edit() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    let off = settings::Settings::preset(settings::Preset::Off);
    let empty = settings::inspect(game);
    assert!(empty.reset_supported());
    settings::save(game, &off).unwrap();
    assert_eq!(
        settings::initialize(game, &empty).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    let original = fixture.get(settings::NAME).unwrap();
    for _ in 0..2 {
        let committed = apply_quick_install_commit(
            &fixture.store,
            &QuickInstallOptions::default(),
            Some(pe_reshade_addon()),
            Some(sdr_image()),
            &|| Ok(()),
        )
        .unwrap();
        assert!(!committed.settings_pending);
        fixture.store.uninstall(&|| Ok(())).unwrap();
        assert_eq!(fixture.get(settings::NAME).unwrap(), original);
    }
    let old = settings::inspect(game);
    let one = settings::Settings::preset(settings::Preset::One);
    settings::save(game, &one).unwrap();
    assert_eq!(
        settings::save_checked(game, &off, &old, false).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    assert_eq!(settings::load(game).unwrap(), Some(one));
}

#[test]
fn explicit_reset_quarantines_invalid_and_oversized_settings_and_refuses_unreadable() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    let one = settings::Settings::preset(settings::Preset::One);
    for (bytes, status) in [
        (b"broken".to_vec(), settings::Status::Invalid),
        (vec![42; 4097], settings::Status::Oversized),
    ] {
        fixture.put(settings::NAME, &bytes);
        let probe = settings::inspect(game);
        assert_eq!(probe.status, status);
        assert!(probe.reset_supported());
        assert!(settings::initialize(game, &probe).is_err());
        assert!(settings::save_checked(game, &one, &probe, false).is_err());
        assert_eq!(fixture.get(settings::NAME).unwrap(), bytes);
        settings::save_checked(game, &one, &probe, true).unwrap();
        assert!(fs::read_dir(game).unwrap().flatten().any(|e| e
            .file_name()
            .to_string_lossy()
            .ends_with(".bak")
            && fs::read(e.path()).unwrap() == bytes
            && revision(&e.path(), FILE_LIMIT).unwrap() == probe.revision));
    }
    fs::remove_file(game.join(settings::NAME)).unwrap();
    fs::create_dir(game.join(settings::NAME)).unwrap();
    let unreadable = settings::inspect(game);
    assert_eq!(unreadable.status, settings::Status::Unreadable);
    assert!(!unreadable.reset_supported());
    assert!(settings::save_checked(game, &one, &unreadable, true).is_err());
    assert!(game.join(settings::NAME).is_dir());
}

#[test]
fn oversized_settings_without_a_revision_never_offer_reset() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    let file = File::create_new(game.join(settings::NAME)).unwrap();
    file.set_len(FILE_LIMIT + 1).unwrap();
    drop(file);
    let probe = settings::inspect(game);
    assert_eq!(probe.status, settings::Status::Oversized);
    assert!(probe.revision.is_none());
    assert!(!probe.reset_supported());
    assert_eq!(
        settings::save_checked(game, &probe.displayed(), &probe, true).unwrap_err(),
        "VISUAL_SETTINGS_INVALID"
    );
    assert_eq!(
        fs::metadata(game.join(settings::NAME)).unwrap().len(),
        FILE_LIMIT + 1
    );
    assert_eq!(fs::read_dir(game).unwrap().count(), 1);
}

#[test]
fn settings_publication_keeps_an_active_revision_before_and_after_replacement() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    let one = settings::Settings::preset(settings::Preset::One);
    let off = settings::Settings::preset(settings::Preset::Off);
    let path = game.join(settings::NAME);
    let backup = game.join("fixture.bak");
    let temp = game.join("fixture.tmp");
    settings::save(game, &one).unwrap();
    let old = settings::inspect(game).revision.unwrap();
    fs::write(&temp, serde_json::to_vec_pretty(&off).unwrap()).unwrap();
    let staged = revision(&temp, FILE_LIMIT).unwrap().unwrap();
    // Abrupt stop before the syscall or an existing backup must leave the
    // original visible. In particular no first move may vacate the path.
    fs::write(&backup, b"unrelated").unwrap();
    assert_eq!(
        settings::replace_existing(&path, &temp, &backup, &old, &staged).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    assert_eq!(revision(&path, FILE_LIMIT).unwrap().as_ref(), Some(&old));
    assert_eq!(fs::read(&backup).unwrap(), b"unrelated");
    fs::remove_file(&backup).unwrap();

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let deny_delete = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .unwrap();
        assert!(settings::replace_existing(&path, &temp, &backup, &old, &staged).is_err());
        drop(deny_delete);
        assert_eq!(revision(&path, FILE_LIMIT).unwrap().as_ref(), Some(&old));
        assert_eq!(revision(&temp, FILE_LIMIT).unwrap().as_ref(), Some(&staged));
    }

    settings::replace_existing(&path, &temp, &backup, &old, &staged).unwrap();
    // Model a stop immediately after replacement, before backup disposal.
    assert_eq!(settings::load(game).unwrap(), Some(off));
    assert_eq!(revision(&path, FILE_LIMIT).unwrap(), Some(staged));
    assert_eq!(revision(&backup, FILE_LIMIT).unwrap(), Some(old));
    assert!(!temp.exists());
    settings::save(game, &one).unwrap();
    assert_eq!(settings::load(game).unwrap(), Some(one));
    assert_eq!(fs::read_dir(game).unwrap().count(), 2);
    assert!(backup.is_file());
}

#[test]
fn committed_install_retains_restore_when_settings_or_refresh_fails() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    let game = &store.game;
    // Inject an unreadable settings path before inspection so the final
    // pre-commit guard stays stable while post-commit initialization fails.
    fs::create_dir(game.join(settings::NAME)).unwrap();
    let files = Inventory::read(game).unwrap();
    let plans = vec![simple_plan(DXGI, b"proxy")];
    let receipt = commit_install(store, &files, plans, true, &|| Ok(())).unwrap();
    assert!(receipt.settings_pending && store.receipt().unwrap().settings_pending);
    let id = store.active().unwrap().unwrap().id;
    let partial = committed(receipt.clone(), Ok(json!({"inspection_token":"ready"})));
    assert_eq!(partial["outcome"], "committed_settings_pending");
    let stale = committed(receipt, Err(changed()));
    assert_eq!(stale["outcome"], "committed_inspection_pending");
    assert_eq!(stale["active_backup"], id);
    assert_eq!(stale["inspection_token"], "refresh_required");
    assert_eq!(stale["settings_pending"], true);
    fs::remove_dir(game.join(settings::NAME)).unwrap();
    let done = commit_install(
        store,
        &Inventory::read(game).unwrap(),
        vec![],
        true,
        &|| Ok(()),
    )
    .unwrap();
    assert!(!done.settings_pending);
    assert_eq!(done.active_backup, Some(id));
    store.uninstall(&|| Ok(())).unwrap();
    assert!(fixture.get(DXGI).is_none());
}

#[test]
fn same_hash_arrival_never_grants_ownership_or_uninstall_authority() {
    let fixture = Fixture::new();
    let calls = std::cell::Cell::new(0);
    let arrival = || {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            fixture.put(DXGI, b"same");
        }
        Ok(())
    };
    assert!(fixture
        .store
        .apply(vec![simple_plan(DXGI, b"same")], false, &arrival)
        .is_err());
    assert!(!fixture.store.pending().unwrap());
    assert!(fixture.store.active().unwrap().is_none());
    fixture.store.uninstall(&|| Ok(())).unwrap();
    assert_eq!(fixture.get(DXGI).unwrap(), b"same");

    let plan = Plan {
        name: DXGI.into(),
        expected: revision(&fixture.store.game.join(DXGI), FILE_LIMIT).unwrap(),
        bytes: Some(b"same".to_vec()),
    };
    fixture.store.apply(vec![plan], false, &|| Ok(())).unwrap();
    assert!(fixture.store.active().unwrap().is_none());
}

#[test]
fn quarantined_before_image_and_external_arrival_survive_recovery_conflict() {
    let fixture = Fixture::new();
    fixture.put(DXGI, b"original");
    let game = &fixture.store.game;
    let plan = Plan {
        name: DXGI.into(),
        expected: revision(&game.join(DXGI), FILE_LIMIT).unwrap(),
        bytes: Some(b"incoming".to_vec()),
    };
    let calls = std::cell::Cell::new(0);
    let inject = || {
        calls.set(calls.get() + 1);
        if calls.get() == 3 {
            fixture.put(DXGI, b"external");
        }
        Ok(())
    };
    assert_eq!(
        fixture.store.apply(vec![plan], false, &inject).unwrap_err(),
        "VISUAL_RECOVERY_REQUIRED"
    );
    assert_eq!(fixture.get(DXGI).unwrap(), b"external");
    assert!(fixture.store.pending().unwrap());
    assert!(fs::read_dir(game).unwrap().flatten().any(|f| f
        .file_name()
        .to_string_lossy()
        .ends_with(".old")
        && fs::read(f.path()).unwrap() == b"original"));
    fs::rename(game.join(DXGI), game.join("external.saved")).unwrap();
    fixture.store.recover(&|| Ok(())).unwrap();
    assert_eq!(fixture.get(DXGI).unwrap(), b"original");
    assert_eq!(fixture.get("external.saved").unwrap(), b"external");
}

fn interrupted_install(fixture: &Fixture, cut: u32) {
    let calls = std::cell::Cell::new(0);
    let fail = || {
        calls.set(calls.get() + 1);
        if calls.get() >= cut {
            return Err(invalid(RUNNING));
        }
        Ok(())
    };
    let plans = vec![simple_plan(DXGI, b"proxy"), simple_plan(ADDON, b"addon")];
    assert_eq!(
        fixture.store.apply(plans, false, &fail).unwrap_err(),
        RUNNING
    );
    assert!(fixture.store.pending().unwrap());
}

#[cfg(windows)]
#[test]
fn restart_with_locked_unrelated_addon_allows_partial_recovery_and_bound_retry() {
    use std::os::windows::fs::OpenOptionsExt;
    let fixture = Fixture::new();
    interrupted_install(&fixture, 4);
    let game = fixture.store.game.clone();
    fixture.put("unrelated.addon", b"external");
    let locked = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(game.join("unrelated.addon"))
        .unwrap();
    fs::rename(game.join(ADDON), game.join("displaced.bin")).unwrap();
    fixture.put(ADDON, b"another writer");
    let Fixture {
        store,
        _cleanup: cleanup,
    } = fixture;
    drop(store);
    let reopened = Store::open(game.clone(), &cleanup.0).unwrap();
    let target = test_target(&reopened);
    assert!(Inventory::read(&game).is_err());
    let view = pending_inspection(&reopened, &target, None, false).unwrap();
    assert_eq!(view["recovery_only"], true);
    assert_eq!(view["pending_recovery"], true);
    assert_eq!(
        view["recovery_blocked_files"],
        json!([ADDON, "unrelated.addon"])
    );
    let supplied = view["inspection_token"].as_str();
    let mut different = target.clone();
    different.executable_id = FileId("1".repeat(48));
    assert_eq!(
        recover_checked(&reopened, &different, supplied, &|| Ok(())).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    assert_eq!(
        recover_checked(&reopened, &target, supplied, &|| Err(invalid(RUNNING))).unwrap_err(),
        RUNNING
    );
    assert!(game.join(DXGI).exists());
    assert_eq!(
        recover_checked(&reopened, &target, supplied, &|| Ok(())).unwrap_err(),
        "VISUAL_RECOVERY_REQUIRED"
    );
    assert!(!game.join(DXGI).exists());
    assert_eq!(fs::read(game.join(ADDON)).unwrap(), b"another writer");
    let retry = pending_inspection(&reopened, &target, None, false).unwrap();
    assert_ne!(retry["inspection_token"], view["inspection_token"]);
    assert_eq!(
        recover_checked(&reopened, &target, supplied, &|| Ok(())).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    drop(locked);
    fs::rename(game.join(ADDON), game.join("external.bin")).unwrap();
    fs::rename(game.join("displaced.bin"), game.join(ADDON)).unwrap();
    let receipt = recover_checked(
        &reopened,
        &target,
        retry["inspection_token"].as_str(),
        &|| Ok(()),
    )
    .unwrap();
    assert!(!receipt.pending_recovery);
    assert!(!game.join(ADDON).exists());
    assert_eq!(
        fs::read(game.join("external.bin")).unwrap(),
        b"another writer"
    );
    assert_eq!(fs::read(game.join("unrelated.addon")).unwrap(), b"external");
}

#[test]
fn recovery_limited_inventory_is_not_install_authority_and_does_not_gate_rollback() {
    let fixture = Fixture::new();
    interrupted_install(&fixture, 4);
    let store = &fixture.store;
    let target = test_target(store);
    let full = Inventory::read(&store.game).unwrap();
    let ordinary = token(&target, store, &full).unwrap();
    for i in 0..=transaction::MAX_FILES {
        fixture.put(&format!("extra-{i}.addon"), b"unchanged");
    }
    assert_eq!(
        Inventory::read(&store.game).err().unwrap(),
        "VISUAL_FILE_INVALID"
    );
    let view = pending_inspection(store, &target, None, false).unwrap();
    assert_eq!(view["recovery_only"], true);
    assert_eq!(view["pending_recovery"], true);
    assert!(!view["recovery_blocked_files"]
        .as_array()
        .unwrap()
        .is_empty());
    let binding = view["inspection_token"].as_str();
    assert_eq!(
        verify_token(binding, &ordinary).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    assert_eq!(
        store
            .apply(vec![simple_plan("new.addon", b"no")], false, &|| Ok(()))
            .unwrap_err(),
        "VISUAL_RECOVERY_REQUIRED"
    );
    let receipt = recover_checked(store, &target, binding, &|| Ok(())).unwrap();
    assert!(!receipt.pending_recovery);
    assert!(fixture.get(DXGI).is_none());
    assert!(fixture.get(ADDON).is_none());
    assert_eq!(fixture.get("extra-0.addon").unwrap(), b"unchanged");
}

#[test]
fn recovery_reverses_independent_completed_entries_and_retries_only_conflicts() {
    let fixture = Fixture::new();
    interrupted_install(&fixture, 4);
    fixture.put(ADDON, b"external");
    for _ in 0..2 {
        assert_eq!(
            fixture.store.recover(&|| Ok(())).unwrap_err(),
            "VISUAL_RECOVERY_REQUIRED"
        );
        assert_eq!(fixture.get(ADDON).unwrap(), b"external");
        assert!(fixture.get(DXGI).is_none());
        assert!(fixture.store.pending().unwrap());
        assert_eq!(state_value(&fixture)["pending"]["phases"][0], "Reverted");
    }
    fs::rename(
        fixture.store.game.join(ADDON),
        fixture.store.game.join("review.bin"),
    )
    .unwrap();
    fixture.store.recover(&|| Ok(())).unwrap();
    assert!(!fixture.store.pending().unwrap());
    assert_eq!(fixture.get("review.bin").unwrap(), b"external");
}

#[test]
fn crash_cuts_reopen_journal_and_clean_only_owned_temporary_files() {
    for cut in 2..=4 {
        let fixture = Fixture::new();
        fixture.put(".nioh3-unknown.tmp", b"not ours");
        interrupted_install(&fixture, cut);
        let mut state = state_value(&fixture);
        if cut > 2 {
            // Model crash after the successful move but before Applied persisted.
            state["pending"]["phases"][cut as usize - 3] = json!("Intent");
            put_state(&fixture, &state);
        }
        let Fixture {
            store,
            _cleanup: cleanup,
        } = fixture;
        let game = store.game.clone();
        drop(store);
        let reopened = Store::open(game.clone(), &cleanup.0).unwrap();
        reopened.recover(&|| Ok(())).unwrap();
        reopened.recover(&|| Ok(())).unwrap();
        assert!(!reopened.pending().unwrap());
        assert_eq!(fs::read_dir(&game).unwrap().count(), 1);
        assert_eq!(
            fs::read(game.join(".nioh3-unknown.tmp")).unwrap(),
            b"not ours"
        );
    }
}

#[test]
fn untouched_late_conflict_does_not_strand_an_earlier_upgrade() {
    let fixture = Fixture::new();
    fixture.put(DXGI, b"old");
    fixture.put("late.addon", b"approved");
    let plan = |name: &str, bytes| Plan {
        name: name.into(),
        expected: revision(&fixture.store.game.join(name), FILE_LIMIT).unwrap(),
        bytes,
    };
    let plans = vec![
        plan(DXGI, Some(b"upgrade".to_vec())),
        plan("late.addon", None),
    ];
    let calls = std::cell::Cell::new(0);
    let external = || {
        calls.set(calls.get() + 1);
        if calls.get() == 3 {
            fixture.put("late.addon", b"owner edit");
        }
        Ok(())
    };
    assert_eq!(
        fixture.store.apply(plans, false, &external).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    assert_eq!(fixture.get(DXGI).unwrap(), b"old");
    assert_eq!(fixture.get("late.addon").unwrap(), b"owner edit");
    assert!(!fixture.store.pending().unwrap());
}

#[test]
fn pending_rejects_legacy_unbound_records_cross_target_history_and_duplicate_names() {
    let fixture = Fixture::new();
    interrupted_install(&fixture, 4);
    let state = state_value(&fixture);
    let id = state["pending"]["id"].as_str().unwrap();
    let manifest = fixture
        ._cleanup
        .0
        .join("visual-addon/backups")
        .join(id)
        .join("manifest.json");
    let original = fs::read(&manifest).unwrap();
    for mut corrupt in [
        state.clone(),
        json!({"active_backup": null, "pending": {"id":id,"changes":[]}}),
    ] {
        if corrupt["pending"]["game_dir"].is_string() {
            corrupt["pending"]["game_dir"] = json!("different target");
        }
        put_state(&fixture, &corrupt);
        assert!(fixture.store.recover(&|| Ok(())).is_err());
        assert_eq!(fixture.get(DXGI).unwrap(), b"proxy");
    }
    for field in ["id", "directory", "previous", "entries", "changes", "hash"] {
        let mut value: Value = serde_json::from_slice(&original).unwrap();
        match field {
            "id" => value["id"] = json!("bad"),
            "directory" => value["transaction"]["directory"] = json!("other"),
            "previous" => value["transaction"]["previous"] = json!(id),
            "entries" => value["entries"][1]["name"] = json!("DXGI.DLL"),
            "changes" => value["transaction"]["changes"][1]["name"] = json!("DXGI.DLL"),
            "hash" => value["transaction"]["changes"][0]["after"]["sha256"] = json!("a".repeat(64)),
            _ => unreachable!(),
        }
        let bytes = serde_json::to_vec(&value).unwrap();
        fs::write(&manifest, &bytes).unwrap();
        let mut altered = state.clone();
        altered["pending"]["manifest_sha256"] = json!(digest(&bytes));
        put_state(&fixture, &altered);
        assert!(fixture.store.recover(&|| Ok(())).is_err(), "{field}");
        assert_eq!(fixture.get(ADDON).unwrap(), b"addon");
        assert_eq!(fixture.get(DXGI).unwrap(), b"proxy");
    }
    fs::write(manifest, original).unwrap();
    put_state(&fixture, &state);
    fixture.store.recover(&|| Ok(())).unwrap();
    assert!(fixture.get(DXGI).is_none());
}

#[test]
fn legacy_pending_is_guidance_only_and_never_adopted_on_reopen() {
    let fixture = Fixture::new();
    fixture.put(DXGI, b"unattributed");
    let old = json!({"active_backup":null,"pending":{
        "id":"20261225T120000000-0123456789abcdef0123456789abcdef",
        "changes":[{"name":DXGI,"before":null,"after":null}]
    }});
    put_state(&fixture, &old);
    let path = state_path(&fixture);
    let Fixture {
        store,
        _cleanup: cleanup,
    } = fixture;
    let game = store.game.clone();
    drop(store);
    let reopened = Store::open(game.clone(), &cleanup.0).unwrap();
    let target = test_target(&reopened);
    let view = pending_inspection(&reopened, &target, None, false).unwrap();
    assert_eq!(view["legacy_pending_unbound"], true);
    assert_eq!(view["pending_recovery"], true);
    assert_eq!(view["inspection_token"], "unavailable");
    assert!(!path.with_extension("owner.json").exists());
    assert_eq!(
        recover_checked(&reopened, &target, None, &|| Ok(())).unwrap_err(),
        "VISUAL_RECOVERY_REQUIRED"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap(),
        old
    );
    assert_eq!(fs::read(game.join(DXGI)).unwrap(), b"unattributed");
}

#[test]
fn profile_pointer_keeps_active_restore_bound_and_retires_after_verified_uninstall() {
    let fixture = Fixture::new();
    let Fixture {
        store,
        _cleanup: cleanup,
    } = fixture;
    let game = store.game.clone();
    drop(store);
    let profile = cleanup.0.join("profile");
    let a = cleanup.0.join("a");
    let b = cleanup.0.join("b");
    let first = Store::open_profile(game.clone(), &profile, &a).unwrap();
    let original = first
        .apply(vec![simple_plan(DXGI, b"managed")], false, &|| Ok(()))
        .unwrap();
    drop(first);
    let offline = cleanup.0.join("unavailable");
    fs::rename(&a, &offline).unwrap();
    assert!(Store::open_profile(game.clone(), &profile, &b).is_err());
    assert!(!b.join("visual-addon").exists());
    fs::rename(&offline, &a).unwrap();
    let second = Store::open_profile(game.clone(), &profile, &b).unwrap();
    assert_eq!(
        second.receipt().unwrap().active_backup,
        original.active_backup
    );
    second.uninstall(&|| Ok(())).unwrap();
    assert!(!game.join(DXGI).exists());
    drop(second);
    fs::rename(&a, &offline).unwrap();
    let rebound = Store::open_profile(game.clone(), &profile, &b).unwrap();
    assert!(rebound.active().unwrap().is_none());
    drop(rebound);
    fs::rename(&game, cleanup.0.join("old-game")).unwrap();
    fs::create_dir(&game).unwrap();
    let recreated = Store::open_profile(game.clone(), &profile, &b).unwrap();
    let huge = File::create_new(game.join("oversized.addon")).unwrap();
    huge.set_len(FILE_LIMIT + 1).unwrap();
    drop(huge);
    assert!(recreated
        .apply(vec![simple_plan(DXGI, b"new")], false, &|| Ok(()))
        .is_err());
    assert!(!game.join(DXGI).exists());
    fs::remove_file(game.join("oversized.addon")).unwrap();
    let installed = recreated
        .apply(vec![simple_plan(DXGI, b"new")], false, &|| Ok(()))
        .unwrap();
    assert!(installed.active_backup.is_some());
    drop(recreated);
    let last = Store::open_profile(game.clone(), &profile, &a).unwrap();
    assert_eq!(
        last.receipt().unwrap().active_backup,
        installed.active_backup
    );
    last.uninstall(&|| Ok(())).unwrap();
    assert!(!game.join(DXGI).exists());
}

#[test]
fn interrupted_uninstall_cleanup_must_finish_before_retirement() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    store
        .apply(vec![simple_plan(DXGI, b"owned")], false, &|| Ok(()))
        .unwrap();
    // staging, pending, intent, applied, commit, then cleanup.
    store.fail_state_write.set(Some(5));
    let receipt = store.uninstall(&|| Ok(())).unwrap();
    assert!(receipt.pending_recovery);
    let owner = state_path(&fixture).with_extension("owner.json");
    let ownership = || {
        serde_json::from_slice::<Value>(&fs::read(&owner).unwrap()).unwrap()["ownership"].clone()
    };
    assert_eq!(ownership(), "Bound");
    store.recover(&|| Ok(())).unwrap();
    assert_eq!(ownership(), "Retired");
    assert_eq!(state_value(&fixture)["ownership"], "Retired");
    assert!(!store.pending().unwrap());
}

#[test]
fn strict_record_file_count_and_byte_budgets_precede_mutation() {
    let fixture = Fixture::new();
    let plans = (0..=transaction::MAX_FILES)
        .map(|i| simple_plan(&format!("{i}.addon"), b"source"))
        .collect();
    assert_eq!(
        fixture.store.apply(plans, false, &|| Ok(())).unwrap_err(),
        "VISUAL_FILE_INVALID"
    );
    assert_eq!(fs::read_dir(&fixture.store.game).unwrap().count(), 0);
    let limit = 1024 * 1024;
    assert_eq!(
        transaction::bounded_json(&"a".repeat(limit - 3))
            .unwrap()
            .len(),
        limit - 1
    );
    assert!(transaction::bounded_json(&"a".repeat(limit - 2)).is_err());
    let file = File::create_new(fixture.store.game.join("huge.addon")).unwrap();
    file.set_len(FILE_LIMIT + 1).unwrap();
    drop(file);
    assert!(other_addons(&fixture.store.game).is_err());
    let cap = transaction::MAX_TOTAL;
    assert_eq!(
        transaction::add_size(cap - FILE_LIMIT, FILE_LIMIT).unwrap(),
        cap
    );
    assert!(transaction::add_size(cap - 1, 2).is_err());
    assert!(transaction::add_size(0, FILE_LIMIT + 1).is_err());
}

#[test]
fn missing_managed_component_repairs_from_verified_snapshot_and_keeps_original_baseline() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    fixture.put(ADDON, b"original");
    let plan = Plan {
        name: ADDON.into(),
        expected: revision(&store.game.join(ADDON), FILE_LIMIT).unwrap(),
        bytes: Some(sdr_image()),
    };
    store.apply(vec![plan], false, &|| Ok(())).unwrap();
    fs::remove_file(store.game.join(ADDON)).unwrap();
    let active = store.active().unwrap().unwrap();
    let drift = store.drift(Some(&active)).unwrap();
    assert_eq!(drift.missing, vec![ADDON]);
    let restored = store.repair_bytes(&active, ADDON).unwrap();
    assert_eq!(restored, sdr_image());
    store
        .apply(vec![simple_plan(ADDON, &restored)], false, &|| Ok(()))
        .unwrap();
    store.uninstall(&|| Ok(())).unwrap();
    assert_eq!(fixture.get(ADDON).unwrap(), b"original");
    let plan = Plan {
        name: ADDON.into(),
        expected: revision(&store.game.join(ADDON), FILE_LIMIT).unwrap(),
        bytes: Some(sdr_image()),
    };
    store.apply(vec![plan], false, &|| Ok(())).unwrap();
    fixture.put(ADDON, b"owner changed");
    assert_eq!(
        store
            .drift(store.active().unwrap().as_ref())
            .unwrap()
            .modified,
        vec![ADDON]
    );
    assert!(store.uninstall(&|| Ok(())).is_err());
    fs::remove_file(store.game.join(ADDON)).unwrap();
    store.uninstall(&|| Ok(())).unwrap();
    assert_eq!(fixture.get(ADDON).unwrap(), b"original");
}

#[test]
fn snapshot_corruption_fails_before_restore_moves_any_entry() {
    let fixture = Fixture::new();
    fixture.put(ADDON, b"baseline");
    let store = &fixture.store;
    let old = revision(&store.game.join(ADDON), FILE_LIMIT).unwrap();
    let plans = vec![
        simple_plan(DXGI, b"installed"),
        Plan {
            name: ADDON.into(),
            expected: old,
            bytes: Some(b"current".to_vec()),
        },
    ];
    let id = store
        .apply(plans, false, &|| Ok(()))
        .unwrap()
        .active_backup
        .unwrap();
    fs::write(
        fixture
            ._cleanup
            .0
            .join("visual-addon/backups")
            .join(id)
            .join(ADDON),
        b"bad",
    )
    .unwrap();
    assert_eq!(
        store.uninstall(&|| Ok(())).unwrap_err(),
        "VISUAL_RECOVERY_REQUIRED"
    );
    assert_eq!(fixture.get(DXGI).unwrap(), b"installed");
    assert_eq!(fixture.get(ADDON).unwrap(), b"current");
}

#[test]
fn pe_limits_tables_ordinals_and_mapped_executable_targets() {
    let original = pe_reshade_addon();
    for (offset, value) in [
        (0xc4, 0),
        (0xc4, 17),
        (0xcc, 0x201),
        (0x214, 0),
        (0x218, 8193),
        (0x21c, 0x11ff),
        (0x220, 0x11fe),
        (0x224, 0x11ff),
        (0x270, 1),
        (0x230, 0),
        (0x230, 0x1040),
        (0x230, 0x1200),
        (0x240, 0x11ff),
        (SECTION + 36, 0x4000_0000),
        (RESOURCE + 12, 0x1100),
        (RESOURCE + 20, 0x300),
        (RESOURCE + 16, 0x101),
    ] {
        let mut corrupt = original.clone();
        put32(&mut corrupt, offset, value);
        assert!(!reshade(&corrupt), "offset={offset:#x} value={value:#x}");
    }
    for count in [0, 97, 65535_u16] {
        let mut corrupt = original.clone();
        corrupt[0x46..0x48].copy_from_slice(&count.to_le_bytes());
        assert!(Pe::parse(&corrupt).is_none());
    }
    let mut truncated = sdr_image();
    put32(&mut truncated, 0x264, 0x11fd);
    assert!(!addon(&truncated));
}

#[test]
fn contradictory_partial_and_overlay_diagnostics_require_explicit_review() {
    let partial = pe_with_export_marker_and_version(
        b"ReShadeRegisterAddon",
        &RESHADE_FULL_ADDON_MARKERS[..1],
        None,
    );
    let mut overlay = partial.clone();
    overlay.extend_from_slice(RESHADE_FULL_ADDON_MARKERS[1]);
    let mut both = pe_reshade_addon();
    let marker = RESHADE_LIMITED_MARKERS[0];
    both[0x380..0x380 + marker.len()].copy_from_slice(marker);
    let fixture = Fixture::new();
    for bytes in [partial, overlay, both] {
        let status = DxgiStatus::new(Some(&bytes));
        assert!(matches!(status, DxgiStatus::ReshadeUnknownFlavor { .. }));
        require_dxgi_consent(&status, Some(&digest(&bytes))).unwrap();
        fixture.put(DXGI, &bytes);
        assert_eq!(
            preflight_quick_install(
                &fixture.store.game,
                &QuickInstallOptions::default(),
                &install_source::RESHADE_MANIFEST,
                &install_source::RENODX_MANIFEST
            )
            .unwrap_err(),
            "VISUAL_CONFIRM_DXGI"
        );
    }
    fixture.put(DXGI, &pe_reshade_addon());
    fixture.put(ADDON, &sdr_image());
    assert_eq!(
        preflight_quick_install(
            &fixture.store.game,
            &QuickInstallOptions::default(),
            &install_source::RESHADE_MANIFEST,
            &install_source::RENODX_MANIFEST
        )
        .unwrap_err(),
        "VISUAL_CONFIRM_ADDON"
    );
}

#[test]
fn sfx_rejects_physical_duplicate_names_before_zip_index_consolidation() {
    let dll = pe_reshade_addon();
    for (first, second) in [
        ("ReShade64.dll", "ReShade65.dll"),
        ("other1.bin", "other2.bin"),
    ] {
        let mut entries: Vec<(&str, &[u8])> = vec![(first, &dll), (second, &dll)];
        if first != "ReShade64.dll" {
            entries.push(("ReShade64.dll", &dll));
        }
        let mut sfx = build_synthetic_sfx(b"MZ-header", &entries, b"signature");
        // ZipWriter prevents duplicate names. Rewrite both the local header
        // and central record of the second real member without changing sizes.
        let offsets: Vec<_> = sfx
            .windows(second.len())
            .enumerate()
            .filter_map(|(i, bytes)| (bytes == second.as_bytes()).then_some(i))
            .collect();
        assert_eq!(offsets.len(), 2);
        for at in offsets {
            sfx[at..at + first.len()].copy_from_slice(first.as_bytes());
        }
        let collapsed = zip::ZipArchive::new(std::io::Cursor::new(&sfx)).unwrap();
        assert_eq!(collapsed.len(), entries.len() - 1);
        assert_eq!(
            install_source::extract_reshade64_from_sfx(&sfx, "ReShade64.dll", &digest(&dll))
                .unwrap_err(),
            "VISUAL_DOWNLOAD_INVALID"
        );
    }
}

#[test]
fn process_enumeration_only_accepts_normal_end_even_after_partial_results() {
    assert!(live::finish_enumeration(vec![], 18).unwrap().is_empty());
    assert_eq!(live::finish_enumeration(vec![42], 18).unwrap(), vec![42]);
    for error in [0, 5, 6, 299] {
        for partial in [vec![], vec![42]] {
            assert_eq!(
                live::finish_enumeration(partial, error).unwrap_err(),
                "VISUAL_GAME_STATE_UNKNOWN"
            );
        }
    }
}

#[test]
fn hdr_requires_complete_sdr_coverage_but_any_confirmed_hdr_warns() {
    use hdr::HdrState::{Disabled, Enabled, Unknown};
    let mut coverage = hdr::Coverage::default();
    assert_eq!(coverage.state(), Unknown);
    coverage.record(Some(hdr::hdr_from_v2_mode(1)));
    assert_eq!(coverage.state(), Disabled);
    coverage.record(None);
    assert_eq!(coverage.state(), Unknown);
    assert_eq!(hdr::hdr_from_v2_mode(3), Unknown);
    coverage.record(Some(hdr::hdr_from_v2_mode(3)));
    assert_eq!(coverage.state(), Unknown);
    coverage.record(Some(Enabled));
    assert_eq!(coverage.state(), Enabled);
    assert_eq!(
        (
            coverage.active,
            coverage.queried,
            coverage.indeterminate,
            coverage.hdr
        ),
        (4, 3, 2, 1)
    );
}

#[test]
fn hdr_xml_validates_complete_path_attributes_comments_and_encoding() {
    use hdr::HdrState::{Disabled, Enabled, Unknown};
    let parse = hdr::parse_nioh3_config_hdr;
    assert_eq!(
        parse("\u{feff}<settings><!-- <HDR>OFF</HDR> --><HDR mode='a > b'>ON</HDR ></settings>"),
        Enabled
    );
    assert_eq!(
        parse("<settings><![CDATA[<HDR>ON</HDR>]]><HDR>OFF</HDR></settings>"),
        Disabled
    );
    for malformed in [
        "<settings><!-- <HDR>ON</HDR> --></settings>",
        "<settings><![CDATA[<HDR>ON</HDR>]]></settings>",
        "<settings><HDR><![CDATA[ON]]></HDR></settings>",
        "<settings><HDR>OFF<![CDATA[ON]]></HDR></settings>",
        "<settings><HDR><![CDATA[OFF]]>ON</HDR></settings>",
        "<settings><HDR>ON</HDR>",
        "<settings><HDR>ON</HDR></settings><x/>",
        "<settings><other><HDR>ON</HDR></other></settings>",
        "<settings><HDR/><HDR>ON</HDR></settings>",
        "<settings><HDR a='x' a='y'>ON</HDR></settings>",
        "<settings><HDR mode=bad>ON</HDR></settings>",
        "<settings><HDR>ON</hdr></settings>",
        "<!DOCTYPE settings><settings><HDR>ON</HDR></settings>",
        "<settings><HDR>O&#78;</HDR></settings>",
        "<other><HDR>OFF</HDR></other>",
    ] {
        assert_eq!(parse(malformed), Unknown, "{malformed}");
    }
    let fixture = Fixture::new();
    let path = fixture.store.game.join("config.xml");
    let secondary = fixture.store.game.join("other.xml");
    fs::write(&secondary, "<settings><HDR>OFF</HDR></settings>").unwrap();
    let xml = "<?xml version='1.0' encoding='UTF-16'?><settings><HDR>ON</HDR></settings>";
    let utf16: Vec<u8> = std::iter::once(0xfeff)
        .chain(xml.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(&path, utf16).unwrap();
    let paths = [path.clone(), secondary];
    assert_eq!(hdr::detect_game_hdr_from_paths(&paths).0, Enabled);
    for bytes in [xml.as_bytes(), &vec![0u8; 65537], &[0xff, 0xfe, 0]] {
        fs::write(&path, bytes).unwrap();
        let (status, used) = hdr::detect_game_hdr_from_paths(&paths);
        assert_eq!(status, Unknown);
        assert_eq!(used.unwrap(), path.to_string_lossy().as_ref());
    }
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(hdr::detect_game_hdr_from_paths(&paths).0, Unknown);
}

#[test]
fn standalone_publisher_verifies_build_receipt_and_tag_before_sole_publish() {
    let workflow = include_str!("../../../../../.github/workflows/renodx-addon.yml");
    let (before, publish) = workflow.split_once("- name: Publish standalone").unwrap();
    assert_eq!(before.matches("persist-credentials: false").count(), 2);
    assert!(!before.contains("GH_TOKEN"));
    assert_eq!(workflow.matches("gh release create").count(), 1);
    for check in [
        "steps.upload.outputs.artifact-id",
        "artifact-ids:",
        "needs.addon.outputs.artifact_id",
        "needs.addon.outputs.file_sha256",
        "$hashes[$name]",
        "$manifest.version",
        "$manifest.file",
        "$manifest.sha256",
        "$manifest.upstream_commit",
        "$manifest.studio_settings_version",
        "$manifest.preset_sha256",
    ] {
        assert!(before.contains(check), "{check}");
    }
    let (verify, release) = publish.split_once("gh release create").unwrap();
    assert!(verify.contains("GH_TOKEN") && verify.contains("git ls-remote"));
    assert!(verify.contains("$ref^{}") && verify.contains("$commit -cne $env:BUILD_SHA"));
    for arg in [
        "--verify-tag",
        "--latest=false",
        "dist/renodx-nioh3-sdr.addon64",
        "dist/renodx-nioh3-sdr.addon64.sha256",
        "dist/renodx-addon-manifest.json",
        "dist/LICENSE",
        "dist/THIRD_PARTY_NOTICES.md",
    ] {
        assert!(release.contains(arg), "{arg}");
    }
}

#[test]
fn every_state_write_cut_preserves_atomic_ownership_and_recoverable_files() {
    // staging, two stage identities, pending, two intent/applied pairs, commit, cleanup
    for cut in 0..10 {
        let fixture = Fixture::new();
        let store = &fixture.store;
        store.fail_state_write.set(Some(cut));
        let plans = vec![simple_plan(DXGI, b"proxy"), simple_plan(ADDON, b"addon")];
        let result = store.apply(plans, false, &|| Ok(()));
        assert!(
            store.fail_state_write.get().is_none(),
            "unreached cut {cut}"
        );
        store.recover(&|| Ok(())).unwrap();
        assert!(!store.pending().unwrap());
        assert_eq!(
            store.active().unwrap().is_some(),
            result.is_ok(),
            "cut {cut}"
        );
        if result.is_ok() {
            assert_eq!(fixture.get(DXGI).unwrap(), b"proxy");
            assert_eq!(fixture.get(ADDON).unwrap(), b"addon");
            store.uninstall(&|| Ok(())).unwrap();
        }
        assert_eq!(fs::read_dir(&store.game).unwrap().count(), 0, "cut {cut}");
    }
}

#[test]
fn legacy_active_manifest_still_restores_but_never_adopts_external_replacements() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    let id = "20261225T120000000-0123456789abcdef0123456789abcdef";
    let folder = fixture._cleanup.0.join("visual-addon/backups").join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(DXGI), b"legacy original").unwrap();
    fixture.put(DXGI, b"legacy installed");
    let legacy = json!({
        "game_dir": store.game, "id": id,
        "entries": [{"name":DXGI,
            "before":{"backup":id,"sha256":digest(b"legacy original")},
            "after":{"backup":id,"sha256":digest(b"legacy installed")}}]
    });
    fs::write(
        folder.join("manifest.json"),
        serde_json::to_vec_pretty(&legacy).unwrap(),
    )
    .unwrap();
    put_state(&fixture, &json!({"active_backup":id, "pending":null}));
    store.uninstall(&|| Ok(())).unwrap();
    assert_eq!(fixture.get(DXGI).unwrap(), b"legacy original");
    store
        .apply(vec![simple_plan(ADDON, b"owned")], false, &|| Ok(()))
        .unwrap();
    fs::rename(store.game.join(ADDON), store.game.join("held.bin")).unwrap();
    fixture.put(ADDON, b"owned");
    assert_eq!(
        store.uninstall(&|| Ok(())).unwrap_err(),
        "VISUAL_FILES_CHANGED"
    );
    assert_eq!(fixture.get(ADDON).unwrap(), b"owned");
}

#[test]
fn recovery_rejects_linked_backup_ancestors_before_reversing_any_entry() {
    let fixture = Fixture::new();
    interrupted_install(&fixture, 4);
    let backups = fixture._cleanup.0.join("visual-addon/backups");
    let moved = fixture._cleanup.0.join("alternate");
    fs::rename(&backups, &moved).unwrap();
    #[cfg(windows)]
    {
        if let Err(error) = std::os::windows::fs::symlink_dir(&moved, &backups) {
            assert_eq!(error.raw_os_error(), Some(1314), "unexpected link failure");
            eprintln!("Directory symlink control requires the Windows symbolic link privilege");
            return;
        }
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&moved, &backups).unwrap();
    assert!(fixture.store.recover(&|| Ok(())).is_err());
    assert_eq!(fixture.get(DXGI).unwrap(), b"proxy");
    assert_eq!(fixture.get(ADDON).unwrap(), b"addon");
}

#[test]
fn final_process_check_cannot_publish_ownership_of_a_swapped_file() {
    let fixture = Fixture::new();
    let game = &fixture.store.game;
    let calls = std::cell::Cell::new(0);
    let swap = || {
        calls.set(calls.get() + 1);
        if calls.get() == 3 {
            fs::rename(game.join(DXGI), game.join("installed.bin")).unwrap();
            fixture.put(DXGI, b"same");
        }
        Ok(())
    };
    let err = fixture
        .store
        .apply(vec![simple_plan(DXGI, b"same")], false, &swap)
        .unwrap_err();
    assert_eq!(err, "VISUAL_RECOVERY_REQUIRED");
    assert!(fixture.store.active().unwrap().is_none());
    assert_eq!(fixture.get(DXGI).unwrap(), b"same");
    assert_eq!(fixture.get("installed.bin").unwrap(), b"same");
}

#[test]
fn interrupted_idle_cleanup_discards_only_verified_partial_scratch_without_touching_backup() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    let id = "20261225T120000000-0123456789abcdef0123456789abcdef";
    let incoming = "20261225T120000000-1123456789abcdef0123456789abcdef";
    let backup = fixture
        ._cleanup
        .0
        .join("visual-addon/backups")
        .join(incoming);
    fs::create_dir_all(&backup).unwrap();
    let owned = format!(".nioh3-{id}-0.tmp");
    let external = format!(".nioh3-{id}-1.tmp");
    let unknown = format!(".nioh3-{id}-2.tmp");
    fixture.put(&owned, b"sta");
    fixture.put(&external, b"foreign");
    fixture.put(&unknown, b"sta");
    let record = |name: &str, file: &str| {
        fs::write(backup.join(name), b"staged payload").unwrap();
        let identity = revision(&store.game.join(file), FILE_LIMIT)
            .unwrap()
            .unwrap()
            .id;
        json!({"name":name,"before":null,"after":{
            "backup":incoming,"sha256":digest(b"staged payload"),"identity":identity
        }})
    };
    let stage = json!({
        "id":id,"incoming":incoming,"game_dir":store.game,"directory":store.directory,
        "changes":[record(DXGI, &owned),record(ADDON, &external)]
    });
    put_state(
        &fixture,
        &json!({"active_backup":null,"pending":null,"staging":stage}),
    );
    store.fail_state_write.set(Some(0));
    assert!(store.recover(&|| Ok(())).is_err());
    assert_eq!(fixture.get(&owned).unwrap(), b"sta");
    assert_eq!(state_value(&fixture)["staging"], stage);
    store.recover(&|| Ok(())).unwrap();
    assert!(!store.pending().unwrap());
    assert!(fixture.get(&owned).is_none());
    assert_eq!(fixture.get(&external).unwrap(), b"foreign");
    assert_eq!(fixture.get(&unknown).unwrap(), b"sta");
    assert_eq!(fs::read(backup.join(DXGI)).unwrap(), b"staged payload");
    assert_eq!(fs::read(backup.join(ADDON)).unwrap(), b"staged payload");
}

#[test]
fn interrupted_staging_cleans_only_recorded_identities_not_matching_names() {
    let fixture = Fixture::new();
    let id = "20261225T120000000-0123456789abcdef0123456789abcdef";
    let incoming = "20261225T120000000-1123456789abcdef0123456789abcdef";
    let owned = format!(".nioh3-{id}-0.tmp");
    let external = format!(".nioh3-{id}-1.tmp");
    fixture.put(&owned, b"staged");
    fixture.put(&external, b"staged");
    let identity = revision(&fixture.store.game.join(&owned), FILE_LIMIT)
        .unwrap()
        .unwrap()
        .id;
    let record = |name| {
        json!({"name": name, "before":null, "after":{
            "backup":incoming, "sha256":digest(b"staged"), "identity":identity
        }})
    };
    put_state(
        &fixture,
        &json!({
            "active_backup":null, "pending":null, "staging":{
                "id":id,"incoming":incoming,"game_dir":fixture.store.game,"directory":fixture.store.directory,
                "changes":[record(DXGI),record(ADDON)]
            }
        }),
    );
    fixture.store.recover(&|| Ok(())).unwrap();
    assert!(fixture.get(&owned).is_none());
    assert_eq!(fixture.get(&external).unwrap(), b"staged");
    assert!(!fixture.store.pending().unwrap());
}

#[test]
fn quick_install_creates_reshade_tutorial_skip_only_when_absent_and_uninstall_preserves_it() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    let game = &store.game;
    let allow = || Ok(());
    let reshade = pe_reshade_addon();
    let addon = pe_with_addon_strings(
        b"RenoDX for Nioh 3 SDR",
        b"Nioh 3 Studio native SDR controls",
    );
    let ini = game.join("ReShade.ini");
    assert!(!ini.exists());

    // First quick install creates ReShade.ini with TutorialProgress=4.
    let files = Inventory::read(game).unwrap();
    let plans = plan_install(
        game,
        &InstallOptions::default(),
        Some(reshade.clone()),
        Some(addon.clone()),
    )
    .unwrap();
    commit_install(store, &files, plans, true, &allow).unwrap();
    assert_eq!(
        fixture.get("ReShade.ini").unwrap(),
        b"[OVERLAY]\r\nTutorialProgress=4\r\n"
    );
    let after = Inventory::read(game).unwrap();
    assert_eq!(after.loader.conflict, None);

    // Uninstall leaves ReShade.ini untouched (user-managed).
    store.uninstall(&allow).unwrap();
    assert_eq!(
        fixture.get("ReShade.ini").unwrap(),
        b"[OVERLAY]\r\nTutorialProgress=4\r\n"
    );

    // Existing ReShade.ini is preserved verbatim on subsequent quick installs.
    let custom = b"[OVERLAY]\r\nTutorialProgress=2\r\nShowFPS=1\r\n";
    fixture.put("ReShade.ini", custom);
    let files2 = Inventory::read(game).unwrap();
    let plans2 =
        plan_install(game, &InstallOptions::default(), Some(reshade), Some(addon)).unwrap();
    commit_install(store, &files2, plans2, true, &allow).unwrap();
    assert_eq!(fixture.get("ReShade.ini").unwrap(), custom);
}
