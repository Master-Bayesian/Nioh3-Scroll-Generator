#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;
use crate::character::EQUIPMENT_OFFSET;
use crate::inventory::{InventoryProcess, CONTAINER_BIAS};
use std::cell::RefCell;
use std::collections::BTreeMap;

const BASE: u64 = 0x140000000;
const OWNER: u64 = 0x200000000;
pub(crate) fn m_data(build: PlayerBuild) -> u64 {
    match build {
        PlayerBuild::Pc202 => OWNER + EQUIPMENT_OFFSET - CONTAINER_BIAS,
        PlayerBuild::Pc30002 | PlayerBuild::Pc30101 => 0x310000000,
    }
}

pub struct Memory {
    data: RefCell<BTreeMap<u64, u8>>,
}
impl Memory {
    fn put(&self, at: u64, data: &[u8]) {
        self.data
            .borrow_mut()
            .extend(data.iter().enumerate().map(|(i, b)| (at + i as u64, *b)));
    }
    fn map(&self, offset: u64, rows: Vec<Vec<u8>>) {
        let map = OWNER + offset;
        let arena = OWNER
            + if matches!(offset, 0x5e68 | 0x5ed0 | 0x5ed8) {
                0x100000
            } else {
                0x200000
            };
        let sentinel = arena + 0x10000;
        let bucket = arena + 0x20000;
        self.put(map + 8, &sentinel.to_le_bytes());
        self.put(map + 0x10, &(rows.len() as u64).to_le_bytes());
        self.put(map + 0x18, &bucket.to_le_bytes());
        self.put(map + 0x30, &0u64.to_le_bytes());
        let nodes: Vec<_> = (0..rows.len())
            .map(|i| arena + 0x30000 + i as u64 * 64)
            .collect();
        self.put(
            bucket,
            &nodes.first().copied().unwrap_or(sentinel).to_le_bytes(),
        );
        self.put(
            bucket + 8,
            &nodes.last().copied().unwrap_or(sentinel).to_le_bytes(),
        );
        for (i, row) in rows.iter().enumerate() {
            self.put(
                nodes[i] + 8,
                &if i == 0 { sentinel } else { nodes[i - 1] }.to_le_bytes(),
            );
            self.put(nodes[i] + 0x10, row);
        }
    }
    pub fn fixture() -> Self {
        Self::for_build(PlayerBuild::Pc202)
    }

    pub fn for_build(build: PlayerBuild) -> Self {
        let m = Self {
            data: RefCell::new(BTreeMap::new()),
        };
        use crate::pc30001::Container;
        let layout = build.character_layout();
        let offsets = PrestigeOffsets::for_build(build);
        let data = m_data(build);
        m.put(BASE + layout.player_pointer_rva, &OWNER.to_le_bytes());
        m.put(
            OWNER,
            &(BASE + layout.player_vtable_rva.unwrap()).to_le_bytes(),
        );
        m.put(
            BASE + layout.inventory_pointer_rva,
            &0x300000000u64.to_le_bytes(),
        );
        m.put(0x300000000, &data.to_le_bytes());
        if let Some(pc3) = build.pc3_build() {
            m.put(BASE + pc3.player() + 0x28, &0x200200000u64.to_le_bytes());
            m.put(0x200200000, &0x200300000u64.to_le_bytes());
            for kind in [Container::Equipment, Container::ScrollMain] {
                let (offset, stride, count) = kind.layout();
                m.put(
                    data + offset + (stride * count) as u64,
                    &(count as u64).to_le_bytes(),
                );
            }
        }
        m.put(BASE + build.wrapper_rva(), &0x300001000u64.to_le_bytes());
        m.put(0x300001000, &OWNER.to_le_bytes());
        for (rva, bytes) in offsets.sites {
            m.put(BASE + rva, bytes);
        }
        m.map(
            offsets.maps.0,
            CATEGORIES
                .iter()
                .map(|key| {
                    [
                        key.to_le_bytes(),
                        10u32.to_le_bytes(),
                        (if build.is_pc3() { 305u32 } else { 505 }).to_le_bytes(),
                        500u32.to_le_bytes(),
                    ]
                    .concat()
                })
                .collect(),
        );
        m.map(
            offsets.maps.1,
            BONUSES
                .iter()
                .map(|(key, cat)| {
                    let mut d = vec![0; 16];
                    d[..2].copy_from_slice(&key.to_le_bytes());
                    d[8..12].copy_from_slice(&1u32.to_le_bytes());
                    d[12..16].copy_from_slice(&if *cat == 2 { 80u32 } else { 40u32 }.to_le_bytes());
                    d
                })
                .collect(),
        );
        m
    }
}
impl InventoryMemory for Memory {
    fn module_base(&self) -> u64 {
        BASE
    }
    fn process(&self) -> InventoryProcess {
        InventoryProcess {
            pid: 42,
            creation_filetime: 77,
        }
    }
    fn recheck_creation_filetime(&self) -> Result<u64, RuntimeError> {
        Ok(77)
    }
    fn read(&self, at: u64, n: usize) -> Result<Vec<u8>, RuntimeError> {
        let d = self.data.borrow();
        (0..n)
            .map(|i| {
                d.get(&(at + i as u64))
                    .copied()
                    .ok_or_else(|| invalid("unmapped test read"))
            })
            .collect()
    }
}
#[cfg(test)]
struct Writer<'a> {
    m: &'a Memory,
    writes: Vec<(u64, Vec<u8>)>,
    birth: u64,
    fail: bool,
    drop_write: bool,
}
#[cfg(test)]
impl TargetProcess for Writer<'_> {
    fn pid(&self) -> u32 {
        42
    }
    fn read(&mut self, at: u64, n: usize) -> Result<Vec<u8>, RuntimeError> {
        self.m.read(at, n)
    }
    fn write(&mut self, at: u64, d: &[u8]) -> Result<(), RuntimeError> {
        self.writes.push((at, d.to_vec()));
        if self.fail {
            self.m.put(at, &d[..1]);
            return Err(invalid("partial write"));
        }
        if !self.drop_write {
            self.m.put(at, d);
        }
        Ok(())
    }
    fn write_code(&mut self, _: u64, _: &[u8]) -> Result<(), RuntimeError> {
        panic!("code writes forbidden")
    }
    fn allocate_executable_near(&mut self, _: u64, _: usize) -> Result<u64, RuntimeError> {
        panic!("allocation forbidden")
    }
    fn free_allocation(&mut self, _: u64) -> Result<(), RuntimeError> {
        panic!("allocation forbidden")
    }
    fn exited(&mut self) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    fn creation_filetime(&mut self) -> Result<Option<u64>, RuntimeError> {
        Ok(Some(self.birth))
    }
    fn close(&mut self) {}
}
#[cfg(test)]
fn writer(m: &Memory) -> Writer<'_> {
    Writer {
        m,
        writes: vec![],
        birth: 77,
        fail: false,
        drop_write: false,
    }
}

#[test]
fn snapshots_derive_independent_available_budgets_and_colliding_keys() {
    let m = Memory::fixture();
    let s = snapshot(&m, PlayerBuild::Pc202).unwrap();
    assert_eq!(s.categories.len(), 9);
    assert_eq!(s.categories[0].spent, 160);
    assert_eq!(s.categories[2].spent, 320);
    assert_eq!(s.json()["prestige"]["categories"][0]["available"], 340);
    assert_eq!(s.json()["prestige"]["categories"][2]["available"], 180);
}
#[test]
fn every_category_writes_exactly_its_budget_u32_and_preserves_all_other_bytes() {
    for key in CATEGORIES {
        let m = Memory::fixture();
        let before = snapshot(&m, PlayerBuild::Pc202).unwrap();
        let bytes_before = m.data.borrow().clone();
        let mut w = writer(&m);
        assert_eq!(
            apply(&m, &mut w, &before, key, 123),
            LiveEditOutcome::Verified
        );
        let at = before
            .categories
            .iter()
            .find(|r| r.id == key)
            .unwrap()
            .node
            .unwrap()
            + 0x1c;
        assert_eq!(w.writes.len(), 1);
        assert_eq!(w.writes[0].0, at);
        assert_eq!(w.writes[0].1.len(), 4);
        let mut after_bytes = m.data.borrow().clone();
        for i in 0..4 {
            after_bytes.insert(at + i, bytes_before[&(at + i)]);
        }
        assert_eq!(after_bytes, bytes_before);
    }
}
#[test]
fn stale_budget_or_allocation_rejects_before_writing() {
    for allocation in [false, true] {
        let m = Memory::fixture();
        let before = snapshot(&m, PlayerBuild::Pc202).unwrap();
        let at = if allocation {
            before.bonuses[0].1.unwrap() + 0x1c
        } else {
            before.categories[0].node.unwrap() + 0x1c
        };
        let original = word(&m, at).unwrap();
        m.put(at, &(original + 1).to_le_bytes());
        let mut w = writer(&m);
        assert!(matches!(
            apply(&m, &mut w, &before, CATEGORIES[0], 123),
            LiveEditOutcome::Rejected(_)
        ));
        assert!(w.writes.is_empty());
    }
}
#[test]
fn recycled_write_handle_is_refused() {
    let m = Memory::fixture();
    let s = snapshot(&m, PlayerBuild::Pc202).unwrap();
    let mut w = writer(&m);
    w.birth = 78;
    assert!(matches!(
        apply(&m, &mut w, &s, CATEGORIES[0], 123),
        LiveEditOutcome::Rejected(_)
    ));
    assert!(w.writes.is_empty());
}
#[test]
fn spent_above_earned_reports_invalid_prestige_state_without_writing() {
    let build = PlayerBuild::Pc30002;
    let memory = Memory::for_build(build);
    let reviewed = snapshot(&memory, build).unwrap();
    let category = &reviewed.categories[0];
    let earned_address = category.node.unwrap() + 0x1c;
    memory.put(earned_address, &(category.spent - 1).to_le_bytes());

    let error = snapshot(&memory, build).unwrap_err();
    assert!(matches!(error, RuntimeError::PrestigeStateInvalid { .. }));
    assert_eq!(error.code(), "PRESTIGE_STATE_INVALID");

    let mut writer = writer(&memory);
    assert!(matches!(
        apply(&memory, &mut writer, &reviewed, category.id, 123),
        LiveEditOutcome::Rejected(_)
    ));
    assert!(writer.writes.is_empty());
}

#[test]
fn invalid_budget_and_unknown_category_never_write() {
    let m = Memory::fixture();
    let s = snapshot(&m, PlayerBuild::Pc202).unwrap();
    for (key, value) in [
        (1, 100),
        (CATEGORIES[0], 2000),
        (CATEGORIES[0], u32::MAX),
        (CATEGORIES[0], 340),
    ] {
        let mut w = writer(&m);
        assert!(matches!(
            apply(&m, &mut w, &s, key, value),
            LiveEditOutcome::Rejected(_)
        ));
        assert!(w.writes.is_empty());
    }
}
#[test]
fn zero_available_and_exact_full_allocation_capacity_are_supported() {
    for available in [0, 1840] {
        let m = Memory::fixture();
        let s = snapshot(&m, PlayerBuild::Pc202).unwrap();
        let mut w = writer(&m);
        assert_eq!(
            apply(&m, &mut w, &s, CATEGORIES[0], available),
            LiveEditOutcome::Verified
        );
    }
}
#[test]
fn partial_or_dropped_writes_are_uncertain_and_never_rolled_back_or_retried() {
    for fail in [true, false] {
        let m = Memory::fixture();
        let s = snapshot(&m, PlayerBuild::Pc202).unwrap();
        let mut w = writer(&m);
        w.fail = fail;
        w.drop_write = !fail;
        assert!(matches!(
            apply(&m, &mut w, &s, CATEGORIES[0], 123),
            LiveEditOutcome::Uncertain(_)
        ));
        assert_eq!(w.writes.len(), 1);
    }
}
#[test]
fn corrupt_layouts_signatures_cycles_and_unknown_records_fail_closed() {
    for fault in 0..7 {
        let m = Memory::fixture();
        let s = snapshot(&m, PlayerBuild::Pc202).unwrap();
        match fault {
            0 => m.put(BASE + SITES[0].0, &[0]),
            1 => m.put(0x300001000, &0x200100000u64.to_le_bytes()),
            2 => m.put(OWNER + 0x5e68 + 0x30, &4096u64.to_le_bytes()),
            3 => m.put(OWNER + 0x5e68 + 0x10, &10u64.to_le_bytes()),
            4 => m.put(s.bonuses[0].1.unwrap() + 0x18, &9u32.to_le_bytes()),
            5 => m.put(s.categories[0].node.unwrap() + 0x10, &1u32.to_le_bytes()),
            _ => {
                let tail = s.categories[8].node.unwrap();
                m.put(tail + 8, &tail.to_le_bytes());
            }
        }
        assert!(snapshot(&m, PlayerBuild::Pc202).is_err(), "fault {fault}");
    }
}
#[test]
fn empty_maps_read_as_zero_but_missing_category_is_not_created() {
    let m = Memory::fixture();
    m.map(0x5e68, vec![]);
    m.map(0x5ea8, vec![]);
    let s = snapshot(&m, PlayerBuild::Pc202).unwrap();
    let mut w = writer(&m);
    assert!(s
        .categories
        .iter()
        .all(|r| r.node.is_none() && r.spent == 0 && r.earned == 0));
    assert!(matches!(
        apply(&m, &mut w, &s, CATEGORIES[0], 100),
        LiveEditOutcome::Rejected(_)
    ));
    assert!(w.writes.is_empty());
}

#[test]
fn pc30002_prestige_checks_shifted_maps_and_native_sites() {
    let build = PlayerBuild::Pc30002;
    let m = Memory::for_build(build);
    let reviewed = snapshot(&m, build).unwrap();
    assert_eq!(reviewed.categories[0].earned, 500);
    assert!(snapshot(&m, PlayerBuild::Pc202).is_err());
    let mut writer = writer(&m);
    assert!(matches!(
        apply(&m, &mut writer, &reviewed, CATEGORIES[0], 460),
        LiveEditOutcome::Verified
    ));
    let updated = snapshot(&m, build).unwrap();
    let public = updated.json();
    let row = &public["prestige"]["categories"][0];
    assert_eq!(row["rank"], 10);
    assert_eq!(row["fame"], 305);
    assert!(matches!(
        apply(&m, &mut writer, &reviewed, CATEGORIES[0], 450),
        LiveEditOutcome::Rejected(_)
    ));
    let empty = Memory::for_build(build);
    empty.map(0x5ed0, vec![]);
    empty.map(0x5f10, vec![]);
    assert!(snapshot(&empty, build)
        .unwrap()
        .categories
        .iter()
        .all(|r| r.node.is_none() && (r.rank, r.fame, r.earned) == (0, 0, 0)));
    m.put(BASE + PC30002_SITES[0].0, &[0]);
    assert!(snapshot(&m, build).is_err());
}

#[test]
fn pc30101_prestige_checks_shifted_maps_and_native_sites() {
    let build = PlayerBuild::Pc30101;
    let m = Memory::for_build(build);
    let reviewed = snapshot(&m, build).unwrap();
    assert_eq!(reviewed.categories[0].earned, 500);
    assert!(snapshot(&m, PlayerBuild::Pc30002).is_err());
    let mut writer = writer(&m);
    assert!(matches!(
        apply(&m, &mut writer, &reviewed, CATEGORIES[0], 460),
        LiveEditOutcome::Verified
    ));
    let empty = Memory::for_build(build);
    empty.map(0x5ed8, vec![]);
    empty.map(0x5f18, vec![]);
    assert!(snapshot(&empty, build)
        .unwrap()
        .categories
        .iter()
        .all(|r| r.node.is_none() && (r.rank, r.fame, r.earned) == (0, 0, 0)));
    m.put(BASE + PC30101_SITES[0].0, &[0]);
    assert!(snapshot(&m, build).is_err());
}

#[test]
fn prestige_fame_uses_the_caps_for_the_verified_build() {
    for (build, rank, fame, accepted) in [
        (PlayerBuild::Pc202, 22u32, 1100u32, true),
        (PlayerBuild::Pc202, 23, 1150, false),
        (PlayerBuild::Pc30002, 22, 1100, true),
        (PlayerBuild::Pc30002, 23, 1150, true),
        (PlayerBuild::Pc30002, 24, 1249, true),
        (PlayerBuild::Pc30002, 25, 1249, false),
        (PlayerBuild::Pc30002, 25, 1250, true),
        (PlayerBuild::Pc30002, 26, 1300, false),
        (PlayerBuild::Pc202, 22, 1101, false),
        (PlayerBuild::Pc202, 23, 1100, false),
        (PlayerBuild::Pc30002, 14, 572, true),
        (PlayerBuild::Pc30002, 17, 735, true),
        (PlayerBuild::Pc30002, 26, 1250, false),
        (PlayerBuild::Pc30002, 25, 1251, false),
        (PlayerBuild::Pc30002, 25, u32::MAX, false),
    ] {
        let memory = Memory::for_build(build);
        let map = Map::read(&memory, OWNER + PrestigeOffsets::for_build(build).maps.0, 9).unwrap();
        let node = map
            .find(&memory, &CATEGORIES[0].to_le_bytes())
            .unwrap()
            .unwrap();
        memory.put(node + 0x14, &rank.to_le_bytes());
        memory.put(node + 0x18, &fame.to_le_bytes());
        let result = snapshot(&memory, build);
        if accepted {
            let category = &result.unwrap().categories[0];
            assert_eq!((category.rank, category.fame), (rank, fame));
        } else {
            assert!(matches!(
                result,
                Err(RuntimeError::PrestigeStateInvalid { .. })
            ));
        }
    }
}

#[test]
fn prestige_distinguishes_a_missing_character() {
    let memory = Memory::for_build(PlayerBuild::Pc30002);
    memory.put(BASE + PlayerBuild::Pc30002.wrapper_rva(), &[0; 8]);
    assert_eq!(
        snapshot(&memory, PlayerBuild::Pc30002),
        Err(RuntimeError::PrestigeCharacterUnloaded),
    );
}

#[test]
fn every_category_uses_the_shared_inclusive_thresholds() {
    let thresholds = [
        0, 20, 40, 60, 80, 105, 135, 170, 210, 255, 305, 355, 410, 470, 530, 595, 660, 730, 810,
        900, 1000, 1050, 1100, 1150, 1200, 1250,
    ];
    for id in CATEGORIES {
        for fame in 0..=1250 {
            let rank = thresholds.iter().take_while(|&&f| f <= fame).count() as u32 - 1;
            validate_rank(PlayerBuild::Pc30002, id, rank, fame).unwrap();
            for wrong in [rank.wrapping_sub(1), rank + 1] {
                assert!(validate_rank(PlayerBuild::Pc30002, id, wrong, fame).is_err());
            }
        }
    }
    for build in [PlayerBuild::Pc30002, PlayerBuild::Pc30101] {
        assert_eq!(
            crate::title_progress::rank_interval(build, u32::MAX)
                .unwrap()
                .rank,
            25
        );
    }
}
