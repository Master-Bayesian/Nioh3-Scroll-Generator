//! Offline regression fixtures for Steam 27377563.
use super::{count::*, inventory::*, live_fakes::*, native_abi::*, trampoline::*};
use crate::{pc30001 as pc, profile::*, FileVersion, RuntimeError};
use serde_json::json;
const DOCUMENT: &str = include_str!("../../../../data/game_versions/pc_v3_00_01.json");
fn profile() -> Result<NativeRuntimeProfile, RuntimeError> {
    NativeRuntimeProfile::from_research_profile_json(DOCUMENT)
}

#[test]
fn exact_version_and_scoped_profiles() -> Result<(), RuntimeError> {
    let v = FileVersion::new(3, 0, 1, 0);
    assert_eq!(supported_display_version(v), Some("3.00.01"));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/game_versions");
    assert!(profile_for_game_version(v, &dir).is_err());
    for purpose in [
        ProfilePurpose::LiveAdd,
        ProfilePurpose::TemporaryOverride,
        ProfilePurpose::NativeOracle,
    ] {
        let p = profile_for_game_version_for(v, &dir, purpose)?;
        assert_eq!(p.canonicalize.rva, 0x236E394);
        assert_eq!(
            p.descriptor_complete.signature,
            [0x48, 0x8B, 0x54, 0x24, 0x60]
        );
        assert_eq!(p.playthrough_selector_pointer_rva, 0x4EB3D40);
    }
    assert!(live_add_binding_for_game_version((3, 0, 1, 1)).is_none());
    assert_eq!(
        live_add_binding_for_game_version((3, 0, 1, 0)),
        Some((&PC_V30001_LIVE_ADD, pc::DISPLAY))
    );
    Ok(())
}

#[test]
fn pinned_signatures_ranges_and_inline_constant() -> Result<(), Box<dyn std::error::Error>> {
    let doc: serde_json::Value = serde_json::from_str(DOCUMENT)?;
    let text = doc["text_sites"].as_object().ok_or("text sites")?;
    assert_eq!(text.len(), 22);
    for site in text.values() {
        assert_eq!(
            site["captured_signature"]
                .as_str()
                .ok_or("signature")?
                .split_whitespace()
                .count(),
            site["signature_size"].as_u64().ok_or("size")? as usize
        );
    }
    assert_eq!(
        doc["text_sites"]["per_effect_finalizer"]["range_size"],
        0x7EE
    );
    assert_eq!(doc["rdata_sites"]["forty_six"]["rva"], json!(null));
    for path in [
        "/text_sites/lcg/rva",
        "/text_sites/assemble_scroll/captured_signature",
        "/text_sites/completion_loop/range_size",
        "/rdata_sites/forty_six/rva",
        "/rdata_sites/twenty/rva",
        "/data_sites/mode_pointer/rva",
        "/provenance/executable_sha256",
    ] {
        let mut bad = doc.clone();
        *bad.pointer_mut(path).ok_or("pointer")? = json!("0x1");
        assert!(NativeRuntimeProfile::from_research_profile_json(&bad.to_string()).is_err());
    }
    Ok(())
}

#[test]
fn capacity_getter_matches_both_registers_and_replays_rbx() -> Result<(), RuntimeError> {
    let code = build_pc30001_challenge_trampoline(0x12345678, 2, 7, 0x1234, 0x5678)?;
    assert_eq!(hex(&code),"9c80f902751c81fa7856341275145048b87856000000000000f048ff00589db007c39d48895c2418ff25000000003412000000000000");
    Ok(())
}

#[test]
fn selector_session_installs_and_restores() -> Result<(), RuntimeError> {
    use super::{ChallengeOverrideProfile, FakeMemoryFactory, OverrideSession, FAKE_MODULE_BASE};
    let factory = FakeMemoryFactory::new();
    let state = factory.state.clone();
    let site = FAKE_MODULE_BASE + pc::CAPACITY_GETTER;
    state.borrow_mut().seed(site, &pc::CAPACITY_SIGNATURE);
    let input = ChallengeOverrideProfile {
        seed: 7,
        capacity: 5,
    };
    assert!(OverrideSession::challenge(input, 4242, profile()?, FakeMemoryFactory::new()).is_err());
    let mut session =
        OverrideSession::challenge_with_selector(input, 1, 4242, profile()?, factory)?;
    session.start()?;
    assert_eq!(session.hook_address(), site);
    assert_eq!(
        state.borrow().bytes(session.allocation(), 4),
        [0x9C, 0x80, 0xF9, 1]
    );
    session.stop()?;
    assert_eq!(state.borrow().bytes(site, 5), pc::CAPACITY_SIGNATURE);
    Ok(())
}

#[test]
fn source_role_is_distinct_from_rule_and_output_offsets() -> Result<(), RuntimeError> {
    let mut row = [0u8; 0x20];
    row[4] = 8;
    row[0x15] = 3;
    row[0x1A] = 6;
    let group = EnemyGroup::from_source(&row, pc::DISPLAY)?;
    assert_eq!(
        group,
        EnemyGroup {
            lookup_key: 8,
            role: 3
        }
    );
    assert_eq!(
        EnemyGroup::from_source(&row, CANDIDATE_DISPLAY_VERSION)?.role,
        6
    );
    let code = build_override_trampoline(
        &OverrideProfile {
            seed: 8,
            enemy_groups: vec![group],
            special_rule_keys: Some([1, 2, 3]),
            terrain_value: None,
        },
        123,
        None,
        &profile()?.descriptor_complete.signature,
    )?;
    assert!(hex(&code).contains("41c7400803000000"));
    assert!(hex(&code).contains("66c7451a0200"));
    Ok(())
}

#[test]
fn compact_and_context_fields_move_together() -> Result<(), RuntimeError> {
    let mut record = assembly_record(0xE604, 11, 4);
    record[0x0F] = 1;
    let desc = super::descriptor::assembly_descriptor_for(&record, false, pc::DISPLAY)?;
    assert_eq!(&desc[0x21..0x24], &[1, 0, 1]);
    let chain = PlaythroughChainRvas::from_profile(&profile()?)?;
    let wrapper = hex(&build_explicit_playthrough_seed_range_wrapper(
        1, 2, 0, 7, 1, 1, 3, 0, &chain,
    )?);
    for bytes in [
        "88842483000000",
        "0f11442448",
        "44887c2444",
        "89442458c644245c01",
        "c74424400000803f",
    ] {
        assert!(wrapper.contains(bytes));
    }
    Ok(())
}

#[test]
fn equipment_conversion_and_win64_insertion() -> Result<(), RuntimeError> {
    let abi = EquipmentAbi::Pc30001;
    let layout = abi.layout();
    assert_eq!(
        (
            pc::EQUIPMENT_LEVEL_CAP,
            layout.capacity,
            layout.serial_index_offset
        ),
        (200, 2500, 0x23B4E8)
    );
    let prefix = equipment_generation_prefix_for(abi, 0x1000, 0, 7, 4, 16);
    let code = hex(&prefix);
    assert_eq!(code.matches("48b81889340000000000ffd0").count(), 7);
    assert!(code.contains("49c742080000000041c742100000000041c742140000000041c7421800000000"));
    assert!(!code.contains("41c7421803000000"));
    assert!(code.contains("48b8808a340000000000ffd0"));
    assert!(code.ends_with("4533c948b88822200000000000ffd0"));
    let shim = build_dispatch_code(
        0x1000,
        0x2000,
        &layout.dispatch_signature,
        Some(layout.builder_rva),
        0x1600,
        Some(0x1400),
        Some(InsertionArgs {
            serial: 1,
            data: 2,
            manager: 3,
            function_address: layout.insertion_rva,
            serial_counter_offset: 8,
        }),
        false,
    )?;
    assert!(hex(&shim).contains("c74424200000000048b80422580000000000ffd0"));
    assert_eq!(layout.insertion_rva + pc::FIFTH_ARGUMENT_SITE, 0x582D4A);
    assert_eq!(pc::FIFTH_ARGUMENT_COMPARE, [0x38, 0x9D, 0x80, 1, 0, 0]);
    assert_eq!(EquipmentAbi::for_game_version((3, 0, 1, 0)), Some(abi));
    assert_eq!(EquipmentAbi::for_game_version((3, 0, 1, 1)), None);
    Ok(())
}

#[test]
fn count_edit_uses_exact_scroll_slot_and_rejects_stale_capture() -> Result<(), RuntimeError> {
    let fixture =
        InventoryFixture::new_for_layout(PC_V30001_INVENTORY_LAYOUT, &[(9, 0x1234, 11)], 0x1235, 7);
    let layout =
        count_layout_for_game_version((3, 0, 1, 0)).ok_or(RuntimeError::CountInstanceChanged)?;
    let mut adapter = WindowsCountMemory::new(
        FIXTURE_PID,
        fixture.base,
        layout,
        FixtureProcesses::new(&fixture),
    )
    .with_expected_creation(FIXTURE_CREATION);
    let before = adapter.capture(0x1234)?;
    assert_eq!(before.address, fixture.data()? + 0x224A60 + 9 * 0xE8);
    assert_eq!(adapter.write(&before, 5)?[0x33], 5);
    assert!(adapter.write(&before, 6).is_err());
    Ok(())
}

/// A compact, byte-addressable fixture with non-overlapping map headers,
/// separate node allocations and real FNV bucket collisions.
struct Snapshot(Vec<u8>);
impl InventoryProcess for Snapshot {
    fn pid(&self) -> u32 {
        FIXTURE_PID
    }
    fn module_base(&self) -> u64 {
        0
    }
    fn creation_time(&mut self) -> Result<String, RuntimeError> {
        Ok(FIXTURE_CREATION.to_string())
    }
    fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
        self.0
            .get(address as usize..address as usize + size)
            .map(<[u8]>::to_vec)
            .ok_or(RuntimeError::RegionNotReadable { address, size })
    }
}
impl Snapshot {
    fn word(&mut self, address: usize, value: u64) {
        self.0[address..address + 8].copy_from_slice(&value.to_le_bytes());
    }
    fn populate(
        &mut self,
        kind: pc::Container,
        layout: LiveAddLayout,
        n: usize,
        head: usize,
        sentinels: &[u64],
    ) {
        let (offset, stride, slots) = kind.layout();
        let start = 0x1000 + offset as usize;
        self.word(start + stride * slots, slots as u64);
        let header = 0x1000 + layout.serial_index_offset as usize;
        let buckets = head + 0x100;
        let mut keys = Vec::new();
        for slot in 0..n {
            let serial = 11300000 + slot as u64;
            self.word(start + slot * stride, 7);
            self.word(start + slot * stride + 0x28, serial);
            keys.push((serial, slot));
        }
        keys.extend(sentinels.iter().map(|&key| (key, slots - 1)));
        keys.sort_by_key(|(key, _)| fnv(*key) & 1023);
        self.word(header + 8, head as u64);
        self.word(header + 16, keys.len() as u64);
        self.word(header + 24, buckets as u64);
        self.word(header + 0x30, 1023);
        self.word(header + 0x38, 1024);
        let mut prev = head;
        let mut last_bucket = None;
        for (i, (key, slot)) in keys.into_iter().enumerate() {
            let node = head + 0x5000 + i * 0x20;
            self.word(prev, node as u64);
            self.word(node + 8, prev as u64);
            self.word(node + 16, key);
            self.word(node + 24, slot as u64);
            let bucket = buckets + (fnv(key) & 1023) as usize * 16;
            if last_bucket != Some(bucket) {
                self.word(bucket, node as u64);
            }
            self.word(bucket + 8, node as u64);
            last_bucket = Some(bucket);
            prev = node;
        }
        self.word(prev, head as u64);
        self.word(head + 8, prev as u64);
    }
}

#[test]
fn equipment_index_mismatch_rereads_without_dispatch() {
    struct Changing {
        fixture: Snapshot,
        reads: usize,
        headers: usize,
        mode: u8,
    }
    impl InventoryProcess for Changing {
        fn pid(&self) -> u32 {
            FIXTURE_PID
        }
        fn module_base(&self) -> u64 {
            0
        }
        fn creation_time(&mut self) -> Result<String, RuntimeError> {
            self.fixture.creation_time()
        }
        fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            if address == 0x1010 {
                self.reads += 1;
                if self.reads == 2 {
                    match self.mode {
                        1 => self.fixture.word(0x1010 + 0x28, 99),
                        2 => return Err(RuntimeError::RegionNotReadable { address, size }),
                        _ => {}
                    }
                }
            }
            if address == 0x1000 + pc::EQUIPMENT_INDEX {
                self.headers += 1;
                if self.headers == 3 {
                    match self.mode {
                        3 => self.fixture.word(0x255018, 0),
                        4 => return Err(RuntimeError::RegionNotReadable { address, size }),
                        _ => {}
                    }
                }
            }
            self.fixture.read(address, size)
        }
    }
    for mode in 0..5 {
        let mut fixture = Snapshot(vec![0; 0x290000]);
        fixture.populate(
            pc::Container::Equipment,
            PC_V30001_EQUIPMENT_ADD,
            1,
            0x250000,
            &[],
        );
        fixture.word(0x255018, 1);
        let mut memory = Changing {
            fixture,
            mode,
            reads: 0,
            headers: 0,
        };
        let mut dispatched = false;
        let result = super::inventory::capture_index_with_context(
            &mut memory,
            0x1000,
            SerialMap::Equipment,
            Some(super::inventory::IndexContext {
                build: pc::Pc3Build::V30002,
                operation_id: "test-01",
                phase: "prepare",
                attempt: 1,
            }),
        )
        .map(|_| dispatched = true);
        assert!(
            matches!(result,Err(RuntimeError::InventoryInvalid{detail}) if detail=="Serial does not match indexed slot")
        );
        assert!(!dispatched);
        assert_eq!(memory.reads, 2);
        assert!(memory.headers >= 3);
    }
}

#[test]
fn closed_sample_dual_index_walk_rechecks_reserved_buckets() -> Result<(), RuntimeError> {
    let mut snapshot = Snapshot(vec![0; 0x290000]);
    snapshot.populate(
        pc::Container::Equipment,
        PC_V30001_EQUIPMENT_ADD,
        607,
        0x250000,
        &[u64::MAX],
    );
    snapshot.populate(
        pc::Container::ScrollMain,
        PC_V30001_LIVE_ADD,
        24,
        0x270000,
        &[0, u64::MAX],
    );
    for (map, header, head, all, occupied) in [
        (SerialMap::Equipment, 0x23B4E8, 0x250000, 608, 607),
        (SerialMap::Scroll, 0x23B5E8, 0x270000, 26, 24),
    ] {
        assert_eq!(inspect_index(&mut snapshot, 0x1000 + header)?.0, all);
        assert_eq!(
            capture_pc30001_index(&mut snapshot, 0x1000, map)?.0,
            occupied
        );
        let bucket = head + 0x100 + (fnv(u64::MAX) & 1023) as usize * 16;
        snapshot.word(bucket + 8, head as u64);
        assert!(capture_pc30001_index(&mut snapshot, 0x1000, map).is_err());
    }
    Ok(())
}

#[test]
fn final_scroll_admission_is_version_bound() -> Result<(), Box<dyn std::error::Error>> {
    use super::{
        catalog::DomainCatalogPolicy,
        live_add::{CandidateEffect, CandidateStage, InstallationCandidate, LiveAddApplication},
        native_executor::NativeLiveAddExecutor,
        native_fakes::FakeLiveAddTransport,
    };
    let root = std::env::temp_dir().join(format!("pc3-admission-{}", std::process::id()));
    let refusal = "四、五周目候选仅供研究预览，禁止通过生成候选安装写入存档。";
    for (version, layout) in [
        ("2.01", PC_V201_LIVE_ADD),
        ("2.02", PC_V202_LIVE_ADD_CANDIDATE),
        (pc::DISPLAY, PC_V30001_LIVE_ADD),
    ] {
        let mut batch = Vec::new();
        let save = root.join("76561198000000123/SAVEDATA00/SAVEDATA.BIN");
        let transport = if version == pc::DISPLAY {
            let fixture = InventoryFixture::new_for_layout(
                PC_V30001_INVENTORY_LAYOUT,
                &[(4, 0x1234, 0xF00D)],
                0x3345,
                11,
            );
            std::fs::create_dir_all(save.parent().ok_or("fixture path")?)?;
            std::fs::write(&save, decrypted_save(&fixture)?)?;
            FakeLiveAddTransport::with_layout_faults(
                &root,
                fixture,
                layout,
                Some(pc::SHA256),
                Default::default(),
            )?
        } else {
            FakeLiveAddTransport::new(&root, InventoryFixture::new(&[], 1, 1))?
        };
        let mut app = LiveAddApplication::new(
            &root,
            "digest",
            Box::new(NativeLiveAddExecutor::new(transport, layout, version)),
            Box::new(FakeSaveBackup::new(&root)),
            Box::new(DomainCatalogPolicy::new()),
        )?;
        for (ng, kind) in [(4, 0xdd82), (5, 0xd523)] {
            let seed = if ng == 5 { 0x3000_002a } else { 42 };
            let mut record = assembly_record(kind, seed, ng);
            record[15] = 2;
            let mut payload = candidate_payload(
                "digest",
                seed,
                ng,
                &record,
                Some(&record),
                CandidateStage::FinalRecord,
            )?;
            let mut candidate = InstallationCandidate::from_payload(&payload, "digest")?;
            candidate.playthrough = Some(ng.into());
            candidate.effects.push(CandidateEffect {
                slot: 1,
                effect_id: 2,
                value: u32::MAX,
                metadata: 0,
                prefix: 3,
                tail_0: 0,
                tail_1: 0,
            });
            payload["playthrough"] = json!(ng);
            payload["effects"] = json!([{"slot":1,"effect_id":2,"value":-1,"metadata":0,"prefix":3,"tail_0":0,"tail_1":0}]);
            payload["candidate_id"] = json!(candidate.identity()?);
            assert_eq!(candidate.record_blocker()?, Some(refusal));
            if version == pc::DISPLAY {
                let (parsed, _) = app.validate_candidate(&payload)?;
                assert_eq!(parsed.effects[0].value, u32::MAX);
                batch.push(payload.clone());
                for invalid in [-4294967297_i64, 8589934591] {
                    payload["effects"][0]["value"] = json!(invalid);
                    assert!(app.validate_candidate(&payload).is_err());
                }
            } else {
                assert!(
                    matches!(app.validate_candidate(&payload), Err(RuntimeError::CandidateRejected{detail}) if detail==refusal)
                );
            }
        }
        if version == pc::DISPLAY {
            let plan = super::LiveAddBatch::prepare(&mut app, &batch, &save)?;
            let result = super::LiveAddBatch::execute(
                &mut app,
                plan["batch_id"].as_str().ok_or("batch")?,
                plan["plan_digest"].as_str().ok_or("digest")?,
                &mut || false,
                &mut |_| {},
            )?;
            assert_eq!(result["verified_count"], 2, "{result}");
            assert_eq!(result["state"], "complete");
        }
    }
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn assembly_versions_enforce_scroll_kind_and_mode_bits() -> Result<(), RuntimeError> {
    use super::descriptor::{assembly_descriptor_for, assembly_record_in_context_for_display};
    for kind in [0xdd82, 0xd523] {
        let mut record = assembly_record(kind, 42, 4);
        for legacy in [PRODUCT_DISPLAY_VERSION, CANDIDATE_DISPLAY_VERSION] {
            assert!(
                matches!(assembly_descriptor_for(&record,false,legacy),Err(RuntimeError::CandidateRejected{detail}) if detail=="Live assembly requires a seeded nonstackable NG1-NG3 scroll")
            );
        }
        record[15] = 2;
        for ctx in [json!({}), json!({"builder_ambient_identity":"123"})] {
            let built = assembly_record_in_context_for_display(&record, &ctx, pc::DISPLAY)?;
            assert_eq!(assembly_descriptor_for(&built, true, pc::DISPLAY)?[0x23], 2);
        }
        record[6] = 200;
        assert!(assembly_descriptor_for(&record, false, pc::DISPLAY).is_ok());
        assert!(assembly_descriptor_for(&record[..20], false, pc::DISPLAY).is_err());
        for (offset, value) in [(0x20, 0), (0x1a, 0), (0x30, 2), (0x0f, 3), (6, 201), (7, 1)] {
            let mut bad = record.clone();
            bad[offset] = value;
            assert!(assembly_descriptor_for(&bad, false, pc::DISPLAY).is_err());
        }
        record[0x23] = 0x30;
        assert_eq!(
            assembly_descriptor_for(&record, false, pc::DISPLAY).is_ok(),
            kind == 0xd523
        );
    }
    Ok(())
}

const V30002_DOCUMENT: &str = include_str!("../../../../data/game_versions/pc_v3_00_02.json");
const V30101_DOCUMENT: &str = include_str!("../../../../data/game_versions/pc_v3_01_01.json");

#[test]
fn v30002_profile_bindings_and_layouts_resolve_cleanly() -> Result<(), Box<dyn std::error::Error>> {
    let v = FileVersion::new(3, 0, 2, 0);
    assert_eq!(supported_display_version(v), Some("3.00.02"));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/game_versions");
    assert!(profile_for_game_version(v, &dir).is_err());
    for purpose in [
        ProfilePurpose::LiveAdd,
        ProfilePurpose::TemporaryOverride,
        ProfilePurpose::NativeOracle,
    ] {
        let p = profile_for_game_version_for(v, &dir, purpose)?;
        assert_eq!(p.canonicalize.rva, 0x236F8C0);
        assert_eq!(
            p.descriptor_complete.signature,
            [0x48, 0x8B, 0x54, 0x24, 0x60]
        );
        assert_eq!(p.playthrough_selector_pointer_rva, 0x4EB4D40);
    }
    let mut bad_doc: serde_json::Value = serde_json::from_str(V30002_DOCUMENT)?;
    *bad_doc
        .pointer_mut("/text_sites/lcg/rva")
        .ok_or("pointer")? = json!("0x1");
    assert!(NativeRuntimeProfile::from_research_profile_json(&bad_doc.to_string()).is_err());

    assert_eq!(
        live_add_binding_for_game_version((3, 0, 2, 0)),
        Some((&PC_V30002_LIVE_ADD, pc::V30002_DISPLAY))
    );
    assert_eq!(
        EquipmentAbi::for_game_version((3, 0, 2, 0)),
        Some(EquipmentAbi::Pc30002)
    );
    assert_eq!(
        count_layout_for_game_version((3, 0, 2, 0)),
        Some(PC_V30002_COUNT_LAYOUT)
    );
    assert_eq!(
        super::session::challenge_capacity_rva(pc::V30002_DISPLAY),
        Some(pc::V30002_CAPACITY_GETTER)
    );
    assert!(builder_identity_for(&PC_V30002_LIVE_ADD).is_some());

    let fixture =
        InventoryFixture::new_for_layout(PC_V30002_INVENTORY_LAYOUT, &[(9, 0x1234, 11)], 0x1235, 7);
    let mut adapter = WindowsCountMemory::new(
        FIXTURE_PID,
        fixture.base,
        PC_V30002_COUNT_LAYOUT,
        FixtureProcesses::new(&fixture),
    )
    .with_expected_creation(FIXTURE_CREATION);
    let before = adapter.capture(0x1234)?;
    assert_eq!(before.address, fixture.data()? + 0x224A60 + 9 * 0xE8);
    assert_eq!(adapter.write(&before, 5)?[0x33], 5);

    let mut row = [0u8; 0x20];
    row[4] = 8;
    row[0x15] = 3;
    assert_eq!(EnemyGroup::from_source(&row, pc::V30002_DISPLAY)?.role, 3);

    let parsed = NativeRuntimeProfile::from_research_profile_json(V30002_DOCUMENT)?;
    let chain = PlaythroughChainRvas::from_profile(&parsed)?;
    let wrapper = build_explicit_playthrough_seed_range_wrapper(1, 2, 0, 7, 1, 1, 3, 0, &chain)?;
    assert!(hex(&wrapper).contains("88842483000000"));
    Ok(())
}

#[test]
fn v30101_profile_bindings_and_layouts_resolve_cleanly() -> Result<(), Box<dyn std::error::Error>> {
    let v = FileVersion::new(3, 1, 1, 0);
    assert_eq!(supported_display_version(v), Some("3.01.01"));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/game_versions");
    assert!(profile_for_game_version(v, &dir).is_err());
    for purpose in [
        ProfilePurpose::LiveAdd,
        ProfilePurpose::TemporaryOverride,
        ProfilePurpose::NativeOracle,
    ] {
        let p = profile_for_game_version_for(v, &dir, purpose)?;
        assert_eq!(p.canonicalize.rva, 0x2373484);
        assert_eq!(
            p.descriptor_complete.signature,
            [0x48, 0x8B, 0x54, 0x24, 0x60]
        );
        assert_eq!(p.playthrough_selector_pointer_rva, 0x4EB9D50);
    }
    let doc: serde_json::Value = serde_json::from_str(V30101_DOCUMENT)?;
    assert_eq!(doc["text_sites"]["generate_effects"]["range_size"], 0xEC6);
    assert_eq!(doc["rdata_sites"]["forty_six"]["rva"], json!(null));
    let mut bad_doc = doc.clone();
    *bad_doc
        .pointer_mut("/text_sites/lcg/rva")
        .ok_or("pointer")? = json!("0x1");
    assert!(NativeRuntimeProfile::from_research_profile_json(&bad_doc.to_string()).is_err());

    assert_eq!(pc::Pc3Build::V30001.menu_parent_vt_128(), 0x325140);
    assert_eq!(pc::Pc3Build::V30002.menu_parent_vt_128(), 0x325140);
    assert_eq!(pc::Pc3Build::V30101.menu_parent_vt_128(), 0x3251E0);

    assert_eq!(
        live_add_binding_for_game_version((3, 1, 1, 0)),
        Some((&PC_V30101_LIVE_ADD, pc::V30101_DISPLAY))
    );
    assert_eq!(
        EquipmentAbi::for_game_version((3, 1, 1, 0)),
        Some(EquipmentAbi::Pc30101)
    );
    assert_eq!(
        count_layout_for_game_version((3, 1, 1, 0)),
        Some(PC_V30101_COUNT_LAYOUT)
    );
    assert_eq!(
        super::session::challenge_capacity_rva(pc::V30101_DISPLAY),
        Some(pc::V30101_CAPACITY_GETTER)
    );
    assert!(builder_identity_for(&PC_V30101_LIVE_ADD).is_some());

    let prefix = equipment_generation_prefix_for(EquipmentAbi::Pc30101, 0x1000, 0, 7, 4, 16);
    let prefix_hex = hex(&prefix);
    assert_eq!(prefix_hex.matches("48b8a889340000000000ffd0").count(), 7);
    assert!(prefix_hex.contains("48b8108b340000000000ffd0"));
    assert!(prefix_hex.ends_with("4533c948b88822200000000000ffd0"));

    let fixture =
        InventoryFixture::new_for_layout(PC_V30101_INVENTORY_LAYOUT, &[(9, 0x1234, 11)], 0x1235, 7);
    let mut adapter = WindowsCountMemory::new(
        FIXTURE_PID,
        fixture.base,
        PC_V30101_COUNT_LAYOUT,
        FixtureProcesses::new(&fixture),
    )
    .with_expected_creation(FIXTURE_CREATION);
    let before = adapter.capture(0x1234)?;
    assert_eq!(before.address, fixture.data()? + 0x224A60 + 9 * 0xE8);
    assert_eq!(adapter.write(&before, 5)?[0x33], 5);

    let mut row = [0u8; 0x20];
    row[4] = 8;
    row[0x15] = 3;
    assert_eq!(EnemyGroup::from_source(&row, pc::V30101_DISPLAY)?.role, 3);

    let parsed = NativeRuntimeProfile::from_research_profile_json(V30101_DOCUMENT)?;
    let chain = PlaythroughChainRvas::from_profile(&parsed)?;
    let wrapper = build_explicit_playthrough_seed_range_wrapper(1, 2, 0, 7, 1, 1, 3, 0, &chain)?;
    assert!(hex(&wrapper).contains("88842483000000"));
    Ok(())
}

#[test]
fn pc3_assembly_clears_template_residue_and_rejects_single_faults() -> Result<(), RuntimeError> {
    use super::descriptor::{
        assembly_descriptor_for, assembly_record_in_context_for_display,
        new_assembly_record_for_ambient_for_display, new_assembly_record_for_display,
        verify_assembly_preview, BUILDER_AMBIENT_IDENTITY_FIELD, BUILDER_OWN_IDENTITY_FLAG,
    };

    let own_account: u64 = 0x0110_0001_2233_4455;
    let mut r5 = assembly_record(0xd523, 0x1912b0f0, 5);
    r5[6] = 200;
    r5[8] = 200;
    r5[15] = 2;
    r5[0x28..0x30].copy_from_slice(&42u64.to_le_bytes());
    r5[0x94..0xac].fill(0);
    r5[0x94..0x96].copy_from_slice(&0xf0beu16.to_le_bytes());
    r5[0x98..0x9c].copy_from_slice(&41127u32.to_le_bytes());
    r5[0x9c..0xa0].copy_from_slice(&388u32.to_le_bytes());
    r5[0xa0..0xa2].copy_from_slice(&[94, 20]);
    r5[0xdc..0xe0].fill(0xff);
    let expected = new_assembly_record_for_display(&r5, pc::V30002_DISPLAY)?;
    let mut preview = expected.clone();
    preview[0x28..0x30].fill(0xff);
    assert_eq!(preview[0x9c], 0x84);
    verify_assembly_preview(&expected, &preview)?;
    let mut stale = expected.clone();
    stale[0x9c..0xa0].copy_from_slice(&407u32.to_le_bytes());
    assert!(verify_assembly_preview(&stale, &preview).is_err());
    for offset in (0..0x24).chain(0x28..0xe4) {
        let mut fault = preview.clone();
        fault[offset] ^= if offset == 0xa2 { 4 } else { 1 };
        assert!(
            verify_assembly_preview(&expected, &fault).is_err(),
            "offset {offset:x}"
        );
    }
    for allocate in [false, true] {
        let descriptor = assembly_descriptor_for(&expected, allocate, pc::V30002_DISPLAY)?;
        assert_eq!(descriptor[0x21], u8::from(!allocate));
        assert_eq!(descriptor[0x8c], 0x84);
    }

    let mut base = assembly_record(0xE604, 224_855_692, 4);
    base[0x0F] = 0; // explicit zero revision
    base[0x02..0x04].copy_from_slice(&((own_account >> 48) as u16).to_le_bytes());
    base[0x04..0x06].copy_from_slice(&((own_account >> 32) as u16).to_le_bytes());
    base[0x14..0x18].copy_from_slice(&(own_account as u32).to_le_bytes());
    base[0x32] = 2; // nonzero pity must be cleared
    base[0xDC..0xE0].copy_from_slice(&3u32.to_le_bytes());
    // Distinct stage-one payload marker bytes that must survive pairing unchanged.
    base[0x34..0x38].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    base[0x38..0x3C].copy_from_slice(&0x0000_BEEFu32.to_le_bytes());

    let mut clean = base.clone();
    clean[0x0A] = 0;
    clean[0x0B] = 0;
    clean[0x0E] = 0;

    for display in [pc::DISPLAY, pc::V30002_DISPLAY, pc::V30101_DISPLAY] {
        let expected_desc = assembly_descriptor_for(&clean, false, display)?;
        let expected_fixed = new_assembly_record_for_display(&clean, display)?;
        assert_eq!(&expected_fixed[0x0A..0x0C], &[0, 0]);
        assert_eq!(expected_fixed[0x0E], 0);
        assert_eq!(expected_fixed[0x0F], 0);
        assert_eq!(expected_fixed[0x32], 0);
        assert_eq!(&expected_fixed[0x34..0xDC], &clean[0x34..0xDC]);

        for (b0a, b0b, b0e) in [
            (0x00, 0x00, 0x00),
            (0x00, 0x00, 0x01),
            (0x00, 0x00, 0x10),
            (0x01, 0x00, 0x00),
            (0x00, 0x02, 0x00),
            (0x34, 0x12, 0x10),
        ] {
            let mut template = base.clone();
            template[0x0A] = b0a;
            template[0x0B] = b0b;
            template[0x0E] = b0e;
            let snapshot = template.clone();

            assert_eq!(
                assembly_descriptor_for(&template, false, display)?,
                expected_desc
            );
            assert_eq!(
                new_assembly_record_for_display(&template, display)?,
                expected_fixed
            );
            // Source template bytes are never mutated.
            assert_eq!(template, snapshot);
            assert_eq!(&expected_fixed[0x34..0xDC], &snapshot[0x34..0xDC]);

            // Own ambient identity sets bit 25; foreign clears bit 25; absent keeps fixed.
            let own_built =
                new_assembly_record_for_ambient_for_display(&template, own_account, display)?;
            let other_built =
                new_assembly_record_for_ambient_for_display(&template, own_account ^ 1, display)?;
            let own_flags = u32::from_le_bytes(own_built[0x18..0x1C].try_into().unwrap_or([0; 4]));
            let other_flags =
                u32::from_le_bytes(other_built[0x18..0x1C].try_into().unwrap_or([0; 4]));
            assert_ne!(own_flags & BUILDER_OWN_IDENTITY_FLAG, 0);
            assert_eq!(other_flags & BUILDER_OWN_IDENTITY_FLAG, 0);
            assert_eq!(own_flags ^ other_flags, BUILDER_OWN_IDENTITY_FLAG);
            assert_eq!(
                assembly_record_in_context_for_display(
                    &template,
                    &json!({ BUILDER_AMBIENT_IDENTITY_FIELD: own_account.to_string() }),
                    display,
                )?,
                own_built
            );
            assert_eq!(
                assembly_record_in_context_for_display(&template, &json!({}), display)?,
                expected_fixed
            );
        }

        // Valid preview with [0xFF; 8] serial sentinel passes.
        let mut preview = expected_fixed.clone();
        preview[0x28..0x30].fill(0xFF);
        verify_assembly_preview(&expected_fixed, &preview)?;

        // Single-fault rejections: revision, flags, slot, transfer, serial.
        for (offset, xor) in [
            (0x0F, 0x01u8),
            (0x1B, 0x02),
            (0x38, 0x01),
            (0xDC, 0x01),
            (0x28, 0x01),
        ] {
            let mut bad = preview.clone();
            bad[offset] ^= xor;
            assert!(
                verify_assembly_preview(&expected_fixed, &bad).is_err(),
                "{display}: expected rejection for fault at offset {offset:#x}"
            );
        }
    }
    Ok(())
}
