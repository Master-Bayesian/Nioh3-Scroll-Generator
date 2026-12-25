#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;
use crate::character::{LiveItemContainer, ITEM_RECORD_BYTES};
use crate::inventory::InventoryProcess;
use crate::prestige::test_fixture::Memory as InnerMemory;
use std::cell::RefCell;
use std::collections::BTreeMap;
pub const BASE: u64 = 0x140000000;
pub const OWNER: u64 = 0x200000000;
pub const ACCOUNT: u64 = 0x400000000;
pub const NOW: u64 = 1_800_000_000;
pub struct Memory {
    inner: InnerMemory,
    build: PlayerBuild,
    pub edits: RefCell<BTreeMap<u64, u8>>,
    pub ingot_owned: bool,
    pub fail_read_container: Option<LiveItemContainer>,
}
impl Memory {
    pub fn put(&self, at: u64, data: &[u8]) {
        self.edits
            .borrow_mut()
            .extend(data.iter().enumerate().map(|(i, v)| (at + i as u64, *v)));
    }
    pub fn fixture() -> Self {
        Self::for_build(PlayerBuild::Pc202)
    }

    pub fn for_build(build: PlayerBuild) -> Self {
        let offsets = PlayerOffsets::for_build(build);
        let m = Self {
            inner: InnerMemory::for_build(build),
            build,
            edits: RefCell::new(BTreeMap::new()),
            ingot_owned: true,
            fail_read_container: None,
        };
        for (rva, bytes) in offsets.sites {
            m.put(BASE + rva, bytes);
        }
        for (i, v) in THRESHOLDS.iter().enumerate() {
            m.put(BASE + offsets.thresholds + i as u64 * 8, &v.to_le_bytes());
        }
        m.put(BASE + offsets.account, &ACCOUNT.to_le_bytes());
        m.put(OWNER + 0x30, &1234567890123u64.to_le_bytes());
        m.put(OWNER + 0x20, &12345u32.to_le_bytes());
        m.put(OWNER + offsets.glory, &12345u32.to_le_bytes());
        m.put(ACCOUNT + 0x21274, &12345u32.to_le_bytes());
        m.put(OWNER + offsets.clan, &7u32.to_le_bytes());
        m.put(ACCOUNT + 0x21220, &7u32.to_le_bytes());
        m.put(OWNER + offsets.sequence, &88u64.to_le_bytes());
        m.put(ACCOUNT + 0x21268, &88u64.to_le_bytes());
        m.put(ACCOUNT + 0x21280, &(NOW - 86400).to_le_bytes());
        m.put(ACCOUNT + 0x21380, &vec![0; 60 * 32]);
        for (index, id) in [3u32, 7, 50].iter().enumerate() {
            let at = ACCOUNT + 0x21380 + index as u64 * 32;
            m.put(at, &id.to_le_bytes());
            m.put(at + 0x10, &15915u64.to_le_bytes());
        }
        m
    }
}
impl InventoryMemory for Memory {
    fn module_base(&self) -> u64 {
        BASE
    }
    fn process(&self) -> InventoryProcess {
        self.inner.process()
    }
    fn recheck_creation_filetime(&self) -> Result<u64, RuntimeError> {
        Ok(77)
    }
    fn read(&self, at: u64, n: usize) -> Result<Vec<u8>, RuntimeError> {
        let mut original = None;
        for container in LiveItemContainer::ALL {
            let kind = match container {
                LiveItemContainer::Held => crate::pc30001::Container::Held,
                LiveItemContainer::Storage => crate::pc30001::Container::ScrollAux,
            };
            let start = crate::prestige::test_fixture::m_data(self.build) + kind.layout().0;
            let size = container.slots() * ITEM_RECORD_BYTES;
            if at == start && n == size {
                if self.fail_read_container == Some(container) {
                    return Err(fail("injected container read failure"));
                }
                let mut data = vec![0; size];
                if self.ingot_owned && container == LiveItemContainer::Held {
                    data[..2].copy_from_slice(&0xdf4du16.to_le_bytes());
                    data[0x18..0x1c].copy_from_slice(&0x200000u32.to_le_bytes());
                }
                original = Some(data);
            }
            if at == start - 8 && n == 8 {
                original = Some(
                    if container == LiveItemContainer::Held {
                        2500u64
                    } else {
                        4000u64
                    }
                    .to_le_bytes()
                    .to_vec(),
                );
            }
            if at == start + size as u64 && n == 8 {
                original = Some((container.slots() as u64).to_le_bytes().to_vec());
            }
        }
        if original.is_none() {
            if self.edits.borrow().range(at..at + n as u64).count() == n {
                original = Some(vec![0; n]);
            } else {
                original = Some(self.inner.read(at, n)?);
            }
        }
        let mut data = original.unwrap();
        for (address, value) in self.edits.borrow().range(at..at + n as u64) {
            data[(*address - at) as usize] = *value;
        }
        Ok(data)
    }
}
pub struct Writer<'a> {
    pub m: &'a Memory,
    pub writes: Vec<(u64, Vec<u8>)>,
    pub birth: u64,
    pub fail_at: Option<usize>,
    pub drop_write: bool,
}
impl<'a> Writer<'a> {
    pub fn new(m: &'a Memory) -> Self {
        Self {
            m,
            writes: vec![],
            birth: 77,
            fail_at: None,
            drop_write: false,
        }
    }
}
impl TargetProcess for Writer<'_> {
    fn pid(&self) -> u32 {
        42
    }
    fn read(&mut self, a: u64, n: usize) -> Result<Vec<u8>, RuntimeError> {
        self.m.read(a, n)
    }
    fn write(&mut self, a: u64, d: &[u8]) -> Result<(), RuntimeError> {
        self.writes.push((a, d.to_vec()));
        if self.fail_at == Some(self.writes.len()) {
            self.m.put(a, &d[..1]);
            return Err(fail("injected partial write"));
        }
        if !self.drop_write {
            self.m.put(a, d);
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
#[test]
fn each_resource_changes_only_its_exact_fields_and_preserves_neighbors() {
    for (field, clan, value, widths) in [
        ("ingot", 0, INGOT_MAX, vec![8]),
        ("fragments", 0, 0, vec![4]),
        ("glory", 0, GLORY_MAX, vec![4, 4]),
        ("clan_rank", 3, 9, vec![8]),
        ("clan_rank", 7, 0, vec![8]),
    ] {
        let m = Memory::fixture();
        let before = snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap();
        let original = m.edits.borrow().clone();
        let (next, patches) = before.plan(field, clan, value).unwrap();
        let mut w = Writer::new(&m);
        assert_eq!(
            apply_at(&m, &mut w, &before, field, clan, value, NOW),
            LiveEditOutcome::Verified
        );
        assert_eq!(
            w.writes.iter().map(|(_, b)| b.len()).collect::<Vec<_>>(),
            widths
        );
        assert_eq!(snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap(), next);
        let mut edited = m.edits.borrow().clone();
        for patch in patches {
            for i in 0..patch.before.len() {
                edited.insert(
                    patch.address + i as u64,
                    original[&(patch.address + i as u64)],
                );
            }
        }
        assert_eq!(edited, original);
    }
}
#[test]
fn bounds_missing_ownership_and_noops_never_write() {
    let mut m = Memory::fixture();
    let s = snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap();
    for (f, c, v) in [
        ("ingot", 0, INGOT_MAX + 1),
        ("fragments", 0, FRAGMENTS_MAX + 1),
        ("glory", 0, GLORY_MAX + 1),
        ("ingot", 0, u64::MAX),
        ("clan_rank", 3, 10),
        ("clan_rank", 49, 9),
        ("glory", 3, 1),
        ("unknown", 0, 1),
        ("glory", 0, 12345),
    ] {
        assert!(s.plan(f, c, v).is_err());
    }
    m.ingot_owned = false;
    assert!(snapshot_at(&m, NOW, PlayerBuild::Pc202)
        .unwrap()
        .plan("ingot", 0, 1)
        .is_err());
}
#[test]
fn pid_reuse_stale_values_and_partial_glory_writes_are_distinguished() {
    let m = Memory::fixture();
    let s = snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap();
    let mut w = Writer::new(&m);
    w.birth = 78;
    assert!(matches!(
        apply_at(&m, &mut w, &s, "glory", 0, 99, NOW),
        LiveEditOutcome::Rejected(_)
    ));
    assert!(w.writes.is_empty());
    w.birth = 77;
    w.fail_at = Some(2);
    assert!(matches!(
        apply_at(&m, &mut w, &s, "glory", 0, 99, NOW),
        LiveEditOutcome::Uncertain(_)
    ));
    assert_eq!(w.writes.len(), 2);
    assert!(snapshot_at(&m, NOW, PlayerBuild::Pc202).is_err());
    let m = Memory::fixture();
    let s = snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap();
    m.put(OWNER + 0x20, &99u32.to_le_bytes());
    let mut w = Writer::new(&m);
    assert!(matches!(
        apply_at(&m, &mut w, &s, "fragments", 0, 8, NOW),
        LiveEditOutcome::Rejected(_)
    ));
    assert!(w.writes.is_empty());
}
#[test]
fn native_boundaries_tenure_steps_and_each_rank_are_exact() {
    for (i, t) in THRESHOLDS.iter().enumerate() {
        assert_eq!(rank(*t), i);
        if i > 0 {
            assert_eq!(rank(t - 1), i - 1);
        }
    }
    assert_eq!(tenure_credit(86_400_000_000, 0).unwrap(), 200);
    assert_eq!(tenure_credit(86_400_000_000 - 1, 0).unwrap(), 0);
    assert_eq!(tenure_credit(1, 2).unwrap(), 0);
    let m = Memory::fixture();
    let mut s = snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap();
    s.clans[0].tenure = 3200;
    assert!(s.plan("clan_rank", 3, 1).is_err());
    assert_eq!(s.plan("clan_rank", 3, 9).unwrap().0.clans[0].stored, 56800);
}
#[test]
fn corrupted_maps_mirrors_thresholds_and_signatures_fail_closed() {
    for kind in 0..5 {
        let m = Memory::fixture();
        match kind {
            0 => m.put(OWNER + 0x62dc, &4u32.to_le_bytes()),
            1 => m.put(ACCOUNT + 0x21380 + 32, &3u32.to_le_bytes()),
            2 => m.put(BASE + SITES[0].0, &[0]),
            3 => m.put(BASE + 0x3bdcb30, &1u64.to_le_bytes()),
            _ => m.put(OWNER + 0x20, &u32::MAX.to_le_bytes()),
        }
        assert!(snapshot_at(&m, NOW, PlayerBuild::Pc202).is_err());
    }
}

#[test]
fn differing_glory_markers_block_glory_but_preserve_unrelated_resource_edits() {
    let m = Memory::fixture();
    m.put(OWNER + 0x62d0, &100u64.to_le_bytes());
    let before = snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap();
    assert_eq!(before.json()["player_resources"]["glory_editable"], false);
    assert!(before.plan("glory", 0, 99).is_err());
    let mut writer = Writer::new(&m);
    assert_eq!(
        apply_at(&m, &mut writer, &before, "fragments", 0, 99, NOW),
        LiveEditOutcome::Verified
    );
    assert_eq!(writer.writes.len(), 1);
    let after = snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap();
    assert_eq!(after.sequence, 88);
    assert_eq!(after.player_sequence, 100);
    assert_eq!(after.glory, before.glory);
    m.put(OWNER + 0x62d0, &88u64.to_le_bytes());
    assert_eq!(
        snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap().json()["player_resources"]
            ["glory_editable"],
        true
    );
}

#[test]
fn pc30002_rejects_changed_resource_signature_trailing_bytes() {
    let build = PlayerBuild::Pc30002;
    for rva in [0x248A7DE, 0x2B7EF21, 0x248A7F0, 0x2B7EE85] {
        let m = Memory::for_build(build);
        snapshot_at(&m, NOW, build).unwrap();
        let trailing_byte = BASE + rva + 15;
        let original = m.read(trailing_byte, 1).unwrap()[0];
        m.put(trailing_byte, &[original ^ 1]);
        assert_eq!(
            snapshot_at(&m, NOW, build).unwrap_err().to_string(),
            fail("native signature changed").to_string(),
            "RVA {rva:#x}",
        );
    }
}

#[test]
fn pc30002_glory_requires_equal_mirrors_and_other_resources_remain_editable() {
    let build = PlayerBuild::Pc30002;
    let m = Memory::for_build(build);
    let reviewed = snapshot_at(&m, NOW, build).unwrap();
    let mut writer = Writer::new(&m);
    assert!(matches!(
        apply_at(&m, &mut writer, &reviewed, "glory", 0, 500, NOW),
        LiveEditOutcome::Verified
    ));
    assert_eq!(writer.writes[1].0, OWNER + 0x6344);
    m.put(OWNER + 0x6344, &501u32.to_le_bytes());
    let desynced = snapshot_at(&m, NOW, build).unwrap();
    assert_eq!(desynced.json()["player_resources"]["glory_editable"], false);
    assert!(desynced.plan("glory", 0, 502).is_err());
    assert!(desynced.plan("ingot", 0, 42).is_ok());
    assert!(snapshot_at(&m, NOW, PlayerBuild::Pc202).is_err());
}

#[test]
fn pc30101_glory_and_shifted_player_offsets_and_signatures() {
    let build = PlayerBuild::Pc30101;
    let m = Memory::for_build(build);
    let reviewed = snapshot_at(&m, NOW, build).unwrap();
    let mut writer = Writer::new(&m);
    assert!(matches!(
        apply_at(&m, &mut writer, &reviewed, "glory", 0, 777, NOW),
        LiveEditOutcome::Verified
    ));
    assert_eq!(writer.writes[1].0, OWNER + 0x634c);
    m.put(OWNER + 0x634c, &778u32.to_le_bytes());
    let desynced = snapshot_at(&m, NOW, build).unwrap();
    assert_eq!(desynced.json()["player_resources"]["glory_editable"], false);
    assert!(desynced.plan("glory", 0, 779).is_err());
    assert!(desynced.plan("ingot", 0, 42).is_ok());
    assert!(snapshot_at(&m, NOW, PlayerBuild::Pc30002).is_err());
    for rva in [0x248E42A, 0x2B830BD, 0x248E43C, 0x2B83021] {
        let m = Memory::for_build(build);
        snapshot_at(&m, NOW, build).unwrap();
        let trailing_byte = BASE + rva + 15;
        let original = m.read(trailing_byte, 1).unwrap()[0];
        m.put(trailing_byte, &[original ^ 1]);
        assert_eq!(
            snapshot_at(&m, NOW, build).unwrap_err().to_string(),
            fail("native signature changed").to_string(),
            "RVA {rva:#x}",
        );
    }
}

#[test]
fn ingot_ownership_container_failures_do_not_block_other_resources() {
    for build in [
        PlayerBuild::Pc202,
        PlayerBuild::Pc30002,
        PlayerBuild::Pc30101,
    ] {
        // Happy paths: Owned and Absent.
        let mut owned = Memory::for_build(build);
        let snap_owned = snapshot_at(&owned, NOW, build).unwrap();
        assert_eq!(
            snap_owned.ingot_ownership_state(),
            IngotOwnershipState::Owned
        );
        assert_eq!(snap_owned.ingot_ownership_reason(), None);
        assert_eq!(
            snap_owned.json()["player_resources"]["ingot_ownership_state"],
            "owned"
        );
        assert!(snap_owned.json()["player_resources"]["ingot_ownership_reason"].is_null());

        owned.ingot_owned = false;
        let snap_absent = snapshot_at(&owned, NOW, build).unwrap();
        assert_eq!(
            snap_absent.ingot_ownership_state(),
            IngotOwnershipState::Absent
        );
        assert_eq!(snap_absent.ingot_ownership_reason(), None);
        assert_eq!(snap_absent.json()["player_resources"]["ingot_owned"], false);
        assert_eq!(
            snap_absent.json()["player_resources"]["ingot_ownership_state"],
            "absent"
        );
        assert!(snap_absent.plan("ingot", 0, 42).is_err());

        // Degraded container paths: Held and Storage (read_failed, framing_mismatch, unrecognized_item_flags).
        for (container, mode, expected_reason) in [
            (
                LiveItemContainer::Held,
                "read_failed",
                IngotOwnershipReason::HeldReadFailed,
            ),
            (
                LiveItemContainer::Held,
                "framing",
                IngotOwnershipReason::HeldFramingMismatch,
            ),
            (
                LiveItemContainer::Held,
                "flags",
                IngotOwnershipReason::HeldUnrecognizedItemFlags,
            ),
            (
                LiveItemContainer::Storage,
                "read_failed",
                IngotOwnershipReason::StorageReadFailed,
            ),
            (
                LiveItemContainer::Storage,
                "framing",
                IngotOwnershipReason::StorageFramingMismatch,
            ),
            (
                LiveItemContainer::Storage,
                "flags",
                IngotOwnershipReason::StorageUnrecognizedItemFlags,
            ),
        ] {
            let mut m = Memory::for_build(build);
            let kind = match container {
                LiveItemContainer::Held => crate::pc30001::Container::Held,
                LiveItemContainer::Storage => crate::pc30001::Container::ScrollAux,
            };
            let start = crate::prestige::test_fixture::m_data(build) + kind.layout().0;
            let size = container.slots() * ITEM_RECORD_BYTES;
            match mode {
                "read_failed" => m.fail_read_container = Some(container),
                "framing" => m.put(start + size as u64, &9999u64.to_le_bytes()),
                "flags" => {
                    let slot_addr = start + ITEM_RECORD_BYTES as u64;
                    m.put(slot_addr, &0x1234u16.to_le_bytes());
                    m.put(slot_addr + 0x18, &0u32.to_le_bytes());
                }
                _ => unreachable!(),
            }
            let snap = snapshot_at(&m, NOW, build).unwrap();
            assert_eq!(
                snap.ingot_ownership_state(),
                IngotOwnershipState::Unavailable,
                "{build:?} {container:?} {mode}"
            );
            assert_eq!(
                snap.ingot_ownership_reason(),
                Some(expected_reason),
                "{build:?} {container:?} {mode}"
            );
            let json = snap.json();
            assert_eq!(json["player_resources"]["ingot_owned"], false);
            assert_eq!(
                json["player_resources"]["ingot_ownership_state"],
                "unavailable"
            );
            assert_eq!(
                json["player_resources"]["ingot_ownership_reason"],
                expected_reason.as_str()
            );
            assert_eq!(snap.glory, 12345);
            assert_eq!(snap.fragments, 12345);
            assert_eq!(snap.clans.len(), 3);
            // Ingot writes remain fail-closed.
            assert!(snap.plan("ingot", 0, 42).is_err());
            let mut writer = Writer::new(&m);
            assert!(matches!(
                apply_at(&m, &mut writer, &snap, "ingot", 0, 42, NOW),
                LiveEditOutcome::Rejected(_)
            ));
            assert!(writer.writes.is_empty());
            // Glory, Soul Fragments, and Clan Rank remain cleanly editable.
            assert_eq!(
                apply_at(&m, &mut writer, &snap, "fragments", 0, 54321, NOW),
                LiveEditOutcome::Verified
            );
            let snap2 = snapshot_at(&m, NOW, build).unwrap();
            assert_eq!(snap2.fragments, 54321);
            assert_eq!(
                apply_at(&m, &mut writer, &snap2, "glory", 0, 500, NOW),
                LiveEditOutcome::Verified
            );
            let snap3 = snapshot_at(&m, NOW, build).unwrap();
            assert_eq!(snap3.glory, 500);
            assert_eq!(
                apply_at(&m, &mut writer, &snap3, "clan_rank", 3, 9, NOW),
                LiveEditOutcome::Verified
            );
        }
    }
}
