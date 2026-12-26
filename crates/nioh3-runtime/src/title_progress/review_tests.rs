// Combined synthetic title and prestige memory; no process discovery.
struct Paired {
    titles: SparseMemory,
    points: crate::prestige::test_fixture::Memory,
    text: Vec<u8>,
    data: Vec<u8>,
}
impl InventoryMemory for Paired {
    fn module_base(&self) -> u64 {
        self.titles.base
    }
    fn process(&self) -> InventoryProcess {
        self.titles.process()
    }
    fn recheck_creation_filetime(&self) -> Result<u64, RuntimeError> {
        self.titles.recheck_creation_filetime()
    }
    fn read(&self, at: u64, n: usize) -> Result<Vec<u8>, RuntimeError> {
        if let Some(rva) = at.checked_sub(self.titles.base) {
            let (data, start) = if rva >= 0x3bf0000 {
                (&self.data, 0x3bf0000)
            } else {
                (&self.text, 4096)
            };
            if let Some(i) = rva.checked_sub(start).map(|v| v as usize) {
                if let Some(bytes) = data.get(i..i + n) {
                    return Ok(bytes.to_vec());
                }
            }
        }
        self.titles.read(at, n).or_else(|_| self.points.read(at, n))
    }
}
impl ResourceWriteView for Paired {
    fn check_private_data(&self, at: u64, size: usize) -> Result<(), RuntimeError> {
        self.titles.check_private_data(at, size)
    }
}

impl ResourceWriteView for SparseMemory {
    fn check_private_data(&self, at: u64, size: usize) -> Result<(), RuntimeError> {
        if self
            .read_only
            .is_some_and(|p| (at..at + size as u64).contains(&p))
        {
            return Err(invalid("Read-only synthetic data"));
        }
        Ok(())
    }
}

pub(super) fn map_fixture(
    build: PlayerBuild,
    capacity: u64,
    claim_keys: &[u32],
    defeat_keys: &[u32],
) -> (SparseMemory, TitleIndexes, projection::ClaimReview) {
    let mut m = SparseMemory {
        base: 0x140000000,
        pid: 42,
        birth: Cell::new(77),
        regions: BTreeMap::new(),
        on_read_count: Cell::new(0),
        switch_owner_at_pass: None,
        read_only: None,
    };
    let at = 0x200000000 + build_layout(build).unwrap().claim_map_offset;
    let defeat_at = 0x200300000 + DEFEAT_MAP_OFFSET;
    for (address, arena, keys) in [
        (at, 0x300000000, claim_keys),
        (defeat_at, 0x400000000, defeat_keys),
    ] {
        let entries = keys
            .iter()
            .enumerate()
            .map(|(i, &key)| (key, arena + 0x30000 + i as u64 * 64, &[0u8; 28][..]))
            .collect::<Vec<_>>();
        write_hash_map(
            &mut m,
            address,
            arena,
            arena + 0x20000,
            capacity - 1,
            &entries,
        );
    }
    let claim_map = TitleMap::read(&m, at, CLAIM_MAP_MAX).unwrap();
    let defeats = TitleMap::read(&m, defeat_at, DEFEAT_MAP_MAX)
        .unwrap()
        .index_with(&m, std::convert::identity)
        .unwrap();
    let claims = claim_map.index_with(&m, std::convert::identity).unwrap();
    let indexes = TitleIndexes {
        defeats,
        claims,
        claim_map,
        claim_at: at,
    };
    let proof = projection::ClaimReview::read(&m, at).unwrap();
    (m, indexes, proof)
}

#[test]
fn writable_claim_backing_covers_empty_maps_and_every_splice_during_forced_rehash() {
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        for count in [0, 8] {
            let keys = (1..=count).collect::<Vec<_>>();
            let (mut m, indexes, claims) = map_fixture(build, 8, &keys, &[38347]);
            let map = &indexes.claim_map;
            let plan = json!({"siblings":[{"id":27265,"before":"absent","after":"acquired"}]});
            let proof = claims.witness(&m, &plan).unwrap();
            assert_eq!(proof.checks.len(), map.insertion_cost());
            assert!(claims.can_insert(1));
            assert_eq!(map.count + 1 > map.mask + 1, count == 8);
            indexes.check_insertion(&m, &m).unwrap();
            let defeat = indexes.defeats[&38347];
            for address in [indexes.claim_at + 0x38, map.buckets + 127, map.sentinel + 8]
                .into_iter()
                .chain(indexes.claims.values().map(|n| n.address + 8))
            {
                m.read_only = Some(address);
                assert!(guards_match(&m, &proof.checks));
                assert!(indexes.check_insertion(&m, &m).is_err());
                defeat.check_defeat(&m).unwrap();
            }
            m.read_only = Some(defeat.address + 0x18);
            assert_eq!(read_word(&m, defeat.address + 0x18).unwrap(), 0);
            assert!(defeat.check_defeat(&m).is_err());
            indexes.check_insertion(&m, &m).unwrap();
        }
    }
}

fn guards_match(m: &SparseMemory, checks: &[Guard]) -> bool {
    checks.iter().all(|&check| {
        let (at, bytes) = match check {
            Guard::Byte(at, v) => (at, vec![v]),
            Guard::Word(at, v) => (at, v.to_le_bytes().to_vec()),
            Guard::Dword(at, v) => (at, v.to_le_bytes().to_vec()),
            Guard::Qword(at, v) => (at, v.to_le_bytes().to_vec()),
        };
        m.read(at, bytes.len()).is_ok_and(|actual| actual == bytes)
    })
}

fn hash_rows(m: &mut SparseMemory, handle: u64, arena: u64, entries: Vec<(u32, u32)>) {
    let mut cells = vec![[u32::MAX; 2]; 1024];
    for (key, index) in entries {
        let x = (key * 9) & 0x7fffffff;
        let y = x ^ (x >> 11);
        let mut slot = ((y << 15).wrapping_add(y).wrapping_add(key >> 16) % 1024) as usize;
        while cells[slot][0] != u32::MAX {
            slot = (slot + 1) % 1024
        }
        cells[slot] = [key, index];
    }
    m.write_u64(handle + 32, arena);
    m.write_u32(arena + 4, u32::MAX);
    m.write_u64(arena + 8, arena + 256);
    m.write_u64(arena + 16, arena + 256 + 8192);
    m.write(
        arena + 256,
        &cells
            .into_iter()
            .flatten()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>(),
    );
}
#[test]
fn title_progress_enhanced_pair_and_native_order() {
    let (mut m, mut profile) = build_valid_fixture();
    let p = m.base + EXPECTED_MANAGER_RVA;
    let eval = m.base + EXPECTED_EVAL_OWNER_RVA;
    let g = 0x600000000;
    let state = g + 0x10000;
    m.write(0x20051001c, &[0; 20]);
    m.write_u64(m.base + 0x4eb4d40, g);
    m.write_u64(g + 8, state);
    m.write(g, &[6]);
    m.write_u32(g + 4, 0);
    m.write(state + 16, &[1]);
    m.write_u32(state + 0x24, 2);
    m.write_u32(state + 0x28, 0);
    m.write(state + 0x2f1, &[1, 255]);
    m.write_u64(m.base + 0x4eb5100, g + 0x20000);
    m.write_u64(g + 0x20000, g + 0x30000);
    m.write(g + 0x30010, &[0; 2]);
    m.write(g + 0x30000 + 0x101af4, &[0]);
    m.write_u64(m.base + 0x4ebd120, g + 0x40000);
    m.write(g + 0x4003c, &[0; 5]);
    m.write_u64(m.base + 0x4ebd948, g + 0x50000);
    m.write_u32(g + 0x50008, 0);
    m.write_u64(m.base + 0x4ebd970, g + 0x60000);
    m.write_u64(g + 0x60008, 768);
    m.write_u64(p + 0x18, g + 0x70000);
    m.write_u64(g + 0x70000, g + 0x71000);
    m.write_u32(g + 0x71004, 3);
    m.write(g + 0x71000 + 8 + 80 + 12, &[1]);
    m.write_u64(p + 0x7f0, g + 0x80000);
    m.write_u64(g + 0x80000, g + 0x81000);
    m.write_u32(g + 0x81004, 9);
    hash_rows(
        &mut m,
        g + 0x70000,
        g + 0x90000,
        vec![(0x83, 1), (0x124, 2)],
    );
    hash_rows(
        &mut m,
        g + 0x80000,
        g + 0xa0000,
        CATEGORIES
            .iter()
            .enumerate()
            .map(|(i, &k)| (k, i as u32))
            .collect(),
    );
    hash_rows(
        &mut m,
        0x200410000,
        g + 0xb0000,
        profile
            .titles
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id, i as u32))
            .collect(),
    );
    hash_rows(
        &mut m,
        0x200420000,
        g + 0xc0000,
        (0..196).map(|i| (1000 + i, i)).collect(),
    );
    let head = g + 0xd0000;
    m.write_u64(eval, head);
    m.write(head + 25, &[1]);
    m.write_u64(head + 8, head + 256);
    m.write_u64(head + 256, head);
    m.write_u64(head + 256 + 16, head);
    m.write(head + 256 + 25, &[0]);
    m.write(head + 256 + 32, &805u16.to_le_bytes());
    m.write_u64(head + 256 + 40, head + 512);
    m.write_u64(head + 256 + 48, head + 520);
    m.write_u32(head + 512, 13368);
    m.write_u32(head + 516, 59714);
    assert!(eligibility::decode(&m, PlayerBuild::Pc30002)
        .unwrap()
        .allowed
        .contains(&59714));
    let mut pair = Paired {
        titles: m,
        points: crate::prestige::test_fixture::Memory::for_build(PlayerBuild::Pc30002),
        text: Vec::new(),
        data: Vec::new(),
    };
    if let Some(dir) = std::env::var_os("NIOH3_TITLE_SECTIONS") {
        let path = std::path::PathBuf::from(dir);
        let text_path = path.join("Nioh3_v3.0.2.0.text.bin");
        let data_path = path.join("Nioh3_v3.0.2.0.rdata.bin");
        if text_path.is_file() && data_path.is_file() {
            pair.text = std::fs::read(text_path).unwrap();
            pair.data = std::fs::read(data_path).unwrap();
            profile.sites = catalog_30002().unwrap().sites.clone();
        }
    }
    let locked = policy::once(
        &pair,
        PlayerBuild::Pc30002,
        None,
        None,
        WriterCapability::Unavailable,
        &profile,
    )
    .unwrap();
    let response = &locked.response["title_progress_review"];
    assert_eq!(
        response["titles"][428]["read_only_reason"],
        "writer_unavailable"
    );
    assert!(response["preview"].is_null());
    if !pair.text.is_empty() {
        let select = Selection {
            kind: 0,
            key: 805,
            target: 10,
            snapshot_id: response["snapshot_id"].as_str().unwrap().into(),
        };
        let read = || {
            policy::once(
                &pair,
                PlayerBuild::Pc30002,
                response["prestige_snapshot_id"].as_str(),
                Some(&select),
                WriterCapability::Ordinary,
                &profile,
            )
            .unwrap()
        };
        let review = read();
        assert!(review == read());
        assert!(valid_plan(review.plan()));
        assert_eq!(review.plan()["siblings"][0]["id"], 13368);
        assert_eq!(review.plan()["siblings"][1]["after"], "acquired");
        assert_ne!(review.expected.as_ref(), Some(&review.before));
        if let Some(dir) = std::env::var_os("NIOH3_TITLE_EVIDENCE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("synthetic-review.json"),
                review.response.to_string(),
            )
            .unwrap();
        }
    }
}

#[test]
fn selector_mode_table_allows_shura_8915_and_absent_entries_and_blocks_bit2() {
    let (mut m, profile) = build_valid_fixture();
    let p = m.base + EXPECTED_MANAGER_RVA;
    let g = 0x600000000;
    let state = g + 0x10000;
    m.write_u64(m.base + 0x4eb4d40, g);
    m.write_u64(g + 8, state);
    m.write(g, &[6]);
    m.write_u32(g + 4, 0);
    m.write(state + 16, &[1]);
    m.write_u32(state + 0x24, 2);
    m.write(state + 0x2f1, &[1, 255]);
    m.write_u64(m.base + 0x4eb5100, g + 0x20000);
    m.write_u64(g + 0x20000, g + 0x30000);
    m.write(g + 0x30010, &[0; 2]);
    m.write(g + 0x30000 + 0x101af4, &[0]);
    m.write_u64(m.base + 0x4ebd120, g + 0x40000);
    m.write(g + 0x4003c, &[0; 5]);
    m.write_u64(m.base + 0x4ebd948, g + 0x50000);
    m.write_u32(g + 0x50008, 0);
    m.write_u64(m.base + 0x4ebd970, g + 0x60000);
    m.write_u64(g + 0x60008, 768);
    m.write_u64(p + 0x18, g + 0x70000);
    m.write_u64(g + 0x70000, g + 0x71000);
    m.write_u32(g + 0x71004, 3);
    m.write(g + 0x71000 + 8 + 80 + 12, &[1]);
    m.write_u64(p + 0x7f0, g + 0x80000);
    m.write_u64(g + 0x80000, g + 0x81000);
    m.write_u32(g + 0x81004, 9);
    hash_rows(
        &mut m,
        g + 0x70000,
        g + 0x90000,
        vec![(0x83, 1), (0x124, 2)],
    );
    hash_rows(
        &mut m,
        g + 0x80000,
        g + 0xa0000,
        CATEGORIES
            .iter()
            .enumerate()
            .map(|(i, &k)| (k, i as u32))
            .collect(),
    );
    hash_rows(
        &mut m,
        0x200410000,
        g + 0xb0000,
        profile
            .titles
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id, i as u32))
            .collect(),
    );
    hash_rows(
        &mut m,
        0x200420000,
        g + 0xc0000,
        (0..196).map(|i| (1000 + i, i)).collect(),
    );
    // Mode table at [manager + 0x00], stride 0x198.
    let mode_handle = g + 0xe0000;
    let mode_store = g + 0xe1000;
    m.write_u64(p, mode_handle);
    m.write_u64(mode_handle, mode_store);
    m.write_u32(mode_store + 4, 2);
    // Row 0: selector 8915 (Shura Battlefield), flags = 0x04c31002 (bit 2 == 0 -> ALLOWED)
    m.write_u32(mode_store + 8 + 0x40, 0x04c31002);
    // Row 1: selector 7655 (tutorial/training), flags = 0x00882005 (bit 2 == 1 -> BLOCKED)
    m.write_u32(mode_store + 8 + 0x198 + 0x40, 0x00882005);
    hash_rows(&mut m, mode_handle, g + 0xf0000, vec![(8915, 0), (7655, 1)]);

    // 1. Shura Battlefield selector = 8915 -> ALLOWED, evidence binds selector + flags.
    m.write_u32(state + 0x28, 8915);
    let shura = eligibility::decode(&m, PlayerBuild::Pc30002).unwrap();
    assert!(shura.allowed.contains(&59714));
    assert_eq!(shura.evidence[2], 8915);
    assert_eq!(shura.evidence[3], json!([mode_store, 0, 0x04c31002u32]));

    assert!(guards_match(&m, &shura.checks));
    // A different permitted scene still invalidates this exact review.
    let scene = g + 0x30000;
    m.write(scene + 16, &2u16.to_le_bytes());
    assert!(eligibility::decode(&m, PlayerBuild::Pc30002).is_ok());
    assert!(!guards_match(&m, &shura.checks));
    m.write(scene + 16, &0u16.to_le_bytes());
    m.write_u64(g + 0x20000, 0);
    assert!(!guards_match(&m, &shura.checks));
    assert!(eligibility::decode(&m, PlayerBuild::Pc30002).is_err());
    m.write_u64(g + 0x20000, scene);
    m.write_u64(mode_handle, 1);
    assert!(!guards_match(&m, &shura.checks));
    assert!(eligibility::decode(&m, PlayerBuild::Pc30002).is_err());
    m.write_u64(mode_handle, mode_store);
    m.write(state + 0x2f1, &[0, 255]);
    assert!(!guards_match(&m, &shura.checks));
    assert!(matches!(eligibility::decode(&m, PlayerBuild::Pc30002),
        Err(RuntimeError::NativeDispatch { detail }) if detail == "Title progression flag is disabled"));
    m.write(state + 0x2f1, &[1, 255]);
    m.write_u32(mode_store + 8 + 0x40, 0x04c31006);
    assert!(!guards_match(&m, &shura.checks));
    assert!(eligibility::decode(&m, PlayerBuild::Pc30002).is_err());
    m.write_u32(mode_store + 8 + 0x40, 0x04c31002);
    assert!(guards_match(&m, &shura.checks));

    // 2. Absent mode-table entry (selector = 99999) -> ALLOWED (native NULL branch).
    m.write_u32(state + 0x28, 99999);
    let absent = eligibility::decode(&m, PlayerBuild::Pc30002).unwrap();
    assert!(absent.allowed.contains(&59714));
    assert!(!guards_match(&m, &shura.checks));
    assert!(guards_match(&m, &absent.checks));
    assert_eq!(absent.evidence[2], 99999);
    assert_eq!(absent.evidence[3], json!([mode_store, null, null]));

    // 3. Blocked mode-table entry (selector = 7655, bit 2 = 1) -> BLOCKED.
    m.write_u32(state + 0x28, 7655);
    assert!(!guards_match(&m, &shura.checks));
    assert!(!guards_match(&m, &absent.checks));
    assert!(eligibility::decode(&m, PlayerBuild::Pc30002).is_err());

    // A matching reserved marker is ambiguous, even for a valid row index.
    m.write_u32(g + 0xf0000 + 4, 7655);
    for idx in [1u32, 2, u32::MAX] {
        m.write_u64(g + 0xf0000 + 16, g + 0xf0000 + 256 + 8);
        m.write_u64(g + 0xf0000 + 256, (u64::from(idx) << 32) | 7655);
        assert!(matches!(eligibility::decode(&m, PlayerBuild::Pc30002),
            Err(RuntimeError::NativeDispatch { detail }) if detail == "Ambiguous mode selector"));
    }

    // 4. Event row (kind == 1) RB-tree order lookup at eval_owner + 0x10 (u16 key).
    let eval = m.base + EXPECTED_EVAL_OWNER_RVA;
    let event_def = profile.titles.iter().find(|t| t.kind == 1).unwrap();
    let event_head = g + 0xd8000;
    m.write_u64(eval + 0x10, event_head);
    m.write(event_head + 25, &[1]);
    m.write_u64(event_head + 8, event_head + 256);
    m.write_u64(event_head + 256, event_head);
    m.write_u64(event_head + 256 + 16, event_head);
    m.write(event_head + 256 + 25, &[0]);
    m.write(event_head + 256 + 32, &(event_def.key as u16).to_le_bytes());
    m.write_u64(event_head + 256 + 40, event_head + 512);
    m.write_u64(event_head + 256 + 48, event_head + 516);
    m.write_u32(event_head + 512, event_def.id);
    let event_row = Title {
        id: event_def.id,
        category_id: event_def.category_id,
        kind: 1,
        key: event_def.key,
        count: Some(0),
        availability: Availability::Present,
        threshold: event_def.threshold,
        fame: event_def.fame,
        acquisition: Acquisition::Absent,
    };
    let ordered = eligibility::order(&m, &[&event_row], PlayerBuild::Pc30002).unwrap();
    assert_eq!(ordered, vec![event_def.id]);
}

#[test]
fn claim_insertions_check_empty_sentinel_vector_capacity_and_load() {
    let (mut m, _) = build_valid_fixture();
    let at = 0x200000000 + CLAIM_MAP_OFFSET;
    let buckets = 0x200600000;
    let head = 0x20060f000;
    let reset = |m: &mut SparseMemory| write_hash_map(m, at, buckets, head, 7, &[]);
    reset(&mut m);
    let plan = json!({"siblings":[{"id":27265,"before":"absent","after":"acquired"}]});
    let proof = |m: &SparseMemory| projection::ClaimReview::read(m, at).ok()?.witness(m, &plan);
    let valid = proof(&m).unwrap();
    assert_eq!(valid.insertions, vec![27265]);
    assert!(guards_match(&m, &valid.checks));
    for (slot, stale) in [
        (head, 0),
        (head + 8, 0),
        (head + 8, head + 0x40),
        (at + 0x20, buckets + 16 * 7),
        (at + 0x20, buckets + 16 * 9),
        (at + 0x28, buckets + 16 * 7),
        (at + 0x28, buckets + 16 * (MAX_MAP_BUCKETS + 1)),
        (at + 0x38, 0),
        (at + 0x38, 16),
    ] {
        m.write_u64(slot, stale);
        assert!(!guards_match(&m, &valid.checks));
        assert!(proof(&m).is_none(), "invalid vector or link at {slot:#x}");
        reset(&mut m);
    }
    for load in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MIN_POSITIVE] {
        m.write_u32(at, load.to_bits());
        assert!(proof(&m).is_none());
        reset(&mut m);
    }
    // No award requires neither a claim lookup nor allocation.
    m.write_u64(head + 8, 0);
    let no_award = json!({"siblings":[{"id":27265,"before":"absent","after":"absent"}]});
    let claims = projection::ClaimReview::read(&m, at).unwrap();
    assert!(claims.witness(&m, &no_award).unwrap().insertions.is_empty());
}

#[test]
fn claim_existing_update_and_new_award_have_distinct_rehash_requirements() {
    let (mut m, _) = build_valid_fixture();
    let at = 0x200000000 + CLAIM_MAP_OFFSET;
    let buckets = 0x200600000;
    let head = 0x20060f000;
    let node = 0x200610000;
    let existing = json!({"siblings":[{"id":27265,"before":"unacquired","after":"acquired"}]});
    let new_claim = json!({"siblings":[{"id":19133,"before":"absent","after":"acquired"}]});
    for count in [1u32, 8] {
        let entries = (0..count)
            .map(|i| (27265 + i, node + u64::from(i) * 64, &[0u8][..]))
            .collect::<Vec<_>>();
        write_hash_map(&mut m, at, buckets, head, 7, &entries);
        let claims = projection::ClaimReview::read(&m, at).unwrap();
        let update = claims.witness(&m, &existing).unwrap();
        let insert = claims.witness(&m, &new_claim).unwrap();
        assert!(update.insertions.is_empty());
        assert_eq!(insert.insertions, vec![19133]);
        assert!(guards_match(&m, &update.checks));
        assert!(guards_match(&m, &insert.checks));
        // Count eight forces growth at load 1. Both paths depend on reachability,
        // but only insertion can use the global forward link and vector capacity.
        m.write_u64(node, 0);
        assert!(!guards_match(&m, &insert.checks));
        let broken = projection::ClaimReview::read(&m, at).unwrap();
        assert!(broken.witness(&m, &new_claim).is_none());
        assert!(broken.witness(&m, &existing).is_some());
        write_hash_map(&mut m, at, buckets, head, 7, &entries);
        m.write_u64(node + 8, 0);
        assert!(projection::ClaimReview::read(&m, at)
            .unwrap()
            .witness(&m, &new_claim)
            .is_none());
        write_hash_map(&mut m, at, buckets, head, 7, &entries);
        m.write_u64(at + 0x38, 64);
        let broken = projection::ClaimReview::read(&m, at).unwrap();
        assert!(broken.witness(&m, &new_claim).is_none());
        assert!(broken.witness(&m, &existing).is_some());
    }
}

#[test]
fn defeat_witness_rejects_same_header_replacement_erasure_rehash_and_chain_changes() {
    let (mut m, _) = build_valid_fixture();
    let at = 0x200300000 + DEFEAT_MAP_OFFSET;
    let buckets = 0x200500000;
    let head = 0x20050f000;
    let node = 0x200510000;
    let key = 38347;
    let other = 57764;
    let read = |m: &SparseMemory| TitleMap::read(m, at, DEFEAT_MAP_MAX).unwrap();
    write_hash_map(&mut m, at, buckets, head, 7, &[(key, node, &[0; 8])]);
    let map = read(&m);
    let witness = map.defeat_witness(&m, at, key).unwrap();
    assert_eq!(witness.bucket, 5);
    assert_eq!(witness.node, node);
    assert!(guards_match(&m, &witness.checks));
    write_hash_map(&mut m, at, buckets, head, 7, &[(other, node + 64, &[0; 8])]);
    assert_eq!(read(&m), map);
    assert_eq!(read_word(&m, node + 16).unwrap(), key);
    assert_eq!(read_word(&m, node + 24).unwrap(), 0);
    assert!(!guards_match(&m, &witness.checks));
    assert!(read(&m).defeat_witness(&m, at, key).is_err());
    write_hash_map(&mut m, at, buckets, head, 7, &[]);
    assert!(!guards_match(&m, &witness.checks));
    write_hash_map(&mut m, at, buckets, head, 15, &[(key, node, &[0; 8])]);
    assert!(!guards_match(&m, &witness.checks));

    let collision = (1..key)
        .find(|&k| map_bucket(k, 7) == witness.bucket)
        .unwrap();
    let tail = node + 128;
    write_hash_map(
        &mut m,
        at,
        buckets,
        head,
        7,
        &[(key, node, &[0; 8]), (collision, tail, &[0; 8])],
    );
    let chained = read(&m).defeat_witness(&m, at, key).unwrap();
    assert!(guards_match(&m, &chained.checks));
    m.write_u64(tail + 8, head);
    assert!(!guards_match(&m, &chained.checks));
    m.write_u64(tail + 8, node);
    m.write_u32(tail + 16, key);
    assert!(!guards_match(&m, &chained.checks));
}

#[test]
fn evaluator_lower_bound_checks_the_suffix_after_equality_for_every_kind() {
    let (mut m, profile) = build_valid_fixture();
    let eval = m.base + EXPECTED_EVAL_OWNER_RVA;
    for (kind, key) in [(0, 805), (1, 101), (2, 38347)] {
        let rows = profile
            .titles
            .iter()
            .filter(|d| (d.kind, d.key) == (kind, key))
            .map(|d| Title {
                id: d.id,
                category_id: d.category_id,
                kind,
                key,
                count: Some(0),
                availability: Availability::Present,
                threshold: d.threshold,
                fame: d.fame,
                acquisition: Acquisition::Absent,
            })
            .collect::<Vec<_>>();
        assert!(!rows.is_empty());
        let refs = rows.iter().collect::<Vec<_>>();
        let ids = rows.iter().map(|s| s.id).collect::<Vec<_>>();
        let head = 0x600000000 + u64::from(kind) * 0x10000;
        let root = head + 256;
        let left = root + 256;
        let start = left + 256;
        m.write_u64(eval + u64::from(kind) * 16, head);
        m.write(head + 25, &[1]);
        m.write_u64(head + 8, root);
        for (node, value) in [(root, key), (left, key - 1)] {
            m.write_u64(node, head);
            m.write_u64(node + 16, head);
            m.write(node + 25, &[0]);
            m.write_u32(node + 32, value);
        }
        m.write_u64(root + 40, start);
        m.write_u64(root + 48, start + 4 * ids.len() as u64);
        for (i, id) in ids.iter().enumerate() {
            m.write_u32(start + i as u64 * 4, *id);
        }
        let order = |mem: &SparseMemory| eligibility::order(mem, &refs, PlayerBuild::Pc30002);
        assert_eq!(order(&m).unwrap(), ids);
        m.write_u64(root, left);
        assert_eq!(order(&m).unwrap(), ids);
        for child in [0, root, left + 1, left + 0x6000] {
            m.write_u64(root, child);
            assert!(order(&m).is_err());
        }
        m.write_u64(root, left);
        m.write(left + 25, &[1]);
        assert!(order(&m).is_err());
        m.write(left + 25, &[0]);
        m.write_u32(left + 32, key);
        assert!(order(&m).is_err());
        m.write_u32(left + 32, key - 1);
        m.write_u64(left + 16, left);
        assert!(order(&m).is_err());
        m.write_u64(left + 16, head);
        assert_eq!(order(&m).unwrap(), ids);
        // A 65-node suffix chain is strictly ordered and acyclic, but too deep.
        let mut parent = root;
        for n in 0..64u32 {
            let child = head + 0x1000 + u64::from(n) * 64;
            m.write_u64(parent + if n == 0 { 0 } else { 16 }, child);
            m.write_u64(child, head);
            m.write_u64(child + 16, head);
            m.write(child + 25, &[0]);
            m.write_u32(child + 32, key - 64 + n);
            parent = child;
        }
        assert!(order(&m).is_err());
    }
}
