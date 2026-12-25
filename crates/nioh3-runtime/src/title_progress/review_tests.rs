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

    // 2. Absent mode-table entry (selector = 99999) -> ALLOWED (native NULL branch).
    m.write_u32(state + 0x28, 99999);
    let absent = eligibility::decode(&m, PlayerBuild::Pc30002).unwrap();
    assert!(absent.allowed.contains(&59714));
    assert_eq!(absent.evidence[2], 99999);
    assert_eq!(absent.evidence[3], json!([mode_store, null, null]));

    // 3. Blocked mode-table entry (selector = 7655, bit 2 = 1) -> BLOCKED.
    m.write_u32(state + 0x28, 7655);
    assert!(eligibility::decode(&m, PlayerBuild::Pc30002).is_err());

    // 4. Event row (kind == 1) RB-tree order lookup at eval_owner + 0x10 (u16 key).
    let eval = m.base + EXPECTED_EVAL_OWNER_RVA;
    let event_def = profile.titles.iter().find(|t| t.kind == 1).unwrap();
    let event_head = g + 0xd8000;
    m.write_u64(eval + 0x10, event_head);
    m.write(event_head + 25, &[1]);
    m.write_u64(event_head + 8, event_head + 256);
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
